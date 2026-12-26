//! The host psi's plugin tests play: a node that answers what the plugin
//! reads of the psi service (the queries of `picture`'s one module of
//! query text), the subscription to the service's events, transactions
//! (the plugin's own, and the shared one the wallet adds to), the wallet's
//! plugin as far as psi asks it, and the items of the live queries. No
//! node and no broker.
//!
//! THE NODE HERE IS THE TEST'S TO SET: it runs no service. What the
//! service stores and says for an action is the chain tests' to show
//! (`service/src/tests.rs`); a test here says what the node has and which
//! events came.
#![allow(dead_code)]

use psi_client_plugin::__dispatcher as plugin;
use psi_core::ui::PsiUi;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tokens_client_api as tokens;

pub const VIEW: &str = "psi/view";
pub const UNIT: u64 = psi_core::UNIT;
/// The tokens of psi and of btc on the played chain.
pub const PSI: u32 = 1;
pub const BTC: u32 = 4;
/// The played calendar: closing 0 at this second, a closing every 1,000 seconds, days of 100.
pub const ANCHOR: u32 = 10_000;
pub const PERIOD: u32 = 1_000;
pub const DAY: u32 = 100;
pub const FOR_SALE: u64 = 1_000 * UNIT;
pub const BTC_RATE: u64 = 700 * UNIT;
/// How much psi the played wallet says was issued, and how much retired.
pub const ISSUED: u64 = 1_000_000 * UNIT;
pub const RETIRED: u64 = 13_000 * UNIT;

/// What the node has now.
#[derive(Default)]
pub struct Node {
    pub block: u32,
    pub started: bool,
    /// The token psi takes as btc (0: none).
    pub btc: u32,
    /// The nine totals, by the query's names.
    pub totals: BTreeMap<&'static str, u64>,
    pub lines: Vec<Value>,
    /// (closing, term) -> (paid, bonds).
    pub pools: BTreeMap<(u32, u8), (u64, u64)>,
    /// day -> (btc, psi).
    pub days: BTreeMap<u32, (u64, u64)>,
    /// maturity -> token.
    pub bonds: BTreeMap<u32, u32>,
    /// maturity -> (sold, redeemed) of the bonds that mature then.
    pub maturing: BTreeMap<u32, (u64, u64)>,
    /// What rolled over: term (0: the day's btc pool) -> the first
    /// closing (day) whose pool of that kind has not sold.
    pub carry: BTreeMap<u8, u32>,
    /// account -> (closing, term) -> paid.
    pub bids: BTreeMap<String, BTreeMap<(u32, u8), u64>>,
    /// account -> day -> paid.
    pub btc_bids: BTreeMap<String, BTreeMap<u32, u64>>,
    /// The node takes the session for nobody's: an account's own is refused.
    pub no_session: bool,
    /// What psi pays an account lands in its own balance (its wallet lets
    /// psi in): the query's `lands`. False: it would be held at psi.
    pub lands: bool,
}

const TOTALS: [&str; 9] = [
    "reserves",
    "sold",
    "redeemed",
    "paidLines",
    "paidBtc",
    "mintedLines",
    "mintedRedeem",
    "mintedBtc",
    "btc",
];

/// How the wallet answers a payment asked of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Decision {
    /// The person approves in the wallet's view (or a permission covers it).
    #[default]
    Approve,
    Decline,
    /// The wallet's view is not shown: the request waits.
    NeedsUser,
    /// The wallet refuses in its own words.
    Refuse(String),
}

