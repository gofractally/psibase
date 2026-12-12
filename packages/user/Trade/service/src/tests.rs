//! The service and its queries on a test chain, with the real token
//! service, held to a second implementation of the standard
//! (`tests/model.rs`): after every action the result or the refusal, the
//! events, every query of every account, and the token service's holding
//! are compared.

#![cfg(test)]
#![allow(non_snake_case)]

mod bench;
mod model;

use crate::events as ev;
use crate::{Price, TakeResult, Wrapper};
use model::{Model, Px};
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::*;
use serde_json::{json, Value};

pub const TRADE: AccountNumber = Wrapper::SERVICE;

pub fn memo() -> Memo {
    Memo::new(String::new()).unwrap()
}

/// One request of the query service's pql doors, with `login` (empty: as nobody).
pub fn door(chain: &Chain, login: &str, post: psio::graphql::Post) -> Result<Vec<u8>, String> {
    let reply = match post {
        psio::graphql::Post::Schema => chain.get_auth(TRADE, "/pql-schema", login),
        psio::graphql::Post::Query(body) => chain.post_auth(TRADE, "/pql", HttpBody { contentType: "application/octet-stream".into(), body: body.to_vec().into() }, login),
    }
    .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!("status {}: {}", reply.status, String::from_utf8_lossy(&reply.body)));
    }
    Ok(reply.body.to_vec())
}

/// The three fields that are 128 bits wide are written by the client as
/// bare numbers; a JSON reader would make doubles of the large ones, so
/// every value of those names is made a string first.
fn keep_wide(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text;
    loop {
        let found = ["\"shares\":", "\"acc\":", "\"acc0\":"].iter().filter_map(|k| rest.find(k).map(|at| (at, k.len()))).min();
        let Some((at, len)) = found else { break };
        out.push_str(&rest[..at + len]);
        rest = &rest[at + len..];
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            out.push('"');
            out.push_str(&rest[..digits]);
            out.push('"');
            rest = &rest[digits..];
        }
    }
    out.push_str(rest);
    out
}

/// A query as `user` (nobody, for `None`), sent as pql: the whole reply.
pub fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Value {
    let login = user.map(|user| chain.login(user, TRADE).unwrap()).unwrap_or_default();
    ask_as(chain, &login, query)
}

