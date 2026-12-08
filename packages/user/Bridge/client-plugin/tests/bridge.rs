//! The bridge plugin against a played host: no node and no broker. The
//! host here keeps the persistent tables, answers the queries the plugin
//! makes of its own service, plays the wallet's plugin (which adds the
//! user's own transfers to a transaction, as the real one does) and the
//! relay app's carrier (THE CARRYING INTERFACE, `api::carrier`), and
//! records every transaction the plugin had signed.

use bridge_client_plugin::__dispatcher as plugin;
use bridge_client_plugin::api::carrier::Carried;
use bridge_client_plugin::api::{state, Deposit, Holdings, Locked, Progress, Receipt, Received, SendReceipt, Waiting};
use bridge_client_plugin::logic::{self, Act};
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use std::collections::BTreeMap;
use tokens_client_api::TokenInfo;

const VIEW: &str = "bridge/view";

fn chain(byte: u8) -> String {
    logic::hex(&[byte; 32])
}
/// This chain, the chain transfers go to and come from, and a third.
fn here() -> String {
    chain(0xaa)
}
fn there() -> String {
    chain(0xbb)
}
fn third() -> String {
    chain(0xcc)
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// A token of this chain as the wallet knows it: number 7, CFE, two places.
fn token(id: u32, symbol: &str, unrecallable: bool, uncancellable: bool) -> TokenInfo {
    TokenInfo { id, precision: 2, symbol: symbol.to_string(), unrecallable, uncancellable, ..TokenInfo::default() }
}

fn lock(home: u8, home_token: u32, amount: u64, receiver: &str) -> Vec<u8> {
    let lock = Lock { token: TokenRef { home: [home; 32], token: home_token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver: account(receiver).value };
    payload::pack(&BridgePayload::Lock(lock)).unwrap()
}

fn ret(home: u8, home_token: u32, amount: u64, receiver: &str) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: [home; 32], token: home_token }, amount, receiver: account(receiver).value })).unwrap()
}

/// Relay's own transaction, as the played carrier submits it: one action
/// standing for `relay.deliver` with its proof (nothing reads its bytes).
fn deliver(seq: u64) -> Vec<Act> {
    vec![Act { service: "relay".to_string(), method: "deliver".to_string(), data: vec![0xde, seq as u8] }]
}

fn carried(state: &str, bytes: Vec<u8>) -> Carried {
    Carried { state: state.to_string(), ready_at_block: if state == state::WAITING { 4242 } else { 0 }, from_service: "bridge".to_string(), payload: bytes }
}