/// The wallet's plugin (`tokens`), as far as psi's plugin asks it.
#[derive(Default)]
pub struct Wallet {
    pub decision: Decision,
    /// Every payment asked: (tx, token, amount as written, from, to, memo, standing asked, back).
    pub payments: Vec<tokens::api::args::request_payment>,
    /// What the person holds at psi: token -> units. None: the wallet has not read yet.
    pub held: Option<BTreeMap<u32, u64>>,
    /// The wallet's `heldBy` fails with these words.
    pub fails: Option<String>,
    /// The tokens each live query opened on it named, in order.
    pub opened: Vec<Vec<u32>>,
    /// How much of each token it says was issued and retired, in units. A
    /// token that is not among them is none it knows.
    pub issued: BTreeMap<u32, (u64, u64)>,
    /// The wallet's `tokens` fails with these words.
    pub tokens_fail: Option<String>,
    /// The tokens each live query's `tokens` named, in order.
    pub asked_of: Vec<Vec<u32>>,
    /// Whether it says its answers are followed.
    pub silent: bool,
    /// The live queries open on it: request -> (query, the answer sent last).
    lives: BTreeMap<u64, (Vec<u8>, Vec<u8>)>,
    /// The decimal places of each token.
    pub places: BTreeMap<u32, u8>,
    /// What it answers an acceptance asked of it (`accept_into`): one of
    /// `tokens_client_api::accepting`, as `decision` says for a payment;
    /// `held` where the person accepted the token before.
    pub accepted_before: bool,
    /// Every acceptance asked: (tx, token, back).
    pub acceptances: Vec<tokens::api::args::accept_into>,
}

mod wallet_schema {
    use std::collections::BTreeMap;
    use tokens_client_api as api;

    /// THE WALLET'S LIVE SCHEMA AS FAR AS PSI ASKS IT: `tokens` and
    /// `heldBy`, each at the place it has among the root's fields in the
    /// schema the wallet publishes (the 11th and the 23rd: the others
    /// before them are the wallet's own view's and are not asked here),
    /// with the wallet's own record types. The engine holds a request to
    /// the definitions it was prepared against, so a wallet that moves or
    /// changes either is answered "other definitions" here, and the
    /// plugin's tests are red until this follows. (As the exchange's
    /// plugin's tests play it.)
    pub struct WalletRoot {
        pub signed_in: bool,
        pub rows: Option<Result<BTreeMap<u32, Vec<api::HeldByRow>>, String>>,
        /// The tokens the query's `heldBy` named.
        pub asked: std::cell::RefCell<Vec<u32>>,
        /// What `tokens` says of each token it knows.
        pub tokens: Result<BTreeMap<u32, api::TokenInfo>, String>,
        /// The tokens the query's `tokens` named; none: it selected none.
        pub asked_of: std::cell::RefCell<Option<Vec<u32>>>,
    }

    impl Default for WalletRoot {
        fn default() -> WalletRoot {
            WalletRoot {
                signed_in: false,
                rows: None,
                asked: Default::default(),
                tokens: Ok(BTreeMap::new()),
                asked_of: Default::default(),
            }
        }
    }

    #[rustfmt::skip]
    #[psio::graphql_object(name = "Query")]
    impl WalletRoot {
        fn d0(&self) -> bool { false }
        fn d1(&self) -> bool { false }
        fn d2(&self) -> bool { false }
        fn d3(&self) -> bool { false }
        fn d4(&self) -> bool { false }
        fn d5(&self) -> bool { false }
        fn d6(&self) -> bool { false }
        fn d7(&self) -> bool { false }
        fn d8(&self) -> bool { false }
        fn d9(&self) -> bool { false }
        // (For a signed-in person: what is public of each token, a number that is no token's null at its place.)
        fn tokens(&self, ids: Vec<u32>) -> std::result::Result<Vec<Option<api::TokenInfo>>, String> {
            *self.asked_of.borrow_mut() = Some(ids.clone());
            if !self.signed_in {
                return Err("not-signed-in".to_string());
            }
            let known = self.tokens.clone()?;
            Ok(ids.iter().map(|id| known.get(id).cloned()).collect())
        }
        fn d11(&self) -> bool { false }
        fn d12(&self) -> bool { false }
        fn d13(&self) -> bool { false }
        fn d14(&self) -> bool { false }
        fn d15(&self) -> bool { false }
        fn d16(&self) -> bool { false }
        fn d17(&self) -> bool { false }
        fn d18(&self) -> bool { false }
        fn d19(&self) -> bool { false }
        fn d20(&self) -> bool { false }
        fn d21(&self) -> bool { false }
        // (Written as the wallet's plugin writes it: a field's signature is made of the text of its type.)
        fn held_by(&self, tokens: Vec<u32>) -> std::result::Result<Option<api::HeldBy>, String> {
            *self.asked.borrow_mut() = tokens.clone();
            if !self.signed_in {
                return Err("not-signed-in".to_string());
            }
            match &self.rows {
                None => Ok(None),
                Some(Err(why)) => Err(why.clone()),
                Some(Ok(rows)) => Ok(Some(api::HeldBy { rows: tokens.iter().flat_map(|token| rows.get(token).cloned().unwrap_or_default()).collect(), more: false })),
            }
        }
    }
}
use wallet_schema::WalletRoot;

