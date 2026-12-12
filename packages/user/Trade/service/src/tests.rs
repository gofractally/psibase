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
}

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
        World { chain, tokens: ids, accounts, issuer, model: Model::default(), dust: Default::default(), logins: Default::default(), page: Page::default() }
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
        let got = text(Wrapper::push_from(&self.chain, a).deposit(token, amount).get());
        let want = self.model.deposit(a.value, token, amount);
        same(&got, &want, "deposit");
        got
    }
    pub fn withdraw(&mut self, a: AccountNumber, token: u32, amount: u64) -> Result<(), String> {
        let got = text(Wrapper::push_from(&self.chain, a).withdraw(token, amount).get());
        same(&got, &self.model.withdraw(a.value, token, amount), "withdraw");
        got
    }
    pub fn create(&mut self, a: AccountNumber, base: u32, quote: u32, x0: u64, y0: u64) -> Result<u32, String> {
        let got = text(Wrapper::push_from(&self.chain, a).create(base, quote, x0, y0).get());
        same(&got, &self.model.create(a.value, base, quote, x0, y0), "create");
        got
    }
    pub fn join(&mut self, a: AccountNumber, market: u32, shares: u64) -> Result<(), String> {
        let got = text(Wrapper::push_from(&self.chain, a).join(market, shares).get());
        same(&got, &self.model.join(a.value, market, shares), "join");
        got
    }
    pub fn leave(&mut self, a: AccountNumber, market: u32, shares: u64) -> Result<(), String> {
        let got = text(Wrapper::push_from(&self.chain, a).leave(market, shares).get());
        same(&got, &self.model.leave(a.value, market, shares), "leave");
        got
    }
    pub fn place(&mut self, a: AccountNumber, market: u32, side: u8, p: Px, amount: u64) -> Result<u64, String> {
        let got = text(Wrapper::push_from(&self.chain, a).place(market, side, p.0, p.1, amount).get());
        same(&got, &self.model.place(a.value, market, side, p, amount), "place");
        got
    }
    pub fn cancel(&mut self, a: AccountNumber, order: u64) -> Result<(), String> {
        let got = text(Wrapper::push_from(&self.chain, a).cancel(order).get());
        same(&got, &self.model.cancel(a.value, order), "cancel");
        got
    }
    pub fn claim(&mut self, a: AccountNumber, order: u64) -> Result<(), String> {
        let got = text(Wrapper::push_from(&self.chain, a).claim(order).get());
        same(&got, &self.model.claim(a.value, order), "claim");
        got
    }
    pub fn take(&mut self, a: AccountNumber, market: u32, side: u8, amount: u64, limit: Option<Px>, rest: bool) -> Result<TakeResult, String> {
        let got = text(Wrapper::push_from(&self.chain, a).take(market, side, amount, limit.map(|(m, x)| Price { m, x }), rest).get());
        let want = self.model.take(a.value, market, side, amount, limit, rest).map(|(base, quote, fee, order)| TakeResult { base, quote, fee, order });
        same(&got, &want, "take");
        got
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

    /// The events of the action just run are the model's, as a set.
    pub fn check_events(&mut self, what: &str) {
        let mut got = self.events();
        let mut want = self.model.events.clone();
        got.sort();
        want.sort();
        assert_eq!(got, want, "the events of {what}");
    }

    /// What the public queries must answer, from the model.
    fn public_wanted(&self) -> Value {
        let m = &self.model;
        let mut want = json!({ "markets": { "pageInfo": { "hasNextPage": false }, "nodes": m.markets.iter().enumerate().map(|(i, m)| json!({
            "id": i + 1, "base": m.base, "quote": m.quote, "poolBase": m.x, "poolQuote": m.y, "shares": m.t.to_string(), "feeBase": m.fx, "feeQuote": m.fy,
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
                    json!({ "id": oid, "market": id, "side": o.side, "m": o.p.0, "x": o.p.1, "generation": o.g, "shares": o.s.to_string(), "acc0": o.acc0.to_string(), "taken": o.taken, "remaining": remaining, "claimable": claimable })
                })
                .collect();
            assert!(nodes.len() <= 100, "the audit reads one page of orders");
            want[format!("o{id}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
        }
        want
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
        let mut q = String::from("query { public { markets { pageInfo { hasNextPage } nodes { id base quote poolBase poolQuote shares feeBase feeQuote } }");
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

        // Personal.
        for a in self.accounts.clone() {
            let mut q = format!("query {{ me(user: \"{a}\") {{ balances {{ pageInfo {{ hasNextPage }} nodes {{ token amount }} }} poolShares {{ pageInfo {{ hasNextPage }} nodes {{ market shares }} }}");
            for id in 1..=markets {
                q += &format!(" o{id}: orders(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ id market side m x generation shares acc0 taken remaining claimable }} }}");
            }
            q += " } }";
            let login = self.login(a);
            let reply = ask_as(&self.chain, &login, &q);
            assert!(reply.get("errors").is_none(), "{q}: {reply}");
            let got = reply["data"]["me"].clone();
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
        self.chain.start_block();
        let markets = self.model.markets.len() as u32;
        let mut q = String::from("query { public {");
        for id in 1..=markets {
            q += &format!(" t{id}: trades(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ market side base quote fee poolBase legs }} }}");
        }
        q += " } }";
        if markets > 0 {
            let got = answer(&self.chain, None, &q)["public"].clone();
            for id in 1..=markets {
                assert_eq!(got[format!("t{id}")], self.page.trades(id), "trades of market {id} after {what}");
            }
        }
        for a in self.accounts.clone() {
            let mut q = format!("query {{ me(user: \"{a}\") {{");
            for id in 0..=markets {
                q += &format!(" h{id}: history(market: {id}) {{ pageInfo {{ hasNextPage }} nodes {{ account market kind token amount base quote fee order }} }}");
            }
            q += " } }";
            let login = self.login(a);
            let reply = ask_as(&self.chain, &login, &q);
            assert!(reply.get("errors").is_none(), "{q}: {reply}");
            for id in 0..=markets {
                assert_eq!(reply["data"]["me"][format!("h{id}")], self.page.history(a, id), "history of {a} in market {id} after {what}");
            }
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
                if w[12] == "true" {
                    self.orders.insert(n(3), (n(2), n(4) as u32, n(5) as u8, n(6) as u16, w[7].parse().unwrap(), n(8) as u32, wide(9), wide(10), n(11)));
                } else {
                    self.orders.remove(&n(3));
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
        })).collect::<Vec<_>>() } });
        for id in self.markets.keys() {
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
                    let (r, s, acc, _) = self.levels[&(o.1, o.2, o.3, o.4)][&o.5];
                    let remaining = if s == 0 { 0 } else { Big::of(o.6).mul(Big::of(r as u128)).floor_div(Big::of(s)).u64().unwrap() };
                    let claimable = Big::of(o.6).mul(Big::of(acc - o.7)).floor_div(Big::of(1 << 64)).u64().unwrap() - o.8;
                    json!({ "id": oid, "market": id, "side": o.2, "m": o.3, "x": o.4, "generation": o.5, "shares": o.6.to_string(), "acc0": o.7.to_string(), "taken": o.8, "remaining": remaining, "claimable": claimable })
                })
                .collect();
            out[format!("o{id}")] = json!({ "pageInfo": { "hasNextPage": false }, "nodes": nodes });
        }
        out
    }

    fn newest(all: Vec<Value>) -> Value {
        let more = all.len() > 100;
        let nodes: Vec<Value> = all.into_iter().rev().take(100).collect();
        json!({ "pageInfo": { "hasNextPage": more }, "nodes": nodes })
    }
    fn trades(&self, market: u32) -> Value {
        Self::newest(self.trades.iter().filter(|(m, _)| *m == market).map(|(_, v)| v.clone()).collect())
    }
    fn history(&self, a: AccountNumber, market: u32) -> Value {
        Self::newest(self.history.iter().filter(|(who, m, _)| *who == a.value && *m == market).map(|(_, _, v)| v.clone()).collect())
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
fn event_text(e: &EmittedEvent) -> String {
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
    no!(w.place(alice, 9, 7, (1, 1), 1), "no market");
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
    no!(w.cancel(carol, bid), "not owner");
    no!(w.claim(alice, 999), "no order");
    no!(w.claim(bob, bid), "not owner");
    no!(w.claim(alice, bid), "nothing done");
    // take
    no!(w.take(carol, 9, 0, 1, None, false), "no market");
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
fn random_action(w: &mut World, rng: &mut Rng) -> String {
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
        let v = if all { BIG } else { rng.below(50_000_000) };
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
        if roll < 56 {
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
    let mut done = 0;
    for step in 0..steps {
        let what = format!("seed {seed} step {step}: {}", random_action(&mut w, &mut rng));
        if what.contains("Ok(") {
            done += 1;
        } else {
            assert!(w.model.events.is_empty());
        }
        w.check_events(&what);
        w.audit(&what);
        if step % 50 == 49 {
            w.audit_lists(&what);
        }
    }
    w.audit_lists("the end of the sequence");
    let orders = w.model.orders.len();
    println!("seed {seed}: {done} of {steps} actions done, {orders} orders left, dust {:?}", w.dust);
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