pub fn ask_as(chain: &Chain, login: &str, query: &str) -> Value {
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(query, &psio::graphql::Variables::new(), Some(&handlers), |post| door(chain, login, post))
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    let answer = keep_wide(&answer);
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

/// The reply's data, which must have come without an error.
pub fn answer(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

/// A chain with the token service and trade, test tokens, and accounts
/// that hold them and accept deposits of them.
pub struct World {
    pub chain: Chain,
    pub tokens: Vec<u32>,
    pub accounts: Vec<AccountNumber>,
    pub issuer: AccountNumber,
    pub model: Model,
    /// The excess of the holding over the books, by token, when last looked at.
    dust: std::collections::BTreeMap<u32, u64>,
    logins: std::collections::BTreeMap<u64, String>,
    /// What a page that only ever applied trade's events holds (rule 12).
    pub page: Page,
    /// The candles the model's trades make at their blocks' times (Amendment 11).
    pub candles: model::Candles,
    /// The events of the action last checked, in the order they were sent.
    pub last: Vec<String>,
}

pub const CANDLE_FIELDS: &str = "start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades";

/// A candle of the model as the query answers it.
pub fn candle_json(start: u64, c: &model::Candle) -> Value {
    json!({ "start": start, "openQuote": c.open.0, "openBase": c.open.1, "highQuote": c.high.0, "highBase": c.high.1, "lowQuote": c.low.0, "lowBase": c.low.1,
        "closeQuote": c.close.0, "closeBase": c.close.1, "volumeBase": c.volume_base, "volumeQuote": c.volume_quote, "trades": c.trades })
}

pub const ORDER_FIELDS: &str = "id market side m x generation shares acc0 taken remaining claimable open page";

pub const NAMES: [&str; 5] = ["alice", "bob", "carol", "dave", "erin"];

impl World {
    pub fn new(chain: Chain, tokens: usize, accounts: usize, each: u64) -> World {
        let issuer = account!("mint");
        chain.new_account(issuer).unwrap();
        let accounts: Vec<AccountNumber> = NAMES[..accounts].iter().map(|n| n.parse::<AccountNumber>().unwrap()).collect();
        for a in &accounts {
            chain.new_account(*a).unwrap();
        }
        let t = Tokens::push_from(&chain, issuer);
        let mut ids = Vec::new();
        for _ in 0..tokens {
            let id = t.create(Precision::new(4).unwrap(), u64::MAX.into()).get().unwrap();
            t.mint(id, (each as u128 * accounts.len() as u128).try_into().map(|v: u64| v.into()).unwrap(), memo()).get().unwrap();
            for a in &accounts {
                let own = Tokens::push_from(&chain, *a);
                own.accept(id).get().unwrap();
                own.setState(id, 1).get().unwrap();
                t.transfer(id, Address::own(issuer), Address::own(*a), each.into(), memo(), vec![], 0, 0).get().unwrap();
            }
            ids.push(id);
        }
        World { chain, tokens: ids, accounts, issuer, model: Model::default(), dust: Default::default(), logins: Default::default(), page: Page::default(), candles: Default::default(), last: Vec::new() }
    }

    pub fn set_aside(&self, a: AccountNumber, token: u32, amount: u64) {
        let to = Address { trustee: a, beneficiary: TRADE, kind: 16, tag: String::new() };
        Tokens::push_from(&self.chain, a).transfer(token, Address::own(a), to, amount.into(), memo(), vec![], 0, 0).get().unwrap();
    }

    /// T2 and T3: the depositor's transfer, then `deposit`.
    pub fn deposit(&mut self, a: AccountNumber, token: u32, amount: u64) -> Result<(), String> {
        if amount > 0 {
            self.set_aside(a, token, amount);
        }
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).deposit(token, amount).get());
        let want = self.model.deposit(a.value, token, amount);
        same(&got, &want, "deposit");
        got
    }
    pub fn withdraw(&mut self, a: AccountNumber, token: u32, amount: u64) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).withdraw(token, amount).get());
        same(&got, &self.model.withdraw(a.value, token, amount), "withdraw");
        got
    }
    pub fn create(&mut self, a: AccountNumber, base: u32, quote: u32, x0: u64, y0: u64) -> Result<u32, String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).create(base, quote, x0, y0).get());
        same(&got, &self.model.create(a.value, base, quote, x0, y0), "create");
        got
    }
    pub fn join(&mut self, a: AccountNumber, market: u32, shares: u64) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).join(market, shares).get());
        same(&got, &self.model.join(a.value, market, shares), "join");
        got
    }
    pub fn leave(&mut self, a: AccountNumber, market: u32, shares: u64) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).leave(market, shares).get());
        same(&got, &self.model.leave(a.value, market, shares), "leave");
        got
    }
    pub fn place(&mut self, a: AccountNumber, market: u32, side: u8, p: Px, amount: u64) -> Result<u64, String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).place(market, side, p.0, p.1, amount).get());
        same(&got, &self.model.place(a.value, market, side, p, amount), "place");
        got
    }
    pub fn cancel(&mut self, a: AccountNumber, order: u64) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).cancel(order).get());
        same(&got, &self.model.cancel(a.value, order), "cancel");
        got
    }
    pub fn claim(&mut self, a: AccountNumber, order: u64) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).claim(order).get());
        same(&got, &self.model.claim(a.value, order), "claim");
        got
    }
    pub fn cancel_all(&mut self, a: AccountNumber, market: u32) -> Result<(), String> {
        self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).cancelAll(market).get());
        same(&got, &self.model.cancel_all(a.value, market), "cancelAll");
        got
    }
    pub fn take(&mut self, a: AccountNumber, market: u32, side: u8, amount: u64, limit: Option<Px>, rest: bool) -> Result<TakeResult, String> {
        // (The block the action goes into: a block is started after every action.)
        let now = self.stamp();
        let got = text(Wrapper::push_from(&self.chain, a).take(market, side, amount, limit.map(|(m, x)| Price { m, x }), rest).get());
        let want = self.model.take(a.value, market, side, amount, limit, rest).map(|(base, quote, fee, order)| TakeResult { base, quote, fee, order });
        same(&got, &want, "take");
        // A take that traded: the model's `traded` record, at the time of
        // its block, goes into the candles.
        if got.is_ok() {
            if let Some(traded) = self.model.events.iter().find(|e| e.starts_with("traded ")) {
                let w: Vec<&str> = traded.split(' ').collect();
                let n = |i: usize| w[i].parse::<u64>().unwrap();
                self.candles.trade(n(2) as u32, now, n(5), n(4));
            }
        }
        got
    }

    /// What the account's orders would pay in a token if all were
    /// collected now: what each has earned, and what is left of those on
    /// closed generations (from the model).
    pub fn owed(&self, a: AccountNumber, token: u32) -> u64 {
        let m = &self.model;
        m.orders.iter().filter(|(_, o)| o.owner == a.value).map(|(id, o)| {
            let k = &m.markets[o.market as usize - 1];
            let (remaining, claimable) = m.figures(*id);
            let (offered, other) = if o.side == 0 { (k.quote, k.base) } else { (k.base, k.quote) };
            (if other == token { claimable } else { 0 }) + (if offered == token && !m.is_open(*id) { remaining } else { 0 })
        }).sum()
    }

    /// Gives the model the time of the block being built, which the next
    /// action goes into (Amendment 12): before every action.
    pub fn stamp(&mut self) -> u64 {
        let status = self.chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
        self.model.now = status.current.time.ticks().div_euclid(1_000_000) as u64;
        self.model.block = status.current.blockNum;
        self.model.now
    }

    /// The time of the block being built, in whole seconds.
    pub fn now(&self) -> u64 {
        let status = self.chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
        status.current.time.ticks().div_euclid(1_000_000) as u64
    }

    /// Finishes the block being built and starts one at `at` seconds.
    pub fn block_at(&mut self, at: u64) -> u64 {
        self.chain.start_block_at(BlockTime::from_ticks(at as i64 * 1_000_000));
        self.logins.clear();
        assert_eq!(self.now(), at);
        at
    }

    /// Finishes the block being built and starts one whose time is the
    /// next multiple of `interval` seconds plus `plus`.
    pub fn block_at_next(&mut self, interval: u64, plus: u64) -> u64 {
        self.block_at((self.now() / interval + 1) * interval + plus)
    }

    /// `candles` of every market at each of the six intervals answers
    /// the newest 100 of what the model's trades make (Amendment 11). The
    /// index is a block behind: a block is finished first.
    pub fn audit_candles(&mut self, what: &str) {
        self.chain.start_block();
        let markets = self.model.markets.len() as u32;
        if markets == 0 {
            return;
        }
        let mut q = String::from("query { public {");
        for id in 1..=markets {
            for interval in model::CANDLE_INTERVALS {
                q += &format!(" c{id}_{interval}: candles(market: {id}, interval: {interval}) {{ pageInfo {{ hasNextPage }} nodes {{ {CANDLE_FIELDS} }} }}");
            }
        }
        q += " } }";
        let got = answer(&self.chain, None, &q)["public"].clone();
        for id in 1..=markets {
            for interval in model::CANDLE_INTERVALS {
                let all = self.candles.of(id, interval);
                let want = json!({ "pageInfo": { "hasNextPage": all.len() > 100 }, "nodes": all.iter().take(100).map(|(start, c)| candle_json(*start, c)).collect::<Vec<_>>() });
                assert_eq!(got[format!("c{id}_{interval}")], want, "candles of market {id} at {interval} s after {what}");
            }
        }
    }

    /// What the token service holds at an address, asked by `asker`.
    pub fn at(&self, asker: AccountNumber, token: u32, address: Address) -> u64 {
        Tokens::push_from(&self.chain, asker).getEscrow(token, address).get().unwrap().amount.value
    }
    /// T8: H(t), trade's holding.
    pub fn holding(&self, token: u32) -> u64 {
        self.at(TRADE, token, Address::own(TRADE))
    }

    fn login(&mut self, a: AccountNumber) -> String {
        if !self.logins.contains_key(&a.value) {
            let login = self.chain.login(a, TRADE).unwrap();
            self.logins.insert(a.value, login);
        }
        self.logins[&a.value].clone()
    }

    /// The events trade emitted since this was last called, as the
    /// model writes them. Finishes the block being built. The page
    /// applies each, in order.
    pub fn events(&mut self) -> Vec<String> {
        self.chain.start_block();
        let events: Vec<String> = self.chain.take_events().iter().filter(|e| e.service == TRADE).map(event_text).collect();
        for e in &events {
            self.page.apply(e);
        }
        events
    }

    /// The events of the action just run are the model's: the collects'
    /// `orderChanged` first and in the model's order (P8, Note 3 (68):
    /// the order the pages were collected in, within a page by id); all
    /// of them as a set.
    pub fn check_events(&mut self, what: &str) {
        let mut got = self.events();
        let mut want = self.model.events.clone();
        self.last = got.clone();
        let first = self.model.from_collects;
        assert_eq!(got[..first.min(got.len())], want[..first], "the collects' events, first and in order, of {what}");
        got.sort();
        want.sort();
        assert_eq!(got, want, "the events of {what}");
    }

    /// What the public queries must answer, from the model.
    fn public_wanted(&self) -> Value {
        let m = &self.model;
        let mut want = json!({ "markets": { "pageInfo": { "hasNextPage": false }, "nodes": m.markets.iter().enumerate().map(|(i, m)| json!({
            "id": i + 1, "base": m.base, "quote": m.quote, "poolBase": m.x, "poolQuote": m.y, "shares": m.t.to_string(), "feeBase": m.fx, "feeQuote": m.fy,
            // Amendment 16, R4: the first level of each side, by the rule of `levels`.
            "bestBid": m.best(0).map(|p| json!({ "m": p.0, "x": p.1 })), "bestAsk": m.best(1).map(|p| json!({ "m": p.0, "x": p.1 })),
        })).collect::<Vec<_>>() } });
        for id in 1..=m.markets.len() as u32 {
            let k = &m.markets[id as usize - 1];
            for side in 0..2u8 {
                let mut live: Vec<(Px, usize)> = k.levels.iter().filter(|((s, _), g)| *s == side && g.last().is_some_and(|g| g.open && g.r > 0)).map(|((_, p), g)| (*p, g.len() - 1)).collect();
                live.sort_by_key(|(p, _)| (p.1, p.0));
                if side == 0 {
                    live.reverse();
                }
                let nodes: Vec<Value> = live
                    .iter()
                    .map(|(p, g)| {
                        let gen = &k.levels[&(side, *p)][*g];
                        json!({ "m": p.0, "x": p.1, "generation": g, "remaining": gen.r, "shares": gen.s.to_string(), "acc": gen.acc.to_string() })
                    })
                    .collect();
                want[format!("l{id}_{side}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
            }
        }
        want
    }

    /// What the personal queries of `a` must answer, from the model.
    fn personal_wanted(&self, a: AccountNumber) -> Value {
        let m = &self.model;
        let mut want = json!({
            "balances": { "pageInfo": { "hasNextPage": false }, "nodes": m.balance.iter().filter(|((who, _), v)| *who == a.value && **v != 0).map(|((_, t), v)| json!({ "token": t, "amount": v })).collect::<Vec<_>>() },
            "poolShares": { "pageInfo": { "hasNextPage": false }, "nodes": m.markets.iter().enumerate().filter_map(|(i, m)| m.shares.get(&a.value).filter(|s| **s != 0).map(|s| json!({ "market": i + 1, "shares": s.to_string() }))).collect::<Vec<_>>() },
        });
        for id in 1..=m.markets.len() as u32 {
            let nodes: Vec<Value> = m
                .orders
                .iter()
                .filter(|(_, o)| o.owner == a.value && o.market == id)
                .map(|(oid, o)| {
                    let (remaining, claimable) = m.figures(*oid);
                    json!({ "id": oid, "market": id, "side": o.side, "m": o.p.0, "x": o.p.1, "generation": o.g, "shares": o.s.to_string(), "acc0": o.acc0.to_string(), "taken": o.taken, "remaining": remaining, "claimable": claimable, "open": m.is_open(*oid), "page": m.page_of(*oid) })
                })
                .collect();
            want[format!("o{id}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
        }
        want
    }

    /// What `orders(market: 0)` of `a` must answer: its orders of every
    /// market, by page then by id (from the model).
    fn every_order(&self, a: AccountNumber) -> Value {
        let m = &self.model;
        let mut nodes = Vec::new();
        for (page, ids) in m.pages.get(&a.value).cloned().unwrap_or_default().iter().enumerate() {
            for oid in ids {
                let o = &m.orders[oid];
                let (remaining, claimable) = m.figures(*oid);
                nodes.push(json!({ "id": oid, "market": o.market, "side": o.side, "m": o.p.0, "x": o.p.1, "generation": o.g, "shares": o.s.to_string(), "acc0": o.acc0.to_string(), "taken": o.taken, "remaining": remaining, "claimable": claimable, "open": m.is_open(*oid), "page": page }));
            }
        }
        json!(nodes)
    }

    /// THE AUDIT: every query of every account answers what the model
    /// holds; a page that only applied the events holds the same (the
    /// replay test of every query); and the token service holds what the
    /// model says (T6: at least the books, and the excess never shrinks).
    pub fn audit(&mut self, what: &str) {
        // The page is brought up to date first.
        self.events();
        let markets = self.model.markets.len() as u32;
        // Public.
        let mut q = String::from("query { public { markets { pageInfo { hasNextPage } nodes { id base quote poolBase poolQuote shares feeBase feeQuote bestBid { m x } bestAsk { m x } } }");
        for id in 1..=markets {
            for side in 0..2 {
                q += &format!(" l{id}_{side}: levels(market: {id}, side: {side}) {{ pageInfo {{ hasNextPage }} nodes {{ m x generation remaining shares acc }} }}");
            }
        }
        q += " } }";
        let got = answer(&self.chain, None, &q)["public"].clone();
        let want = self.public_wanted();
        assert_eq!(got, want, "the public queries after {what}");
        assert_eq!(self.page.public(), want, "the page that applied the events, public, after {what}");
        // `market(id)` answers what `markets` does.
        if markets > 0 {
            let one = answer(&self.chain, None, "query { public { market(id: 1) { id base quote poolBase poolQuote shares feeBase feeQuote bestBid { m x } bestAsk { m x } } } }");
            assert_eq!(one["public"]["market"], want["markets"]["nodes"][0], "market(1) after {what}");
        }

        // Personal.
        for a in self.accounts.clone() {
            let mut q = format!("query {{ me(user: \"{a}\") {{ balances {{ pageInfo {{ hasNextPage }} nodes {{ token amount }} }} poolShares {{ pageInfo {{ hasNextPage }} nodes {{ market shares }} }}");
            for id in 1..=markets {
                q += &format!(" o{id}: orders(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ {ORDER_FIELDS} }} }}");
            }
            // Amendment 16, R1: the orders of every market, by page then id.
            q += &format!(" o0: orders(market: 0) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {ORDER_FIELDS} }} }}");
            q += " } }";
            let login = self.login(a);
            let reply = ask_as(&self.chain, &login, &q);
            assert!(reply.get("errors").is_none(), "{q}: {reply}");
            let mut got = reply["data"]["me"].clone();
            let mut every = got.as_object_mut().unwrap().remove("o0").unwrap();
            while every["pageInfo"]["hasNextPage"] == json!(true) {
                let q = format!("query {{ me(user: \"{a}\") {{ orders(market: 0, after: \"{}\") {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {ORDER_FIELDS} }} }} }} }}", every["pageInfo"]["endCursor"].as_str().unwrap());
                let reply = ask_as(&self.chain, &login, &q);
                assert!(reply.get("errors").is_none(), "{q}: {reply}");
                let more = reply["data"]["me"]["orders"].clone();
                assert_eq!(every["nodes"].as_array().unwrap().len() % 100, 0, "a page before the last is full");
                every["nodes"].as_array_mut().unwrap().extend(more["nodes"].as_array().unwrap().iter().cloned());
                every["pageInfo"] = more["pageInfo"].clone();
            }
            assert_eq!(every["nodes"], self.every_order(a), "orders(market: 0) of {a} after {what}");
            // An account may have more orders in a market than a page of
            // the query holds (up to 256): the rest is read by the cursors.
            for id in 1..=markets {
                let list = format!("o{id}");
                while got[&list]["pageInfo"]["hasNextPage"] == json!(true) {
                    let after = got[&list]["nodes"].as_array().unwrap().last().unwrap()["id"].as_u64().unwrap();
                    let q = format!("query {{ me(user: \"{a}\") {{ orders(market: {id}, after: \"{after:016x}\") {{ pageInfo {{ hasNextPage }} nodes {{ {ORDER_FIELDS} }} }} }} }}");
                    let reply = ask_as(&self.chain, &login, &q);
                    assert!(reply.get("errors").is_none(), "{q}: {reply}");
                    let more = reply["data"]["me"]["orders"].clone();
                    assert_eq!(got[&list]["nodes"].as_array().unwrap().len() % 100, 0, "a page before the last is full");
                    got[&list]["nodes"].as_array_mut().unwrap().extend(more["nodes"].as_array().unwrap().iter().cloned());
                    got[&list]["pageInfo"] = more["pageInfo"].clone();
                }
            }
            let want = self.personal_wanted(a);
            assert_eq!(got, want, "the personal queries of {a} after {what}");
            assert_eq!(self.page.personal(a.value, markets), want, "the page of {a} that applied the events, after {what}");
        }

        // The token service.
        for t in self.tokens.clone() {
            let held = self.holding(t);
            assert_eq!(held, self.model.holding.get(&t).copied().unwrap_or(0), "trade's holding of token {t} after {what}");
            let books = self.model.books(t);
            assert!(held >= books, "token {t} after {what}: the holding {held} is below the books {books}");
            let dust = held - books;
            let before = self.dust.insert(t, dust).unwrap_or(0);
            assert!(dust >= before, "token {t} after {what}: the dust shrank from {before} to {dust}");
        }
    }

    /// `trades` of every market and `history` of every account in every
    /// market (and market 0) answer the newest 100 of what the page
    /// collected from the `traded` and `activity` events. The index is a
    /// block behind: a block is finished first.
    pub fn audit_lists(&mut self, what: &str) {
        self.audit_candles(what);
        let markets = self.model.markets.len() as u32;
        let mut q = String::from("query { public {");
        for id in 1..=markets {
            q += &format!(" t{id}: trades(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ market side base quote fee poolBase legs time block }} }}");
        }
        q += " } }";
        if markets > 0 {
            let got = answer(&self.chain, None, &q)["public"].clone();
            for id in 1..=markets {
                assert_eq!(got[format!("t{id}")], self.page.trades(id, &self.model), "trades of market {id} after {what}");
            }
        }
        for a in self.accounts.clone() {
            let mut q = format!("query {{ me(user: \"{a}\") {{");
            for id in 0..=markets {
                q += &format!(" h{id}: history(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ account market kind token amount base quote fee order time block }} }}");
            }
            // Amendment 16, R3: the entries of every market, newest first.
            q += " all: activity { pageInfo { hasNextPage } nodes { account market kind token amount base quote fee order time block } }";
            q += " } }";
            let login = self.login(a);
            let reply = ask_as(&self.chain, &login, &q);
            assert!(reply.get("errors").is_none(), "{q}: {reply}");
            for id in 0..=markets {
                assert_eq!(reply["data"]["me"][format!("h{id}")], self.page.history(a, Some(id), &self.model), "history of {a} in market {id} after {what}");
            }
            assert_eq!(reply["data"]["me"]["all"], self.page.history(a, None, &self.model), "activity of {a} after {what}");
        }
    }
}

/// A PAGE: what an open page holds, having started with the queries'
/// answers on an empty chain (nothing) and applied every event since, in
/// order, reading nothing else. Its answers must be the queries' (rule
/// 12, and the replay test of the app guide for every query).
#[derive(Default)]
pub struct Page {
    markets: std::collections::BTreeMap<u32, [u64; 7]>,
    /// (market, side, m, x) to its generations: (remaining, shares, acc, open).
    levels: std::collections::BTreeMap<(u32, u8, u16, i8), std::collections::BTreeMap<u32, (u64, u128, u128, bool)>>,
    balances: std::collections::BTreeMap<(u64, u32), u64>,
    shares: std::collections::BTreeMap<(u64, u32), u64>,
    /// id to (account, market, side, m, x, generation, shares, acc0, taken)
    orders: std::collections::BTreeMap<u64, (u64, u32, u8, u16, i8, u32, u128, u128, u64)>,
    trades: Vec<(u32, Value)>,
    history: Vec<(u64, u32, Value)>,
    /// An account's pages, by P1's rule from the events alone: a new
    /// order is in the lowest page with room.
    pages: std::collections::BTreeMap<u64, [Vec<u64>; model::PAGES]>,
}

impl Page {
    pub fn apply(&mut self, event: &str) {
        let w: Vec<&str> = event.split(' ').collect();
        let n = |i: usize| w[i].parse::<u64>().unwrap();
        let wide = |i: usize| w[i].parse::<u128>().unwrap();
        match w[0] {
            "marketCreated" => {
                self.markets.insert(n(2) as u32, [n(3), n(4), 0, 0, 0, 0, 0]);
            }
            "poolChanged" => {
                let m = self.markets.get_mut(&(n(2) as u32)).expect("a pool changed before its market was created");
                m[2..7].copy_from_slice(&[n(3), n(4), n(5), n(6), n(7)]);
            }
            "levelChanged" => {
                let key = (n(2) as u32, n(3) as u8, n(4) as u16, w[5].parse::<i8>().unwrap());
                self.levels.entry(key).or_default().insert(n(6) as u32, (n(7), wide(8), wide(9), w[10] == "true"));
            }
            "balanceChanged" => {
                self.balances.insert((n(2), n(3) as u32), n(4));
            }
            "poolShareChanged" => {
                self.shares.insert((n(2), n(3) as u32), n(4));
            }
            "orderChanged" => {
                let pages = self.pages.entry(n(2)).or_default();
                if w[12] == "true" {
                    if self.orders.insert(n(3), (n(2), n(4) as u32, n(5) as u8, n(6) as u16, w[7].parse().unwrap(), n(8) as u32, wide(9), wide(10), n(11))).is_none() {
                        pages.iter_mut().find(|p| p.len() < model::PAGE_ORDERS).expect("a 257th order").push(n(3));
                    }
                } else {
                    self.orders.remove(&n(3));
                    for p in pages.iter_mut() {
                        p.retain(|id| *id != n(3));
                    }
                }
            }
            "traded" => {
                let v = json!({ "market": n(2), "side": n(3), "base": n(4), "quote": n(5), "fee": n(6), "poolBase": n(7), "legs": n(8) });
                self.trades.push((n(2) as u32, v));
            }
            "activity" => {
                let account = AccountNumber::new(n(2)).to_string();
                let v = json!({ "account": account, "market": n(3), "kind": n(4), "token": n(5), "amount": n(6), "base": n(7), "quote": n(8), "fee": n(9), "order": n(10) });
                self.history.push((n(2), n(3) as u32, v));
            }
            other => panic!("an event the page does not know: {other}"),
        }
    }

    fn public(&self) -> Value {
        let mut out = json!({ "markets": { "pageInfo": { "hasNextPage": false }, "nodes": self.markets.iter().map(|(id, m)| json!({
            "id": id, "base": m[0], "quote": m[1], "poolBase": m[2], "poolQuote": m[3], "shares": m[4].to_string(), "feeBase": m[5], "feeQuote": m[6],
            "bestBid": Value::Null, "bestAsk": Value::Null,
        })).collect::<Vec<_>>() } });
        for (at, id) in self.markets.keys().enumerate() {
            for side in 0..2u8 {
                // Only the last generation of a level, if it is open and has something left.
                let mut live: Vec<(i8, u16, u32, (u64, u128, u128, bool))> = self
                    .levels
                    .iter()
                    .filter(|((m, s, _, _), _)| m == id && *s == side)
                    .filter_map(|((_, _, m, x), gens)| gens.iter().next_back().filter(|(_, g)| g.3 && g.0 > 0).map(|(g, v)| (*x, *m, *g, *v)))
                    .collect();
                live.sort();
                if side == 0 {
                    live.reverse();
                }
                let nodes: Vec<Value> = live.iter().map(|(x, m, g, v)| json!({ "m": m, "x": x, "generation": g, "remaining": v.0, "shares": v.1.to_string(), "acc": v.2.to_string() })).collect();
                // R4: the best level is the first of the side's levels.
                if let Some(first) = nodes.first() {
                    out["markets"]["nodes"][at][if side == 0 { "bestBid" } else { "bestAsk" }] = json!({ "m": first["m"], "x": first["x"] });
                }
                out[format!("l{id}_{side}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
            }
        }
        out
    }

    fn personal(&self, a: u64, markets: u32) -> Value {
        use model::Big;
        let mut out = json!({
            "balances": { "pageInfo": { "hasNextPage": false }, "nodes": self.balances.iter().filter(|((who, _), v)| *who == a && **v != 0).map(|((_, t), v)| json!({ "token": t, "amount": v })).collect::<Vec<_>>() },
            "poolShares": { "pageInfo": { "hasNextPage": false }, "nodes": self.shares.iter().filter(|((who, _), v)| *who == a && **v != 0).map(|((_, m), v)| json!({ "market": m, "shares": v.to_string() })).collect::<Vec<_>>() },
        });
        for id in 1..=markets {
            let nodes: Vec<Value> = self
                .orders
                .iter()
                .filter(|(_, o)| o.0 == a && o.1 == id)
                .map(|(oid, o)| {
                    // The maker's own figures, from the public level events alone.
                    let (r, s, acc, open) = self.levels[&(o.1, o.2, o.3, o.4)][&o.5];
                    let remaining = if s == 0 { 0 } else { Big::of(o.6).mul(Big::of(r as u128)).floor_div(Big::of(s)).u64().unwrap() };
                    let claimable = Big::of(o.6).mul(Big::of(acc - o.7)).floor_div(Big::of(1 << 64)).u64().unwrap() - o.8;
                    json!({ "id": oid, "market": id, "side": o.2, "m": o.3, "x": o.4, "generation": o.5, "shares": o.6.to_string(), "acc0": o.7.to_string(), "taken": o.8, "remaining": remaining, "claimable": claimable, "open": open, "page": self.pages[&a].iter().position(|p| p.contains(oid)).unwrap() })
                })
                .collect();
            out[format!("o{id}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
        }
        out
    }

    /// The newest 100 of a list, each entry with its `time` (Amendment
    /// 12): the records are the events', the times the model's, which
    /// has the block's time of every action (the events carry none).
    fn newest(all: Vec<Value>, times: Vec<(u64, u32)>, what: &str) -> Value {
        assert_eq!(all.len(), times.len(), "{what}: the events' records and the model's");
        let more = all.len() > 100;
        let nodes: Vec<Value> = all
            .into_iter()
            .zip(times)
            .rev()
            .take(100)
            .map(|(mut v, (time, block))| {
                v["time"] = json!(time);
                v["block"] = json!(block);
                v
            })
            .collect();
        json!({ "pageInfo": { "hasNextPage": more }, "nodes": nodes })
    }
    fn trades(&self, market: u32, model: &Model) -> Value {
        let times = model.trade_times.iter().filter(|(m, _, _)| *m == market).map(|(_, t, b)| (*t, *b)).collect();
        Self::newest(self.trades.iter().filter(|(m, _)| *m == market).map(|(_, v)| v.clone()).collect(), times, "trades")
    }
    /// The account's entries of a market, or of every market (`None`).
    fn history(&self, a: AccountNumber, market: Option<u32>, model: &Model) -> Value {
        let times = model.history_times.iter().filter(|(who, m, _, _)| *who == a.value && market.is_none_or(|of| *m == of)).map(|(_, _, t, b)| (*t, *b)).collect();
        Self::newest(self.history.iter().filter(|(who, m, _)| *who == a.value && market.is_none_or(|of| *m == of)).map(|(_, _, v)| v.clone()).collect(), times, "history")
    }
}

/// A result as the tests compare it: the value, or the refusal's text.
pub fn text<T>(r: Result<T, anyhow::Error>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

/// The chain's result is the model's; a refusal is in the model's words.
fn same<T: PartialEq + std::fmt::Debug>(got: &Result<T, String>, want: &Result<T, &'static str>, what: &str) {
    match (got, want) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "{what}"),
        (Err(a), Err(b)) => assert!(a.contains(b), "{what}: refused with '{a}', the standard says '{b}'"),
        _ => panic!("{what}: the service says {got:?}, the standard {want:?}"),
    }
}

/// An emitted event as the model writes one.
pub fn event_text(e: &EmittedEvent) -> String {
    let b = &e.event;
    let body_at = 2 + u16::from_le_bytes([b[4], b[5]]) as usize;
    let to = if b[6] == 1 {
        assert!(b[7..39].iter().all(|x| *x == 0));
        "public".to_string()
    } else {
        let readers: Vec<u64> = b[11..body_at].chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(readers.len(), 1, "a personal event is to the one account");
        readers[0].to_string()
    };
    let body = &b[body_at..];
    let number = (u64::from_le_bytes(body[10..18].try_into().unwrap()) & ((1 << 56) - 1)).trailing_zeros() as u8;
    let data = &body[20..];
    assert_eq!(e.kind, 0);
    // A UI event: the PSSZ packing of its record, nothing after it.
    fn rec<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(data: &[u8]) -> T {
        let r: T = psio::from_pssz(data).unwrap_or_else(|e| panic!("{e:?}: {} bytes {data:?}; a level record packs as {:?}", data.len(), psio::to_pssz(&ev::LevelChanged { market: 1, side: 2, m: 3, x: 4, generation: 5, remaining: 6, shares: 7, acc: 8, open: true })));
        assert_eq!(psio::to_pssz(&r), data, "the event's data is the packing of its record");
        r
    }
    match number {
        ev::TRADED => {
            let r: ev::Traded = rec(data);
            format!("traded to={to} {} {} {} {} {} {} {}", r.market, r.side, r.base, r.quote, r.fee, r.poolBase, r.legs)
        }
        ev::ACTIVITY => {
            let r: ev::Activity = rec(data);
            format!("activity to={to} {} {} {} {} {} {} {} {} {}", r.account, r.market, r.kind, r.token, r.amount, r.base, r.quote, r.fee, r.order)
        }
        ev::MARKET_CREATED => {
            let r: ev::MarketCreated = rec(data);
            format!("marketCreated to={to} {} {} {}", r.market, r.base, r.quote)
        }
        ev::POOL_CHANGED => {
            let r: ev::PoolChanged = rec(data);
            format!("poolChanged to={to} {} {} {} {} {} {}", r.market, r.poolBase, r.poolQuote, r.shares, r.feeBase, r.feeQuote)
        }
        ev::LEVEL_CHANGED => {
            let r: ev::LevelChanged = rec(data);
            format!("levelChanged to={to} {} {} {} {} {} {} {} {} {}", r.market, r.side, r.m, r.x, r.generation, r.remaining, r.shares, r.acc, r.open)
        }
        ev::BALANCE_CHANGED => {
            let r: ev::BalanceChanged = rec(data);
            format!("balanceChanged to={to} {} {} {}", r.account, r.token, r.amount)
        }
        ev::ORDER_CHANGED => {
            let r: ev::OrderChanged = rec(data);
            format!("orderChanged to={to} {} {} {} {} {} {} {} {} {} {} {}", r.account, r.order, r.market, r.side, r.m, r.x, r.generation, r.shares, r.acc0, r.taken, r.open)
        }
        ev::POOL_SHARE_CHANGED => {
            let r: ev::PoolShareChanged = rec(data);
            format!("poolShareChanged to={to} {} {} {}", r.account, r.market, r.shares)
        }
        other => panic!("an event of no known number: {other}"),
    }
}

/// A small generator of numbers that repeats from its seed.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// The grid price `steps` grid steps from the price nearest `y / x`.
pub fn near(x: u64, y: u64, steps: i32) -> Px {
    let ratio = y as f64 / x as f64;
    let mut e = ratio.log2().floor() as i32 - 9;
    let mut m = (ratio / 2f64.powi(e)).round() as i32;
    m += steps;
    while m > 1023 {
        m -= 512;
        e += 1;
    }
    while m < 512 {
        m += 512;
        e -= 1;
    }
    (m as u16, e as i8)
}

const BIG: u64 = 1_000_000_000_000;

/// THE PINNED NUMBERS of the standard, after Amendment 1.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_pinned_numbers(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let (base, quote) = (w.tokens[0], w.tokens[1]);
    // Pool X = 1,000,000,000, Y = 100,000,000,000; a buy bounded by (801, -3).
    assert_eq!(w.create(alice, base, quote, 1_000_000_000, 100_000_000_000), Ok(1));
    let r = w.take(bob, 1, 0, 5_000_000, Some((801, -3)), false).unwrap();
    assert_eq!(r, TakeResult { base: 624_414, quote: 62_480_414, fee: 62_481, order: 0 });
    let m = w.model.markets[0].clone();
    assert_eq!((m.x, m.y, m.fx, m.fy), (999_375_586, 100_062_480_414, 0, 62_481));
    w.audit("the pinned pool leg");

    // Ask level at (801, -3), R = S = 300,000; a buy of 200,000.
    let first = w.place(alice, 1, 1, (801, -3), 300_000).unwrap();
    let r = w.take(bob, 1, 0, 200_000, None, false).unwrap();
    assert_eq!(r, TakeResult { base: 200_000, quote: 20_025_000, fee: 20_025, order: 0 });
    let level = w.model.markets[0].levels[&(1, (801, -3))][0].clone();
    assert_eq!((level.r, level.s, level.acc), (100_000, 300_000, 1231320166920112570368));
    assert_eq!(w.model.markets[0].fy, 62_481 + 20_025);
    // An order of 50,000 joining afterwards gets s = 150,000; it can join straight after the fill.
    let second = w.place(carol, 1, 1, (801, -3), 50_000).unwrap();
    assert_eq!(w.model.orders[&second].s, 150_000);
    // The first maker's earned is 20,025,000.
    assert_eq!(w.model.figures(first), (100_000, 20_025_000));
    w.audit("the pinned level leg");
    let before = w.model.bal(alice.value, quote);
    w.claim(alice, first).unwrap();
    assert_eq!(w.model.bal(alice.value, quote), before + 20_025_000);
    w.audit("the first maker's claim");
    w.audit_lists("the pinned numbers");
    Ok(())
}

/// A bid level at (799, -3) with R = 1,000,000 can buy at most 10,012
/// base; a sell of 5,000 into it receives 499,375.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_pinned_bid_level(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let (base, quote) = (w.tokens[0], w.tokens[1]);
    w.create(alice, base, quote, 1_000_000_000, 100_000_000_000).unwrap();
    assert_eq!(crate::math::max_base(1_000_000, crate::math::Price { m: 799, x: -3 }), 10_012);
    w.place(alice, 1, 0, (799, -3), 1_000_000).unwrap();
    w.events();
    // The pool is at 100 and the bid at 99.875: the pool takes what moves
    // it down to the bid, the level buys its 10,012 atoms for 999,948 and,
    // unable to buy another with the 52 left, is closed; the pool takes
    // the rest.
    let r = w.take(bob, 1, 1, 5_000_000, None, false).unwrap();
    w.check_events("the sell");
    w.audit("the sell into the pinned bid");
    assert_eq!(r.base, 5_000_000);
    let level = w.model.markets[0].levels[&(0, (799, -3))][0].clone();
    assert_eq!((level.r, level.open), (52, false));
    // Its maker takes the base and the 52 back by one claim, and the order is
    // gone. Of the 10,012 base it gets 10,011: `acc` is rounded down, and the
    // atom that leaves is nobody's (it stays in the service).
    let (base_before, quote_before) = (w.model.bal(alice.value, base), w.model.bal(alice.value, quote));
    w.claim(alice, 1).unwrap();
    assert_eq!((w.model.bal(alice.value, base) - base_before, w.model.bal(alice.value, quote) - quote_before), (10_011, 52));
    assert!(w.model.orders.is_empty());
    w.check_events("the claim of a closed bid");
    w.audit("the claim of a closed bid");
    w.audit_lists("the pinned bid");
    // A sell of 5,000 into that price receives 499,375.
    assert_eq!(crate::math::quote_floor(5_000, crate::math::Price { m: 799, x: -3 }), Some(499_375));
    Ok(())
}

/// A world with every account funded in the service, and markets.
fn funded(chain: Chain, tokens: usize, accounts: usize) -> World {
    let mut w = World::new(chain, tokens, accounts, BIG);
    for a in w.accounts.clone() {
        for t in w.tokens.clone() {
            w.deposit(a, t, BIG / 2).unwrap();
        }
    }
    w.events();
    w
}

fn refused<T: std::fmt::Debug>(r: Result<T, String>, why: &str) {
    match r {
        Err(text) => assert!(text.contains(why), "refused with '{text}', not '{why}'"),
        Ok(v) => panic!("not refused ('{why}'): {v:?}"),
    }
}

/// Every refusal of every action, in the order the standard checks; and
/// after each, nothing has changed anywhere.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn every_refusal_and_nothing_changes(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 3, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [base, quote, other] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    w.events();
    macro_rules! no {
        ($call:expr, $why:expr) => {{
            refused($call, $why);
            assert!(w.events().is_empty(), "a refused action emitted an event ({})", $why);
            w.audit($why);
        }};
    }
    // deposit, withdraw
    no!(w.deposit(alice, base, 0), "zero amount");
    refused(text(Wrapper::push_from(&w.chain, alice).deposit(base, 5).get()), ""); // nothing set aside: the token service's refusal
    w.audit("a deposit of nothing set aside");
    no!(w.withdraw(alice, base, 0), "zero amount");
    no!(w.withdraw(alice, base, BIG), "insufficient balance");
    no!(w.withdraw(alice, 99, 1), "insufficient balance");
    // create
    no!(w.create(alice, base, base, 2_000_000, 2_000_000), "same token");
    no!(w.create(alice, base, quote, 999_999, 2_000_000), "pool too small");
    no!(w.create(alice, base, quote, 2_000_000, 999_999), "pool too small");
    no!(w.create(alice, base, quote, BIG, 2_000_000), "insufficient balance");
    no!(w.create(alice, base, quote, 2_000_000, BIG), "insufficient balance");
    no!(w.create(alice, 99, quote, 2_000_000, 2_000_000), "insufficient balance");
    assert_eq!(w.create(alice, base, quote, 1_000_000_000, 100_000_000_000), Ok(1));
    // Two markets on one pair, in either orientation, are allowed (A9).
    assert_eq!(w.create(bob, quote, base, 100_000_000_000, 1_000_000_000), Ok(2));
    assert_eq!(w.create(bob, base, quote, 1_000_000_000, 100_000_000_000), Ok(3));
    w.events();
    // join, leave
    no!(w.join(alice, 9, 1), "no market");
    no!(w.join(alice, 0, 1), "no market");
    no!(w.join(alice, 1, 0), "zero amount");
    no!(w.join(alice, 1, 100_000_000_000), "insufficient balance");
    no!(w.leave(alice, 9, 1), "no market");
    no!(w.leave(alice, 1, 0), "insufficient shares");
    no!(w.leave(carol, 1, 1), "insufficient shares");
    no!(w.leave(alice, 1, 1_000_000_001), "insufficient shares");
    no!(w.leave(alice, 1, 999_500_000), "pool too small");
    // place
    no!(w.place(alice, 9, 0, (799, -3), 20_000), "no market");
    // Note 3 (65): the checks that need no state come before `no market`.
    no!(w.place(alice, 9, 7, (1, 1), 1), "bad side");
    no!(w.place(alice, 9, 1, (1, 1), 1), "bad price");
    no!(w.place(alice, 9, 1, (799, -3), 1), "order too small");
    no!(w.join(alice, 9, 0), "zero amount");
    no!(w.place(alice, 1, 2, (1, 1), 1), "bad side");
    no!(w.place(alice, 1, 0, (511, -3), 1), "bad price");
    no!(w.place(alice, 1, 0, (1024, -3), 1), "bad price");
    no!(w.place(alice, 1, 0, (800, 65), 1), "bad price");
    no!(w.place(alice, 1, 0, (800, -65), 1), "bad price");
    no!(w.place(alice, 1, 0, (799, -3), 9_999), "order too small");
    no!(w.place(alice, 1, 0, (799, -3), BIG), "insufficient balance");
    no!(w.place(alice, 1, 0, (801, -3), 20_000), "would cross"); // the pool
    no!(w.place(alice, 1, 1, (799, -3), 20_000), "would cross"); // the pool
    let bid = w.place(alice, 1, 0, (799, -3), 1_000_000).unwrap();
    let ask = w.place(bob, 1, 1, (801, -3), 1_000_000).unwrap();
    w.events();
    // The widest prices: a comparison never overflows (A3); an amount does.
    no!(w.place(alice, 1, 1, (1023, 64), u64::MAX), "insufficient balance");
    let far = w.place(alice, 1, 1, (1023, 64), 20_000).unwrap();
    let low = w.place(alice, 1, 0, (512, -64), 20_000).unwrap();
    w.events();
    w.audit("orders at the ends of the grid");
    // cancel, claim
    no!(w.cancel(alice, 999), "no order");
    no!(w.cancel(alice, 0), "no order");
    // P5: an order is looked for among the sender's own; `not owner` is withdrawn.
    no!(w.cancel(carol, bid), "no order");
    no!(w.claim(alice, 999), "no order");
    no!(w.claim(bob, bid), "no order");
    // cancelAll
    no!(w.cancel_all(alice, 9), "no market");
    no!(w.cancel_all(carol, 9), "no market");
    no!(w.cancel_all(carol, 1), "nothing done");
    no!(w.cancel_all(carol, 0), "nothing done");
    no!(w.cancel_all(alice, 2), "nothing done");
    // take
    no!(w.take(carol, 9, 0, 1, None, false), "no market");
    no!(w.take(carol, 9, 2, 0, Some((1, 1)), false), "bad side");
    no!(w.take(carol, 9, 0, 0, Some((1, 1)), false), "zero amount");
    no!(w.take(carol, 9, 0, 5, Some((1, 1)), false), "bad price");
    no!(w.take(carol, 1, 2, 0, Some((1, 1)), false), "bad side");
    no!(w.take(carol, 1, 0, 0, Some((1, 1)), false), "zero amount");
    no!(w.take(carol, 1, 0, 5, Some((1, 1)), false), "bad price");
    no!(w.take(carol, 1, 0, 5, Some((512, -64)), false), "nothing done");
    no!(w.take(carol, 1, 1, 5, Some((1023, 64)), false), "nothing done");
    no!(w.take(carol, 1, 0, 5, Some((512, -64)), true), "nothing done"); // the remainder is too small to rest
    no!(w.take(carol, 1, 0, 900_000_000, None, false), "insufficient balance");
    no!(w.take(carol, 1, 1, BIG, None, false), "insufficient balance");
    // Buying through the ask at the end of the grid: its price times the amount does not fit.
    w.cancel(bob, ask).unwrap();
    w.events();
    no!(w.take(carol, 1, 0, 998_990_000, None, false), "insufficient balance");
    // An account that is not the service's own cannot be acted for: the
    // sender is who the action is for, so there is nobody else to refuse.
    w.cancel(alice, far).unwrap();
    w.cancel(alice, low).unwrap();
    w.cancel(alice, bid).unwrap();
    w.audit("the end");
    w.audit_lists("the refusals");
    Ok(())
}

/// One random action of one account, sensible or not.
pub fn random_action(w: &mut World, rng: &mut Rng) -> String {
    let a = w.accounts[rng.below(w.accounts.len() as u64) as usize];
    let markets = w.model.markets.len() as u32;
    let market = 1 + rng.below(markets as u64) as u32;
    let k = w.model.markets[market as usize - 1].clone();
    let roll = rng.below(100);
    let amount = |rng: &mut Rng| match rng.below(10) {
        0 => rng.below(20_000),
        1 => 10_000 + rng.below(200_000_000),
        _ => 10_000 + rng.below(3_000_000),
    };
    if roll < 4 {
        let t = w.tokens[rng.below(w.tokens.len() as u64) as usize];
        let v = rng.below(50_000_000);
        format!("deposit {a} {t} {v}: {:?}", w.deposit(a, t, v))
    } else if roll < 8 {
        let t = w.tokens[rng.below(w.tokens.len() as u64) as usize];
        let all = rng.chance(10);
        // Sometimes about what the balance and the orders together would give (P3).
        let v = if all {
            BIG
        } else if rng.chance(30) {
            let has = w.model.bal(a.value, t);
            let owed = w.owed(a, t);
            has + owed.saturating_sub(rng.below(3)) + rng.below(2)
        } else {
            rng.below(50_000_000)
        };
        format!("withdraw {a} {t} {v}: {:?}", w.withdraw(a, t, v))
    } else if roll < 11 {
        let v = rng.below(30_000_000);
        format!("join {a} {market} {v}: {:?}", w.join(a, market, v))
    } else if roll < 14 {
        let mine = k.shares.get(&a.value).copied().unwrap_or(0);
        let over = rng.chance(20);
        let v = if over { mine + 1 } else { rng.below(mine / 4 + 2) };
        format!("leave {a} {market} {v}: {:?}", w.leave(a, market, v))
    } else if roll < 44 {
        let bad = rng.chance(3);
        let side = if bad { 2 } else { rng.below(2) as u8 };
        let span = if rng.chance(70) { 4 } else { 14 };
        let away = 1 + rng.below(span) as i32;
        // Mostly on its own side of the pool; sometimes across it.
        let across = rng.chance(8);
        let steps = if (side == 0) != across { -away } else { away };
        let odd = rng.chance(2);
        let p = if odd { (rng.below(1100) as u16, 3) } else { near(k.x, k.y, steps) };
        let v = amount(rng);
        format!("place {a} {market} {side} {p:?} {v}: {:?}", w.place(a, market, side, p, v))
    } else if roll < 56 || roll < 68 {
        // An order: mostly one of the account's own.
        let own: Vec<u64> = w.model.orders.iter().filter(|(_, o)| o.owner == a.value).map(|(id, _)| *id).collect();
        let any = own.is_empty() || rng.chance(6);
        let id = if any { rng.below(w.model.last_order + 3) } else { own[rng.below(own.len() as u64) as usize] };
        if roll == 55 {
            let which = if rng.chance(50) { 0 } else { rng.below(markets as u64 + 2) as u32 };
            format!("cancelAll {a} {which}: {:?}", w.cancel_all(a, which))
        } else if roll < 56 {
            format!("cancel {a} {id}: {:?}", w.cancel(a, id))
        } else {
            format!("claim {a} {id}: {:?}", w.claim(a, id))
        }
    } else if roll < 98 {
        let bad = rng.chance(2);
        let side = if bad { 3 } else { rng.below(2) as u8 };
        let v = match rng.below(12) {
            0 => rng.below(3),
            1 => 100_000_000 + rng.below(400_000_000),
            _ => 1 + rng.below(4_000_000),
        };
        let limit = if rng.chance(55) {
            let steps = rng.below(9) as i32 - 2;
            Some(near(k.x, k.y, if side == 0 { steps } else { -steps }))
        } else {
            None
        };
        let rest = rng.chance(50);
        format!("take {a} {market} {side} {v} {limit:?} {rest}: {:?}", w.take(a, market, side, v, limit, rest))
    } else {
        format!("take in no market: {:?}", w.take(a, markets + 1, 0, 5, None, false))
    }
}

/// A seeded sequence of every action by several accounts in two markets
/// (one of them at a price far from 1, and sharing a token with the
/// other). After EVERY action: the result or the refusal, the events,
/// every query of every account, the page that only applied events, and
/// the token service's holding against the books.
fn a_sequence(chain: Chain, seed: u64, steps: usize) {
    let mut w = funded(chain, 3, 4);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.create(bob, t2, t1, 40_000_000_000, 1_300_000_000).unwrap();
    w.audit("the two markets");
    let mut rng = Rng(seed);
    // The blocks' times (a stream of its own, so the actions of a seed are
    // what they were): mostly a second apart; sometimes seconds, minutes,
    // an hour, two hours or days pass, over every interval's boundary.
    let mut clock = Rng(seed ^ 0xC0FFEE);
    let mut done = 0;
    for step in 0..steps {
        if clock.chance(12) {
            let quiet = [7, 45, 61, 290, 400, 3_500, 3_700, 7_300, 80_000, 86_400, 200_000][clock.below(11) as usize];
            w.chain.start_block_after(MicroSeconds::from_ticks(quiet * 1_000_000 + clock.below(1_000_000) as i64));
            w.logins.clear();
        }
        let what = format!("seed {seed} step {step}: {}", random_action(&mut w, &mut rng));
        if what.contains("Ok(") {
            done += 1;
        } else {
            assert!(w.model.events.is_empty());
        }
        w.check_events(&what);
        w.audit(&what);
        // The candles, and `trades` and `history` with every entry's `time`
        // (Amendment 12), after every action.
        w.audit_lists(&what);
    }
    w.audit_lists("the end of the sequence");
    let orders = w.model.orders.len();
    let candles: Vec<usize> = model::CANDLE_INTERVALS.iter().map(|i| w.candles.rows.keys().filter(|k| k.1 == *i).count()).collect();
    println!("seed {seed}: {done} of {steps} actions done, {orders} orders left, dust {:?}, candles by interval {candles:?}", w.dust);
    assert!(candles.windows(2).all(|c| c[0] > c[1]) && candles[5] > 2, "the blocks' times do not cross every interval: {candles:?}");
    assert!(done > steps / 3, "most random actions are refused: the test tests little");
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_1(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence(chain, 0x9E3779B97F4A7C15, 400);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_2(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence(chain, 0xD1B54A32D192ED03, 400);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_3(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence(chain, 0x2545F4914F6CDD1D, 400);
    Ok(())
}

/// Every step of a scripted scene is held to the model and audited.
macro_rules! step {
    ($w:expr, $what:expr, $call:expr) => {{
        let out = $call;
        $w.check_events($what);
        $w.audit($what);
        out
    }};
}

/// T1 to T4: the set-aside, the pull of exactly the amount, the holding, the withdrawal.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn deposits_and_withdrawals_in_the_token_service(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = World::new(chain, 2, 2, BIG);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let t = w.tokens[0];
    let aside = |a: AccountNumber| Address { trustee: a, beneficiary: TRADE, kind: 16, tag: String::new() };
    let own = |w: &World, a: AccountNumber| Tokens::push_from(&w.chain, a).getBalance(t, a).get().unwrap().value;
    // More is set aside than is deposited: trade pulls exactly the amount.
    w.set_aside(alice, t, 1_000);
    assert_eq!(w.at(alice, t, aside(alice)), 1_000);
    refused(text(Wrapper::push_from(&w.chain, alice).deposit(t, 1_001).get()), "");
    assert_eq!((w.at(alice, t, aside(alice)), w.holding(t)), (1_000, 0));
    w.stamp();
    Wrapper::push_from(&w.chain, alice).deposit(t, 400).get()?;
    w.model.deposit(alice.value, t, 400).unwrap();
    w.check_events("a deposit of part of the set-aside");
    assert_eq!((w.at(alice, t, aside(alice)), w.holding(t), own(&w, alice)), (600, 400, BIG - 1_000));
    // What is left in the set-aside is still the depositor's.
    Tokens::push_from(&w.chain, alice).transfer(t, aside(alice), Address::own(alice), 600u64.into(), memo(), vec![], 0, 0).get()?;
    assert_eq!(own(&w, alice), BIG - 400);
    // Bob cannot deposit what alice set aside, nor withdraw what alice deposited.
    refused(text(Wrapper::push_from(&w.chain, bob).deposit(t, 1).get()), "");
    step!(w, "bob's withdrawal of nothing he has", refused(w.withdraw(bob, t, 1), "insufficient balance"));
    step!(w, "a withdrawal", w.withdraw(alice, t, 150).unwrap());
    assert_eq!((w.holding(t), own(&w, alice)), (250, BIG - 250));
    step!(w, "the rest", w.withdraw(alice, t, 250).unwrap());
    assert_eq!((w.holding(t), own(&w, alice)), (0, BIG));
    w.audit_lists("deposits and withdrawals");
    Ok(())
}

/// Three makers at one price, filled in proportion: each one's share
/// exact, the remainder nobody's; an order joining after a fill earns
/// nothing of it; a claim after partial fills; a cancel during fills;
/// the level emptied, closed, and claimed.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn fills_in_proportion_claims_and_cancels(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 5);
    let [alice, bob, carol, dave, erin] = [w.accounts[0], w.accounts[1], w.accounts[2], w.accounts[3], w.accounts[4]];
    let (base, quote) = (w.tokens[0], w.tokens[1]);
    step!(w, "create", w.create(erin, base, quote, 1_000_000_000, 100_000_000_000).unwrap());
    let p = (801, -3);
    let a = step!(w, "alice's ask", w.place(alice, 1, 1, p, 300_000).unwrap());
    let b = step!(w, "bob's ask", w.place(bob, 1, 1, p, 500_001).unwrap());
    let c = step!(w, "carol's ask", w.place(carol, 1, 1, p, 199_999).unwrap());
    // Move the pool up to the level, then fill 333,333 of the 1,000,000.
    step!(w, "the pool up to the level", w.take(dave, 1, 0, 624_414, Some(p), false).unwrap());
    let r = step!(w, "the first fill", w.take(dave, 1, 0, 333_333, None, false).unwrap());
    assert_eq!((r.base, r.quote), (333_333, 33_374_967)); // ceil(333,333 * 100.125)
    // acc = floor(33,374,967 * 2^64 / 1,000,000); each maker floor(s * acc / 2^64).
    let acc = (33_374_967u128 << 64) / 1_000_000;
    let earned = |s: u128| ((s * acc) >> 64) as u64;
    assert_eq!([w.model.figures(a).1, w.model.figures(b).1, w.model.figures(c).1], [earned(300_000), earned(500_001), earned(199_999)]);
    assert_eq!([earned(300_000), earned(500_001), earned(199_999)], [10_012_490, 16_687_516, 6_674_960]);
    // 33,374,966 of the 33,374,967 paid are the makers'; the 1 left is in the service and nobody's.
    assert_eq!(earned(300_000) + earned(500_001) + earned(199_999), 33_374_966);
    // What is left of each: floor(s * R / S), R = 666,667.
    assert_eq!([w.model.figures(a).0, w.model.figures(b).0, w.model.figures(c).0], [200_000, 333_334, 133_332]);
    // An order that joins now: s = floor(100,000 * 1,000,000 / 666,667); it has earned nothing.
    let d = step!(w, "erin joins after the fill", w.place(erin, 1, 1, p, 100_000).unwrap());
    assert_eq!((w.model.orders[&d].s, w.model.figures(d)), (149_999, (99_999, 0)));
    // A claim after a partial fill pays what was earned and keeps the order.
    step!(w, "alice claims", w.claim(alice, a).unwrap());
    // P5: a claim with nothing to pay is done all the same.
    step!(w, "alice claims again", w.claim(alice, a).unwrap());
    step!(w, "the second fill", w.take(dave, 1, 0, 250_000, None, false).unwrap());
    // A cancel between fills: what is left of the order and what it earned since.
    step!(w, "bob cancels during the fills", w.cancel(bob, b).unwrap());
    step!(w, "the third fill", w.take(dave, 1, 0, 100_000, None, false).unwrap());
    step!(w, "alice claims the second and third fills", w.claim(alice, a).unwrap());
    // The level is emptied: its generation is closed and leaves the book.
    let left = w.model.markets[0].levels[&(1, p)][0].r;
    let r = step!(w, "the level emptied", w.take(dave, 1, 0, left, Some(p), false).unwrap());
    assert_eq!(r.base, left);
    assert!(!w.model.markets[0].levels[&(1, p)][0].open);
    // A new order at the price opens generation 1.
    let e = step!(w, "a new generation", w.place(bob, 1, 1, p, 50_000).unwrap());
    assert_eq!(w.model.orders[&e].g, 1);
    // The orders of the closed generation are claimed, or cancelled, and are gone.
    step!(w, "alice's last claim", w.claim(alice, a).unwrap());
    step!(w, "carol cancels a closed order", w.cancel(carol, c).unwrap());
    step!(w, "erin's claim", w.claim(erin, d).unwrap());
    step!(w, "a claim of an order that is gone", refused(w.claim(alice, a), "no order"));
    assert_eq!(w.model.orders.len(), 1);
    // The last order of generation 1 leaves it open and empty; the next joins it again.
    step!(w, "bob cancels the only order", w.cancel(bob, e).unwrap());
    let f = step!(w, "the open and empty generation is joined", w.place(carol, 1, 1, p, 60_000).unwrap());
    assert_eq!(w.model.orders[&f].g, 1);
    w.audit_lists("the fills");
    Ok(())
}

/// A4, W6: a generation with S > R * 65536 is closed at the join and a new one opened.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_nearly_empty_generation_is_not_joined(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    step!(w, "create", w.create(carol, w.tokens[0], w.tokens[1], 1_000_000_000, 100_000_000_000).unwrap());
    let p = (801, -3);
    let a = step!(w, "an ask", w.place(alice, 1, 1, p, 1_000_000).unwrap());
    step!(w, "the pool up to the level", w.take(bob, 1, 0, 624_414, Some(p), false).unwrap());
    step!(w, "all but 10 atoms filled", w.take(bob, 1, 0, 999_990, Some(p), false).unwrap());
    // S = 1,000,000 > 10 * 65536: a join that is refused leaves the generation open.
    step!(w, "a join that is refused closes nothing", refused(w.place(carol, 1, 1, p, 9_999), "order too small"));
    assert!(w.model.markets[0].levels[&(1, p)][0].open);
    let b = step!(w, "the join closes it and opens another", w.place(carol, 1, 1, p, 20_000).unwrap());
    assert_eq!((w.model.orders[&b].g, w.model.orders[&b].s), (1, 20_000));
    assert_eq!(w.model.events.iter().filter(|e| e.starts_with("levelChanged")).count(), 2);
    // The closed generation's 10 atoms go back to its order by claim, with what it earned.
    let before = w.model.bal(alice.value, w.tokens[0]);
    step!(w, "the closed generation's order", w.claim(alice, a).unwrap());
    assert_eq!(w.model.bal(alice.value, w.tokens[0]), before + 10);
    // A buy takes the new generation only.
    let r = step!(w, "a buy", w.take(bob, 1, 0, 30_000, Some(p), false).unwrap());
    assert_eq!(r.base, 20_000);
    w.audit_lists("the generations");
    Ok(())
}

/// Rule 9's limits: 32 legs and no more; a take stopped by its 32nd leg
/// rests nothing; the remainder of a take that was not stopped rests at
/// its limit; a remainder that cannot rest is not an error.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn legs_limits_and_the_resting_remainder(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    step!(w, "create", w.create(carol, w.tokens[0], w.tokens[1], 1_000_000_000, 100_000_000_000).unwrap());
    // 40 ask levels of 10,000 each, from the first grid price above the pool.
    let prices: Vec<Px> = (1..=40).map(|i| near(1_000_000_000, 100_000_000_000, i)).collect();
    for p in &prices {
        w.place(alice, 1, 1, *p, 10_000).unwrap();
    }
    w.audit("40 levels");
    let top = prices[39];
    // The pool leg up to each level, then the level: 32 legs is 16 levels.
    let r = step!(w, "a buy of everything", w.take(bob, 1, 0, 900_000_000, Some(top), true).unwrap());
    assert_eq!(r.order, 0, "a take stopped by its 32nd leg rests nothing");
    assert_eq!(w.model.events.iter().filter(|e| e.starts_with("traded")).map(|e| e.rsplit(' ').next().unwrap().to_string()).collect::<Vec<_>>(), ["32"]);
    assert_eq!(w.model.markets[0].levels.values().filter(|g| !g[0].open).count(), 16);
    // A take that is not stopped by its legs rests what is left at its limit.
    let limit = prices[17];
    let r = step!(w, "a buy to a limit, the remainder resting", w.take(bob, 1, 0, 50_000_000, Some(limit), true).unwrap());
    assert!(r.order != 0 && r.base < 50_000_000);
    let o = w.model.orders[&r.order].clone();
    assert_eq!((o.side, o.p), (0, limit));
    // The same without `rest` places nothing; the bid is now the best buyer.
    step!(w, "nothing more below the limit", refused(w.take(carol, 1, 0, 1_000, Some(limit), false), "nothing done"));
    // A remainder too small to rest is not an error when something traded.
    let r = step!(w, "a sell into the resting bid and beyond", w.take(carol, 1, 1, w.model.figures(r.order).0, None, false).unwrap());
    assert!(r.base > 0);
    w.audit_lists("the legs");
    Ok(())
}

/// X2, K1: a bid level that cannot buy one atom is closed and passed
/// over by a sell, counts toward the 32, and is not a leg that traded;
/// when the passes use the 32 up, nothing is done and nothing is closed.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn bid_levels_that_cannot_buy_one_atom(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    // One base atom costs 20,000 quote: a bid of 10,000 cannot buy one.
    step!(w, "create", w.create(carol, w.tokens[0], w.tokens[1], 2_000_000, 40_000_000_000).unwrap());
    let prices: Vec<Px> = (1..=40).map(|i| near(2_000_000, 40_000_000_000, -i)).collect();
    for p in &prices[..5] {
        w.place(alice, 1, 0, *p, 10_000).unwrap();
    }
    w.audit("5 bids that cannot buy an atom");
    let r = step!(w, "a sell passes them over", w.take(bob, 1, 1, 100, None, false).unwrap());
    assert_eq!(r.base, 100);
    assert!(w.model.markets[0].best(0).is_none(), "the five are closed");
    assert!(w.model.events.iter().any(|e| e.starts_with("traded") && e.ends_with(" 1")), "one leg traded: {:?}", w.model.events);
    // Their makers get the 10,000 back by claim.
    let before = w.model.bal(alice.value, w.tokens[1]);
    step!(w, "the maker's claim", w.claim(alice, 1).unwrap());
    // (The action's minimum collect settles the whole page: all five.)
    assert_eq!(w.model.bal(alice.value, w.tokens[1]), before + 50_000);
    // 33 such levels: the passes use up the 32, nothing trades, the take is refused and nothing is closed.
    let pool = w.model.markets[0].clone();
    let prices: Vec<Px> = (1..=33).map(|i| near(pool.x, pool.y, -i)).collect();
    for p in &prices {
        w.place(alice, 1, 0, *p, 10_000).unwrap();
    }
    w.audit("33 bids that cannot buy an atom");
    step!(w, "a sell that only passes over", refused(w.take(bob, 1, 1, 100, None, false), "nothing done"));
    assert_eq!(w.model.markets[0].levels.iter().filter(|((s, _), g)| *s == 0 && g.last().unwrap().open).count(), 33);
    w.audit_lists("the passes");
    Ok(())
}

/// Every list is a connection read a page at a time; a cursor is opaque
/// and good for the next page; `first` is at most 100; the personal root
/// answers its own account only; GraphQL text gets the same answer.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn queries_pages_and_who_may_ask(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 3, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    let [t0, t1, t2] = [w.tokens[0], w.tokens[1], w.tokens[2]];
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.create(alice, t2, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.create(alice, t0, t2, 1_000_000_000, 1_000_000_000).unwrap();
    // 130 ask levels and 7 bids in market 1, alice's; 12 trades by bob.
    for i in 1..=130 {
        w.place(alice, 1, 1, near(1_000_000_000, 100_000_000_000, i + 3), 10_000 + i as u64).unwrap();
    }
    for i in 1..=7 {
        w.place(alice, 1, 0, near(1_000_000_000, 100_000_000_000, -i - 3), 20_000).unwrap();
    }
    for i in 0..12 {
        w.take(bob, 1, i % 2, 1_000 + i as u64, None, false).unwrap();
    }
    // (More rows than the audit's one page: the lists are read below, page by page.)
    w.events();
    w.audit_lists("the book");

    // Reads a whole list `size` rows at a time, following the cursors.
    let all = |w: &World, user: Option<AccountNumber>, root: &str, field: &str, args: &str, fields: &str, size: usize| -> Vec<Value> {
        let mut out = Vec::new();
        let mut after = String::new();
        loop {
            let sep = if args.is_empty() { "" } else { ", " };
            let q = format!("query {{ {root} {{ {field}({args}{sep}first: {size}{after}) {{ edges {{ cursor node {{ {fields} }} }} pageInfo {{ hasNextPage hasPreviousPage endCursor }} }} }} }}");
            let data = answer(&w.chain, user, &q);
            let list = &data[root.split('(').next().unwrap()][field];
            let edges = list["edges"].as_array().unwrap();
            assert!(edges.len() <= size.min(100));
            assert_eq!(list["pageInfo"]["hasPreviousPage"], json!(!after.is_empty()));
            out.extend(edges.iter().map(|e| e["node"].clone()));
            if list["pageInfo"]["hasNextPage"] != json!(true) {
                break;
            }
            assert_eq!(edges.len(), size.min(100), "a page before the last is full");
            assert_eq!(list["pageInfo"]["endCursor"], edges.last().unwrap()["cursor"]);
            after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
        }
        out
    };
    let me = format!("me(user: \"{alice}\")");
    for size in [1usize, 7, 100, 1000] {
        if size > 1 {
            assert_eq!(all(&w, None, "public", "levels", "market: 1, side: 1", "m x generation remaining shares acc", size).len(), 130);
            assert_eq!(all(&w, Some(alice), &me, "orders", "market: 1", "id", size).len(), 137);
        }
        assert_eq!(all(&w, None, "public", "markets", "", "id", size), [json!({"id": 1}), json!({"id": 2}), json!({"id": 3})]);
        assert_eq!(all(&w, None, "public", "levels", "market: 1, side: 0", "remaining", size).len(), 7);
        assert_eq!(all(&w, None, "public", "trades", "market: 1", "base", size), (0..12).rev().map(|i| json!({"base": 1_000 + i})).collect::<Vec<_>>());
        assert_eq!(all(&w, Some(alice), &me, "balances", "", "token", size), [json!({"token": t0}), json!({"token": t1}), json!({"token": t2})]);
        assert_eq!(all(&w, Some(alice), &me, "poolShares", "", "market", size), [json!({"market": 1}), json!({"market": 2}), json!({"market": 3})]);
        // Newest first: the last bid placed is first, the create is last.
        let history = all(&w, Some(alice), &me, "history", "market: 1", "kind order", size);
        assert_eq!(history.len(), 138);
        assert_eq!((&history[0], &history[137]), (&json!({"kind": 5, "order": 137}), &json!({"kind": 2, "order": 0})));
        assert_eq!(all(&w, Some(alice), &me, "history", "market: 0", "kind token", size).len(), 3);
    }
    // The orders are by id, oldest first; the levels best first.
    let asks = all(&w, None, "public", "levels", "market: 1, side: 1", "m x", 50);
    assert_eq!(asks[0], { let p = near(1_000_000_000, 100_000_000_000, 4); json!({"m": p.0, "x": p.1}) });
    let bids = all(&w, None, "public", "levels", "market: 1, side: 0", "m x", 50);
    assert_eq!(bids[0], { let p = near(1_000_000_000, 100_000_000_000, -4); json!({"m": p.0, "x": p.1}) });
    assert_eq!(all(&w, Some(alice), &me, "orders", "market: 1", "id", 100)[..3], [json!({"id": 1}), json!({"id": 2}), json!({"id": 3})]);
    // A cursor that is not one of the list.
    let reply = ask(&w.chain, None, "query { public { markets(after: \"zz\") { nodes { id } } } }");
    assert!(reply["errors"][0]["message"].as_str().unwrap().contains("not a cursor"), "{reply}");
    assert!(ask(&w.chain, None, "query { public { levels(market: 1, side: 2) { nodes { m } } } }")["errors"][0]["message"].as_str().unwrap().contains("bad side"));
    // A market that does not exist: nothing, not an error.
    assert_eq!(answer(&w.chain, None, "query { public { market(id: 9) { id } levels(market: 9, side: 0) { nodes { m } } trades(market: 9) { nodes { base } } } }"), json!({"public": {"market": null, "levels": {"nodes": []}, "trades": {"nodes": []}}}));

    // THE PERSONAL ROOT: its own account only. Another account, and nobody, get an error and no data.
    let q = format!("query {{ {me} {{ balances {{ nodes {{ token amount }} }} orders(market: 1) {{ nodes {{ id }} }} poolShares {{ nodes {{ market }} }} history(market: 1) {{ nodes {{ kind }} }} }} }}");
    for other in [Some(bob), Some(carol), None] {
        let reply = ask(&w.chain, other, &q);
        assert_eq!(reply["data"]["me"], Value::Null, "{reply}");
        assert!(reply["errors"][0]["message"].as_str().unwrap().contains("permission denied"), "{reply}");
        assert!(!reply.to_string().contains("amount"), "nothing of alice's is in a refusal");
    }
    // And bob's own answer has nothing of alice's.
    let bobs = answer(&w.chain, Some(bob), &format!("query {{ me(user: \"{bob}\") {{ orders(market: 1) {{ nodes {{ id }} }} poolShares {{ nodes {{ market }} }} history(market: 1) {{ nodes {{ account kind }} }} }} }}"));
    assert_eq!(bobs["me"]["orders"]["nodes"], json!([]));
    assert_eq!(bobs["me"]["poolShares"]["nodes"], json!([]));
    // (Amendment 17, U1: his twelve takes, a buy (kind 8) and a sell (kind 9) in turn; newest first.)
    assert_eq!(bobs["me"]["history"]["nodes"].as_array().unwrap().iter().map(|n| (n["account"].as_str().unwrap(), n["kind"].as_u64().unwrap())).collect::<Vec<_>>(), (0..12).rev().map(|i| ("bob", 8 + i % 2)).collect::<Vec<_>>());
    // The public root is the same for everybody, signed in or not.
    let q = "query { public { markets { nodes { id poolBase poolQuote shares feeBase feeQuote } } levels(market: 1, side: 0) { nodes { m x remaining shares acc } } trades(market: 1, first: 3) { nodes { side base quote fee poolBase legs } } } }";
    assert_eq!(ask(&w.chain, None, q), ask(&w.chain, Some(alice), q));
    assert_eq!(ask(&w.chain, None, q), ask(&w.chain, Some(bob), q));

    // GRAPHQL TEXT, as a tool without a host sends it: the node's `http`
    // compiles it and asks the same door; the same data.
    if w.chain.kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2"))).unwrap().is_some_and(|row| row.codeHash != [0u8; 32]) {
        let login = w.chain.login(alice, TRADE).unwrap();
        for (user, q) in [("", q.to_string()), (login.as_str(), format!("query {{ {me} {{ balances {{ nodes {{ token amount }} }} orders(market: 1, first: 2) {{ nodes {{ id remaining claimable }} }} }} }}"))] {
            let reply = w.chain.post_auth(TRADE, "/graphql", HttpBody::graphql(&q), user).unwrap();
            assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
            let as_text: Value = serde_json::from_str(&keep_wide(&String::from_utf8_lossy(&reply.body))).unwrap();
            assert_eq!(as_text, ask_as(&w.chain, user, &q), "{q}");
        }
        println!("GraphQL text through http: checked");
    } else {
        println!("GraphQL text through http: NOT checked (this chain's http has no compiler)");
    }
    Ok(())
}