struct Host {
    store: Store,
    user: String,
    // ---- the wallet ----
    tokens: Vec<TokenInfo>,
    // ---- the bridge's query service ----
    /// (home chain, home token, the wrapped token here).
    wrapped: Vec<(String, u32, u32)>,
    opened: Vec<u32>,
    endorsed: Vec<String>,
    deposits: BTreeMap<u32, u64>,
    vaults: BTreeMap<(u32, String), u64>,
    /// The `sent` events, the oldest first: (seq, to chain, token, units, receiver, locked).
    sent_events: Vec<(u64, String, u32, u64, String, bool)>,
    /// What a delivery makes when it is applied: a wrapped token.
    delivery_wraps: Option<(String, u32, u32)>,
    /// What a delivery puts into the user's deposit when it is applied.
    delivery_deposits: Option<(u32, u64)>,
    // ---- the carrier ----
    /// What `carry` fails with, whatever `carried` said.
    carry_refuses: Option<String>,
    /// (from chain, to chain, seq) -> its answer, or why it cannot be asked.
    carrier: BTreeMap<(String, String, u64), Result<Carried, String>>,
    // ---- transactions ----
    open: BTreeMap<u64, Vec<Act>>,
    /// The transactions applied, in order.
    applied: Vec<Vec<Act>>,
    /// The refusal of the n-th submit from now, if it is refused.
    refusals: Vec<Option<String>>,
    queries: Vec<String>,
    events: Vec<String>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        Host::start_as("alice")
    }

    fn start_as(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            user: user.to_string(),
            tokens: vec![token(7, "cfe", true, true), token(8, "tea", true, true), token(9, "", false, true), token(10, "cnc", true, false), token(12, "", true, true)],
            wrapped: Vec::new(),
            opened: Vec::new(),
            endorsed: vec![there(), third()],
            deposits: BTreeMap::new(),
            vaults: BTreeMap::new(),
            sent_events: Vec::new(),
            delivery_wraps: None,
            delivery_deposits: None,
            carrier: BTreeMap::new(),
            carry_refuses: None,
            open: BTreeMap::new(),
            applied: Vec::new(),
            refusals: Vec::new(),
            queries: Vec::new(),
            events: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "bridge", &here());
        host.serve(None);
        host
    }

    fn says(&mut self, from: &str, to: &str, seq: u64, answer: Carried) {
        self.carrier.insert((from.to_string(), to.to_string(), seq), Ok(answer));
    }

    fn home_json(&self, row: &(String, u32, u32)) -> String {
        format!(r#"{{"homeChain":"{}","homeToken":{},"token":{}}}"#, row.0, row.1, row.2)
    }

    /// The bridge's query service, played: the fields the plugin asks.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let number = |text: &str, name: &str| -> u64 { text.split_once(name).unwrap().1.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap() };
        let quoted = |text: &str, name: &str| -> String { text.split_once(name).unwrap().1.split('"').next().unwrap().to_string() };
        let mut fields = Vec::new();
        if query.contains("home(localToken: ") {
            let token = number(query, "home(localToken: ") as u32;
            let home = self.wrapped.iter().find(|row| row.2 == token).map_or("null".to_string(), |row| self.home_json(row));
            fields.push(format!(r#""home":{home}"#));
        }
        if query.contains("opened(token: ") {
            let token = number(query, "opened(token: ") as u32;
            fields.push(format!(r#""opened":{}"#, self.opened.contains(&token) || self.wrapped.iter().any(|row| row.2 == token)));
        }
        if query.contains("endorsed(chain: \"") {
            fields.push(format!(r#""endorsed":{}"#, self.endorsed.contains(&quoted(query, "endorsed(chain: \""))));
        }
        if query.contains("wrapped(homeChain: \"") {
            let (chain, token) = (quoted(query, "wrapped(homeChain: \""), number(query, "homeToken: ") as u32);
            let found = self.wrapped.iter().find(|row| row.0 == chain && row.1 == token).map_or("null".to_string(), |row| row.2.to_string());
            fields.push(format!(r#""wrapped":{found}"#));
        }
        if query.contains("wrappedTokens") {
            fields.push(format!(r#""wrappedTokens":[{}]"#, self.wrapped.iter().map(|row| self.home_json(row)).collect::<Vec<_>>().join(",")));
        }
        for (i, part) in query.split(": vault(token: ").skip(1).enumerate() {
            let token: u32 = part.split(',').next().unwrap().parse().unwrap();
            let chain = quoted(part, "chain: \"");
            fields.push(format!(r#""v{i}":"{}""#, self.vaults.get(&(token, chain)).copied().unwrap_or(0)));
        }
        for (i, part) in query.split(": deposit(user: \"").skip(1).enumerate() {
            if !part.starts_with(&format!("{}\"", self.user)) {
                return r#"{"errors":[{"message":"permission denied: these are another account's own"}]}"#.to_string();
            }
            let token = number(part, "token: ") as u32;
            fields.push(format!(r#""d{i}":"{}""#, self.deposits.get(&token).copied().unwrap_or(0)));
        }
        if query.contains("sentBy(user: \"") {
            let first = number(query, "first: ") as usize;
            let rows: Vec<String> = self
                .sent_events
                .iter()
                .rev()
                .take(first)
                .map(|(seq, to, token, units, receiver, locked)| format!(r#"{{"seq":"{seq}","toChain":"{to}","token":{token},"amount":"{units}","receiver":"{receiver}","locked":{locked}}}"#))
                .collect();
            fields.push(format!(r#""sentBy":[{}]"#, rows.join(",")));
        }
        assert!(!fields.is_empty(), "a query the played service does not know: {query}");
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// The wallet's plugin, played: what the real one answers and adds.
    fn wallet(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use bridge_client_plugin::wallet::args as w;
        let me = account(&self.user);
        let bridge = account("bridge");
        let fail = |text: &str| (ERROR, psio::to_pssz(&text.to_string()));
        match envelope.method.as_str() {
            "find_token" => {
                let a: w::find_token = psio::from_pssz(&envelope.body).unwrap();
                let name = a.name.trim_start_matches('#').to_lowercase();
                (OK, psio::to_pssz(&self.tokens.iter().find(|t| t.id.to_string() == name || (!t.symbol.is_empty() && t.symbol == name)).cloned()))
            }
            "token" => {
                let a: w::token = psio::from_pssz(&envelope.body).unwrap();
                (OK, psio::to_pssz(&self.tokens.iter().find(|t| t.id == a.id).cloned()))
            }
            "to_units" => {
                let a: w::to_units = psio::from_pssz(&envelope.body).unwrap();
                let precision = self.tokens.iter().find(|t| t.id == a.token).unwrap().precision;
                match tokens_core::decimal::parse(&a.amount, precision) {
                    Some(units) => (OK, psio::to_pssz(&units)),
                    None => fail(&format!("“{}” is not an amount", a.amount)),
                }
            }
            "deposit_into" => {
                let a: w::deposit_into = psio::from_pssz(&envelope.body).unwrap();
                let to = Address { trustee: bridge, beneficiary: me, kind: a.kind, tag: String::new() };
                let action = Tokens::pack().transfer(a.token, Address::own(me), to, Quantity::new(a.amount_units.parse().unwrap()), Memo::new(a.memo).unwrap(), vec![], 0, 0);
                self.open.get_mut(&a.tx).expect("an open transaction").push(Act { service: "tokens".to_string(), method: action.method.to_string(), data: action.rawData });
                (OK, Vec::new())
            }
            "withdraw_from" => {
                let a: w::withdraw_from = psio::from_pssz(&envelope.body).unwrap();
                let from = Address { trustee: bridge, beneficiary: me, kind: a.kind, tag: String::new() };
                let action = Tokens::pack().transfer(a.token, from, Address::own(me), Quantity::new(a.amount_units.parse().unwrap()), Memo::new(a.memo).unwrap(), vec![], 0, 0);
                self.open.get_mut(&a.tx).expect("an open transaction").push(Act { service: "tokens".to_string(), method: action.method.to_string(), data: action.rawData });
                (OK, Vec::new())
            }
            "accept_into" => {
                let a: w::accept_into = psio::from_pssz(&envelope.body).unwrap();
                let action = Tokens::pack().accept(a.token);
                self.open.get_mut(&a.tx).expect("an open transaction").push(Act { service: "tokens".to_string(), method: action.method.to_string(), data: action.rawData });
                (OK, Vec::new())
            }
            other => fail(&format!("no such method: {other}")),
        }
    }

    /// The relay app's carrier, played.
    fn carry(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use bridge_client_plugin::api::carrier::api::args as c;
        match envelope.method.as_str() {
            "carried" => {
                let a: c::carried = psio::from_pssz(&envelope.body).unwrap();
                match self.carrier.get(&(a.from_chain, a.to_chain, a.seq)) {
                    Some(Ok(answer)) => (OK, psio::to_pssz(answer)),
                    Some(Err(why)) => (ERROR, psio::to_pssz(why)),
                    None => (OK, psio::to_pssz(&Carried { state: state::NOT_SENT.to_string(), ..Carried::default() })),
                }
            }
            "carry" => {
                // RELAY'S OWN TRANSACTION, which its plugin submits itself.
                let a: c::carry = psio::from_pssz(&envelope.body).unwrap();
                if let Some(why) = &self.carry_refuses {
                    return (ERROR, psio::to_pssz(why));
                }
                match self.carrier.get(&(a.from_chain, here(), a.seq)) {
                    Some(Ok(answer)) if answer.state == state::READY => {
                        self.next += 1;
                        self.open.insert(self.next, deliver(a.seq));
                        match self.submit(self.next) {
                            (OK, _) => (OK, Vec::new()),
                            refused => refused,
                        }
                    }
                    // A message already delivered is not an error.
                    Some(Ok(answer)) if answer.state == state::RECEIVED => (OK, Vec::new()),
                    _ => (ERROR, psio::to_pssz(&"that message cannot be proven yet: its block is not final".to_string())),
                }
            }
            other => panic!("the plugin asked the carrier for {other}"),
        }
    }

    fn submit(&mut self, handle: u64) -> (&'static str, Vec<u8>) {
        let actions = self.open.remove(&handle).expect("an open transaction");
        if !self.refusals.is_empty() {
            if let Some(why) = self.refusals.remove(0) {
                return (ERROR, psio::to_pssz(&why));
            }
        }
        // What the chain does with it, as far as the plugin reads it back.
        if actions.iter().any(|a| a.service == "relay") {
            if let Some(row) = self.delivery_wraps.take() {
                self.wrapped.push(row);
            }
            if let Some((token, units)) = self.delivery_deposits.take() {
                *self.deposits.entry(token).or_default() += units;
            }
        }
        if actions.iter().any(|a| a.service == "tokens" && a.method == "transfer") && actions.iter().any(|a| a.service == "tokens" && a.method == "accept") {
            self.deposits.clear();
        }
        self.applied.push(actions);
        (OK, psio::to_pssz(&Applied { id: format!("{:064x}", self.applied.len()), block: None }))
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match envelope.to.as_str() {
                    "tokens" => self.wallet(&envelope),
                    "relay" => self.carry(&envelope),
                    HOST => match envelope.method.as_str() {
                        "table_get" => {
                            let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                            (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                        }
                        "table_range" => {
                            let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                            (OK, psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()))
                        }
                        "table_apply" => {
                            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                            (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                        }
                        "query" => {
                            let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                            let query = String::from_utf8(a.request.body).unwrap();
                            (OK, psio::to_pssz(&self.answer_query(&query).into_bytes()))
                        }
                        "tx_open" => {
                            self.next += 1;
                            self.open.insert(self.next, Vec::new());
                            (OK, psio::to_pssz(&self.next))
                        }
                        "tx_add" => {
                            // The broker's rule: a plugin adds its own service's actions.
                            let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                            let ours = a.actions.into_iter().map(|action| Act { service: "bridge".to_string(), method: action.method, data: action.data });
                            self.open.get_mut(&a.handle).expect("an open transaction").extend(ours);
                            (OK, Vec::new())
                        }
                        "tx_submit" => {
                            let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                            self.submit(a.handle)
                        }
                        other => panic!("the plugin asked the host for {other}"),
                    },
                    other => panic!("the plugin sent a request to {other}"),
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_on(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of the bridge's own view.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("bridge", VIEW, method, body)
    }

    fn send(&mut self, token: &str, amount: &str, to: &str, receiver: &str, days: u16) -> Result<SendReceipt, String> {
        let body = psio::to_pssz(&(token.to_string(), amount.to_string(), to.to_string(), receiver.to_string(), days));
        self.view("send", body).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn sent(&mut self) -> Vec<Progress> {
        let page: Connection<Progress> = psio::from_pssz(&self.view("sent", psio::to_pssz(&(Page::first(20),))).unwrap()).unwrap();
        page.edges.into_iter().map(|e| e.node).collect()
    }

    fn status(&mut self, to: &str, seq: u64) -> Result<Progress, String> {
        self.view("status", psio::to_pssz(&(to.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn transfer(&mut self, from: &str, seq: u64) -> Waiting {
        psio::from_pssz(&self.view("transfer", psio::to_pssz(&(from.to_string(), seq))).unwrap()).unwrap()
    }

    fn add_link(&mut self, from: &str, seq: u64) -> Result<Waiting, String> {
        self.view("add_link", psio::to_pssz(&(from.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn waiting(&mut self) -> Vec<Waiting> {
        let page: Connection<Waiting> = psio::from_pssz(&self.view("waiting", psio::to_pssz(&(Page::first(20),))).unwrap()).unwrap();
        page.edges.into_iter().map(|e| e.node).collect()
    }

    fn receive(&mut self, from: &str, seq: u64) -> Result<Received, String> {
        self.view("receive", psio::to_pssz(&(from.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn deposits(&mut self) -> Vec<Deposit> {
        psio::from_pssz(&self.view("deposits", psio::to_pssz(&())).unwrap()).unwrap()
    }

    fn take(&mut self, token: u32) -> Result<Receipt, String> {
        self.view("take", psio::to_pssz(&(token,))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn holdings(&mut self) -> Holdings {
        psio::from_pssz(&self.view("holdings", psio::to_pssz(&())).unwrap()).unwrap()
    }

    /// A send that is applied: the service's `sent` event of it follows.
    fn sends(&mut self, token: &str, id: u32, amount: &str, units: u64, to: &str, receiver: &str, locked: bool) -> SendReceipt {
        let seq = self.sent_events.iter().filter(|event| event.1 == to).count() as u64;
        self.sent_events.push((seq, to.to_string(), id, units, receiver.to_string(), locked));
        self.send(token, amount, to, receiver, 7).unwrap()
    }
}

// ---- send ----

#[test]
fn a_token_never_sent_before_is_opened_deposited_and_sent_in_one_transaction() {
    let mut host = Host::start();
    let receipt = host.sends("cfe", 7, "10", 1000, &there(), "bob", true);
    // ONE transaction, and exactly the list the chain tests push.
    let expected = logic::send_actions(account("alice"), 7, 1000, &[0xbb; 32], account("bob"), 7, false);
    assert_eq!(host.applied, vec![expected.clone()]);
    assert_eq!(expected.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["bridge.open", "tokens.transfer", "bridge.send"]);
    assert_eq!(receipt.seq, Some(0));
    assert_eq!(receipt.link, format!("/receive?from={}&n=0", here()));
    assert_eq!(
        receipt.text,
        "10.00 CFE is locked here. bob receives 10.00 wrapped CFE on chain bbbbbbbb…, which can be sent back at any time. It is on its way, as number 0."
    );
    assert_eq!(host.events, ["transfers_changed"]);

    // It is kept on this device, and shown with what the carrier says.
    host.says(&here(), &there(), 0, carried(state::WAITING, lock(0xaa, 7, 1000, "bob")));
    let sent = host.sent();
    assert_eq!(sent.len(), 1);
    let row = &sent[0];
    assert_eq!((row.token, row.token_name.as_str(), row.amount.as_str(), row.units, row.receiver.as_str(), row.locked), (7, "CFE", "10.00", 1000, "bob", true));
    assert_eq!((row.state.as_str(), row.ready_at_block, row.link.as_str()), (state::WAITING, 4242, receipt.link.as_str()));
}

#[test]
fn a_token_sent_before_is_not_opened_again_and_a_second_send_gets_the_next_number() {
    let mut host = Host::start();
    host.opened.push(7);
    let first = host.sends("#7", 7, "2.5", 250, &there(), "bob", true);
    let second = host.sends("7", 7, "2.5", 250, &there(), "bob", true);
    let expected = logic::send_actions(account("alice"), 7, 250, &[0xbb; 32], account("bob"), 7, true);
    assert_eq!(expected.len(), 2, "into the deposit, and send");
    assert_eq!(host.applied, vec![expected.clone(), expected]);
    // The same token, amount, chain and receiver twice: each is its own transfer.
    assert_eq!((first.seq, second.seq), (Some(0), Some(1)));
    assert_eq!(host.sent().len(), 2);
}

#[test]
fn a_wrapped_token_is_sent_home_without_opening_and_the_words_say_so() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    let receipt = host.sends("12", 12, "4", 400, &there(), "carol", false);
    assert_eq!(host.applied, vec![logic::send_actions(account("alice"), 12, 400, &[0xbb; 32], account("carol"), 7, true)]);
    assert_eq!(receipt.text, "4.00 wrapped #12 is on its way home. carol receives 4.00 of the original on chain bbbbbbbb…. It is on its way, as number 0.");
    assert!(!host.sent()[0].locked);
    assert_eq!(host.sent()[0].token_name, "wrapped #12");
}

#[test]
fn send_refuses_before_anything_is_signed_what_the_service_would_refuse() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.endorsed = vec![there()];
    let unknown = chain(0xdd);
    let cases: Vec<(&str, &str, String, &str, u16, &str)> = vec![
        // A wrapped token to a chain that is not its home.
        ("12", "1", third(), "bob", 7, "this chain's producers have endorsed no channel to that chain, and bridge uses no other"),
        ("cfe", "0", there(), "bob", 7, "amount must be more than zero"),
        ("cfe", "0.00", there(), "bob", 7, "amount must be more than zero"),
        ("cfe", " ", there(), "bob", 7, "say how much to send"),
        ("", "1", there(), "bob", 7, "name the token to send"),
        ("cfe", "1", here(), "bob", 7, "that is this chain: name another chain"),
        ("cfe", "1", there(), "", 7, "name the account that is to receive"),
        ("cfe", "1", there(), "Not An Account!", 7, "name the account that is to receive"),
        ("cfe", "1", unknown, "bob", 7, "this chain's producers have endorsed no channel to that chain, and bridge uses no other"),
        ("9", "1", there(), "bob", 7, "only a token its issuer can no longer take back (unrecallable) can be sent to another chain"),
        ("cnc", "1", there(), "bob", 7, "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain"),
        ("cfe", "1", there(), "bob", 0, "a proof is kept 1 to 30 days"),
        ("cfe", "1", there(), "bob", 31, "a proof is kept 1 to 30 days"),
        ("nope", "1", there(), "bob", 7, "there is no token nope"),
        ("cfe", "1", "bbbb".to_string(), "bob", 7, "a chain is named by its id: 64 hex digits"),
        ("cfe", "ten", there(), "bob", 7, "“ten” is not an amount"),
    ];
    for (token, amount, to, receiver, days, words) in cases {
        assert_eq!(host.send(token, amount, &to, receiver, days), Err(words.to_string()), "{token} {amount} {receiver} {days}");
    }
    // The wrapped token, to a chain that IS endorsed and is not its home.
    host.endorsed.push(third());
    assert_eq!(host.send("12", "1", &third(), "bob", 7), Err("a wrapped token can be sent only to its home chain".to_string()));
    assert!(host.applied.is_empty() && host.open.is_empty(), "nothing was signed, and no transaction was opened");
    assert!(host.sent().is_empty());
}

#[test]
fn a_refusal_of_the_chain_is_said_in_the_services_own_words() {
    let mut host = Host::start();
    host.refusals = vec![Some("chain: service 'tokens' aborted with message: insufficient balance".to_string())];
    assert_eq!(host.send("cfe", "10", &there(), "bob", 7), Err("chain: insufficient balance".to_string()));
    assert!(host.sent().is_empty(), "nothing is kept of a transfer that was not sent");
    // The user says no to the transaction.
    host.refusals = vec![Some("declined: you did not approve the transaction".to_string())];
    assert_eq!(host.send("cfe", "10", &there(), "bob", 7), Err("declined: you did not approve the transaction".to_string()));
}

#[test]
fn a_send_whose_number_cannot_be_read_yet_says_so() {
    let mut host = Host::start();
    // Applied, and the service's event of it is not in the history yet.
    let receipt = host.send("cfe", "10", &there(), "bob", 7).unwrap();
    assert_eq!(receipt.seq, None);
    assert!(receipt.link.is_empty());
    assert!(receipt.text.ends_with("It is on its way; its number could not be read yet."), "{}", receipt.text);
    assert_eq!(host.applied.len(), 1);
}

#[test]
fn commands_are_the_apps_own_views_and_need_somebody_signed_in() {
    let mut host = Host::start();
    let body = psio::to_pssz(&("cfe".to_string(), "1".to_string(), there(), "bob".to_string(), 7u16));
    // Another app's plugin, and another app's view.
    assert_eq!(host.call_on("shop", "shop", "send", body.clone()), Err("this is for the Bridge app's own view".to_string()));
    assert_eq!(host.call_on("shop", "shop/view", "take", psio::to_pssz(&(7u32,))), Err("this is for the Bridge app's own view".to_string()));
    assert_eq!(host.call_on("shop", "shop", "receive", psio::to_pssz(&(there(), 0u64))), Err("this is for the Bridge app's own view".to_string()));
    assert!(host.applied.is_empty());

    let mut host = Host::start_as("");
    assert_eq!(host.view("send", body), Err("not-signed-in: sign in first".to_string()));
    assert_eq!(host.view("receive", psio::to_pssz(&(there(), 0u64))), Err("not-signed-in: sign in first".to_string()));
    // A transfer named by a link is shown whoever is signed in, or nobody.
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    let shown = host.transfer(&there(), 0);
    assert_eq!((shown.state.as_str(), shown.receiver.as_str(), shown.mine), (state::READY, "bob", false));
}

// ---- on its way ----

#[test]
fn status_says_each_of_the_carriers_answers() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", true);
    let key = (here(), there(), 0u64);

    // Nothing known of it there yet: the carrier answers "not sent".
    assert_eq!(host.status(&there(), 0).unwrap().state, state::NOT_SENT);
    host.carrier.insert(key.clone(), Ok(carried(state::WAITING, lock(0xaa, 7, 1000, "bob"))));
    let waiting = host.status(&there(), 0).unwrap();
    assert_eq!((waiting.state.as_str(), waiting.ready_at_block), (state::WAITING, 4242));
    host.carrier.insert(key.clone(), Ok(carried(state::READY, lock(0xaa, 7, 1000, "bob"))));
    assert_eq!(host.status(&there(), 0).unwrap().state, state::READY);
    host.carrier.insert(key.clone(), Ok(carried(state::RECEIVED, lock(0xaa, 7, 1000, "bob"))));
    assert_eq!(host.status(&there(), 0).unwrap().state, state::RECEIVED);
    // The relay app cannot be asked: the transfer is still shown, with its link.
    host.carrier.insert(key, Err("no such app: relay".to_string()));
    let unknown = host.status(&there(), 0).unwrap();
    assert_eq!((unknown.state.as_str(), unknown.problem.as_str()), (state::UNKNOWN, "no such app: relay"));
    assert_eq!((unknown.amount.as_str(), unknown.link), ("10.00", format!("/receive?from={}&n=0", here())));

    assert_eq!(host.status(&there(), 5), Err("no transfer number 5 to chain bbbbbbbb… was sent from this device".to_string()));
}

// ---- waiting for you ----

#[test]
fn a_transfer_named_by_a_link_is_shown_as_far_as_the_carrier_knows_it() {
    let mut host = Host::start_as("bob");
    // Not sent.
    let none = host.transfer(&there(), 9);
    assert_eq!((none.state.as_str(), none.amount.as_str(), none.receiver.as_str()), (state::NOT_SENT, "", ""));
    // Waiting for its block to be final: of a token that has no wrapped form here yet.
    host.says(&there(), &here(), 0, carried(state::WAITING, lock(0xbb, 3, 1000, "bob")));
    let waiting = host.transfer(&there(), 0);
    assert_eq!((waiting.state.as_str(), waiting.ready_at_block), (state::WAITING, 4242));
    assert_eq!((waiting.token, waiting.token_name.as_str(), waiting.amount.as_str(), waiting.units), (0, "wrapped token", "10.00", 1000));
    assert_eq!((waiting.home_chain.clone(), waiting.home_token, waiting.wrapped, waiting.mine), (there(), 3, true, true));
    // Ready, of a token that is here already.
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    let ready = host.transfer(&there(), 0);
    assert_eq!((ready.state.as_str(), ready.token, ready.token_name.as_str()), (state::READY, 12, "wrapped #12"));
    // A token of this chain coming home, for somebody else.
    host.says(&there(), &here(), 1, carried(state::READY, ret(0xaa, 7, 400, "alice")));
    let home = host.transfer(&there(), 1);
    assert_eq!((home.token, home.token_name.as_str(), home.amount.as_str(), home.wrapped, home.receiver.as_str(), home.mine), (7, "CFE", "4.00", false, "alice", false));
    // Received already.
    host.says(&there(), &here(), 0, carried(state::RECEIVED, lock(0xbb, 3, 1000, "bob")));
    assert_eq!(host.transfer(&there(), 0).state, state::RECEIVED);
    // The relay app cannot be asked.
    host.carrier.insert((there(), here(), 2), Err("no such app: relay".to_string()));
    let unknown = host.transfer(&there(), 2);
    assert_eq!((unknown.state.as_str(), unknown.problem.as_str()), (state::UNKNOWN, "no such app: relay"));
    assert!(host.applied.is_empty());
}

#[test]
fn a_message_the_bridge_would_refuse_is_shown_with_why_and_is_not_received() {
    let mut host = Host::start_as("bob");
    let mut other = carried(state::READY, lock(0xbb, 3, 1000, "bob"));
    other.from_service = "mallory".to_string();
    let cases = [
        (other, "a message is accepted only from the bridge of the sending chain"),
        (carried(state::READY, vec![7, 7, 7]), "this is not a bridge message"),
        // A token of a third chain, said to arrive from `there`.
        (carried(state::READY, lock(0xcc, 3, 1000, "bob")), "a token arrives only from its home chain"),
        // A token of a third chain, said to come home here.
        (carried(state::READY, ret(0xcc, 3, 1000, "bob")), "a wrapped token returns only to its home chain, and this is not it"),
    ];
    for (answer, words) in cases {
        host.says(&there(), &here(), 0, answer);
        assert_eq!(host.transfer(&there(), 0).problem, words);
        assert_eq!(host.receive(&there(), 0), Err(words.to_string()));
    }
    assert!(host.applied.is_empty() && host.open.is_empty());
}

#[test]
fn the_transfers_a_user_was_given_are_kept_until_received_or_forgotten() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    host.says(&there(), &here(), 1, carried(state::WAITING, lock(0xbb, 3, 350, "bob")));
    assert!(host.waiting().is_empty());
    assert!(host.add_link(&there(), 0).unwrap().kept);
    host.add_link(&there(), 1).unwrap();
    host.add_link(&there(), 1).unwrap();
    assert_eq!(host.add_link(&there(), 9), Err("chain bbbbbbbb… has sent no transfer number 9 to this chain".to_string()));
    assert_eq!(host.add_link(&here(), 0), Err("that is this chain: a transfer arrives from another chain".to_string()));
    let waiting = host.waiting();
    assert_eq!(waiting.iter().map(|w| (w.seq, w.state.as_str(), w.amount.as_str())).collect::<Vec<_>>(), [(0, state::READY, "10.00"), (1, state::WAITING, "3.50")]);
    assert_eq!(host.events.iter().filter(|e| *e == "transfers_changed").count(), 2, "told once for each that was new");
    host.view("forget_link", psio::to_pssz(&(there(), 1u64))).unwrap();
    assert_eq!(host.waiting().len(), 1);
    // Received: it is no longer waiting.
    host.receive(&there(), 0).unwrap();
    assert!(host.waiting().is_empty());
}

// ---- receive ----

#[test]
fn receive_refuses_what_is_not_ready_in_plain_words() {
    let mut host = Host::start_as("bob");
    assert_eq!(host.receive(&there(), 0), Err("chain bbbbbbbb… has sent no transfer number 0 to this chain".to_string()));
    host.says(&there(), &here(), 0, carried(state::WAITING, lock(0xbb, 3, 1000, "bob")));
    assert_eq!(host.receive(&there(), 0), Err("this transfer is waiting for its block to be final on chain bbbbbbbb…: it can be received from block 4242 there".to_string()));
    let mut unknown_block = carried(state::WAITING, lock(0xbb, 3, 1000, "bob"));
    unknown_block.ready_at_block = 0;
    host.says(&there(), &here(), 0, unknown_block);
    assert_eq!(host.receive(&there(), 0), Err("this transfer is waiting for its block to be final on chain bbbbbbbb…: it cannot be received yet".to_string()));
    host.carrier.insert((there(), here(), 0), Err("no such app: relay".to_string()));
    assert_eq!(host.receive(&there(), 0), Err("whether this transfer can be received is asked of the relay app, which could not be asked: no such app: relay".to_string()));
    assert_eq!(host.receive(&here(), 0), Err("that is this chain: a transfer arrives from another chain".to_string()));
    assert!(host.applied.is_empty() && host.open.is_empty());
}

#[test]
fn a_transfer_received_already_is_said_and_nothing_is_signed() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::RECEIVED, lock(0xbb, 3, 1000, "bob")));
    host.says(&there(), &here(), 1, carried(state::RECEIVED, lock(0xbb, 3, 1000, "carol")));
    let done = host.receive(&there(), 0).unwrap();
    assert_eq!((done.transactions, done.delivered, done.taken), (0, true, false));
    assert_eq!(done.text, "This transfer was received already. What arrived for you and is not yet in your balance can be taken into it.");
    assert_eq!(host.receive(&there(), 1).unwrap().text, "This transfer was received already.");
    assert!(host.applied.is_empty() && host.open.is_empty());
}

#[test]
fn receiving_ones_own_is_two_transactions_the_relays_delivery_and_into_the_balance() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 4, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    let received = host.receive(&there(), 4).unwrap();
    let take = logic::take_actions(account("bob"), 12, 1000);
    assert_eq!(take.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["tokens.accept", "tokens.transfer"]);
    // Relay's own transaction, alone; then the take, exactly the list the chain tests push.
    assert_eq!(host.applied, vec![deliver(4), take]);
    assert_eq!((received.transactions, received.delivered, received.taken, received.token), (2, true, true, 12));
    assert_eq!(received.text, "Received: 10.00 wrapped #12 is in your balance.");
    assert!(received.problem.is_empty());
}

#[test]
fn a_token_of_this_chain_coming_home_is_the_same_two_transactions() {
    let mut host = Host::start();
    host.says(&there(), &here(), 0, carried(state::READY, ret(0xaa, 7, 400, "alice")));
    let received = host.receive(&there(), 0).unwrap();
    assert_eq!(host.applied, vec![deliver(0), logic::take_actions(account("alice"), 7, 400)]);
    assert_eq!((received.transactions, received.token), (2, 7));
    assert_eq!(received.text, "Received: 4.00 CFE is in your balance.");
}

#[test]
fn a_wrapped_token_that_is_not_here_yet_gets_its_number_from_the_delivery() {
    let mut host = Host::start_as("bob");
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    assert_eq!(host.transfer(&there(), 0).token, 0, "no wrapped token stands for it here yet");
    // The delivery makes the wrapped token: number 12 here.
    host.delivery_wraps = Some((there(), 3, 12));
    let received = host.receive(&there(), 0).unwrap();
    // The same two transactions: the second names the number read after the first.
    assert_eq!(host.applied, vec![deliver(0), logic::take_actions(account("bob"), 12, 1000)]);
    assert_eq!((received.transactions, received.delivered, received.taken, received.token), (2, true, true, 12));
    assert!(received.problem.is_empty());
    assert_eq!(received.text, "Received: 10.00 wrapped token is in your balance.");
}

#[test]
fn somebody_elses_transfer_is_delivered_alone_and_waits_for_its_receiver() {
    let mut host = Host::start_as("carol");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    let received = host.receive(&there(), 0).unwrap();
    assert_eq!(host.applied, vec![deliver(0)], "relay's delivery, and nothing of carol's");
    assert_eq!((received.transactions, received.delivered, received.taken), (1, true, false));
    assert_eq!(received.text, "Delivered: 10.00 wrapped #12 is waiting for bob, who takes it into their balance.");
}

#[test]
fn a_receive_whose_second_transaction_fails_is_in_the_deposit_and_take_finishes_it() {
    let mut host = Host::start_as("bob");
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    host.delivery_wraps = Some((there(), 3, 12));
    host.delivery_deposits = Some((12, 1000));
    // The delivery is applied; the second transaction is refused.
    host.refusals = vec![None, Some("chain: service 'tokens' aborted with message: the receiver rejects this token".to_string())];
    let received = host.receive(&there(), 0).unwrap();
    assert_eq!(host.applied, vec![deliver(0)]);
    assert_eq!((received.transactions, received.delivered, received.taken), (1, true, false));
    assert_eq!(received.problem, "the receiver rejects this token");
    assert_eq!(received.text, "Received, not yet in your balance: 10.00 wrapped token. Taking it into your balance was refused: the receiver rejects this token.");

    // It is shown under what arrived and is not yet in the balance ...
    host.says(&there(), &here(), 0, carried(state::RECEIVED, lock(0xbb, 3, 1000, "bob")));
    assert_eq!(host.deposits(), vec![Deposit { token: 12, token_name: "wrapped #12".to_string(), amount: "10.00".to_string(), units: 1000 }]);
    // ... and `take` finishes it: one transaction.
    let taken = host.take(12).unwrap();
    assert_eq!(taken.text, "10.00 wrapped #12 is in your balance.");
    assert_eq!(host.applied.len(), 2);
    assert_eq!(host.applied[1], logic::take_actions(account("bob"), 12, 1000));
    assert!(host.deposits().is_empty());

    // The same when the user says no to the second transaction, of a token that was here.
    host.says(&there(), &here(), 1, carried(state::READY, lock(0xbb, 3, 250, "bob")));
    host.refusals = vec![None, Some("declined: you did not approve the transaction".to_string())];
    let received = host.receive(&there(), 1).unwrap();
    assert_eq!((received.transactions, received.delivered, received.taken, received.problem.as_str()), (1, true, false, "you did not approve the transaction"));
}

#[test]
fn a_delivery_that_is_refused_is_said_in_the_refusers_words_and_nothing_is_taken() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    host.add_link(&there(), 0).unwrap();
    // The chain refuses relay's transaction.
    host.refusals = vec![Some("chain: service 'bridge' aborted with message: bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from".to_string())];
    assert_eq!(
        host.receive(&there(), 0),
        Err("chain: bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from".to_string())
    );
    assert!(host.applied.is_empty() && host.open.is_empty(), "no take was opened");
    assert_eq!(host.waiting().len(), 1, "it still waits");

    // The carrier itself refuses: between the plugin's look and the
    // carrying, the message is no longer what it was said to be.
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.says(&there(), &here(), 0, carried(state::READY, lock(0xbb, 3, 1000, "bob")));
    host.carry_refuses = Some("that message cannot be proven yet: its block is not final".to_string());
    assert_eq!(host.receive(&there(), 0), Err("that message cannot be proven yet: its block is not final".to_string()));
    assert!(host.applied.is_empty() && host.open.is_empty());
}

// ---- take, and what is held ----

#[test]
fn take_moves_all_that_is_in_the_deposit_and_refuses_an_empty_one() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    assert_eq!(host.take(12), Err("nothing of wrapped #12 waits in your deposit".to_string()));
    assert_eq!(host.take(7), Err("nothing of CFE waits in your deposit".to_string()));
    assert!(host.applied.is_empty() && host.open.is_empty());
    host.deposits.insert(12, 250);
    host.deposits.insert(7, 40);
    assert_eq!(
        host.deposits(),
        vec![Deposit { token: 12, token_name: "wrapped #12".to_string(), amount: "2.50".to_string(), units: 250 }],
        "of the wrapped tokens here and of what the user sent from this device: token 7 is neither"
    );
    let taken = host.take(12).unwrap();
    assert_eq!(host.applied, vec![logic::take_actions(account("bob"), 12, 250)]);
    assert_eq!(taken.text, "2.50 wrapped #12 is in your balance.");
    host.refusals = vec![Some("chain: service 'tokens' aborted with message: the receiver rejects this token".to_string())];
    host.deposits.insert(12, 1);
    assert_eq!(host.take(12), Err("chain: the receiver rejects this token".to_string()));
}

#[test]
fn holdings_are_the_wrapped_tokens_here_and_what_is_locked_for_the_chains_sent_to() {
    let mut host = Host::start();
    host.wrapped.push((there(), 3, 12));
    host.wrapped.push((third(), 1, 8));
    host.sends("cfe", 7, "10", 1000, &there(), "bob", true);
    host.sends("cfe", 7, "5", 500, &there(), "bob", true);
    host.sends("12", 12, "1", 100, &there(), "bob", false);
    host.vaults.insert((7, there()), 124_000);
    let holdings = host.holdings();
    assert_eq!(
        holdings.wrapped.iter().map(|w| (w.token, w.token_name.as_str(), w.home_chain.clone(), w.home_token)).collect::<Vec<_>>(),
        [(12, "wrapped #12", there(), 3), (8, "wrapped TEA", third(), 1)]
    );
    assert_eq!(holdings.locked, vec![Locked { token: 7, token_name: "CFE".to_string(), chain: there(), amount: "1240.00".to_string(), units: 124_000 }]);
    // One vault, asked by name.
    let locked: Locked = psio::from_pssz(&host.view("locked", psio::to_pssz(&(7u32, third()))).unwrap()).unwrap();
    assert_eq!((locked.amount.as_str(), locked.units), ("0.00", 0));
}
