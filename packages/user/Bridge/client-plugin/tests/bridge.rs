//! The bridge plugin against a played host: no node and no broker. The
//! host here keeps the persistent tables, answers the queries the plugin
//! makes of its own service, plays the wallet's plugin (which adds the
//! user's own transfers to a transaction, as the real one does) and the
//! relay app's plugin AS IT IS TODAY (`relay-client-api`: it says whether
//! this chain sent or received a message and nothing of the other chain,
//! and it does not carry), and records every transaction the plugin had
//! signed.

use bridge_client_plugin::__dispatcher as plugin;
use bridge_client_plugin::api::{state, Delivered, Deposit, HeldTransfer, Holdings, Locked, Progress, Receipt, Received, SendReceipt, Waiting};
use bridge_client_plugin::{InboxMessage, InboxOf};
use bridge_core::payload::{self, BridgePayload, Lock, Return, TokenRef};
use bridge_client_plugin::logic::{self, Act};
use relay_client_api::Carried;
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use std::collections::{BTreeMap, BTreeSet};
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

/// The channel this chain holds for a chain, as relay's sentence names it.
const CHANNEL: &str = "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0";

/// What relay's plugin says when it is asked to carry: its own sentence,
/// with the carrier program's command.
fn cannot_carry(user: &str) -> String {
    format!(
        "This page cannot carry a message yet: its proof is on the other chain, which a page cannot ask. \
         The carrier program can: carry https://node.chain-b.example <the address of this network> --as {user} --channel {CHANNEL} --once"
    )
}

const NO_CHANNEL: &str = "this chain has no channel for that chain: nothing from it can be received here until it is registered";

/// The channel this chain's producers endorsed for a chain: its id (hex).
fn channel_of(chain: &str) -> String {
    format!("c0{}", &chain[2..])
}
fn channel_bytes(chain: &str) -> [u8; 32] {
    logic::chain_id(&channel_of(chain)).unwrap()
}

fn lock(home: u8, home_token: u32, amount: u64, receiver: &str) -> Vec<u8> {
    let lock = Lock { token: TokenRef { home: [home; 32], token: home_token }, precision: 2, maxIssued: 1_000_000_000, amount, receiver: account(receiver).value, sender: Some(account("carol").value) };
    payload::pack(&BridgePayload::Lock(lock)).unwrap()
}

fn ret(home: u8, home_token: u32, amount: u64, receiver: &str) -> Vec<u8> {
    payload::pack(&BridgePayload::Return(Return { token: TokenRef { home: [home; 32], token: home_token }, amount, receiver: account(receiver).value, sender: Some(account("carol").value) })).unwrap()
}

/// A message in relay's inbox for the bridge, and what the bridge's
/// service would do with it.
#[derive(Clone)]
struct Row {
    from_chain: String,
    seq: u64,
    from_service: String,
    payload: Vec<u8>,
    /// "applied", "held", "dropped", "sent-back"; and the reason's number.
    would: &'static str,
    reason: u8,
}