/// Amendments 7, 8 and 9 (G1, H2, N1), with their numbers: a bid of
/// 1,000,000 quote at (1000, -11) = 0.488. A sell's leg that would pay
/// the taker nothing is not made: a pool leg is skipped and the take
/// goes on with the level; a level leg ends the take.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_sell_leg_that_would_pay_nothing_is_not_made(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 3);
    let [alice, bob, carol] = [w.accounts[0], w.accounts[1], w.accounts[2]];
    // The pool at 0.5 quote per base.
    step!(w, "create", w.create(carol, w.tokens[0], w.tokens[1], 2_000_000_000, 1_000_000_000).unwrap());
    let p = (1000, -11);
    // No bid level: a pool leg of one atom would pay floor(1,000,000,000 / 2,000,000,001) = 0,
    // there is no level to go on to: no leg, nothing done.
    step!(w, "a sell of 1 into the pool", refused(w.take(bob, 1, 1, 1, None, false), "nothing done"));
    // With a limit and `rest` it ends as a take its limit stopped: the remainder may rest (here: too small).
    step!(w, "the same, to rest", refused(w.take(bob, 1, 1, 1, Some((1023, -10)), true), "nothing done"));
    let r = step!(w, "the same, resting 20,000", w.take(bob, 1, 1, 20_000, Some((1023, -10)), true).unwrap());
    assert!(r.base == 0 && r.order != 0, "{r:?}");
    step!(w, "the ask is taken away", w.cancel(bob, r.order).unwrap());
    let bid = step!(w, "the bid", w.place(alice, 1, 0, p, 1_000_000).unwrap());
    // The pool down to the bid's price; the level untouched.
    step!(w, "the pool down to the bid", w.take(bob, 1, 1, 23_857_702, Some(p), false).unwrap());
    let k = w.model.markets[0].clone();
    assert_eq!((k.x, k.y, k.levels[&(0, p)][0].r), (2_023_857_702, 988_211_770, 1_000_000));
    // The pool is left a hair better than the bid: a pool leg of one atom
    // fits and would pay 0. It is not made, and the take goes on with the
    // level (N1). There a leg of 1 or 2 atoms would pay floor(0.488 d) = 0:
    // not made, and the take ends (H2). 3 atoms are paid 1.
    step!(w, "a sell of 1", refused(w.take(bob, 1, 1, 1, None, false), "nothing done"));
    step!(w, "a sell of 2", refused(w.take(bob, 1, 1, 2, None, false), "nothing done"));
    let r = step!(w, "a sell of 3", w.take(bob, 1, 1, 3, None, false).unwrap());
    assert_eq!(r, TakeResult { base: 3, quote: 1, fee: 1, order: 0 });
    // 200 sells against the one bid level all trade (under H2 as first written, 100 of them did).
    for i in 0..200 {
        let r = w.take(bob, 1, 1, 1_000 + i, None, false).unwrap();
        assert!(r.base == 1_000 + i && r.quote > 0, "sell {i}: {r:?}");
        w.check_events("one of 200 sells");
    }
    w.audit("200 sells");
    // G1, Q1: the level is bought out; what is left of it cannot pay for what
    // it buys, and it is closed in the take that left it so (the event says
    // `open` false; it is off `levels`).
    let r = step!(w, "the level bought out", w.take(bob, 1, 1, 3_000_000, Some(p), false).unwrap());
    assert!(r.base > 1_500_000 && r.quote > 800_000, "{r:?}");
    let level = w.model.markets[0].levels[&(0, p)][0].clone();
    assert!(!level.open && level.r < 3, "{level:?}");
    assert!(w.model.events.iter().any(|e| e.starts_with("levelChanged") && e.ends_with("false")), "{:?}", w.model.events);
    step!(w, "the maker's claim of the closed level", w.claim(alice, bid).unwrap());
    w.audit_lists("the sells");
    Ok(())
}