/// Which of the wallet's two fields a live query selected, with the tokens it named.
enum Asked {
    HeldBy(Vec<u32>),
    Tokens(Vec<u32>),
}

/// `units` as a token with `places` decimal places writes them.
pub fn written(units: u64, places: u8) -> String {
    let scale = 10u64.pow(u32::from(places));
    match places {
        0 => units.to_string(),
        _ => format!(
            "{}.{:0width$}",
            units / scale,
            units % scale,
            width = usize::from(places)
        ),
    }
}

/// An action of a transaction: whose it is, its method and its packed arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub service: &'static str,
    pub method: String,
    pub data: Vec<u8>,
}

pub fn psi_step<T: psio::pssz::PsszPack<psio::Pssz>>(method: &str, arguments: &T) -> Step {
    Step {
        service: "psi",
        method: method.to_string(),
        data: psio::to_pssz(arguments),
    }
}

#[derive(Default)]
pub struct Host {
    pub user: String,
    pub node: Node,
    pub wallet: Wallet,
    /// The queries the plugin had the host read.
    pub reads: Vec<String>,
    /// Reads of the node are not answered until `answer_reads`.
    pub hold_reads: bool,
    held_reads: Vec<(u64, String)>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Step>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// The shared transactions that are open, and those that were dropped.
    txs: BTreeMap<u64, Vec<Step>>,
    pub dropped: usize,
    next_tx: u64,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made, by request, in order.
    pub subscriptions: Vec<u64>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes. Otherwise the node answers it at once and its next block
    /// follows: the plugin is sent the service's events from then on.
    pub hold_subscriptions: bool,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

/// What follows `marker` in `text` up to `end`.
fn after<'a>(text: &'a str, marker: &str, end: char) -> Option<&'a str> {
    let rest = &text[text.find(marker)? + marker.len()..];
    Some(&rest[..rest.find(end)?])
}

/// The ranges a query names for `field`: (alias, from, to).
fn ranges(query: &str, field: &str) -> Vec<(String, u32, u32)> {
    let marker = format!(": {field}(from: ");
    query
        .match_indices(&marker)
        .map(|(at, _)| {
            let alias = query[..at].rsplit(' ').next().unwrap().to_string();
            let rest = &query[at + marker.len()..];
            let from: u32 = rest[..rest.find(',').unwrap()].parse().unwrap();
            let to: u32 = after(rest, "to: ", ')').unwrap().parse().unwrap();
            (alias, from, to)
        })
        .collect()
}