fn row(from_chain: &str, seq: u64, payload: Vec<u8>) -> Row {
    Row { from_chain: from_chain.to_string(), seq, from_service: "bridge".to_string(), payload, would: "applied", reason: 0 }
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
    /// What the bridge holds: (from chain, seq, reason, payload).
    held: Vec<(String, u64, u8, Vec<u8>)>,
    /// The number the next wrapped token gets when a receive makes one.
    next_wrapped: u32,
    // ---- relay's inbox for the bridge ----
    /// None: relay's plugin cannot list it (the partial of today).
    inbox: Option<Vec<Row>>,
    limit: u32,
    // ---- relay's plugin ----
    /// The chains this chain holds a channel for.
    channels: Vec<String>,
    /// (from chain, seq): the messages delivered on this chain.
    delivered: BTreeSet<(String, u64)>,
    /// The relay app cannot be asked at all: why.
    relay_down: Option<String>,
    /// What the plugin asked relay to carry.
    carries: Vec<(String, u64)>,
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
            held: Vec::new(),
            next_wrapped: 12,
            inbox: None,
            limit: 256,
            channels: vec![there(), third()],
            delivered: BTreeSet::new(),
            relay_down: None,
            carries: Vec::new(),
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

    /// The carrier program (or anybody) delivered message `seq` of `from`
    /// here: `units` of `token` are in the signed-in account's deposit.
    fn delivered_here(&mut self, from: &str, seq: u64, token: u32, units: u64) {
        self.delivered.insert((from.to_string(), seq));
        *self.deposits.entry(token).or_default() += units;
    }

    fn home_json(&self, row: &(String, u32, u32)) -> String {
        format!(r#"{{"homeChain":"{}","homeToken":{},"token":{}}}"#, row.0, row.1, row.2)
    }

    /// The bridge's query service, played: the fields the plugin asks.
    /// What a message says, as the bridge's service reads it.
    fn said_json(&self, bytes: &[u8]) -> String {
        let name = |number: u64| AccountNumber::new(number).to_string();
        match payload::unpack(bytes) {
            Some(BridgePayload::Lock(lock)) => {
                let home = logic::hex(&lock.token.home);
                let token = self.wrapped.iter().find(|row| row.0 == home && row.1 == lock.token.token).map_or("null".to_string(), |row| row.2.to_string());
                format!(r#""kind":"lock","homeChain":"{home}","homeToken":{},"token":{token},"amount":"{}","receiver":"{}""#, lock.token.token, lock.amount, name(lock.receiver))
            }
            Some(BridgePayload::Return(ret)) => {
                format!(r#""kind":"return","homeChain":"{}","homeToken":{},"token":{},"amount":"{}","receiver":"{}""#, logic::hex(&ret.token.home), ret.token.token, ret.token.token, ret.amount, name(ret.receiver))
            }
            None => r#""kind":null,"homeChain":null,"homeToken":null,"token":null,"amount":null,"receiver":null"#.to_string(),
        }
    }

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
        if query.contains("channel(chain: \"") {
            let chain = quoted(query, "channel(chain: \"");
            fields.push(format!(r#""channel":{}"#, if self.endorsed.contains(&chain) { format!("\"{}\"", channel_of(&chain)) } else { "null".to_string() }));
        }
        if query.contains("judged(channel: \"") {
            let bytes = quoted(query, "payload: \"");
            let found = self.inbox.iter().flatten().find(|row| logic::hex(&row.payload) == bytes).expect("a message of the inbox");
            let why = if found.reason == 0 { "" } else { bridge_core::reason::words(found.reason) };
            fields.push(format!(r#""judged":{{"would":"{}","reason":{},"why":"{why}",{}}}"#, found.would, found.reason, self.said_json(&found.payload)));
        }
        if query.contains("held {") {
            let rows: Vec<String> = self
                .held
                .iter()
                .map(|(chain, seq, why, bytes)| format!(r#"{{"channel":"{}","fromChain":"{chain}","seq":"{seq}","reason":{why},"why":"{}",{}}}"#, channel_of(chain), bridge_core::reason::words(*why), self.said_json(bytes)))
                .collect();
            fields.push(format!(r#""held":[{}]"#, rows.join(",")));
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
        if query.contains(" deposits(user: \"") {
            if quoted(query, " deposits(user: \"") != self.user {
                return r#"{"errors":[{"message":"permission denied: these are another account's own"}]}"#.to_string();
            }
            let rows: Vec<String> = self
                .deposits
                .iter()
                .filter(|(_, units)| **units > 0)
                .map(|(token, units)| format!(r#"{{"token":{token},"amount":"{units}","wrapped":{}}}"#, self.wrapped.iter().any(|row| row.2 == *token)))
                .collect();
            fields.push(format!(r#""deposits":[{}]"#, rows.join(",")));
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

    /// The relay app's plugin, played as it is today: what one chain can
    /// tell, and no carrying.
    fn carry(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use relay_client_api::api::args as c;
        use relay_client_api::state as said;
        let fail = |text: &str| (ERROR, psio::to_pssz(&text.to_string()));
        if let Some(why) = &self.relay_down {
            return fail(why);
        }
        let answer = |state: &str| (OK, psio::to_pssz(&Carried { state: state.to_string(), ..Carried::default() }));
        let waits = |host: &Host, chain: &str, seq: u64| host.inbox.iter().flatten().any(|row| row.from_chain == chain && row.seq == seq);
        match envelope.method.as_str() {
            // What the bridge's plugin needs of relay's to list what was
            // delivered: not in the partial of today.
            "inboxes" => match &self.inbox {
                None => fail("no such method: inboxes"),
                Some(rows) => {
                    let all: Vec<InboxOf> = self
                        .channels
                        .iter()
                        .map(|chain| {
                            let messages: Vec<InboxMessage> = rows.iter().filter(|row| row.from_chain == *chain).map(|row| InboxMessage { seq: row.seq, from_service: row.from_service.clone(), payload: row.payload.clone() }).collect();
                            InboxOf { from_chain: chain.clone(), channel: channel_of(chain), waiting: messages.len() as u32, limit: self.limit, full: messages.len() as u32 >= self.limit, messages }
                        })
                        .collect();
                    (OK, psio::to_pssz(&all))
                }
            },
            "carried" => {
                let a: c::carried = psio::from_pssz(&envelope.body).unwrap();
                if a.to_chain == here() {
                    // The receiving chain: received on its channel for that chain, or not.
                    if !self.channels.contains(&a.from_chain) {
                        return fail(NO_CHANNEL);
                    }
                    answer(if waits(self, &a.from_chain, a.seq) || self.delivered.contains(&(a.from_chain, a.seq)) { said::RECEIVED } else { said::NOT_RECEIVED })
                } else if a.from_chain == here() {
                    // The sending chain: sent, or not.
                    let sent = self.sent_events.iter().filter(|event| event.1 == a.to_chain).count() as u64;
                    answer(if a.seq < sent { said::SENT } else { said::NOT_SENT })
                } else {
                    fail("neither of those chains is this one: this page can say nothing of a message between two other chains")
                }
            }
            "carry" => {
                let a: c::carry = psio::from_pssz(&envelope.body).unwrap();
                self.carries.push((a.from_chain.clone(), a.seq));
                if !self.channels.contains(&a.from_chain) {
                    return fail(NO_CHANNEL);
                }
                // A message already delivered is not an error. Anything else: it cannot.
                match waits(self, &a.from_chain, a.seq) || self.delivered.contains(&(a.from_chain, a.seq)) {
                    true => (OK, Vec::new()),
                    false => fail(&cannot_carry(&self.user)),
                }
            }
            other => panic!("the plugin asked the relay app for {other}"),
        }
    }

    /// A message is applied: into its receiver's deposit; a Lock of a
    /// token that has no wrapped form here makes one.
    fn arrives(&mut self, bytes: &[u8]) {
        let (token, units, receiver) = match payload::unpack(bytes).unwrap() {
            BridgePayload::Lock(lock) => {
                let home = logic::hex(&lock.token.home);
                let token = match self.wrapped.iter().find(|row| row.0 == home && row.1 == lock.token.token) {
                    Some(row) => row.2,
                    None => {
                        self.wrapped.push((home, lock.token.token, self.next_wrapped));
                        self.next_wrapped
                    }
                };
                (token, lock.amount, lock.receiver)
            }
            BridgePayload::Return(ret) => (ret.token.token, ret.amount, ret.receiver),
        };
        if AccountNumber::new(receiver).to_string() == self.user {
            *self.deposits.entry(token).or_default() += units;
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
        assert!(actions.iter().all(|a| a.service != "relay"), "nothing of relay's is in a transaction of this plugin's");
        for action in actions.iter().filter(|a| a.service == "bridge" && (a.method == "receive" || a.method == "apply")) {
            let (channel, seq): ([u8; 32], u64) = psio::from_pssz(&action.data).unwrap();
            let chain = self.channels.iter().find(|chain| channel_bytes(chain) == channel).expect("a channel of this chain").clone();
            if action.method == "apply" {
                // A held message is applied once nothing holds it (reason 0 here).
                if let Some(at) = self.held.iter().position(|row| row.0 == chain && row.1 == seq && row.2 == 0) {
                    let (_, _, _, bytes) = self.held.remove(at);
                    self.arrives(&bytes);
                }
                continue;
            }
            // `receive`: what waits is taken; what does not is nothing.
            let Some(at) = self.inbox.as_ref().and_then(|rows| rows.iter().position(|row| row.from_chain == chain && row.seq == seq)) else { continue };
            let taken = self.inbox.as_mut().unwrap().remove(at);
            self.delivered.insert((chain.clone(), seq));
            match taken.would {
                "applied" => self.arrives(&taken.payload),
                "held" => self.held.push((chain, seq, taken.reason, taken.payload)),
                _ => {}
            }
        }
        // (After the bridge's part: a take in the same transaction takes what just arrived.)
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

    fn delivered(&mut self) -> Result<Vec<Delivered>, String> {
        self.view("delivered", psio::to_pssz(&())).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn held_rows(&mut self) -> Vec<HeldTransfer> {
        psio::from_pssz(&self.view("held", psio::to_pssz(&())).unwrap()).unwrap()
    }

    fn try_again(&mut self, from: &str, seq: u64) -> Result<Received, String> {
        self.view("try_again", psio::to_pssz(&(from.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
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

    // It is kept on this device, and shown with what this chain's relay says: sent.
    let sent = host.sent();
    assert_eq!(sent.len(), 1);
    let row = &sent[0];
    assert_eq!((row.token, row.token_name.as_str(), row.amount.as_str(), row.units, row.receiver.as_str(), row.locked), (7, "CFE", "10.00", 1000, "bob", true));
    assert_eq!((row.state.as_str(), row.problem.as_str(), row.link.as_str()), (state::SENT, "", receipt.link.as_str()));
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
    let shown = host.transfer(&there(), 0);
    assert_eq!(shown, Waiting { from_chain: there(), seq: 0, state: state::NOT_RECEIVED.to_string(), problem: String::new(), kept: false });
}

// ---- on its way ----

#[test]
fn a_transfer_sent_is_said_as_sent_and_no_more_is_known_on_the_sending_chain() {
    let mut host = Host::start();
    host.sends("cfe", 7, "10", 1000, &there(), "bob", true);
    let sent = host.status(&there(), 0).unwrap();
    assert_eq!((sent.state.as_str(), sent.problem.as_str()), (state::SENT, ""));
    assert_eq!((sent.amount.as_str(), sent.token_name.as_str(), sent.receiver.as_str(), sent.link), ("10.00", "CFE", "bob", format!("/receive?from={}&n=0", here())));
    // Delivered on the other chain or not: the answer here is the same.
    assert_eq!(host.status(&there(), 0).unwrap().state, state::SENT);

    // A transfer kept on this device that this chain's relay does not know.
    host.sent_events.clear();
    assert_eq!(host.status(&there(), 0).unwrap().state, state::NOT_SENT);

    // The relay app cannot be asked: the transfer is still shown, with its link.
    host.relay_down = Some("no such app: relay".to_string());
    let unknown = host.status(&there(), 0).unwrap();
    assert_eq!((unknown.state.as_str(), unknown.problem.as_str()), (state::UNKNOWN, "no such app: relay"));
    assert_eq!((unknown.amount.as_str(), unknown.link), ("10.00", format!("/receive?from={}&n=0", here())));

    assert_eq!(host.status(&there(), 5), Err("no transfer number 5 to chain bbbbbbbb… was sent from this device".to_string()));
    assert!(host.carries.is_empty(), "looking carries nothing");
}

// ---- waiting for you ----

#[test]
fn a_transfer_from_another_chain_is_shown_with_what_was_entered_and_whether_it_is_here() {
    let mut host = Host::start_as("bob");
    // Not received: it may not have been sent, or not carried. Only what was entered is said.
    let waiting = host.transfer(&there(), 9);
    assert_eq!(waiting, Waiting { from_chain: there(), seq: 9, state: state::NOT_RECEIVED.to_string(), problem: String::new(), kept: false });
    // Received: the carrier program delivered it.
    host.delivered_here(&there(), 9, 12, 1000);
    assert_eq!(host.transfer(&there(), 9).state, state::RECEIVED);
    // A chain this chain holds no channel for: relay's words.
    let unknown = host.transfer(&chain(0xdd), 0);
    assert_eq!((unknown.state.as_str(), unknown.problem.as_str()), (state::UNKNOWN, NO_CHANNEL));
    // The relay app cannot be asked.
    host.relay_down = Some("no such app: relay".to_string());
    let unknown = host.transfer(&there(), 2);
    assert_eq!((unknown.state.as_str(), unknown.problem.as_str()), (state::UNKNOWN, "no such app: relay"));
    // What is not a transfer from another chain is refused in words.
    assert_eq!(host.view("transfer", psio::to_pssz(&(here(), 0u64))), Err("that is this chain: a transfer arrives from another chain".to_string()));
    assert_eq!(host.view("transfer", psio::to_pssz(&("bbbb".to_string(), 0u64))), Err("a chain is named by its id: 64 hex digits".to_string()));
    assert!(host.applied.is_empty() && host.carries.is_empty());
}

#[test]
fn the_transfers_a_user_was_given_are_kept_until_received_or_forgotten() {
    let mut host = Host::start_as("bob");
    assert!(host.waiting().is_empty());
    assert!(host.add_link(&there(), 0).unwrap().kept);
    host.add_link(&there(), 1).unwrap();
    host.add_link(&there(), 1).unwrap();
    assert_eq!(host.add_link(&here(), 0), Err("that is this chain: a transfer arrives from another chain".to_string()));
    assert_eq!(host.waiting().iter().map(|w| (w.seq, w.state.as_str(), w.kept)).collect::<Vec<_>>(), [(0, state::NOT_RECEIVED, true), (1, state::NOT_RECEIVED, true)]);
    assert_eq!(host.events.iter().filter(|e| *e == "transfers_changed").count(), 2, "told once for each that was new");
    host.view("forget_link", psio::to_pssz(&(there(), 1u64))).unwrap();
    assert_eq!(host.waiting().len(), 1);
    // Delivered: it shows as received, and a receive takes it off the list.
    host.delivered_here(&there(), 0, 12, 1000);
    assert_eq!(host.waiting()[0].state, state::RECEIVED);
    host.receive(&there(), 0).unwrap();
    assert!(host.waiting().is_empty());
}

// ---- receive ----

#[test]
fn receive_gives_relays_sentence_with_its_command_and_signs_nothing() {
    let mut host = Host::start_as("bob");
    host.add_link(&there(), 0).unwrap();
    // The transfer is not here: relay's plugin cannot carry it, and says how it is carried.
    let said = host.receive(&there(), 0).unwrap_err();
    assert_eq!(said, cannot_carry("bob"), "relay's sentence, unchanged");
    assert!(said.ends_with(&format!("carry https://node.chain-b.example <the address of this network> --as bob --channel {CHANNEL} --once")), "{said}");
    assert_eq!(host.carries, vec![(there(), 0)]);
    assert!(host.applied.is_empty() && host.open.is_empty(), "no transaction");
    assert_eq!(host.waiting().len(), 1, "it still waits");
    // Relay's other refusals come as they are, too.
    assert_eq!(host.receive(&chain(0xdd), 0), Err(NO_CHANNEL.to_string()));
    host.relay_down = Some("no such app: relay".to_string());
    assert_eq!(host.receive(&there(), 0), Err("no such app: relay".to_string()));
    // And what is not a transfer from another chain is not asked of relay at all.
    host.carries.clear();
    assert_eq!(host.receive(&here(), 0), Err("that is this chain: a transfer arrives from another chain".to_string()));
    assert_eq!(host.receive("bbbb", 0), Err("a chain is named by its id: 64 hex digits".to_string()));
    assert!(host.carries.is_empty() && host.applied.is_empty());
}

#[test]
fn a_transfer_delivered_where_the_inbox_cannot_be_listed_is_received_by_its_number_and_then_taken() {
    // Relay's plugin of today: it says the transfer was delivered here,
    // and cannot list its inbox. The bridge is asked to receive that
    // number (which does nothing if it was received), and what arrived
    // shows in the deposit.
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.add_link(&there(), 4).unwrap();
    assert_eq!(host.delivered(), Err("What was delivered here and waits to be received cannot be listed yet: the relay app's page does not say. A transfer is received by its chain and its number.".to_string()));
    host.delivered_here(&there(), 4, 12, 1000);
    let received = host.receive(&there(), 4).unwrap();
    assert_eq!(received.text, "Received here. What arrived for you shows under “Received, not yet in your balance”: take it into your balance there.");
    assert_eq!((received.taken, received.drained), (false, 0));
    assert_eq!(host.applied, vec![logic::receive_actions(&channel_bytes(&there()), 4, None)], "the bridge's receive, alone");
    assert!(host.waiting().is_empty(), "it is no longer waiting");
    assert_eq!(host.deposits(), vec![Deposit { token: 12, token_name: "wrapped #12".to_string(), amount: "10.00".to_string(), units: 1000 }]);
    // THE TAKE: one transaction, exactly the list the chain tests push.
    let taken = host.take(12).unwrap();
    let take = logic::take_actions(account("bob"), 12, 1000);
    assert_eq!(take.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["tokens.accept", "tokens.transfer"]);
    assert_eq!(host.applied[1], take);
    assert_eq!(taken.text, "10.00 wrapped #12 is in your balance.");
    assert!(host.deposits().is_empty());
    // A chain with no endorsed channel: said, and nothing signed.
    host.delivered_here(&third(), 0, 12, 5);
    host.endorsed = vec![there()];
    assert_eq!(host.receive(&third(), 0), Err("this chain's producers have endorsed no channel for that chain: the bridge receives nothing from it".to_string()));
    assert_eq!(host.applied.len(), 2);
}

// ---- delivered here: waiting in relay's inbox ----

#[test]
fn what_was_delivered_for_the_account_is_listed_with_what_it_says() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    let mut held = row(&there(), 2, ret(0xaa, 7, 400, "bob"));
    (held.would, held.reason) = ("held", bridge_core::reason::FROZEN);
    host.inbox = Some(vec![row(&there(), 0, lock(0xbb, 3, 1000, "bob")), row(&there(), 1, lock(0xbb, 3, 5, "carol")), held, row(&third(), 0, lock(0xcc, 9, 250, "bob"))]);
    let rows = host.delivered().unwrap();
    // Bob's own, and not carol's: a wrapped token that is here, a token of
    // this chain coming home (which would be held), and a wrapped token
    // that does not exist here yet.
    assert_eq!(
        rows.iter().map(|r| (r.from_chain.clone(), r.seq, r.token, r.token_name.as_str(), r.amount.as_str(), r.would.as_str(), r.why.as_str())).collect::<Vec<_>>(),
        [
            (there(), 0, 12, "wrapped #12", "10.00", "applied", ""),
            (there(), 2, 7, "CFE", "4.00", "held", "the token's issuer has frozen it"),
            (third(), 0, 0, "wrapped token", "250", "applied", ""),
        ]
    );
    assert!(rows.iter().all(|r| r.receiver == "bob"));
    assert!(host.applied.is_empty() && host.carries.is_empty(), "looking signs nothing");
}

#[test]
fn receiving_ones_own_delivered_transfer_is_one_transaction() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.inbox = Some(vec![row(&there(), 4, lock(0xbb, 3, 1000, "bob"))]);
    host.add_link(&there(), 4).unwrap();
    let received = host.receive(&there(), 4).unwrap();
    // ONE transaction, and exactly the list of `logic`: receive, accept, out of the deposit.
    let expected = logic::receive_actions(&channel_bytes(&there()), 4, Some((account("bob"), 12, 1000)));
    assert_eq!(expected.iter().map(|a| format!("{}.{}", a.service, a.method)).collect::<Vec<_>>(), ["bridge.receive", "tokens.accept", "tokens.transfer"]);
    assert_eq!(host.applied, vec![expected]);
    assert_eq!((received.text.as_str(), received.taken, received.drained), ("Received: 10.00 wrapped #12 is in your balance.", true, 0));
    assert!(host.carries.is_empty(), "relay is not asked to carry what is here");
    assert!(host.waiting().is_empty() && host.delivered().unwrap().is_empty() && host.deposits().is_empty());
    // A token of this chain coming home: the same.
    host.inbox = Some(vec![row(&there(), 5, ret(0xaa, 7, 400, "bob"))]);
    assert_eq!(host.receive(&there(), 5).unwrap().text, "Received: 4.00 CFE is in your balance.");
    assert_eq!(host.applied[1], logic::receive_actions(&channel_bytes(&there()), 5, Some((account("bob"), 7, 400))));
}

#[test]
fn a_tokens_first_arrival_is_two_transactions_on_the_one_press() {
    let mut host = Host::start_as("bob");
    host.inbox = Some(vec![row(&there(), 0, lock(0xbb, 3, 1000, "bob")), row(&there(), 1, lock(0xbb, 4, 700, "bob"))]);
    // No wrapped token of it is here: the receive makes it (number 12).
    let received = host.receive(&there(), 0).unwrap();
    assert_eq!(host.applied, vec![logic::receive_actions(&channel_bytes(&there()), 0, None), logic::take_actions(account("bob"), 12, 1000)]);
    // The person is told what any arrival tells them.
    assert_eq!((received.text.as_str(), received.taken), ("Received: 10.00 wrapped #12 is in your balance.", true));
    assert!(host.deposits().is_empty());

    // The second transaction is refused: it is in the deposit, and `take` finishes it.
    host.next_wrapped = 8;
    host.refusals = vec![None, Some("chain: service 'tokens' aborted with message: the receiver rejects this token".to_string())];
    let received = host.receive(&there(), 1).unwrap();
    assert_eq!((received.text.as_str(), received.taken), ("Received, not yet in your balance. Taking it into your balance was refused: the receiver rejects this token.", false));
    assert_eq!(host.applied.len(), 3, "the receive was applied; the take was not");
    assert_eq!(host.deposits(), vec![Deposit { token: 8, token_name: "wrapped TEA".to_string(), amount: "7.00".to_string(), units: 700 }]);
    host.take(8).unwrap();
    assert_eq!(host.applied[3], logic::take_actions(account("bob"), 8, 700));
}

#[test]
fn what_the_bridge_makes_of_a_press_is_said_in_the_reasons_words() {
    let mut host = Host::start_as("carol");
    host.wrapped.push((there(), 3, 12));
    let with = |seq: u64, receiver: &str, would: &'static str, reason: u8| {
        let mut row = row(&there(), seq, lock(0xbb, 3, 1000, receiver));
        (row.would, row.reason) = (would, reason);
        row
    };
    host.inbox = Some(vec![
        with(0, "bob", "applied", 0),
        with(1, "nobody", "sent-back", 0),
        with(2, "carol", "held", bridge_core::reason::FROZEN),
        with(3, "carol", "dropped", bridge_core::reason::PAST_MAXIMUM),
    ]);
    let texts: Vec<String> = (0..4).map(|seq| host.receive(&there(), seq).unwrap().text).collect();
    assert_eq!(
        texts,
        [
            // Somebody else's: received for them, and nothing of carol's.
            "Received: 10.00 wrapped #12 is waiting for bob, who takes it into their balance.",
            "Sent back to the account that sent it: nobody is not an account here.",
            "Held: the token's issuer has frozen it. It shows under “Held”.",
            "Dropped: it is for more than the token can ever be issued.",
        ]
    );
    // Each press: the bridge's receive, alone.
    assert_eq!(host.applied, (0..4).map(|seq| logic::receive_actions(&channel_bytes(&there()), seq, None)).collect::<Vec<_>>());
    assert!(host.inbox.as_ref().unwrap().is_empty());
}

#[test]
fn a_full_inbox_is_emptied_first_eight_a_transaction_and_said_in_one_line() {
    let mut host = Host::start_as("bob");
    host.wrapped.push((there(), 3, 12));
    host.limit = 10;
    // Nine of other people's (dust and junk among them) and bob's own, the last: the inbox is full.
    let mut rows: Vec<Row> = (0..9).map(|seq| row(&there(), seq, lock(0xbb, 3, 1, "nobody"))).collect();
    for junk in &mut rows[..3] {
        (junk.would, junk.reason) = ("dropped", bridge_core::reason::NOT_BRIDGE);
    }
    rows.push(row(&there(), 9, lock(0xbb, 3, 1000, "bob")));
    host.inbox = Some(rows);
    let received = host.receive(&there(), 9).unwrap();
    let channel = channel_bytes(&there());
    assert_eq!(
        host.applied,
        vec![
            (0..8).map(|seq| logic::receive(&channel, seq)).collect::<Vec<_>>(),
            vec![logic::receive(&channel, 8)],
            logic::receive_actions(&channel, 9, Some((account("bob"), 12, 1000))),
        ]
    );
    assert_eq!((received.drained, received.taken), (9, true));
    assert_eq!(received.text, "Received: 10.00 wrapped #12 is in your balance. 9 other transfers that were waiting were received first: the inbox was full.");

    // An inbox that is not full is left as it is: the press is the one transaction.
    host.limit = 256;
    host.inbox = Some(vec![row(&there(), 10, lock(0xbb, 3, 1, "carol")), row(&there(), 11, lock(0xbb, 3, 2000, "bob"))]);
    let received = host.receive(&there(), 11).unwrap();
    assert_eq!((received.drained, host.applied.len(), host.inbox.as_ref().unwrap().len()), (0, 4, 1));
}

#[test]
fn what_the_bridge_holds_for_the_account_is_listed_with_why_and_tried_again() {
    let mut host = Host::start_as("bob");
    let frozen = bridge_core::reason::FROZEN;
    host.held = vec![(there(), 3, frozen, ret(0xaa, 7, 400, "bob")), (there(), 4, frozen, ret(0xaa, 7, 1, "carol")), (there(), 5, bridge_core::reason::UNKNOWN_ALTERNATIVE, vec![9, 9])];
    let rows = host.held_rows();
    assert_eq!(
        rows,
        vec![HeldTransfer { from_chain: there(), seq: 3, token: 7, token_name: "CFE".to_string(), amount: "4.00".to_string(), units: 400, receiver: "bob".to_string(), reason: frozen, why: "the token's issuer has frozen it".to_string() }],
        "bob's own, and not what is held for others or cannot be read"
    );
    // Try again: one transaction, the bridge's `apply`. Still frozen.
    let again = host.try_again(&there(), 3).unwrap();
    assert_eq!(host.applied, vec![vec![logic::apply(&channel_bytes(&there()), 3)]]);
    assert_eq!(again.text, "Still held: the token's issuer has frozen it.");
    assert_eq!(host.held_rows().len(), 1);
    // The issuer unfroze it (the played service applies a row whose reason is gone).
    host.held[0].2 = 0;
    let again = host.try_again(&there(), 3).unwrap();
    assert_eq!(again.text, "It is no longer held. What arrived for you shows under “Received, not yet in your balance”.");
    assert!(host.held_rows().is_empty());
    assert_eq!(host.deposits(), vec![Deposit { token: 7, token_name: "CFE".to_string(), amount: "4.00".to_string(), units: 400 }]);
    // Nothing is held under that number any more: said, and nothing signed.
    assert_eq!(host.try_again(&there(), 3), Err("the bridge holds no transfer number 3 from chain bbbbbbbb… was sent".replace(" was sent", "")));
    assert_eq!(host.applied.len(), 2);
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
    // EVERYTHING in the account's deposit, as the chain says it: token 7
    // too, which is no wrapped token and was never sent from this device.
    let listed = host.deposits();
    assert_eq!(listed.iter().map(|d| (d.token, d.token_name.as_str(), d.units)).collect::<Vec<_>>(), vec![(7, "CFE", 40), (12, "wrapped #12", 250)]);
    assert_eq!(listed[1], Deposit { token: 12, token_name: "wrapped #12".to_string(), amount: "2.50".to_string(), units: 250 });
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