/// The service finds a pool leg by false position; the text's own
/// condition, bisected in wide numbers, gives the same leg: pools of
/// every size, prices near the pool's and anywhere on the grid, amounts
/// small and vast, with and without a bound. (30,000 pools, a buy and a
/// sell each.)
#[test]
fn the_pool_leg_is_the_largest_that_fits() {
    let mut rng = Rng(0xA076_1D64_78BD_642F);
    let mut bounded = 0;
    for case in 0..30_000 {
        let size = |rng: &mut Rng| {
            let bits = 20 + rng.below(43);
            model::MIN_POOL + rng.below(1 << bits)
        };
        let (x, y) = (size(&mut rng), size(&mut rng));
        let left = match rng.below(4) {
            0 => 1 + rng.below(1000),
            1 => 1 + rng.below(x / 50 + 1),
            2 => 1 + rng.below(x),
            _ => rng.next() | 1,
        };
        let bound = match rng.below(8) {
            0 => None,
            1 => Some((512 + rng.below(512) as u16, rng.below(129) as i8 - 64)),
            _ => Some(near(x, y, rng.below(81) as i32 - 40)),
        };
        let price = bound.map(|(m, x)| crate::math::Price { m, x });
        for buy in [true, false] {
            let got = if buy { crate::math::buy_pool_leg(x, y, left, price) } else { crate::math::sell_pool_leg(x, y, left, price) };
            let want = model::pool_leg(x, y, left, bound, buy);
            assert_eq!(got, want, "case {case}: x {x} y {y} left {left} bound {bound:?} buy {buy}");
            if want > 0 && want < left.min(x - model::MIN_POOL) {
                bounded += 1;
            }
        }
    }
    assert!(bounded > 5_000, "only {bounded} legs were cut by their bound");
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_4(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence(chain, 0x853C49E6748FEA9B, 600);
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn a_random_sequence_5(chain: psibase::Chain) -> Result<(), psibase::Error> {
    a_sequence(chain, 0xDA3E39CB94B95BDB, 600);
    Ok(())
}

/// The packed `db.open` actions the services send are what the service
/// library would pack.
#[test]
fn the_open_actions_are_the_library_s() {
    use psibase::services::db::Wrapper as DbService;
    let packed = |sender: AccountNumber, mode: KvMode| {
        psio::to_pssz(&DbService::pack_from(sender).open(DbId::Service, sender.value.to_be_bytes().to_vec(), mode as u8))
    };
    assert_eq!(packed(TRADE, KvMode::ReadWrite), crate::store::open_action(TRADE.value, KvMode::ReadWrite));
    let index = crate::index::SERVICE;
    assert_eq!(packed(index, KvMode::Write), crate::store::open_action(index.value, KvMode::Write));
}

/// The nodes of `candles(market, interval)`, read `size` rows at a time
/// following the cursors.
fn candles_read(w: &World, market: u32, interval: u64, size: usize) -> Vec<Value> {
    let mut out = Vec::new();
    let mut after = String::new();
    loop {
        let q = format!("query {{ public {{ candles(market: {market}, interval: {interval}, first: {size}{after}) {{ edges {{ cursor node {{ {CANDLE_FIELDS} }} }} pageInfo {{ hasNextPage hasPreviousPage endCursor }} }} }} }}");
        let data = answer(&w.chain, None, &q);
        let list = &data["public"]["candles"];
        let edges = list["edges"].as_array().unwrap();
        assert!(edges.len() <= size.min(100));
        assert_eq!(list["pageInfo"]["hasPreviousPage"], json!(!after.is_empty()));
        out.extend(edges.iter().map(|e| e["node"].clone()));
        if list["pageInfo"]["hasNextPage"] != json!(true) {
            break;
        }
        assert_eq!(edges.len(), size.min(100), "a page before the last is full");
        assert_eq!(list["pageInfo"]["endCursor"], edges.last().unwrap()["cursor"]);
        after = format!(", after: \"{}\"", list["pageInfo"]["endCursor"].as_str().unwrap());
    }
    out
}

/// Amendment 11: the candles of a market, by the blocks' times. The last
/// second of a day and the first of the next; trades of one block in
/// order; equal prices; a quiet gap; a take that does not trade; pages;
/// a wrong interval; `trades` and `history` as before.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn candles_by_the_blocks_time(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.events();
    // Nothing traded: no candle at any interval.
    w.audit_candles("a market without a trade");
    for interval in model::CANDLE_INTERVALS {
        assert!(candles_read(&w, 1, interval, 100).is_empty());
    }

    // THE LAST SECOND OF A DAY, then THE FIRST OF THE NEXT (a trade exactly
    // at the boundary of every interval): two candles at each interval.
    let last = w.block_at_next(86400, 86399);
    let a = w.take(bob, 1, 0, 1_000, None, false).unwrap();
    // (A block is started after every action: the next is a second later.)
    let day = w.now();
    assert_eq!((day, day % 86400), (last + 1, 0));
    w.chain.set_auto_block_start(false);
    let b = w.take(bob, 1, 0, 2_000, None, false).unwrap();
    // A second trade in the same block: the same candle, in emission order.
    let c = w.take(bob, 1, 1, 500, None, false).unwrap();
    assert_eq!(w.now(), day);
    w.chain.set_auto_block_start(true);
    w.events();
    w.audit_candles("the day's boundary");
    for interval in model::CANDLE_INTERVALS {
        let got = candles_read(&w, 1, interval, 100);
        assert_eq!(got.len(), 2, "{interval}");
        // Newest first. The first trade of an interval is its open, high, low and close.
        assert_eq!(got[1], json!({ "start": last + 1 - interval, "openQuote": a.quote, "openBase": a.base, "highQuote": a.quote, "highBase": a.base, "lowQuote": a.quote, "lowBase": a.base,
            "closeQuote": a.quote, "closeBase": a.base, "volumeBase": a.base, "volumeQuote": a.quote, "trades": 1 }), "{interval}");
        // The second block's two trades: whichever is dearer is the high, the other the low.
        let dearer = model::price_cmp((c.quote, c.base), (b.quote, b.base));
        assert_ne!(dearer, std::cmp::Ordering::Equal);
        let (high, low) = if dearer == std::cmp::Ordering::Greater { (c, b) } else { (b, c) };
        assert_eq!(got[0], json!({ "start": day, "openQuote": b.quote, "openBase": b.base, "highQuote": high.quote, "highBase": high.base, "lowQuote": low.quote, "lowBase": low.base,
            "closeQuote": c.quote, "closeBase": c.base, "volumeBase": b.base + c.base, "volumeQuote": b.quote + c.quote, "trades": 2 }), "{interval}");
    }

    // EQUAL PRICES: the earlier trade keeps high and low. An ask level at
    // (801, -3) = 100.125; a buy brings the pool to it; then, in a new
    // hour, two buys from the level alone at exactly its price.
    w.place(alice, 1, 1, (801, -3), 3_000_000).unwrap();
    w.take(bob, 1, 0, 3_000_000, Some((801, -3)), false).unwrap();
    w.events();
    let hour = w.block_at_next(3600, 0);
    w.chain.set_auto_block_start(false);
    let first = w.take(bob, 1, 0, 200_000, None, false).unwrap();
    let second = w.take(bob, 1, 0, 400_000, None, false).unwrap();
    w.chain.set_auto_block_start(true);
    assert_eq!((first.quote, first.base, second.quote, second.base), (20_025_000, 200_000, 40_050_000, 400_000));
    w.events();
    w.audit_candles("equal prices");
    for interval in [5, 15, 60, 300, 3600] {
        assert_eq!(candles_read(&w, 1, interval, 1)[0], json!({ "start": hour, "openQuote": 20_025_000, "openBase": 200_000, "highQuote": 20_025_000, "highBase": 200_000,
            "lowQuote": 20_025_000, "lowBase": 200_000, "closeQuote": 40_050_000, "closeBase": 400_000, "volumeBase": 600_000, "volumeQuote": 60_075_000, "trades": 2 }), "{interval}");
    }
    // In the day's candle (dearer than everything before it) the first of the two set the high.
    let of_day = candles_read(&w, 1, 86400, 1)[0].clone();
    assert_eq!((&of_day["highQuote"], &of_day["highBase"], &of_day["start"]), (&json!(20_025_000), &json!(200_000), &json!(day)));

    // A QUIET GAP of more than two hours: no candle for the time without a trade.
    let before: Vec<usize> = model::CANDLE_INTERVALS.iter().map(|i| candles_read(&w, 1, *i, 100).len()).collect();
    let later = w.block_at_next(3600, 2 * 3600 + 125);
    w.take(bob, 1, 1, 100_000, None, false).unwrap();
    w.events();
    w.audit_candles("a quiet gap");
    for (i, interval) in model::CANDLE_INTERVALS.iter().enumerate() {
        let got = candles_read(&w, 1, *interval, 100);
        let same_day = later / 86400 == hour / 86400;
        assert_eq!(got.len(), before[i] + if *interval == 86400 && same_day { 0 } else { 1 }, "{interval}");
        assert_eq!(got[0]["start"], json!(later - later % interval));
    }
    assert_eq!(candles_read(&w, 1, 3600, 100)[1]["start"], json!(hour), "the hours between have no candle");

    // A TAKE THAT DOES NOT TRADE (it only rests an order), and a refused
    // one, in a minute of their own: no candle.
    let minute = w.block_at_next(60, 0);
    let rested = w.take(bob, 1, 0, 50_000, Some(near(1_000_000_000, 100_000_000_000, -30)), true).unwrap();
    assert!(rested.base == 0 && rested.order != 0);
    assert!(w.take(bob, 1, 0, 0, None, false).is_err());
    w.events();
    w.audit_candles("a take that did not trade");
    assert_ne!(candles_read(&w, 1, 60, 1)[0]["start"], json!(minute));

    // PAGES: every size reads the same series; the cursors are followed.
    for interval in model::CANDLE_INTERVALS {
        let want: Vec<Value> = w.candles.of(1, interval).iter().map(|(start, c)| candle_json(*start, c)).collect();
        for size in [1usize, 2, 3, 100, 1000] {
            assert_eq!(candles_read(&w, 1, interval, size), want, "{interval} by {size}");
        }
    }
    assert_eq!(answer(&w.chain, None, "query { public { candles(market: 1, interval: 60, first: 0) { nodes { start } pageInfo { hasNextPage } } } }")["public"]["candles"]["nodes"], json!([]));
    let reply = ask(&w.chain, None, "query { public { candles(market: 1, interval: 60, after: \"zz\") { nodes { start } } } }");
    assert!(reply["errors"][0]["message"].as_str().unwrap().contains("not a cursor"), "{reply}");
    // A WRONG INTERVAL is an error: `bad interval`.
    for interval in [0u32, 1, 4, 6, 10, 14, 16, 30, 59, 61, 600, 900, 3601, 604800, u32::MAX] {
        let reply = ask(&w.chain, None, &format!("query {{ public {{ candles(market: 1, interval: {interval}) {{ nodes {{ start }} }} }} }}"));
        assert_eq!(reply["errors"][0]["message"], json!("bad interval"), "{reply}");
    }
    // The interval is looked at first (Note 3): with a cursor that is none, and in a market that is none.
    let reply = ask(&w.chain, None, "query { public { candles(market: 9, interval: 7, after: \"zz\") { nodes { start } } } }");
    assert_eq!(reply["errors"][0]["message"], json!("bad interval"), "{reply}");
    // A request that is no query (the app's page, where the package has one): not a query's answer.
    let page = w.chain.get(TRADE, "/no-such-page.txt");
    println!("a request that is no query: {:?}", page.as_ref().map(|r| (r.status, String::from_utf8_lossy(&r.body).chars().take(120).collect::<String>())).map_err(|e| e.to_string()));
    // A market that does not exist: an empty page.
    assert_eq!(answer(&w.chain, None, "query { public { candles(market: 9, interval: 300) { nodes { start } pageInfo { hasNextPage } } } }"), json!({"public": {"candles": {"nodes": [], "pageInfo": {"hasNextPage": false}}}}));
    // The same for everybody.
    let q = format!("query {{ public {{ candles(market: 1, interval: 3600, first: 2) {{ nodes {{ {CANDLE_FIELDS} }} }} }} }}");
    assert_eq!(ask(&w.chain, None, &q), ask(&w.chain, Some(alice), &q));
    // GraphQL text through the node's `http`: the same data as pql.
    if w.chain.kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2"))).unwrap().is_some_and(|row| row.codeHash != [0u8; 32]) {
        let reply = w.chain.post_auth(TRADE, "/graphql", HttpBody::graphql(&q), "").unwrap();
        assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
        let as_text: Value = serde_json::from_str(&String::from_utf8_lossy(&reply.body)).unwrap();
        assert_eq!(as_text, ask_as(&w.chain, "", &q), "{q}");
        let reply = w.chain.post_auth(TRADE, "/graphql", HttpBody::graphql("query { public { candles(market: 1, interval: 7) { nodes { start } } } }"), "").unwrap();
        assert!(String::from_utf8_lossy(&reply.body).contains("bad interval"), "{}", String::from_utf8_lossy(&reply.body));
        println!("GraphQL text through http: candles checked");
    } else {
        println!("GraphQL text through http: candles NOT checked (this chain's http has no compiler)");
    }
    // `trades` and `history` are what they were.
    w.audit_lists("the candles");
    w.audit("the candles");
    Ok(())
}