impl Host {
    /// A started psi with btc, alice signed in, at block 40.
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        broker::reset();
        psi_client_plugin::picture::start_again_for_tests();
        broker::set_now(u64::from(ANCHOR - 500) * 1000);
        let mut host = Host {
            user: user.to_string(),
            node: Node {
                block: 40,
                started: true,
                btc: BTC,
                ..Node::default()
            },
            wallet: Wallet {
                places: [(PSI, 4), (BTC, 8)].into(),
                held: Some(BTreeMap::new()),
                issued: [(PSI, (ISSUED, RETIRED))].into(),
                ..Wallet::default()
            },
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, "psi", "c0ffee");
        host.serve();
        host
    }

    /// Somebody else signs in at this app: the same module, another person.
    pub fn sign_in(&mut self, user: &str) {
        self.user = user.to_string();
        broker::login(plugin, user, "psi", "c0ffee");
        self.serve();
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    /// The node's answer to the plugin's query text, as the query service answers it.
    fn answer(&self, query: &str) -> String {
        let node = &self.node;
        let mut data = serde_json::Map::new();
        let mut errors = Vec::new();
        if query.contains(" config {") {
            data.insert(
                "config".into(),
                match node.started {
                    true => json!({ "token": PSI, "btc": node.btc, "anchor": ANCHOR, "period": PERIOD, "day": DAY, "forSale": FOR_SALE, "btcRate": BTC_RATE, "precision": 4, "btcPrecision": if node.btc == 0 { 0 } else { 8 } }),
                    false => Value::Null,
                },
            );
            data.insert(
                "totals".into(),
                Value::Object(
                    TOTALS
                        .iter()
                        .map(|name| {
                            (
                                name.to_string(),
                                json!(node.totals.get(name).copied().unwrap_or(0)),
                            )
                        })
                        .collect(),
                ),
            );
            data.insert("lines".into(), json!(node.lines));
            let carry: Vec<Value> = node
                .carry
                .iter()
                .map(|(term, since)| json!({ "term": term, "since": since }))
                .collect();
            data.insert("carry".into(), json!(carry));
        }
        if query.contains(" lands(") {
            data.insert("lands".into(), json!(node.lands));
        }
        for (alias, from, to) in ranges(query, "pools") {
            assert!(
                to >= from && to - from < 12,
                "the query service refuses {query}"
            );
            let rows: Vec<Value> =
                node.pools.range((from, 0)..=(to, u8::MAX)).map(|(&(closing, term), &(paid, bonds))| json!({ "closing": closing, "term": term, "paid": paid, "bonds": bonds })).collect();
            data.insert(alias, json!(rows));
        }
        for (alias, from, to) in ranges(query, "days") {
            assert!(
                to >= from && to - from < 31,
                "the query service refuses {query}"
            );
            let rows: Vec<Value> = node
                .days
                .range(from..=to)
                .map(|(&day, &(btc, psi))| json!({ "day": day, "btc": btc, "psi": psi }))
                .collect();
            data.insert(alias, json!(rows));
        }
        for (alias, from, to) in ranges(query, "maturing") {
            assert!(
                to >= from && to - from < 128,
                "the query service refuses {query}"
            );
            let rows: Vec<Value> = node
                .maturing
                .range(from..=to)
                .map(|(&maturity, &(sold, redeemed))| json!({ "maturity": maturity, "sold": sold, "redeemed": redeemed }))
                .collect();
            data.insert(alias, json!(rows));
        }
        if query.contains(" allBonds {") {
            let rows: Vec<Value> = node
                .bonds
                .iter()
                .take(64)
                .map(|(maturity, token)| json!({ "maturity": maturity, "token": token }))
                .collect();
            data.insert(
                "allBonds".into(),
                json!({ "rows": rows, "more": node.bonds.len() > 64 }),
            );
        }
        if let Some(list) = after(query, "bonds(maturities: [", ']') {
            let rows: Vec<Value> = list
                .split(", ")
                .map(|m| m.parse::<u32>().unwrap())
                .map(|maturity| match node.bonds.get(&maturity) {
                    Some(token) => json!({ "maturity": maturity, "token": token }),
                    None => Value::Null,
                })
                .collect();
            assert!(rows.len() <= 64, "the query service refuses {query}");
            data.insert("bonds".into(), json!(rows));
        }
        if let Some(account) = after(query, "bids(account: \"", '"') {
            if node.no_session || account != self.user {
                data.insert("bids".into(), Value::Null);
                data.insert("btcBids".into(), Value::Null);
                errors.push(json!({ "message": "this is answered to the account itself, signed in to psi" }));
            } else {
                let bids: Vec<Value> = node
                    .bids
                    .get(account)
                    .into_iter()
                    .flatten()
                    .take(64)
                    .map(|(&(closing, term), &paid)| {
                        let (pool_paid, pool_bonds) = node.pools.get(&(closing, term)).copied().unwrap_or((0, 0));
                        json!({ "closing": closing, "term": term, "paid": paid, "poolPaid": pool_paid, "poolBonds": pool_bonds })
                    })
                    .collect();
                let more = node.bids.get(account).is_some_and(|rows| rows.len() > 64);
                data.insert("bids".into(), json!({ "rows": bids, "more": more }));
                let btc: Vec<Value> = node
                    .btc_bids
                    .get(account)
                    .into_iter()
                    .flatten()
                    .take(64)
                    .map(|(&day, &paid)| {
                        let (day_btc, day_psi) = node.days.get(&day).copied().unwrap_or((0, 0));
                        json!({ "day": day, "paid": paid, "dayBtc": day_btc, "dayPsi": day_psi })
                    })
                    .collect();
                data.insert("btcBids".into(), json!({ "rows": btc, "more": false }));
            }
        }
        match errors.is_empty() {
            true => json!({ "data": data }).to_string(),
            false => json!({ "data": data, "errors": errors }).to_string(),
        }
    }

    /// What the wallet answers a live query now: which of the two it
    /// selected, with the tokens it named.
    fn held_answer(&self, query: &[u8], read: bool) -> (Asked, Vec<u8>) {
        let rows = match (&self.wallet.fails, &self.wallet.held, read) {
            (Some(why), _, _) => Some(Err(why.clone())),
            (None, Some(held), true) => Some(Ok(held
                .iter()
                .map(|(&token, &units)| {
                    let amount =
                        written(units, self.wallet.places.get(&token).copied().unwrap_or(4));
                    (
                        token,
                        vec![tokens::HeldByRow {
                            token_id: token,
                            kind: psi_client_plugin::api::HELD_KIND,
                            tag: 0,
                            amount,
                            terms: 3,
                            ..tokens::HeldByRow::default()
                        }],
                    )
                })
                .collect())),
            _ => None,
        };
        let tokens = match &self.wallet.tokens_fail {
            Some(why) => Err(why.clone()),
            None => Ok(self
                .wallet
                .issued
                .iter()
                .map(|(&id, &(issued, retired))| {
                    let places = self.wallet.places.get(&id).copied().unwrap_or(4);
                    (
                        id,
                        tokens::TokenInfo {
                            id,
                            precision: places,
                            issued: written(issued, places),
                            retired: written(retired, places),
                            ..tokens::TokenInfo::default()
                        },
                    )
                })
                .collect()),
        };
        let root = WalletRoot {
            signed_in: !self.user.is_empty(),
            rows,
            tokens,
            ..WalletRoot::default()
        };
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        if let Some(ids) = root.asked_of.take() {
            return (Asked::Tokens(ids), answer);
        }
        (Asked::HeldBy(root.asked.take()), answer)
    }

    /// A live query opened on the wallet's plugin, as the real one serves
    /// it: its first answer comes before the wallet has read (the field
    /// null), the next when it has.
    fn wallet_live(&mut self, id: u64, body: &[u8]) {
        let (query,): (Vec<u8>,) = psio::from_pssz(body).unwrap();
        let block = self.node.block;
        let followed = !self.wallet.silent;
        let (asked, unread) = self.held_answer(&query, false);
        match asked {
            Asked::HeldBy(tokens) => {
                self.wallet.opened.push(tokens);
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    psio::to_pssz(&Live {
                        block,
                        pending: false,
                        followed,
                        answer: unread,
                    }),
                );
            }
            // (A token's details are read before the wallet answers: one answer.)
            Asked::Tokens(ids) => self.wallet.asked_of.push(ids),
        }
        let (_, answer) = self.held_answer(&query, true);
        broker::reply(
            plugin,
            id,
            NEXT,
            psio::to_pssz(&Live {
                block,
                pending: false,
                followed,
                answer: answer.clone(),
            }),
        );
        self.wallet.lives.insert(id, (query, answer));
    }

    /// The wallet heard of a change (the test set `wallet.held`): each
    /// live query whose answer is another now is answered again.
    pub fn wallet_says(&mut self) {
        let block = self.node.block;
        let ids: Vec<u64> = self.wallet.lives.keys().copied().collect();
        for id in ids {
            let (_, answer) = self.held_answer(&self.wallet.lives[&id].0, true);
            if answer != self.wallet.lives[&id].1 {
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    psio::to_pssz(&Live {
                        block,
                        pending: false,
                        followed: !self.wallet.silent,
                        answer: answer.clone(),
                    }),
                );
                self.wallet.lives.get_mut(&id).unwrap().1 = answer;
            }
        }
        self.serve();
    }

    /// The live queries open on the wallet's plugin now.
    pub fn wallet_lives(&self) -> usize {
        self.wallet.lives.len()
    }

    /// A call of the wallet's plugin: its reply.
    fn wallet_call(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        use tokens::api::args as w;
        match envelope.method.as_str() {
            "to_decimal" => {
                let a: w::to_decimal = psio::from_pssz(&envelope.body).unwrap();
                match self.wallet.places.get(&a.token) {
                    Some(places) => (OK, psio::to_pssz(&written(a.units, *places))),
                    None => (ERROR, psio::to_pssz(&"no such token".to_string())),
                }
            }
            "request_payment" => {
                let a: w::request_payment = psio::from_pssz(&envelope.body).unwrap();
                let reply = match &self.wallet.decision {
                    Decision::Approve => {
                        // The wallet adds ITS OWN action to the transaction the caller opened.
                        self.txs
                            .get_mut(&a.tx)
                            .expect("an open transaction")
                            .push(Step {
                                service: "tokens",
                                method: "transfer".into(),
                                data: envelope.body.clone(),
                            });
                        (OK, psio::to_pssz(&true))
                    }
                    Decision::Decline => (OK, psio::to_pssz(&false)),
                    Decision::NeedsUser => (
                        ERROR,
                        psio::to_pssz(&psibase_client_plugin::failure(
                            "needs-user",
                            "tokens tokens-17: approve this in your wallet",
                        )),
                    ),
                    Decision::Refuse(why) => (ERROR, psio::to_pssz(why)),
                };
                self.wallet.payments.push(a);
                reply
            }
            "accept_into" => {
                let a: w::accept_into = psio::from_pssz(&envelope.body).unwrap();
                use tokens::accepting::{ADDED, DECLINED, HELD};
                let reply = match &self.wallet.decision {
                    _ if self.wallet.accepted_before => (OK, psio::to_pssz(&HELD.to_string())),
                    Decision::Approve => {
                        // The wallet adds ITS OWN action to the transaction the caller opened.
                        self.txs
                            .get_mut(&a.tx)
                            .expect("an open transaction")
                            .push(Step {
                                service: "tokens",
                                method: "accept".into(),
                                data: psio::to_pssz(&(a.token,)),
                            });
                        (OK, psio::to_pssz(&ADDED.to_string()))
                    }
                    Decision::Decline => (OK, psio::to_pssz(&DECLINED.to_string())),
                    Decision::NeedsUser => (
                        ERROR,
                        psio::to_pssz(&psibase_client_plugin::failure(
                            "needs-user",
                            "tokens tokens-18: hold psi in your balance?",
                        )),
                    ),
                    Decision::Refuse(why) => (ERROR, psio::to_pssz(why)),
                };
                self.wallet.acceptances.push(a);
                reply
            }
            other => panic!("psi's plugin asked the wallet's plugin for {other}"),
        }
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..500 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                if let Some(request) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else {
                        self.replies.insert(request, envelope);
                    }
                    continue;
                }
                if envelope.to == "tokens" && envelope.method == "live" {
                    self.wallet_live(envelope.request, &envelope.body);
                    continue;
                }
                if envelope.to == "tokens" {
                    let (method, body) = self.wallet_call(&envelope);
                    broker::reply(plugin, envelope.request, method, body);
                    continue;
                }
                if envelope.to == HOST && envelope.method == CANCEL {
                    let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                    self.wallet.lives.remove(&gone);
                    continue;
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, query));
                            continue;
                        }
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: self.stamp(),
                        })
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        let steps = a
                            .actions
                            .into_iter()
                            .map(|Action { method, data }| Step {
                                service: "psi",
                                method,
                                data,
                            })
                            .collect();
                        self.submitted.push(steps);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: self.stamp(),
                            answers: None,
                        })
                    }
                    "tx_open" => {
                        self.next_tx += 1;
                        self.txs.insert(self.next_tx, Vec::new());
                        psio::to_pssz(&self.next_tx)
                    }
                    "tx_add" => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.txs
                            .get_mut(&a.handle)
                            .expect("an open transaction")
                            .extend(a.actions.into_iter().map(|Action { method, data }| Step {
                                service: "psi",
                                method,
                                data,
                            }));
                        Vec::new()
                    }
                    "tx_submit" => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        let steps = self.txs.remove(&a.handle).expect("an open transaction");
                        self.submitted.push(steps);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: self.stamp(),
                            answers: None,
                        })
                    }
                    "tx_drop" => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.txs.remove(&a.handle).expect("an open transaction");
                        self.dropped += 1;
                        Vec::new()
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        if !self.hold_subscriptions {
                            let block = self.node.block;
                            for update in [
                                Update {
                                    block,
                                    answer: Some(br#"{"data":{"totals":{"btc":0}}}"#.to_vec()),
                                    events: vec![],
                                    time: None,
                                },
                                Update {
                                    block: block + 1,
                                    answer: None,
                                    events: vec![],
                                    time: None,
                                },
                            ] {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    NEXT,
                                    psio::to_pssz(&update),
                                );
                            }
                            self.node.block = block + 1;
                        }
                        continue;
                    }
                    other => {
                        self.other.push(other.to_string());
                        Vec::new()
                    }
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The shared transactions that are open and neither submitted nor dropped.
    pub fn open_transactions(&self) -> usize {
        self.txs.len()
    }

    /// The reads that were held are answered, with what the node has now.
    pub fn answer_reads(&mut self) {
        for (request, query) in std::mem::take(&mut self.held_reads) {
            let answer = self.answer(&query);
            self.reads.push(query);
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Stamped {
                    body: answer.into_bytes(),
                    block: self.stamp(),
                }),
            );
        }
        self.serve();
    }

    /// The transactions that were held are applied, in the node's next
    /// block. (Its events are the test's to send: `block`.)
    pub fn applied(&mut self) -> u32 {
        for request in std::mem::take(&mut self.held) {
            self.node.block += 1;
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Applied {
                    id: "cd".repeat(32),
                    block: self.stamp(),
                    answers: None,
                }),
            );
        }
        self.serve();
        self.node.block
    }

    /// The transactions that were held are applied, in the block `block`
    /// (whose events the plugin may have been sent already).
    pub fn applied_in(&mut self, block: u32) {
        self.node.block = self.node.block.max(block);
        for request in std::mem::take(&mut self.held) {
            broker::reply(
                plugin,
                request,
                OK,
                psio::to_pssz(&Applied {
                    id: "cd".repeat(32),
                    block: Some(Stamp {
                        number: block,
                        id: "ab".repeat(32),
                    }),
                    answers: None,
                }),
            );
        }
        self.serve();
    }

    /// The transactions that were held are refused by the chain.
    pub fn refused(&mut self, why: &str) {
        for request in std::mem::take(&mut self.held) {
            broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&psibase_client_plugin::failure("chain", why)),
            );
        }
        self.serve();
    }

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        self.update(Update {
            block: self.node.block,
            answer: Some(br#"{"data":{"totals":{"btc":0}}}"#.to_vec()),
            events: vec![],
            time: None,
        });
    }

    /// The block `block`, with these events of the service in it, as a
    /// subscriber who may read them is sent it.
    pub fn block(&mut self, block: u32, events: Vec<PsiUi>) {
        self.node.block = self.node.block.max(block);
        self.update(Update {
            block,
            answer: None,
            events: events.into_iter().map(said).collect(),
            time: None,
        });
    }

    /// The node's next block, with these events in it. Its number.
    pub fn next_block(&mut self, events: Vec<PsiUi>) -> u32 {
        let block = self.node.block + 1;
        self.block(block, events);
        block
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(
            plugin,
            request,
            ERROR,
            psio::to_pssz(&psibase_client_plugin::failure(kind, "as the host says it")),
        );
        self.serve();
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        self.serve();
        request
    }

    /// The reply to `request`, if it has come: the answer's bytes, or the failure as it was said.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve();
        self.replies
            .remove(&request)
            .map(|reply| match reply.method == OK {
                true => Ok(reply.body),
                false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
            })
    }

    /// A request and its reply.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        self.reply(request).expect("an answer")
    }

    /// A request of psi's own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("psi", VIEW, method, body)
    }

    /// An intent of psi's own view, sent and not yet answered. Its number: see `reply`.
    pub fn intent<T: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        arguments: &T,
    ) -> u64 {
        self.send("psi", VIEW, method, psio::to_pssz(arguments))
    }

    /// An intent and the id of its transaction, or the failure as it was said.
    pub fn does<T: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        method: &str,
        arguments: &T,
    ) -> Result<String, String> {
        self.view(method, psio::to_pssz(arguments))
            .map(|id| psio::from_pssz::<String>(&id).unwrap())
    }

    /// Psi's own view opens a live query. Its number: see `items`, `withdraw`.
    pub fn open(&mut self, query: &Prepared) -> u64 {
        self.open_with(query, "{}")
    }

    /// The host's clock now says `time`, in seconds since 1970.
    pub fn clock(&mut self, time: u32) {
        broker::set_now(u64::from(time) * 1000);
        self.serve();
    }

    /// The same, with these values of the query's parameters (JSON).
    pub fn open_with(&mut self, query: &Prepared, values: &str) -> u64 {
        self.open_request(query.request(values))
    }

    /// The same, of a request as a view built it.
    pub fn open_request(&mut self, request: Vec<u8>) -> u64 {
        self.send("psi", VIEW, "live", psio::to_pssz(&(request,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The newest item that came since last asked: what the view shows now.
    pub fn shown(&mut self, request: u64) -> Live {
        self.items(request).pop().expect("an answer")
    }

    /// Why the live query ended, if it has.
    pub fn ended(&mut self, request: u64) -> Option<String> {
        self.replies
            .get(&request)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
    }

    /// The asker lets go of the live query.
    pub fn withdraw(&mut self, request: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&request),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve();
    }
}

/// An event of the psi service, as the node sends a subscriber an event.
pub fn said(event: PsiUi) -> Vec<u8> {
    said_by("psi", event)
}

/// The same, of `service`.
pub fn said_by(service: &str, event: PsiUi) -> Vec<u8> {
    use psibase::{AccountNumber, UiEvents};
    let bit = event.ui_event_bit();
    // (The node writes the emitting service and the kind into the body.)
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &AccountNumber::from_exact(service)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

pub fn account(name: &str) -> psibase::AccountNumber {
    psibase::AccountNumber::from_exact(name).unwrap()
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(psi_client_plugin::api::live::SCHEMA)
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }

    /// The `data` of an item's answer.
    pub fn data(&self, item: &Live) -> Value {
        self.read(&item.answer)["data"].clone()
    }
}