/// Amendment 12 (D1): the entries of `trades` and of `history` carry
/// `time`, the time of the action's block in whole seconds, rounded down.
/// A trade in the last second of a day; two trades of one block have the
/// same time; a block whose time is not a whole second; deposits and
/// withdrawals (market 0) carry it too; GraphQL text answers the same.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn the_time_of_trades_and_history(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    let made = w.block_at_next(60, 17);
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.events();

    // THE LAST SECOND OF A DAY: its own time, not the day's start.
    let last = w.block_at_next(86400, 86399);
    w.take(bob, 1, 0, 1_000, None, false).unwrap();
    // (A block is started after every action: the next is a second later.)
    let day = w.now();
    assert_eq!((day, day % 86400), (last + 1, 0));
    // TWO TRADES IN ONE BLOCK (the first second of the next day), and a
    // third action of the block that does not trade.
    w.chain.set_auto_block_start(false);
    w.take(bob, 1, 0, 2_000, None, false).unwrap();
    w.take(alice, 1, 1, 500, None, false).unwrap();
    let rested = w.place(bob, 1, 0, near(1_000_000_000, 100_000_000_000, -30), 70_000).unwrap();
    assert_eq!(w.now(), day);
    w.chain.set_auto_block_start(true);
    w.events();
    // A BLOCK WHOSE TIME IS NOT A WHOLE SECOND: rounded down.
    let part = day + 3_000;
    w.chain.start_block_at(BlockTime::from_ticks(part as i64 * 1_000_000 + 999_999));
    w.logins.clear();
    assert_eq!(w.now(), part);
    w.take(bob, 1, 1, 3_000, None, false).unwrap();
    w.events();
    // A WITHDRAWAL, then A DEPOSIT (the set-aside and the deposit in one block): market 0.
    let out = w.block_at_next(3600, 3599);
    w.withdraw(bob, t0, 77).unwrap();
    w.events();
    let back = w.block_at_next(300, 0);
    w.chain.set_auto_block_start(false);
    w.deposit(bob, t1, 55).unwrap();
    assert_eq!(w.now(), back);
    w.chain.set_auto_block_start(true);
    w.events();
    // A cancel much later: its own block's time, not the order's.
    let gone = w.block_at_next(86400, 12);
    w.cancel(bob, rested).unwrap();
    w.events();
    // (The index is a block behind.)
    w.chain.start_block();

    let q = "query { public { trades(market: 1) { nodes { side base time } } } }";
    let trades = answer(&w.chain, None, q)["public"]["trades"]["nodes"].clone();
    assert_eq!(trades, json!([
        { "side": 1, "base": 3_000, "time": part },
        { "side": 1, "base": 500, "time": day },
        { "side": 0, "base": 2_000, "time": day },
        { "side": 0, "base": 1_000, "time": last },
    ]));
    let me = format!("me(user: \"{bob}\")");
    let hq = format!("query {{ {me} {{ in1: history(market: 1) {{ nodes {{ kind time }} }} in0: history(market: 0, first: 2) {{ nodes {{ kind token amount time }} }} }} }}");
    let mine = answer(&w.chain, Some(bob), &hq)["me"].clone();
    use model::kind::*;
    assert_eq!(mine["in1"]["nodes"], json!([
        { "kind": CANCEL, "time": gone },
        { "kind": TAKE_SELL, "time": part },
        { "kind": PLACE, "time": day },
        { "kind": TAKE, "time": day },
        { "kind": TAKE, "time": last },
    ]));
    assert_eq!(mine["in0"]["nodes"], json!([
        { "kind": DEPOSIT, "token": t1, "amount": 55, "time": back },
        { "kind": WITHDRAW, "token": t0, "amount": 77, "time": out },
    ]));
    // Alice's: the market's creation and her one take, each at its block's time.
    let hers = answer(&w.chain, Some(alice), &format!("query {{ me(user: \"{alice}\") {{ history(market: 1) {{ nodes {{ kind time }} }} }} }}"))["me"]["history"]["nodes"].clone();
    assert_eq!(hers, json!([{ "kind": TAKE_SELL, "time": day }, { "kind": CREATE, "time": made }]));
    // The deposits that funded the accounts (market 0) have a time too: no entry is without.
    let all = answer(&w.chain, Some(bob), &format!("query {{ {me} {{ history(market: 0) {{ nodes {{ kind time }} }} }} }}"))["me"]["history"]["nodes"].clone();
    assert_eq!(all.as_array().unwrap().len(), 4);
    assert!(all.as_array().unwrap().iter().all(|n| n["time"].as_u64().unwrap() > 0 && n["time"].as_u64().unwrap() <= back), "{all}");
    // The same for everybody.
    assert_eq!(ask(&w.chain, None, q), ask(&w.chain, Some(alice), q));
    // GraphQL text through the node's `http`: the same data as pql.
    if w.chain.kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2"))).unwrap().is_some_and(|row| row.codeHash != [0u8; 32]) {
        let login = w.chain.login(bob, TRADE).unwrap();
        for (user, q) in [("", q.to_string()), (login.as_str(), hq.clone())] {
            let reply = w.chain.post_auth(TRADE, "/graphql", HttpBody::graphql(&q), user).unwrap();
            assert_eq!(reply.status, 200, "{}", String::from_utf8_lossy(&reply.body));
            let as_text: Value = serde_json::from_str(&String::from_utf8_lossy(&reply.body)).unwrap();
            assert_eq!(as_text, ask_as(&w.chain, user, &q), "{q}");
            assert!(String::from_utf8_lossy(&reply.body).contains(&format!("\"time\":{}", if user.is_empty() { part } else { gone })), "{}", String::from_utf8_lossy(&reply.body));
        }
        println!("GraphQL text through http: time checked");
    } else {
        println!("GraphQL text through http: time NOT checked (this chain's http has no compiler)");
    }
    // The whole lists against the second implementation.
    w.audit_lists("the times");
    w.audit("the times");
    Ok(())
}

/// Amendment 13 (F1): the series of 5 and of 15 seconds, by the same
/// rule. Two trades 5 seconds apart are in different 5 s candles and in
/// the same 15 s one; a time that is a multiple of 5 and not of 15 begins
/// a 5 s candle only; one that is a multiple of both begins both, and the
/// second before it belongs to the candles before.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn candles_of_five_and_fifteen_seconds(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = funded(chain, 2, 2);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    w.create(alice, t0, t1, 1_000_000_000, 100_000_000_000).unwrap();
    w.events();
    // A minute's start (a multiple of 5, 15 and 60), in the middle of an hour.
    let t = w.block_at_next(3600, 1_800);
    let mut made = Vec::new();
    // Seconds after `t`: 1 and 6 (five apart); 10 (a multiple of 5 only);
    // 14 and 15 (the second before a multiple of both, and it); 29, 30.
    for (i, plus) in [1u64, 6, 10, 14, 15, 29, 30].iter().enumerate() {
        // (A block is started after every action, a second later.)
        if w.now() != t + plus {
            w.block_at(t + plus);
        }
        let r = w.take(bob, 1, (i % 2) as u8, 1_000 * (i as u64 + 1), None, false).unwrap();
        assert_eq!(w.model.now, t + plus);
        made.push((r.quote, r.base));
    }
    w.events();
    w.audit_candles("the short candles");
    // Newest first: (start, the trades in it by their place above).
    let series = |w: &World, interval: u64| -> Vec<(u64, u64, Value, Value)> {
        candles_read(w, 1, interval, 100).iter().map(|c| (c["start"].as_u64().unwrap(), c["trades"].as_u64().unwrap(), c["openBase"].clone(), c["closeBase"].clone())).collect()
    };
    let b = |i: usize| json!(made[i].1);
    assert_eq!(series(&w, 5), [(t + 30, 1, b(6), b(6)), (t + 25, 1, b(5), b(5)), (t + 15, 1, b(4), b(4)), (t + 10, 2, b(2), b(3)), (t + 5, 1, b(1), b(1)), (t, 1, b(0), b(0))]);
    assert_eq!(series(&w, 15), [(t + 30, 1, b(6), b(6)), (t + 15, 2, b(4), b(5)), (t, 4, b(0), b(3))]);
    assert_eq!(series(&w, 60), [(t, 7, b(0), b(6))]);
    assert_eq!(series(&w, 300), [(t, 7, b(0), b(6))]);
    // The 15 s candle of the first four trades, whole, from the trades themselves.
    let first = &made[..4];
    let high = first.iter().copied().reduce(|h, p| if model::price_cmp(p, h) == std::cmp::Ordering::Greater { p } else { h }).unwrap();
    let low = first.iter().copied().reduce(|l, p| if model::price_cmp(p, l) == std::cmp::Ordering::Less { p } else { l }).unwrap();
    assert_eq!(candles_read(&w, 1, 15, 100)[2], json!({ "start": t, "openQuote": first[0].0, "openBase": first[0].1, "highQuote": high.0, "highBase": high.1, "lowQuote": low.0, "lowBase": low.1,
        "closeQuote": first[3].0, "closeBase": first[3].1, "volumeBase": first.iter().map(|p| p.1).sum::<u64>(), "volumeQuote": first.iter().map(|p| p.0).sum::<u64>(), "trades": 4 }));
    // Pages of the short series, by the cursors.
    for size in [1usize, 2, 5] {
        assert_eq!(candles_read(&w, 1, 5, size).len(), 6);
        assert_eq!(candles_read(&w, 1, 15, size).len(), 3);
    }
    w.audit_lists("the short candles");
    w.audit("the short candles");
    Ok(())
}

/// Amendment 11: prices are compared exactly. A pool of 2^61 a side and
/// takes of about 2^60: prices that differ by a part in 10^18, which
/// doubles cannot tell apart; and volumes that pass a u64 and hold at
/// its maximum.
#[psibase::test_case(packages("Tokens", "Trade"))]
fn candles_compare_prices_exactly(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut w = World::new(chain, 2, 2, 1 << 62);
    let [alice, bob] = [w.accounts[0], w.accounts[1]];
    let [t0, t1] = [w.tokens[0], w.tokens[1]];
    for t in [t0, t1] {
        w.deposit(alice, t, 1 << 61).unwrap();
    }
    w.deposit(bob, t0, 1 << 58).unwrap();
    w.deposit(bob, t1, (1 << 61) + (1 << 58)).unwrap();
    w.create(alice, t0, t1, 1 << 61, 1 << 61).unwrap();
    w.events();
    w.block_at_next(86400, 10);
    let mut pairs: Vec<(u64, u64)> = Vec::new();
    for round in 0..9u64 {
        // A buy and the sell that brings the pool back, a little more each round.
        let bought = w.take(bob, 1, 0, (1 << 60) + round, None, false).unwrap();
        pairs.push((bought.quote, bought.base));
        let sold = w.take(bob, 1, 1, bought.base, None, false).unwrap();
        pairs.push((sold.quote, sold.base));
        w.events();
        w.audit_candles(&format!("round {round}"));
    }
    // The day's candle, from the pairs directly: the first of the dearest, the first of the cheapest.
    let (mut high, mut low) = (pairs[0], pairs[0]);
    let mut doubles_fail = 0;
    for p in &pairs[1..] {
        let (q, b, hq, hb, lq, lb) = (p.0 as u128, p.1 as u128, high.0 as u128, high.1 as u128, low.0 as u128, low.1 as u128);
        let as_double = |v: (u64, u64)| v.0 as f64 / v.1 as f64;
        if q * hb > hq * b {
            doubles_fail += (as_double(*p) <= as_double(high)) as u32;
            high = *p;
        }
        if q * lb < lq * b {
            doubles_fail += (as_double(*p) >= as_double(low)) as u32;
            low = *p;
        }
    }
    assert!(doubles_fail >= 2, "the test has no new high or low that doubles would miss ({doubles_fail}): {pairs:?}");
    let got = candles_read(&w, 1, 86400, 1)[0].clone();
    assert_eq!((&got["highQuote"], &got["highBase"], &got["lowQuote"], &got["lowBase"]), (&json!(high.0), &json!(high.1), &json!(low.0), &json!(low.1)));
    assert_ne!((high, low), (pairs[0], pairs[1]), "a later trade set the high or the low");
    // 18 trades of 2^60 base and about 2^61 quote: both sums pass a u64 and hold.
    assert_eq!((&got["volumeBase"], &got["volumeQuote"], &got["trades"]), (&json!(u64::MAX), &json!(u64::MAX), &json!(18)));
    println!("new highs and lows that doubles would have missed: {doubles_fail}");
    w.audit_lists("the large trades");
    Ok(())
}

/// The index service's fold of a trade into a candle, on prices one part
/// in 2^126 apart (as doubles all three are 1.0), on equal prices, and
/// at the maxima of the sums and of the count.
#[test]
fn a_candle_folds_exactly() {
    use crate::index::{candle_fold, candle_of, CANDLE_VALUE};
    let at = |c: &[u8], i: usize| u64::from_le_bytes(c[i * 8..i * 8 + 8].try_into().unwrap());
    let big = 1u64 << 63;
    let mut c = [0u8; CANDLE_VALUE];
    candle_of(&mut c, big, big); // exactly 1
    candle_fold(&mut c, big, big - 1); // 1 + 1/(2^63 - 1): a new high
    candle_fold(&mut c, big + 1, big); // 1 + 1/2^63: between the two
    candle_fold(&mut c, big - 1, big); // below 1: a new low
    candle_fold(&mut c, big - 2, big - 1); // 1 - 1/(2^63 - 1): lower still
    candle_fold(&mut c, 2 * (big - 2) / 2, big - 1); // equal to the low: the earlier keeps it
    candle_fold(&mut c, 7, 7); // 1 again: neither
    assert_eq!((big as f64 / (big - 1) as f64, (big + 1) as f64 / big as f64, (big - 2) as f64 / (big - 1) as f64), (1.0, 1.0, 1.0));
    assert_eq!([at(&c, 0), at(&c, 1)], [big, big], "open");
    assert_eq!([at(&c, 2), at(&c, 3)], [big, big - 1], "high");
    assert_eq!([at(&c, 4), at(&c, 5)], [big - 2, big - 1], "low");
    assert_eq!([at(&c, 6), at(&c, 7)], [7, 7], "close");
    assert_eq!((at(&c, 8), at(&c, 9)), (u64::MAX, u64::MAX), "the volumes hold at the maximum");
    assert_eq!(u32::from_le_bytes(c[80..84].try_into().unwrap()), 7);
    // Equal prices in other terms: 1/2 and 2/4 and 3/6.
    candle_of(&mut c, 1, 2);
    candle_fold(&mut c, 2, 4);
    candle_fold(&mut c, 3, 6);
    assert_eq!([at(&c, 2), at(&c, 3), at(&c, 4), at(&c, 5), at(&c, 6), at(&c, 7), at(&c, 8), at(&c, 9)], [1, 2, 1, 2, 3, 6, 12, 6]);
    // The count holds at its maximum.
    c[80..84].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
    candle_fold(&mut c, 1, 2);
    candle_fold(&mut c, 1, 2);
    assert_eq!(c[80..84], u32::MAX.to_le_bytes());
    // The seconds of a block's time, and the starts.
    assert_eq!(crate::index::seconds(1_799_999_999_999_999), 1_799_999_999);
    assert_eq!(crate::index::seconds(86_400_000_000), 86_400);
}

mod pages;
