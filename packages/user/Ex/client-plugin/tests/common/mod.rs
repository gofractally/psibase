//! The host the exchange's plugin's tests play: the device's tables, the
//! node (the mock service `ex`, driven by the model, with its index and
//! the mock token service), the wallet's plugin, and the live queries its
//! view opened. EVERYTHING the plugin asks is counted: a test says how
//! often the node was read.
#![allow(dead_code)]

use ex_client_plugin::__dispatcher as plugin;
pub use ex_client_plugin::api;
use ex_client_plugin::api::Receipt;
use ex_client_plugin::picture::Picture;
pub use ex_mock_backends::MockEx;
pub use ex_model::ledger::{flags, terms, Token};
pub use ex_model::{Action, Address, Ledger, OrderInput, Pair, Ratio};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use psio::{PsszPack, PsszUnpack};
use std::collections::BTreeMap;
use tokens_client_api as wallet;

pub const VIEW: &str = "ex/view";
pub const BASE: u32 = 1;
pub const QUOTE: u32 = 2;
/// A third token, for a second market.
pub const OTHER: u32 = 3;
pub const T0: u32 = 1_800_000_000;

// The arguments of the service's actions, as its signatures say them.
#[derive(Debug, Clone, Copy, PsszPack, PsszUnpack)]
pub struct ARatio {
    pub quote: u64,
    pub base: u64,
}
#[derive(Debug, Clone, Copy, PsszPack, PsszUnpack)]
pub struct APair {
    pub base: u64,
    pub quote: u64,
}
#[derive(Debug, Clone, Copy, PsszPack, PsszUnpack)]
pub struct AOrder {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: ARatio,
    pub kind: u8,
}

/// One step of a transaction: an action of `ex`, or the wallet's payment.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Ex(String, Vec<u8>),
    Pay {
        token: u32,
        from: Address,
        to: Address,
        amount: u64,
        memo: String,
    },
}

/// A payment an app asked the person for, as the wallet keeps it on record
/// (the real plugin's `Asked` row of a payment).
#[derive(Debug, Clone, PartialEq)]
pub struct AskedPayment {
    /// 32 hex digits, as the real plugin's ids are.
    pub id: String,
    /// `tokens_client_api::decision`: waiting, allowed or declined.
    pub status: String,
    pub token: u32,
    /// What was asked: the SAME request, asked again, finds this record
    /// (where to return is no part of what is paid).
    pub amount: String,
    pub from: Address,
    pub to: Address,
    pub memo: String,
    pub standing: Option<wallet::Limits>,
    /// The device's clock (s) when it was asked: it runs out `PAYMENT_WITHIN` later.
    pub asked_at: u64,
}

/// A standing permission the person gave on a payment request: for one
/// token and ONE destination, from their own balance.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub token: u32,
    pub to: Address,
    /// The most one payment may be, and what is left of the total, in atoms.
    pub each: u64,
    pub left: u64,
}

/// THE WALLET'S PLUGIN (`tokens`), PLAYED AS THE REAL ONE ANSWERS ANOTHER
/// APP'S PLUGIN (`packages/user/Tokens/client-plugin`: `request_payment`
/// with its record of what was asked, `request_read`, `balances_of_user`,
/// `token`, `my_permission`, and the live query's `heldBy` and
/// `userBalances`). What the person does on the wallet's own page is the
/// test's to say (`approve`, [`Wallet::decide`], [`Wallet::give`]).
#[derive(Default)]
pub struct Wallet {
    /// THE HOST SHOWS THE WALLET'S VIEW AND THE PERSON ALLOWS THERE: a host
    /// that presents the view holds the app's call and delivers it again
    /// after the decision, so the app sees ONE call that ends `true`.
    /// (Home's frame and a terminal do that: `Supervisor/DOCK-APPS.md` 5.)
    /// False: the view is not shown (a host that cannot show it; nobody
    /// there): the app's call ends `needs-user` with the request's id at
    /// once, and the request waits for [`Wallet::decide`].
    pub approve: bool,
    /// The read grant: none: not decided (`needs-user`).
    pub read: Option<bool>,
    /// The payments on record.
    pub asked: Vec<AskedPayment>,
    /// The standing permissions the person gave.
    pub standing: Vec<Standing>,
    /// Every call, by method.
    pub calls: Vec<String>,
    /// Every payment the wallet added to a transaction of the app's.
    pub payments: Vec<wallet::api::args::request_payment>,
    /// The live queries of `heldBy` open on it: by request, the query and the answer sent last.
    pub lives: BTreeMap<u64, (Vec<u8>, Vec<u8>)>,
    /// Every live query of `heldBy` opened on it, by the tokens it named.
    pub opened: Vec<Vec<u32>>,
    /// The live queries of `userBalances` (the person's own balances, under the read grant) open on it: by
    /// request, the query and the answer sent last.
    pub own_lives: BTreeMap<u64, (Vec<u8>, Vec<u8>)>,
    /// Every live query of `userBalances` opened on it, by the tokens it named.
    pub own_opened: Vec<Vec<u32>>,
    /// The wallet cannot read the rows: `heldBy` fails with these words.
    pub fail_held: Option<String>,
    /// The wallet cannot say the person's own balances: `userBalances` fails with these words.
    pub fail_own: Option<String>,
    /// THE WALLET HAS NOT READ YET: a query of `userBalances` newly opened on it is answered "not read yet"
    /// and no more, until the wallet next says something ([`Host::wallet_decided`], a block).
    pub slow: bool,
    /// THE WALLET'S TABLES ARE AS OF THE BLOCK IT HEARD LAST (as the real one's are): what it is asked between
    /// an applied transaction and that block's events is answered as it was before. (Off: it reads the chain.)
    pub behind: bool,
    /// THE NODE'S EVENTS REACH THE EXCHANGE'S PLUGIN BEFORE THE WALLET'S: what the exchange's plugin asks at a block
    /// (a query on the wallet opened anew for a new market's tokens) is answered while the wallet's tables are as
    /// of the block before; only then does the wallet hear the block. (The two plugins are two modules on one
    /// socket: which of them is handed a block first is the host's. Met on a node, 2026-12-18.)
    pub late: bool,
    /// THE WALLET'S ANSWERS OF `heldBy` ARE ON THEIR WAY: what it would say at a block is made then (the rows as
    /// it read them, the block its tables were at) and reaches the exchange's plugin only with
    /// [`Host::held_arrives`], the oldest first. (The real one reads the node for each answer, one token after
    /// another: a block or more can go by before its answer is there.)
    pub on_its_way: bool,
    /// Those answers: the request, the block, the answer.
    out: Vec<(u64, u32, Vec<u8>)>,
    /// The person's balances as the wallet's tables have them, while it is `behind`.
    seen: Option<Ledger>,
    ids: u64,
}

impl Wallet {
    /// A wallet whose view the host shows and where the person allows (`approve`), with the read grant given.
    pub fn shown() -> Wallet {
        Wallet {
            approve: true,
            read: Some(true),
            ..Wallet::default()
        }
    }

    /// The requests that wait for the person, by id.
    pub fn waiting(&self) -> Vec<String> {
        self.asked
            .iter()
            .filter(|a| a.status == wallet::decision::WAITING)
            .map(|a| a.id.clone())
            .collect()
    }

    /// The person decides a request on the wallet's own page.
    pub fn decide(&mut self, id: &str, allow: bool) {
        let asked = self
            .asked
            .iter_mut()
            .find(|a| a.id == id && a.status == wallet::decision::WAITING)
            .expect("a request that waits");
        asked.status = if allow {
            wallet::decision::ALLOWED
        } else {
            wallet::decision::DECLINED
        }
        .to_string();
    }

    /// The person gives a standing permission (on a request that asked for one): payments of `token`
    /// from their own balance to `to`, each at most `each`, `total` in all.
    pub fn give(&mut self, token: u32, to: Address, each: u64, total: u64) {
        self.standing.retain(|p| !(p.token == token && p.to == to));
        self.standing.push(Standing {
            token,
            to,
            each,
            left: total,
        });
    }
}

mod wallet_schema {
    use std::collections::BTreeMap;
    // (The wallet's records under the name its plugin has for them.)
    use tokens_client_api as api;

    /// THE WALLET'S LIVE SCHEMA AS FAR AS THE EXCHANGE ASKS IT: `heldBy` and
    /// `userBalances`, at the places they have among the root's fields in
    /// the schema the wallet publishes (the 23rd and the 24th: the 22
    /// before them are the wallet's own view's and are not asked here),
    /// with the wallet's own record types. The engine holds a request to
    /// the definitions it was prepared against, so a wallet that moves or
    /// changes one of them is answered "other definitions" here, and the
    /// plugin's tests are red until this follows.
    #[derive(Default)]
    pub struct WalletRoot {
        pub signed_in: bool,
        /// What the wallet read: none: not yet. By token: the rows whose
        /// trustee is the asking app and whose beneficiary is the person.
        pub rows: Option<Result<BTreeMap<u32, Vec<api::HeldByRow>>, String>>,
        /// The person's own balances as the wallet's tables have them:
        /// none: not read yet. By token: its balance; a number that is not
        /// among them is no token's. `Err`: the field's failure (the
        /// missing read grant above all).
        pub own: Option<Result<BTreeMap<u32, api::OneBalance>, String>>,
        /// The tokens the query's `heldBy` named.
        pub asked: std::cell::RefCell<Vec<u32>>,
        /// The tokens the query's `userBalances` named; none: it selects none.
        pub asked_own: std::cell::RefCell<Option<Vec<u32>>>,
    }

    #[psio::graphql_object(name = "Query")]
    impl WalletRoot {
        fn d0(&self) -> bool {
            false
        }
        fn d1(&self) -> bool {
            false
        }
        fn d2(&self) -> bool {
            false
        }
        fn d3(&self) -> bool {
            false
        }
        fn d4(&self) -> bool {
            false
        }
        fn d5(&self) -> bool {
            false
        }
        fn d6(&self) -> bool {
            false
        }
        fn d7(&self) -> bool {
            false
        }
        fn d8(&self) -> bool {
            false
        }
        fn d9(&self) -> bool {
            false
        }
        fn d10(&self) -> bool {
            false
        }
        fn d11(&self) -> bool {
            false
        }
        fn d12(&self) -> bool {
            false
        }
        fn d13(&self) -> bool {
            false
        }
        fn d14(&self) -> bool {
            false
        }
        fn d15(&self) -> bool {
            false
        }
        fn d16(&self) -> bool {
            false
        }
        fn d17(&self) -> bool {
            false
        }
        fn d18(&self) -> bool {
            false
        }
        fn d19(&self) -> bool {
            false
        }
        fn d20(&self) -> bool {
            false
        }
        fn d21(&self) -> bool {
            false
        }
        // (Written as the wallet's plugin writes it: a field's signature is made of the text of its type.)
        fn held_by(&self, tokens: Vec<u32>) -> std::result::Result<Option<api::HeldBy>, String> {
            *self.asked.borrow_mut() = tokens.clone();
            if !self.signed_in {
                return Err("not-signed-in".to_string());
            }
            if tokens.len() > api::live_schema::MAX_TOKENS {
                return Err(format!(
                    "at most {} tokens are read in one query",
                    api::live_schema::MAX_TOKENS
                ));
            }
            match &self.rows {
                None => Ok(None),
                Some(Err(why)) => Err(why.clone()),
                Some(Ok(rows)) => Ok(Some(api::HeldBy {
                    rows: tokens
                        .iter()
                        .flat_map(|token| rows.get(token).cloned().unwrap_or_default())
                        .collect(),
                    more: false,
                })),
            }
        }
        // (As the wallet's plugin writes it. The person's own balance of each token, in the order given; a
        // number that is no token's is null at its place; without the read grant the field fails.)
        fn user_balances(
            &self,
            tokens: Vec<u32>,
        ) -> std::result::Result<Option<Vec<Option<api::OneBalance>>>, String> {
            *self.asked_own.borrow_mut() = Some(tokens.clone());
            if !self.signed_in {
                return Err("not-signed-in".to_string());
            }
            if tokens.len() > api::live_schema::MAX_TOKENS {
                return Err(format!(
                    "at most {} tokens are read in one query",
                    api::live_schema::MAX_TOKENS
                ));
            }
            match &self.own {
                None => Ok(None),
                Some(Err(why)) => Err(why.clone()),
                Some(Ok(own)) => Ok(Some(
                    tokens.iter().map(|token| own.get(token).cloned()).collect(),
                )),
            }
        }
    }
}
pub use wallet_schema::WalletRoot;

/// WHAT THE REAL WALLET'S PLUGIN SAYS TO AN APP THE PERSON HAS NOT LET READ (`Tokens/client-plugin/src/plugin.rs`,
/// `readers_app`): the failure of a call that reads the person's own balances, and of the live `userBalances`.
pub const NOT_GRANTED: &str = "not-granted: you have not let ex read your balances and accepted tokens: it asks with request_read";

/// The tokens a live query's `heldBy` names (what the wallet then reads).
pub fn wallet_live_tokens(query: &[u8]) -> Vec<u32> {
    let root = WalletRoot {
        signed_in: true,
        ..WalletRoot::default()
    };
    psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    root.asked.take()
}

/// The tokens a live query's `userBalances` names; none: the query selects no `userBalances`.
pub fn wallet_own_tokens(query: &[u8]) -> Option<Vec<u32>> {
    let root = WalletRoot {
        signed_in: true,
        ..WalletRoot::default()
    };
    psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    root.asked_own.take()
}

/// One answer of the wallet's plugin to a live query of `heldBy`.
pub fn wallet_live_answer(
    query: &[u8],
    signed_in: bool,
    rows: Option<Result<BTreeMap<u32, Vec<wallet::HeldByRow>>, String>>,
) -> Vec<u8> {
    psio::graphql::service::answer(
        &WalletRoot {
            signed_in,
            rows,
            ..WalletRoot::default()
        },
        query,
        &psio::graphql::Limits::default(),
    )
}

/// One answer of the wallet's plugin to a live query of `userBalances`.
pub fn wallet_own_answer(
    query: &[u8],
    signed_in: bool,
    own: Option<Result<BTreeMap<u32, wallet::OneBalance>, String>>,
) -> Vec<u8> {
    psio::graphql::service::answer(
        &WalletRoot {
            signed_in,
            own,
            ..WalletRoot::default()
        },
        query,
        &psio::graphql::Limits::default(),
    )
}

/// The person's own balances of `tokens` as `ledger` has them, as the wallet says them to an app (`userBalances`).
pub fn own_balances(
    chain: &MockEx,
    ledger: &Ledger,
    user: &str,
    tokens: &[u32],
) -> BTreeMap<u32, wallet::OneBalance> {
    let said = chain
        .tokens
        .user_balances(ledger, Some(user), true, tokens)
        .expect("the mock's balances");
    let said = said.as_array().expect("one a token");
    tokens
        .iter()
        .zip(said)
        .filter(|(_, one)| !one.is_null())
        .map(|(token, one)| {
            (
                *token,
                wallet::OneBalance {
                    units: one["units"].as_u64().unwrap(),
                    text: one["text"].as_str().unwrap().to_string(),
                    // The mock keeps no transfer that waits to be accepted and says nothing of what waits, and
                    // the exchange asks for neither figure: null, the wallet's "cannot say" (the real wallet
                    // says 0 where nothing waits).
                    waiting: None,
                    waiting_text: None,
                },
            )
        })
        .collect()
}

/// The rows the exchange holds for `user` in `tokens`, from the mock's ledger, as the wallet says them.
pub fn held_rows(
    chain: &MockEx,
    user: &str,
    tokens: &[u32],
) -> BTreeMap<u32, Vec<wallet::HeldByRow>> {
    let mut out: BTreeMap<u32, Vec<wallet::HeldByRow>> = BTreeMap::new();
    let said = chain
        .tokens
        .held_by(&chain.model.ledger, "ex", Some(user), tokens, 0)
        .expect("the mock's rows");
    for row in said["rows"].as_array().expect("rows") {
        let token = row["tokenId"].as_u64().unwrap() as u32;
        out.entry(token).or_default().push(wallet::HeldByRow {
            token_id: token,
            kind: row["kind"].as_u64().unwrap() as u8,
            tag: row["tag"].as_u64().unwrap(),
            amount: row["amount"].as_str().unwrap().to_string(),
            terms: row["terms"].as_u64().unwrap() as u8,
            frozen: row["frozen"].as_bool().unwrap(),
            changed: row["changed"].as_u64(),
        });
    }
    out
}

struct Sub {
    text: String,
    /// The first block whose events it is sent: the one that was open when it was answered.
    from: u32,
}

/// A READ OF THE INDEX ALONE: a series (candles, pool points) or a page of the tape. The mock answers `ex`'s
/// own rows as of the open block so far and the index as of the blocks before it; such a read holds nothing
/// of the open block, so it is as of the block finished last, and is stamped so.
fn of_the_index_alone(text: &str) -> bool {
    ["candles(", "poolPoints(", "trades("]
        .iter()
        .any(|root| text.starts_with(&format!("query {{ public {{ {root}")))
}

/// BOTH REAL HOSTS ANSWER A SLEEP AFTER A MINUTE AT THE MOST, whatever was asked (`Math.min(60_000, ms)` in
/// `Supervisor/ui/src/host/host.ts`; `a.ms.min(60_000)` in `rust/clpsi/src/driver.rs`). The played host too.
pub const LONGEST_SLEEP_MS: u32 = 60_000;

/// What a real host does with a transaction that no view's call accounts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gate {
    /// A HOST THAT SENDS IN THE BACKGROUND (`Supervisor/BACKGROUND-SEND.md`, in clpsi's words:
    /// `rust/clpsi/src/background.rs`): `submit_under` is signed ONLY WHILE THE PERSON'S SWITCH IS ON
    /// ([`Host::background`]), else refused ([`switched_off`], kind `host`); `submit` would have to ask
    /// and nobody is there (`needs-user`).
    #[default]
    Terminal,
    /// A HOST THAT SENDS NOTHING IN THE BACKGROUND, WHATEVER THE SWITCH (the browser with the app open at
    /// its own address only, where nobody could be told of it): refused, whichever it is ("no page asked
    /// for this transaction", kind `host`).
    Browser,
}

/// What a host says of a transaction sent in the background while the person's switch is off (clpsi's
/// words, `rust/clpsi/src/background.rs`; kind `host`).
pub fn switched_off(user: &str) -> String {
    format!(
        "no view asked for this transaction: \"Background transactions\" is not switched on for ex as {user} on this device"
    )
}

/// What a host says of `background_ask` outside a request the app's own view made (clpsi's words; kind
/// `host`).
pub const ASKED_BY_NOBODY: &str =
    "background_ask: ex asks this from its own open view, inside a request that view made: nobody is asked otherwise";

/// What the person does with the host's question (`background_ask` of an app that was never asked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Person {
    /// "Allow": kept as on.
    #[default]
    Allows,
    /// "Not now": kept as off, and nobody is asked again.
    NotNow,
    /// Closes it with nothing pressed: nothing is kept, and the next ask is put again.
    Closes,
}

/// What a host hands of the answers of the plugin's own actions (`Applied.answers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hands {
    /// Every one, as its service packed it.
    Answers,
    /// NONE (`Applied.answers` is none: a node whose reply does not carry them, a host that does not hand
    /// them on).
    Nothing,
    /// Entries that are NOT WHAT THE ACTIONS ANSWER (a service of another version than the plugin): one for
    /// each action, and none can be read.
    Unreadable,
}

pub struct Host {
    /// THE DEVICE'S TABLES OF WHO IS SIGNED IN NOW. A device keeps an app's tables per person: who signs in
    /// finds their own and nobody else's ([`Host::others`]).
    pub store: Store,
    /// The device's tables of everybody else who was signed in on it, each by their account's NUMBER (the
    /// same person under the other text of their number is the same person; nobody: 0), kept for when they
    /// sign in again.
    pub others: BTreeMap<u64, Store>,
    pub chain: MockEx,
    pub user: String,
    pub wallet: Wallet,
    /// The node follows a subscription with events (false: it answers and
    /// says `no-place`; the next subscription is held until `place`).
    pub follows: bool,
    /// The node refuses every subscription with these words (kind `refused`): nothing is answered.
    pub refuse_subscriptions: Option<String>,
    /// THE NODE NO LONGER KNOWS THE PERSON'S SESSION (it ran out there; the plugin was told nothing): what
    /// the plugin asks is asked by nobody, and the query service answers a personal root to its own
    /// account only (`ex+1`, `me`: "permission denied: this is answered to '<account>' only, signed in to
    /// ex", in the body of an answer the node gives 200).
    pub no_session: bool,
    subs: BTreeMap<u64, Sub>,
    held_subs: Vec<(u64, String)>,
    /// Every subscription asked for, by its query's text.
    pub subscribed: Vec<String>,
    /// Every read (`read`, `read_at`), by its query's text.
    pub reads: Vec<String>,
    /// The node does not answer reads (the connection is gone).
    pub fail_reads: bool,
    /// A READ AS OF A BLOCK THE NODE HAS NOT FINISHED (`read_at`) is held until that block ends, as by a
    /// client that asks the node for that block and is answered then: an answer as of a block holds what
    /// the index took of that block. On: the client stopped asking and gives what the node has now, stamped
    /// as it is (the last block finished: an earlier one than was asked for).
    pub early_reads: bool,
    /// The reads that wait for their block: (the request, the block, the query's text).
    late_reads: Vec<(u64, u32, String)>,
    /// THE EVENTS OF A BLOCK ARE ON THEIR WAY: the block is finished at the node (a read is answered as of
    /// it, the index took it) and no subscription has been sent its events, until `send_held_events`. (A
    /// read goes its own way to the node; its answer may be there before the socket's word of the same block.)
    pub hold_events: bool,
    held_events: Vec<u32>,
    /// A READ IS ON ITS WAY TO THE NODE: it is answered as the node is when it gets there (`reads_arrive`),
    /// not as it was when the plugin asked. (`hold`: the other half of the way; the answer is made at once
    /// and is late in reaching the plugin.)
    pub slow_reads: bool,
    slow: Vec<(u64, u32, String)>,
    /// This many more reads are answered; then the connection is gone (`fail_reads`).
    pub fail_after: Option<usize>,
    /// THE NODE ANSWERS A READ IN ANOTHER FORM THAN IT IS ASKED IN (a node whose services are of another
    /// version than the plugin): the body of a read the node answers is passed through this before it is
    /// sent (the query's text, the body). A subscription's answer is not.
    pub reform: Option<fn(&str, String) -> String>,
    /// The device takes no write (its store is full, or gone): a table's write fails.
    pub fail_writes: bool,
    /// The device's tables cannot be read: a table's read fails.
    pub fail_tables: bool,
    /// The host's answer to an applied transaction names no block (`Applied.block` is a trailing optional: a
    /// node that does not say it).
    pub names_no_block: bool,
    /// WHAT THE HOST HANDS OF THE ACTIONS' ANSWERS with an applied transaction (`Applied.answers`), as the
    /// host library has it: one entry for each action THE PLUGIN ITSELF added, in the order it added them:
    /// the bytes that action answered, as the service packs them ([`packed_answer`]). Never an entry for an
    /// action the wallet's plugin added.
    pub hands: Hands,
    /// NO REPLY COMES TO A TRANSACTION (the host's `unknown-outcome` kind: a timeout, a connection lost while
    /// it was on its way). `Some(true)`: the chain applied it all the same; `Some(false)`: it never reached
    /// the chain. None: every transaction is answered.
    pub no_reply: Option<bool>,
    /// THE HOST FAILS EVERY TRANSACTION WITH THIS MESSAGE, as a failure travels: `kind: text` (the host
    /// library's kinds), or a text that names no kind. Nothing reaches the chain. None: the chain answers.
    pub fail_submit: Option<String>,
    /// Every transaction that was applied, and every one the chain refused.
    pub applied: Vec<Vec<Step>>,
    pub refused: Vec<String>,
    /// THE HOST'S OWN GATE on a transaction no view's call accounts for (one the plugin starts of its
    /// own accord: from a wake-up, from an event). As the two real hosts have it on this tree.
    pub gate: Gate,
    /// THE PERSON'S SWITCH "Background transactions" for the exchange, AS THE HOST KEEPS IT (its own
    /// record: `host::background()` answers it, and no plugin writes it). None: the app never asked.
    /// `Some(true)`: on. `Some(false)`: off (the person said "Not now", or switched it off in the host's
    /// settings). ON WHERE A TEST SAYS NOTHING: most tests here are of what the plugin sends by itself;
    /// the tests of the switch set it.
    pub background: Option<bool>,
    /// What the person does when the host puts its question.
    pub person: Person,
    /// Every `background_ask` the host took: (the app's reason, whether the host PUT ITS QUESTION to the
    /// person: only for an app that was never asked).
    pub asked: Vec<(String, bool)>,
    /// How many times the plugin asked the host for the switch (`host::background()`).
    pub switch_asked: usize,
    /// The words of every transaction sent under a permission given before (`submit_under`).
    pub under: Vec<String>,
    /// What the gate did not send, in the host's words.
    pub unsent: Vec<String>,
    /// The host does not answer these of the plugin's requests (by method) until `answer_held`: they are out.
    pub hold: Vec<&'static str>,
    held: Vec<(u64, &'static str, Vec<u8>)>,
    /// A transaction is not answered until `release`.
    pub hold_submit: bool,
    held_submits: Vec<(u64, Vec<Step>)>,
    /// A TRANSACTION IS APPLIED AND ITS ANSWER IS ON ITS WAY: the chain has it, the plugin is not told until
    /// `answer_held`. (What the block says, and what the wallet says of it, may reach the plugin first.)
    pub hold_reply: bool,
    txs: BTreeMap<u64, Vec<Step>>,
    next_tx: u64,
    /// The wake-ups asked of the host: (due, ms; the request).
    pub sleepers: Vec<(u64, u64)>,
    /// Every sleep asked for, in ms.
    pub slept: Vec<u32>,
    pub other: Vec<String>,
    pub notified: Vec<(String, String)>,
    pub items: BTreeMap<u64, Vec<Live>>,
    pub replies: BTreeMap<u64, Envelope>,
    /// By live query: `followed` of the newest answer taken (`answers`, `latest`).
    said_followed: BTreeMap<u64, bool>,
}

pub fn ledger() -> Ledger {
    let mut ledger = Ledger::default();
    for (id, precision) in [(BASE, 4u8), (QUOTE, 2), (OTHER, 0)] {
        ledger
            .create(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        ledger.accepted.insert(id);
        for person in ["alice", "bob", "carol"] {
            ledger
                .issue(&Address::spot(person), id, 1_000_000_000, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(person), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    ledger
}

fn failure(kind: &str, text: &str) -> Vec<u8> {
    psio::to_pssz(&format!("{kind}: {text}"))
}

/// BOTH REAL HOSTS KEEP ONE SUBSCRIPTION A SERVICE: a new one replaces the service's earlier one, which
/// ends with the failure `host` and these words (`Supervisor/ui/src/host/events.ts`, `subscribe`;
/// `rust/clpsi/src/events.rs`, `Command::Subscribe`). The played hosts do the same.
pub const REPLACED: &str = "replaced by a newer subscription";

/// An account's NUMBER, from its name: what the plugin holds of an account
/// (`ex_client_plugin::names`).
pub fn number(name: &str) -> u64 {
    ex_client_plugin::names::number(name)
}

/// THE WORDS OF A RUN OF A QUERY THAT THE NODE COULD NOT FINISH, for the
/// tests of a list that could not be read (`MockTokens::ends`: the node
/// answers 500 with them). The tests' own words: no service says them.
pub const ENDED: &str = "the run of the query was ended";

/// A QUERY THE NODE DID NOT ANSWER (a status other than 200), AS A REAL HOST
/// TELLS A PLUGIN: the call fails, kind `refused`, "the node refused the
/// query (<status>): <words>" (`Supervisor/ui/src/host/refused-query.ts`
/// for a read and a subscription alike; `rust/clpsi/src/driver.rs` for a
/// subscription). The words: of a refusal (status 500, the node's JSON) its
/// `text`; of anything else the body as it is; 200 characters at the most.
/// No body of such an answer reaches a plugin.
pub fn refused_query(status: u16, body: &[u8]) -> Vec<u8> {
    let refusal = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .filter(|_| status == 500)
        .and_then(|said| {
            said.get("text")
                .and_then(|t| t.as_str())
                .map(str::to_string)
        });
    let words: String = refusal
        .unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_string())
        .chars()
        .take(200)
        .collect();
    failure(
        "refused",
        &format!("the node refused the query ({status}): {words}"),
    )
}

fn units(decimal: &str, precision: u8) -> u64 {
    let (whole, part) = decimal.split_once('.').unwrap_or((decimal, ""));
    assert_eq!(
        part.len(),
        precision as usize,
        "{decimal} has not the token's places"
    );
    format!("{whole}{part}").parse().unwrap()
}

fn model_address(a: &wallet::Address, user: &str) -> Address {
    if a.trustee.is_empty() && a.beneficiary.is_empty() {
        return Address::wallet(user);
    }
    Address {
        trustee: a.trustee.clone(),
        beneficiary: a.beneficiary.clone(),
        kind: a.kind,
        tag: a.tag,
    }
}

fn refused(words: impl Into<String>) -> (&'static str, Vec<u8>) {
    (ERROR, psio::to_pssz(&words.into()))
}

/// What the wallet's plugin (`tokens`) answers the exchange's plugin's
/// CALLS, as the real one does: the token's facts and the lines of the
/// person's own balances from `chain`'s ledger; a payment as the real `request_payment`
/// decides it (its refusals in its words, its record of what was asked, an
/// approval used once, a standing permission counted), added as a step of
/// the transaction the plugin opened (`txs`). One function for every host
/// that plays it. (Its live queries are [`wallet_live_answer`] and
/// [`wallet_own_answer`]. A figure of the person's own balance is asked by
/// no call: `sources_of_user` is not played, and a plugin that calls it
/// fails the test.)
pub fn wallet_answer(
    wallet_state: &mut Wallet,
    chain: &MockEx,
    user: &str,
    txs: &mut BTreeMap<u64, Vec<Step>>,
    envelope: &Envelope,
) -> (&'static str, Vec<u8>) {
    use wallet::api::args as w;
    use wallet::decision::{ALLOWED, DECLINED, WAITING};
    wallet_state.calls.push(envelope.method.clone());
    let user = user.to_string();
    match envelope.method.as_str() {
        "token" => {
            let a: w::token = psio::from_pssz(&envelope.body).unwrap();
            let info = chain.tokens.token(&chain.model.ledger, a.id).map(|facts| wallet::TokenInfo {
                id: a.id,
                precision: facts.precision,
                label: facts.label,
                unrecallable: facts.listable,
                unfreezable: facts.listable,
                uncancellable: facts.listable,
                may_proxy: 0,
                ..wallet::TokenInfo::default()
            });
            (OK, psio::to_pssz(&info))
        }
        "request_read" => match wallet_state.read {
            None => (ERROR, failure("needs-user", "tokens read-1: whether ex may read your balances is yours to decide, in tokens")),
            Some(true) => (OK, psio::to_pssz(&wallet::read::GRANTED.to_string())),
            Some(false) => (OK, psio::to_pssz(&wallet::read::REFUSED.to_string())),
        },
        // THE WALLET'S OWN LIST: one line per row of the person's own balance (a line that holds nothing
        // included), by token number, the amount as decimal text with the token's places. Under the read grant.
        "balances_of_user" => {
            let a: w::balances_of_user = psio::from_pssz(&envelope.body).unwrap();
            if wallet_state.read != Some(true) {
                return (ERROR, psio::to_pssz(&NOT_GRANTED.to_string()));
            }
            assert_eq!((a.page.size().unwrap(), &a.page.after), ((100, true), &None), "the wallet's first hundred lines, in one page");
            let me = Address::wallet(&user);
            let seen = wallet_state.seen.clone().filter(|_| wallet_state.behind);
            let ledger = seen.as_ref().unwrap_or(&chain.model.ledger);
            let edges = ledger
                .tokens
                .keys()
                .filter(|id| ledger.row(&me, **id).is_some())
                .filter_map(|id| chain.tokens.token(ledger, *id).map(|facts| (*id, facts)))
                .map(|(id, facts)| {
                    let p = facts.precision as usize;
                    let digits = format!("{:0width$}", ledger.balance(&me, id), width = p + 1);
                    let balance = if p == 0 { digits } else { format!("{}.{}", &digits[..digits.len() - p], &digits[digits.len() - p..]) };
                    psibase_client_plugin::page::Edge { node: wallet::UserBalance { token_id: id, label: facts.label, precision: facts.precision, balance }, cursor: id.to_string() }
                })
                .collect();
            (OK, psio::to_pssz(&psibase_client_plugin::page::Connection { edges, ..Default::default() }))
        }
        // The app's own permission for `pay` (payments to its OWN balance): the exchange has none. A standing
        // permission for a destination (a deposit's) is not told to the app by any call.
        "my_permission" => (OK, psio::to_pssz(&None::<wallet::StandingPermission>)),
        "request_payment" => {
            let a: w::request_payment = psio::from_pssz(&envelope.body).unwrap();
            // AN ADDRESS AN APP GIVES NAMES ITS ACCOUNTS BY SPELLING: the `#` text of a number is refused
            // (the real plugin's `place_name`: a hash literal is not a spelling a user can approve).
            if [&a.from.trustee, &a.from.beneficiary, &a.to.trustee, &a.to.beneficiary].iter().any(|name| name.starts_with('#')) {
                return refused("Use the account's full name.");
            }
            let now = psibase_client_plugin::now_ms() / 1000;
            let Some(facts) = chain.tokens.token(&chain.model.ledger, a.token) else { return refused("no token") };
            let amount = units(&a.amount, facts.precision);
            // The person's own balance where the app names no source.
            let me = Address::wallet(&user);
            let from = if a.from == wallet::Address::default() { me.clone() } else { model_address(&a.from, &user) };
            if from.beneficiary != user {
                return refused("a payment is of the user's own tokens: its source is the user's balance, or what somebody holds for the user");
            }
            if a.to.trustee.is_empty() || a.to.beneficiary.is_empty() {
                return refused("not an address");
            }
            let to = model_address(&a.to, &user);
            if from == to {
                return refused("from an address to itself is no payment");
            }
            // Out of what an app holds for the person: only the app that holds it, only home, each time asked.
            if from.trustee != user && from.kind >= 16 {
                if from.trustee != "ex" {
                    return refused(format!("ex may ask to take your tokens out of what it holds for you, not out of what {} holds for you", from.trustee));
                }
                if to != me {
                    return refused("out of what ex holds for you, it may ask only to bring your tokens into your own balance");
                }
                if a.standing.is_some() {
                    return refused("a standing permission to bring your tokens home is not given yet: each time is asked");
                }
            }
            let on_the_askers_origin = a.back.is_empty() || (a.back.starts_with('/') && !a.back.starts_with("//") && a.back.len() <= wallet::MAX_BACK && !a.back.chars().any(|c| c.is_control() || c == '\\'));
            if !on_the_askers_origin {
                return refused(format!("where to return is a path on ex's own pages (it begins with one /), at most {} characters", wallet::MAX_BACK));
            }
            // (The payment is added by the wallet, to the transaction the app opened.)
            let mut pay = |wallet_state: &mut Wallet, a: w::request_payment| {
                txs.get_mut(&a.tx).expect("the transaction the app opened").push(Step::Pay { token: a.token, from: from.clone(), to: to.clone(), amount, memo: a.memo.clone() });
                wallet_state.payments.push(a);
                (OK, psio::to_pssz(&true))
            };
            // (The host that shows the wallet's view delivers the call once more after the decision.)
            for _ in 0..2 {
                // 1. This very request, decided since it was asked: an approval covers exactly what was recorded, once.
                wallet_state.asked.retain(|r| now.saturating_sub(r.asked_at) <= wallet::PAYMENT_WITHIN);
                let same = |r: &AskedPayment| r.token == a.token && r.amount == a.amount && r.from == from && r.to == to && r.memo == a.memo && r.standing == a.standing;
                let mut waiting_id = None;
                if let Some(at) = wallet_state.asked.iter().position(same) {
                    match wallet_state.asked[at].status.as_str() {
                        ALLOWED => {
                            // Used up BEFORE the action is added.
                            wallet_state.asked.remove(at);
                            return pay(wallet_state, a);
                        }
                        DECLINED => {
                            // No, for this request only: heard once.
                            wallet_state.asked.remove(at);
                            return (OK, psio::to_pssz(&false));
                        }
                        _ => waiting_id = Some(wallet_state.asked[at].id.clone()),
                    }
                }
                // 2. A standing permission for this token and destination, from the person's own balance.
                if from == me {
                    if let Some(permission) = wallet_state.standing.iter_mut().find(|p| p.token == a.token && p.to == to).filter(|p| amount <= p.each && amount <= p.left) {
                        permission.left -= amount;
                        wallet_state.asked.retain(|r| Some(&r.id) != waiting_id.as_ref());
                        return pay(wallet_state, a);
                    }
                }
                // 3. The person decides, in the wallet's own view.
                let id = match waiting_id {
                    Some(id) => id,
                    None => {
                        if wallet_state.waiting().len() >= wallet::MAX_WAITING {
                            return refused(format!("ex has {} requests waiting for {user} in the wallet already: no more are taken until those are decided or run out", wallet::MAX_WAITING));
                        }
                        wallet_state.ids += 1;
                        let id = format!("{:032x}", wallet_state.ids);
                        wallet_state.asked.push(AskedPayment { id: id.clone(), status: WAITING.to_string(), token: a.token, amount: a.amount.clone(), from: from.clone(), to: to.clone(), memo: a.memo.clone(), standing: a.standing.clone(), asked_at: now });
                        id
                    }
                };
                if !wallet_state.approve {
                    return (ERROR, failure("needs-user", &format!("tokens {id}: Wallet needs your OK: @ex wants to move {} {}.", a.amount, facts.label)));
                }
                wallet_state.decide(&id, true);
            }
            unreachable!("an approval is found by the request it was given for")
        }
        other => panic!("the plugin asked the wallet for {other}"),
    }
}

impl Host {
    /// A chain with three tokens, three funded people and no market;
    /// alice is signed in.
    pub fn start() -> Host {
        Host::on(ledger())
    }

    /// The same over tokens and balances of a test's own (tokens of other places than `ledger`'s).
    pub fn on(ledger: Ledger) -> Host {
        Host::on_at(ledger, T0)
    }

    /// The same, its first block at `time`.
    pub fn on_at(ledger: Ledger, time: u32) -> Host {
        let mut chain = MockEx::new(ledger);
        // (The least take at one atom: these tests trade small amounts, as the small-amount vectors do.
        // The rule itself, at the service's default and as `ex` sets it: intents.rs.)
        chain.model.min_take = 1;
        // (The exchange's rows link their transfers by counterparty: the pair's read has the history to
        // give. NOT THE EXCHANGE OF TODAY, whose rows are not linked and whose pair reads empty on a chain:
        // `MockTokens::links`.)
        chain.tokens.links.insert("ex".into());
        chain.next_block(time);
        let mut host = Host {
            store: Store::default(),
            others: BTreeMap::new(),
            chain,
            user: String::new(),
            wallet: Wallet {
                approve: true,
                read: Some(true),
                ..Wallet::default()
            },
            follows: true,
            refuse_subscriptions: None,
            no_session: false,
            subs: BTreeMap::new(),
            held_subs: Vec::new(),
            subscribed: Vec::new(),
            reads: Vec::new(),
            fail_reads: false,
            fail_after: None,
            reform: None,
            fail_writes: false,
            fail_tables: false,
            names_no_block: false,
            hands: Hands::Answers,
            no_reply: None,
            fail_submit: None,
            applied: Vec::new(),
            refused: Vec::new(),
            gate: Gate::default(),
            background: Some(true),
            person: Person::default(),
            asked: Vec::new(),
            switch_asked: 0,
            under: Vec::new(),
            unsent: Vec::new(),
            hold: Vec::new(),
            held: Vec::new(),
            hold_submit: false,
            held_submits: Vec::new(),
            early_reads: false,
            late_reads: Vec::new(),
            hold_events: false,
            held_events: Vec::new(),
            slow_reads: false,
            slow: Vec::new(),
            hold_reply: false,
            txs: BTreeMap::new(),
            next_tx: 1,
            sleepers: Vec::new(),
            slept: Vec::new(),
            other: Vec::new(),
            notified: Vec::new(),
            items: BTreeMap::new(),
            replies: BTreeMap::new(),
            said_followed: BTreeMap::new(),
        };
        host.sign_in("alice");
        host
    }

    /// With one market (1: BASE/QUOTE, fee 0.3%) made by carol at 1 base atom = 2 quote atoms.
    pub fn with_market() -> Host {
        let mut host = Host::start();
        host.chain
            .act(
                "carol",
                &Action::CreateMarket {
                    base: BASE,
                    quote: QUOTE,
                    base_amount: 10_000_000,
                    quote_amount: 20_000_000,
                    fee_ppm: 3000,
                    base_name: String::new(),
                    quote_name: String::new(),
                },
            )
            .unwrap();
        host.block();
        host
    }

    /// A PLAY OF THE MODEL'S OWN ON THE PLAYED EXCHANGE: the steps of the vector file `name` (stage 2), each
    /// sent by its sender at its time (the steps of one time are of one block), AS FAR AS the first step
    /// `stop` names, which is not sent; then `user` signs in. The chain is the vector's own: its tokens and
    /// funds, its level limit, its least take, the parts it has open. What a step is refused with is the
    /// vector's own affair.
    pub fn played(name: &str, stop: impl Fn(&serde_json::Value) -> bool, user: &str) -> Host {
        Host::played_from("vectors/stage2", name, stop, user)
    }

    /// [`Host::played`] of a vector file of another folder of the package (`tests/vectors-2`: the plays the
    /// service's own tests add to the model's).
    pub fn played_from(
        folder: &str,
        name: &str,
        stop: impl Fn(&serde_json::Value) -> bool,
        user: &str,
    ) -> Host {
        let path = format!("{}/../{folder}/{name}.vec.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let v: serde_json::Value = serde_json::from_str(&text).expect("a vector");
        let setup = ex_model::vector::setup(&v).expect("the vector's setup");
        let steps = v["steps"].as_array().expect("the vector's steps");
        let time_of = |step: &serde_json::Value| step["time"].as_u64().expect("a time") as u32;
        let mut host = Host::on_at(setup.ledger.clone(), time_of(&steps[0]));
        let block = host.chain.block;
        host.chain.model = setup;
        host.chain.model.at_block(block);
        for step in steps {
            if stop(step) {
                break;
            }
            if time_of(step) != host.chain.time {
                host.chain.next_block(time_of(step));
            }
            let action = step["action"].as_str().expect("an action's name");
            let action = ex_model::vector::action(action, &step["args"]).expect("an action");
            let _ = host
                .chain
                .act(step["sender"].as_str().expect("a sender"), &action);
        }
        host.block();
        host.sign_in(user);
        host
    }

    /// THE DEVICE'S TABLES ARE THE NEXT PERSON'S: those of who was signed in are put by, and `user`'s own are
    /// taken up (none yet: empty). The same person again: the same tables.
    fn tables_of(&mut self, user: &str) {
        let (next, before) = (number(user), number(&self.user));
        if next == before {
            return;
        }
        let put_by = std::mem::take(&mut self.store);
        self.others.insert(before, put_by);
        self.store = self.others.remove(&next).unwrap_or_default();
    }

    /// The module as new, for `user`, over the same device and chain.
    pub fn sign_in(&mut self, user: &str) {
        broker::reset();
        ex_client_plugin::start_again_for_tests();
        broker::set_now(self.chain.time as u64 * 1000);
        self.subs.clear();
        self.held_subs.clear();
        self.sleepers.clear();
        self.wallet.lives.clear();
        self.wallet.own_lives.clear();
        self.tables_of(user);
        self.user = user.to_string();
        broker::login(plugin, user, "ex", "c0ffee");
        self.serve(None);
    }

    /// ANOTHER PERSON SIGNS IN ON THE MODULE AS IT RUNS (`user` empty: the person signs out): Home tells the
    /// plugin `login`, and nothing is started again. What the wallet's plugin had on its way for the person
    /// before (one more answer of each query of `userBalances` whose figures changed since it last said them)
    /// arrives AFTER that word, as an answer on its way does.
    pub fn becomes(&mut self, user: &str) {
        let block = self.chain.head();
        let late: Vec<(u64, Vec<u8>)> = self
            .wallet
            .own_lives
            .iter()
            .map(|(id, (query, _))| (*id, self.own_answer(query)))
            .filter(|(id, answer)| *answer != self.wallet.own_lives[id].1)
            .collect();
        self.tables_of(user);
        self.user = user.to_string();
        broker::login(plugin, user, "ex", "c0ffee");
        for (id, answer) in late {
            broker::reply(
                plugin,
                id,
                NEXT,
                psio::to_pssz(&Live {
                    block,
                    pending: false,
                    followed: self.follows,
                    answer,
                }),
            );
        }
        self.serve(None);
    }

    /// THE SAME WORD OF THE HOST'S, SENT AS A REQUEST: whether the plugin answered it (did not fail it).
    pub fn becomes_asked(&mut self, user: &str) -> bool {
        self.tables_of(user);
        self.user = user.to_string();
        let named = (user.to_string(), "ex".to_string(), "c0ffee".to_string());
        self.call_on("ex", HOST, "login", psio::to_pssz(&named))
            .is_ok()
    }

    fn reader(&self) -> Option<&str> {
        (!self.user.is_empty() && !self.no_session).then_some(self.user.as_str())
    }

    fn stamp(&self) -> Stamp {
        Stamp {
            number: self.chain.head(),
            id: format!("{:08x}", self.chain.head()),
        }
    }

    /// A read's answer: of the node as it is now, with the block it is as of. A read that asked for a
    /// block the node has not finished, and is answered all the same (`early_reads`), is as of the last
    /// block that is finished: what the index holds.
    fn answer_read(&mut self, text: &str, at_least: u32) -> (&'static str, Vec<u8>) {
        match self.fail_after {
            Some(0) => {
                self.fail_reads = true;
                self.fail_after = None;
            }
            Some(left) => self.fail_after = Some(left - 1),
            None => {}
        }
        if self.fail_reads {
            return (
                ERROR,
                failure("lost", "the connection to the node was lost"),
            );
        }
        let (status, body) = self
            .chain
            .answered(self.reader().map(str::to_string).as_deref(), text);
        let body = match self.reform {
            Some(reform) if status == 200 => reform(text, body),
            _ => body,
        };
        let mut block = self.stamp();
        if at_least >= self.chain.block || of_the_index_alone(text) {
            let finished = self.chain.block - 1;
            block = Stamp {
                number: finished,
                id: format!("{finished:08x}"),
            };
        }
        match status {
            200 => (
                OK,
                psio::to_pssz(&Stamped {
                    body: body.into_bytes(),
                    block: Some(block),
                }),
            ),
            _ => (ERROR, refused_query(status, body.as_bytes())),
        }
    }

    /// How many reads wait for a block the node does not have yet.
    pub fn reads_waiting(&self) -> usize {
        self.late_reads.len()
    }

    fn answer_subscription(&mut self, id: u64, text: String) {
        let reader = self.reader().map(str::to_string);
        let (status, answer) = self.chain.answered(reader.as_deref(), &text);
        if status != 200 {
            broker::reply(plugin, id, ERROR, refused_query(status, answer.as_bytes()));
            return;
        }
        let answer = answer.into_bytes();
        let block = self.chain.head();
        broker::reply(
            plugin,
            id,
            NEXT,
            psio::to_pssz(&Update {
                block,
                answer: Some(answer),
                events: Vec::new(),
                time: None,
            }),
        );
        if self.follows {
            let from = self.chain.block;
            self.subs.insert(id, Sub { text, from });
        } else {
            broker::reply(
                plugin,
                id,
                ERROR,
                failure("no-place", "the node sends no events now"),
            );
        }
    }

    /// One transaction, whole or not at all: what each action of the plugin's own answered, in its order.
    fn run(&mut self, steps: &[Step]) -> Result<Vec<Vec<u8>>, String> {
        let before = self.chain.clone();
        let user = self.user.clone();
        let mut answers = Vec::new();
        for step in steps {
            let done = match step {
                Step::Pay {
                    token,
                    from,
                    to,
                    amount,
                    memo,
                } => self.chain.transfer(&user, *token, from, to, *amount, memo),
                Step::Ex(method, data) => model_action(method, data).and_then(|action| {
                    let out = self.chain.act(&user, &action)?;
                    answers.push(packed_answer(&action, &out));
                    Ok(())
                }),
            };
            if let Err(why) = done {
                self.chain = before;
                return Err(why);
            }
        }
        Ok(answers)
    }

    fn submit(&mut self, id: u64, steps: Vec<Step>) {
        // (`fail_submit`: the host fails the transaction itself, in its own message; the chain never has it.)
        if let Some(message) = &self.fail_submit {
            broker::reply(plugin, id, ERROR, psio::to_pssz(message));
            return;
        }
        // (`no_reply`: the transaction left this device, and the host's word of it is that no reply came,
        // whatever the chain did with it.)
        if let Some(reached) = self.no_reply {
            if reached && self.run(&steps).is_ok() {
                self.applied.push(steps);
            }
            let lost = failure("unknown-outcome", "the connection ended");
            broker::reply(plugin, id, ERROR, lost);
            return;
        }
        let (method, body) = match self.run(&steps) {
            Ok(answers) => {
                self.applied.push(steps);
                let done = Applied {
                    id: format!("{:04x}", self.applied.len()),
                    block: (!self.names_no_block).then(|| self.stamp()),
                    answers: match self.hands {
                        Hands::Answers => Some(answers),
                        Hands::Nothing => None,
                        Hands::Unreadable => Some(answers.iter().map(|_| vec![0xff; 3]).collect()),
                    },
                };
                (OK, psio::to_pssz(&done))
            }
            Err(why) => {
                self.refused.push(why.clone());
                (ERROR, failure("chain", &why))
            }
        };
        // (`hold_reply`: the chain has done it; the host's answer is on its way.)
        if self.hold_reply {
            self.held.push((id, method, body));
        } else {
            broker::reply(plugin, id, method, body);
        }
    }

    fn wallet_call(&mut self, envelope: &Envelope) -> (&'static str, Vec<u8>) {
        wallet_answer(
            &mut self.wallet,
            &self.chain,
            &self.user,
            &mut self.txs,
            envelope,
        )
    }

    /// What the wallet's plugin answers a live query now: the rows of the mock's ledger.
    fn held_answer(&self, query: &[u8]) -> Vec<u8> {
        let tokens = wallet_live_tokens(query);
        let rows = match &self.wallet.fail_held {
            Some(why) => Err(why.clone()),
            None => Ok(held_rows(&self.chain, &self.user, &tokens)),
        };
        wallet_live_answer(query, !self.user.is_empty(), Some(rows))
    }

    /// What the wallet's plugin answers a live query of `userBalances` now: the person's own balances AS ITS
    /// TABLES HAVE THEM (as of the block it heard last, where it is `behind`), or its failure where the
    /// person has not let the exchange read.
    fn own_answer(&self, query: &[u8]) -> Vec<u8> {
        let tokens = wallet_own_tokens(query).expect("a query of userBalances");
        let own = match self.wallet.read {
            _ if self.wallet.fail_own.is_some() => Err(self.wallet.fail_own.clone().unwrap()),
            Some(true) => {
                let seen = self.wallet.seen.as_ref().filter(|_| self.wallet.behind);
                Ok(own_balances(
                    &self.chain,
                    seen.unwrap_or(&self.chain.model.ledger),
                    &self.user,
                    &tokens,
                ))
            }
            _ => Err(NOT_GRANTED.to_string()),
        };
        wallet_own_answer(query, !self.user.is_empty(), Some(own))
    }

    /// A live query on the wallet's plugin, as the real one serves it: its first answer comes before the
    /// wallet has read (the field null), the next when it has; then one whenever what it says changed,
    /// as far as the node sends the wallet its events (`follows`). `heldBy` it reads from the node;
    /// `userBalances` from its own tables.
    fn wallet_live(&mut self, id: u64, body: &[u8]) {
        let (query,): (Vec<u8>,) = psio::from_pssz(body).unwrap();
        self.wallet.calls.push("live".into());
        let block = self.chain.head();
        let said = |answer: Vec<u8>| {
            psio::to_pssz(&Live {
                block,
                pending: false,
                followed: self.follows,
                answer,
            })
        };
        match wallet_own_tokens(&query) {
            Some(tokens) => {
                self.wallet.own_opened.push(tokens);
                let unread = wallet_own_answer(&query, !self.user.is_empty(), None);
                broker::reply(plugin, id, NEXT, said(unread.clone()));
                if self.wallet.slow {
                    self.wallet.own_lives.insert(id, (query, unread));
                    return;
                }
                let answer = self.own_answer(&query);
                broker::reply(plugin, id, NEXT, said(answer.clone()));
                self.wallet.own_lives.insert(id, (query, answer));
            }
            None => {
                self.wallet.opened.push(wallet_live_tokens(&query));
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    said(wallet_live_answer(&query, !self.user.is_empty(), None)),
                );
                let answer = self.held_answer(&query);
                broker::reply(plugin, id, NEXT, said(answer.clone()));
                self.wallet.lives.insert(id, (query, answer));
            }
        }
    }

    /// The wallet's plugin heard the block's events (or the person decided something in it): each live query
    /// whose answer is another now is answered again; one whose answer is the same is sent nothing.
    fn wallet_lives_again(&mut self) {
        let block = self.chain.head();
        let ids: Vec<u64> = self.wallet.lives.keys().copied().collect();
        for id in ids {
            let answer = self.held_answer(&self.wallet.lives[&id].0);
            if answer != self.wallet.lives[&id].1 {
                if self.wallet.on_its_way {
                    self.wallet.out.push((id, block, answer.clone()));
                } else {
                    broker::reply(
                        plugin,
                        id,
                        NEXT,
                        psio::to_pssz(&Live {
                            block,
                            pending: false,
                            followed: self.follows,
                            answer: answer.clone(),
                        }),
                    );
                }
                self.wallet.lives.get_mut(&id).unwrap().1 = answer;
            }
        }
        self.own_lives_again();
    }

    /// THE OLDEST ANSWER OF `heldBy` THAT WAS ON ITS WAY REACHES THE PLUGIN: the rows as the wallet read them
    /// when it made the answer, stamped with the block its tables were at then; or, `stamp`, with a later block.
    /// THE REAL WALLET'S STAMP IS THE BLOCK ITS TABLES ARE AT WHEN IT HAS DONE READING
    /// (`Tokens/client-plugin/src/live.rs`, `evaluate`: `block: state::block()` at its end, each read made for
    /// the block the tables were at when that read began): a wallet that hears the next block while it reads
    /// says the rows of the block before under the next block's number, and then answers again.
    pub fn held_arrives(&mut self, stamp: Option<u32>) {
        let (id, block, answer) = self.wallet.out.remove(0);
        if self.wallet.lives.contains_key(&id) {
            broker::reply(
                plugin,
                id,
                NEXT,
                psio::to_pssz(&Live {
                    block: stamp.unwrap_or(block),
                    pending: false,
                    followed: self.follows,
                    answer,
                }),
            );
        }
        self.serve(None);
    }

    fn own_lives_again(&mut self) {
        let block = self.chain.head();
        let ids: Vec<u64> = self.wallet.own_lives.keys().copied().collect();
        for id in ids {
            let answer = self.own_answer(&self.wallet.own_lives[&id].0);
            if answer != self.wallet.own_lives[&id].1 {
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    psio::to_pssz(&Live {
                        block,
                        pending: false,
                        followed: self.follows,
                        answer: answer.clone(),
                    }),
                );
                self.wallet.own_lives.get_mut(&id).unwrap().1 = answer;
            }
        }
    }

    /// THE PERSON DECIDED SOMETHING ON THE WALLET'S OWN PAGE (the read grant given or taken back: the test set
    /// `wallet.read`), or the wallet has read what it had not: the wallet's plugin answers its open queries
    /// again, as the real one does by itself.
    pub fn wallet_decided(&mut self) {
        self.own_lives_again();
        self.serve(None);
    }

    /// The wallet's plugin ends the live queries of `userBalances` open on it, with these words (those of
    /// `heldBy` stand).
    pub fn end_own_lives(&mut self, words: &str) {
        for (id, _) in std::mem::take(&mut self.wallet.own_lives) {
            broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()));
        }
        self.serve(None);
    }

    /// The wallet's plugin ends every live query open on it, with these words.
    pub fn end_wallet_lives(&mut self, words: &str) {
        for (id, _) in std::mem::take(&mut self.wallet.lives)
            .into_iter()
            .chain(std::mem::take(&mut self.wallet.own_lives))
        {
            broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()));
        }
        self.serve(None);
    }

    pub fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if let Some(answered) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(answered)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else if request == Some(answered) {
                        reply = Some(envelope);
                    } else {
                        self.replies.insert(answered, envelope);
                    }
                    continue;
                }
                let id = envelope.request;
                if envelope.to == "tokens" && envelope.method == "live" {
                    self.wallet_live(id, &envelope.body);
                    continue;
                }
                if envelope.to == "tokens" {
                    let (method, body) = self.wallet_call(&envelope);
                    broker::reply(plugin, id, method, body);
                    // (The grant decided: the real wallet's plugin answers its open queries again by itself.)
                    if envelope.method == "request_read" {
                        self.own_lives_again();
                    }
                    continue;
                }
                if envelope.to == HOST && envelope.method == CANCEL {
                    let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                    self.wallet.lives.remove(&gone);
                    self.wallet.own_lives.remove(&gone);
                    self.subs.remove(&gone);
                    self.held_subs.retain(|(id, _)| *id != gone);
                    self.sleepers.retain(|(_, id)| *id != gone);
                    continue;
                }
                if envelope.to != HOST || id == 0 {
                    self.notified
                        .push((envelope.to.clone(), envelope.method.clone()));
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
                    "table_get" | "table_range" if self.fail_tables => {
                        (ERROR, failure("host", "the device could not be read"))
                    }
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()),
                        )
                    }
                    "table_apply" if self.fail_writes => {
                        (ERROR, failure("host", "the device could not be written"))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        let text = String::from_utf8(a.request.body).unwrap();
                        self.subscribed.push(text.clone());
                        // ONE SUBSCRIPTION A SERVICE, as both real hosts keep it: the older one is over.
                        let older: Vec<u64> = self
                            .subs
                            .keys()
                            .copied()
                            .chain(self.held_subs.iter().map(|(id, _)| *id))
                            .collect();
                        self.subs.clear();
                        self.held_subs.clear();
                        for old in older {
                            broker::reply(plugin, old, ERROR, failure("host", REPLACED));
                        }
                        if let Some(why) = &self.refuse_subscriptions {
                            broker::reply(plugin, id, ERROR, failure("refused", why));
                            continue;
                        }
                        // After `no-place` the host holds the next subscription until the node can be asked.
                        if self.follows {
                            self.answer_subscription(id, text);
                        } else if self.subscribed.iter().filter(|t| **t == text).count() == 1 {
                            self.answer_subscription(id, text);
                        } else {
                            // (Held by the host: the plugin's wait for it is not timed.)
                            broker::reply(
                                plugin,
                                id,
                                psibase_client_plugin::envelope::HELD,
                                Vec::new(),
                            );
                            self.held_subs.push((id, text));
                        }
                        continue;
                    }
                    "read" | "read_at" => {
                        let (text, at_least) = match envelope.method.as_str() {
                            "read" => (
                                String::from_utf8(
                                    psio::from_pssz::<args::read>(&envelope.body)
                                        .unwrap()
                                        .request
                                        .body,
                                )
                                .unwrap(),
                                0,
                            ),
                            _ => {
                                let a: args::read_at = psio::from_pssz(&envelope.body).unwrap();
                                (String::from_utf8(a.request.body).unwrap(), a.at_least)
                            }
                        };
                        self.reads.push(text.clone());
                        // (ON ITS WAY TO THE NODE: answered as the node is when it arrives, `reads_arrive`.)
                        if self.slow_reads {
                            self.slow.push((id, at_least, text));
                            continue;
                        }
                        // (ASKED AS OF A BLOCK THE NODE HAS NOT FINISHED: it waits for that block's end,
                        // `block_after`.)
                        if at_least >= self.chain.block && !self.early_reads {
                            self.late_reads.push((id, at_least, text));
                            continue;
                        }
                        self.answer_read(&text, at_least)
                    }
                    "submit" | "submit_under" => {
                        let actions = if envelope.method == "submit" {
                            psio::from_pssz::<args::submit>(&envelope.body)
                                .unwrap()
                                .actions
                        } else {
                            let a: args::submit_under = psio::from_pssz(&envelope.body).unwrap();
                            self.under.push(a.permission);
                            a.actions
                        };
                        // The host's gate: is a view's call at the root of this one? If none is, it is sent
                        // IN THE BACKGROUND, which a host does only while the person's switch is on.
                        let refusal = match (envelope.on_behalf_of.is_some(), self.gate, envelope.method.as_str()) {
                            (true, _, _) => None,
                            (false, Gate::Terminal, "submit_under") if self.background == Some(true) => None,
                            (false, Gate::Terminal, "submit_under") => Some(("host", switched_off(&self.user))),
                            (false, Gate::Terminal, _) => Some(("needs-user", "no-terminal: a transaction that crosses apps needs your approval, and nobody is here to be asked".to_string())),
                            (false, Gate::Browser, _) => Some(("host", "no page asked for this transaction".to_string())),
                        };
                        if let Some((kind, text)) = refusal {
                            self.unsent.push(text.clone());
                            // (`hold`: the host's answer is on its way; the plugin's attempt is out.)
                            if self.hold.contains(&envelope.method.as_str()) {
                                self.held.push((id, ERROR, failure(kind, &text)));
                            } else {
                                broker::reply(plugin, id, ERROR, failure(kind, &text));
                            }
                            continue;
                        }
                        let steps: Vec<Step> = actions
                            .into_iter()
                            .map(|action| Step::Ex(action.method, action.data))
                            .collect();
                        if self.hold_submit {
                            self.held_submits.push((id, steps));
                        } else {
                            self.submit(id, steps);
                        }
                        continue;
                    }
                    "tx_open" => {
                        self.next_tx += 1;
                        self.txs.insert(self.next_tx, Vec::new());
                        (OK, psio::to_pssz(&self.next_tx))
                    }
                    "tx_add" => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.txs
                            .get_mut(&a.handle)
                            .expect("an open transaction")
                            .extend(
                                a.actions
                                    .into_iter()
                                    .map(|action| Step::Ex(action.method, action.data)),
                            );
                        (OK, Vec::new())
                    }
                    "tx_submit" => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        let steps = self.txs.remove(&a.handle).expect("an open transaction");
                        if self.hold_submit {
                            self.held_submits.push((id, steps));
                        } else {
                            self.submit(id, steps);
                        }
                        continue;
                    }
                    "tx_drop" => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.txs.remove(&a.handle);
                        (OK, Vec::new())
                    }
                    "sleep" => {
                        let a: args::sleep = psio::from_pssz(&envelope.body).unwrap();
                        self.slept.push(a.ms);
                        self.sleepers.push((
                            psibase_client_plugin::now_ms() + a.ms.min(LONGEST_SLEEP_MS) as u64,
                            id,
                        ));
                        continue;
                    }
                    // THE PERSON'S SWITCH (`Supervisor/BACKGROUND-SEND.md`): the host's own record, for who is
                    // signed in. Nobody is asked.
                    "background" => {
                        self.switch_asked += 1;
                        (
                            OK,
                            psio::to_pssz(
                                &(self.background == Some(true) && !self.user.is_empty()),
                            ),
                        )
                    }
                    // THE ONE QUESTION: taken only inside a request the app's own view made. A row answers it,
                    // on or off, with no question; an app that was never asked has the host put its question,
                    // and "Allow" and "Not now" are kept.
                    "background_ask" if envelope.on_behalf_of.is_none() => {
                        (ERROR, failure("host", ASKED_BY_NOBODY))
                    }
                    "background_ask" => {
                        let a: args::background_ask = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push((a.reason, self.background.is_none()));
                        if self.background.is_none() {
                            self.background = match self.person {
                                Person::Allows => Some(true),
                                Person::NotNow => Some(false),
                                Person::Closes => None,
                            };
                        }
                        (OK, psio::to_pssz(&(self.background == Some(true))))
                    }
                    other => {
                        self.other.push(other.to_string());
                        (OK, Vec::new())
                    }
                };
                if self.hold.contains(&envelope.method.as_str()) {
                    self.held.push((id, method, body));
                    continue;
                }
                broker::reply(plugin, id, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    // ------------------------------------------------------- the chain

    /// The open block is done: every subscription is sent its events, and
    /// the next block opens `seconds` later.
    ///
    /// A SUBSCRIPTION ANSWERED WHILE THE BLOCK WAS OPEN IS SENT THE WHOLE BLOCK, its events from before the
    /// answer too. A node answers a subscription as of a block that is finished and sends the next block
    /// whole; here the answer held the open block's rows so far and the index of the blocks before it, so the
    /// block's trades are in the answer's index figures only by its events, each once.
    pub fn block_after(&mut self, seconds: u32) {
        let block = self.chain.block;
        if self.hold_events {
            self.held_events.push(block);
        } else {
            self.send_events(block);
        }
        // (A wallet that is `late`: the exchange's plugin has done with the block before the wallet hears of it.)
        if self.wallet.late {
            self.serve(None);
        }
        // (The wallet's plugin is on the same node: it hears of the block as the exchange's does, or not at all.)
        if self.follows {
            // (Its tables first, then its word to whoever watches them.)
            self.wallet.seen = self.wallet.behind.then(|| self.chain.model.ledger.clone());
            self.wallet_lives_again();
        }
        self.serve(None);
        self.chain.next_block(self.chain.time + seconds);
        // The block a read waited for is finished: it is answered now.
        let open = self.chain.block;
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.late_reads)
            .into_iter()
            .partition(|(_, at_least, _)| *at_least < open);
        self.late_reads = later;
        for (id, at_least, text) in now {
            let (method, body) = self.answer_read(&text, at_least);
            broker::reply(plugin, id, method, body);
        }
        self.pass(self.chain.time as u64 * 1000);
    }

    pub fn block(&mut self) {
        self.block_after(1);
    }

    /// Every subscription that was answered before `block` ended is sent the block's events, whole.
    fn send_events(&mut self, block: u32) {
        let ids: Vec<u64> = self
            .subs
            .iter()
            .filter(|(_, sub)| sub.from <= block)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let events = self.chain.events(block, self.reader());
            broker::reply(
                plugin,
                id,
                NEXT,
                psio::to_pssz(&Update {
                    block,
                    answer: None,
                    events,
                    time: None,
                }),
            );
        }
    }

    /// The reads that were on their way (`slow_reads`) reach the node and are answered as it is now; none is
    /// slow from now on.
    pub fn reads_arrive(&mut self) {
        self.slow_reads = false;
        for (id, at_least, text) in std::mem::take(&mut self.slow) {
            let (method, body) = self.answer_read(&text, at_least);
            broker::reply(plugin, id, method, body);
        }
        self.serve(None);
    }

    /// The events of the OLDEST block that were on their way (`hold_events`) arrive. With the last such block,
    /// none is held from now on.
    pub fn send_held_block(&mut self) {
        let block = self.held_events.remove(0);
        self.hold_events = !self.held_events.is_empty();
        self.send_events(block);
        self.serve(None);
    }

    /// From now on the wallet's plugin answers from its tables as of the block it heard last ([`Wallet::behind`]).
    pub fn wallet_behind(&mut self) {
        self.wallet.behind = true;
        self.wallet.seen = Some(self.chain.model.ledger.clone());
    }

    /// Somebody's action in the open block.
    pub fn act(&mut self, sender: &str, action: Action) -> Result<ex_model::Outcome, String> {
        self.chain.act(sender, &action)
    }

    /// Every subscription ends with `kind` (a fork: `reset`; the socket: `lost`).
    pub fn end_subscriptions(&mut self, kind: &str) {
        for (id, _) in std::mem::take(&mut self.subs) {
            broker::reply(plugin, id, ERROR, failure(kind, "the subscription ended"));
        }
        self.serve(None);
    }

    /// The node has a place again: the subscriptions the host held are answered.
    pub fn place(&mut self) {
        self.follows = true;
        for (id, text) in std::mem::take(&mut self.held_subs) {
            self.answer_subscription(id, text);
        }
        self.serve(None);
    }

    pub fn held_subscriptions(&self) -> usize {
        self.held_subs.len()
    }

    pub fn open_subscriptions(&self) -> Vec<String> {
        self.subs.values().map(|s| s.text.clone()).collect()
    }

    /// The transactions the host held are answered.
    pub fn release(&mut self) {
        self.hold_submit = false;
        for (id, steps) in std::mem::take(&mut self.held_submits) {
            self.submit(id, steps);
        }
        self.serve(None);
    }

    /// The requests that are out (`hold`).
    pub fn held_out(&self) -> usize {
        self.held.len()
    }

    /// The host answers what it held (also what nobody waits for any more), and holds nothing from now on.
    pub fn answer_held(&mut self) {
        self.hold.clear();
        self.hold_reply = false;
        for (id, method, body) in std::mem::take(&mut self.held) {
            broker::reply(plugin, id, method, body);
        }
        self.serve(None);
    }

    /// The transactions that left the plugin and were not answered (`hold_submit`).
    pub fn held_submitted(&self) -> Vec<Vec<Step>> {
        self.held_submits
            .iter()
            .map(|(_, steps)| steps.clone())
            .collect()
    }

    /// The app is CLOSED on this device for `seconds` (the module does not
    /// run: no event, no wake-up reaches it); the chain goes on. `sign_in`
    /// opens it again.
    pub fn closed_for(&mut self, seconds: u32) {
        broker::reset();
        self.subs.clear();
        self.held_subs.clear();
        self.sleepers.clear();
        self.late_reads.clear();
        self.wallet.lives.clear();
        self.wallet.own_lives.clear();
        self.chain.next_block(self.chain.time + seconds);
    }

    /// Time passes on this device, with no block.
    pub fn wait(&mut self, ms: u64) {
        self.pass(psibase_client_plugin::now_ms() + ms);
    }

    /// The device's clock goes to `until` (ms): every sleep is answered at its own time on the way, and
    /// what the plugin asks for then is served before the clock goes on.
    fn pass(&mut self, until: u64) {
        loop {
            let next = self
                .sleepers
                .iter()
                .map(|(at, _)| *at)
                .min()
                .filter(|at| *at < until && *at > psibase_client_plugin::now_ms());
            let Some(at) = next else { break };
            broker::set_now(at);
            self.timers();
        }
        broker::set_now(until);
        self.timers();
    }

    fn timers(&mut self) {
        let now = psibase_client_plugin::now_ms();
        let due: Vec<u64> = self
            .sleepers
            .iter()
            .filter(|(at, _)| *at <= now)
            .map(|(_, id)| *id)
            .collect();
        self.sleepers.retain(|(at, _)| *at > now);
        for id in due {
            broker::reply(plugin, id, OK, Vec::new());
        }
        broker::tick();
        self.serve(None);
    }

    // ------------------------------------------------------- the view

    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        let reply = match self.replies.remove(&request) {
            Some(reply) => reply,
            None => self.serve(Some(request)).expect("an answer"),
        };
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("ex", VIEW, method, body)
    }

    /// An intent of the exchange's own view: its receipt.
    pub fn intent(&mut self, method: &str, body: Vec<u8>) -> Receipt {
        psio::from_pssz(
            &self
                .view(method, body)
                .unwrap_or_else(|e| panic!("{method}: {e}")),
        )
        .unwrap()
    }

    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        let request = next_request();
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
        self.serve(None);
        request
    }

    /// The view opens a live query (prepared against the published schema). Its number.
    pub fn open(&mut self, text: &str) -> Query {
        let prepared = Prepared::new(text);
        let request = self.send(
            "ex",
            VIEW,
            "live",
            psio::to_pssz(&(prepared.request("{}"),)),
        );
        Query { request, prepared }
    }

    /// The answers a live query was given since last asked, as (stamp block, pending, GraphQL response).
    /// A view's own prepared request, opened as a live query: its number.
    pub fn watch(&mut self, request: Vec<u8>) -> u64 {
        self.send("ex", VIEW, "live", psio::to_pssz(&(request,)))
    }

    /// The answers a watch got since last asked.
    pub fn watched(&mut self, watch: u64) -> Vec<Live> {
        self.serve(None);
        self.items.remove(&watch).unwrap_or_default()
    }

    pub fn unwatch(&mut self, watch: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&watch),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve(None);
    }

    pub fn answers(&mut self, query: &Query) -> Vec<(u32, bool, serde_json::Value)> {
        self.serve(None);
        let items = self.items.remove(&query.request).unwrap_or_default();
        if let Some(newest) = items.last() {
            self.said_followed.insert(query.request, newest.followed);
        }
        items
            .iter()
            .map(|item| (item.block, item.pending, query.prepared.read(&item.answer)))
            .collect()
    }

    /// `followed` of the newest answer of the query (the library's word that the plugin is sent the
    /// node's events: what a view says "not live" from).
    pub fn followed(&mut self, query: &Query) -> bool {
        self.answers_kept(query);
        self.said_followed[&query.request]
    }

    fn answers_kept(&mut self, query: &Query) {
        self.serve(None);
        if let Some(newest) = self
            .items
            .get(&query.request)
            .and_then(|items| items.last())
        {
            self.said_followed.insert(query.request, newest.followed);
        }
    }

    /// The newest answer since last asked (there is one).
    pub fn latest(&mut self, query: &Query) -> serde_json::Value {
        self.answers(query).pop().expect("an answer").2["data"].clone()
    }

    /// The newest answer since last asked, whole: `data`, and `errors` where a field failed.
    pub fn latest_response(&mut self, query: &Query) -> serde_json::Value {
        self.answers(query).pop().expect("an answer").2
    }

    /// Whether the query was answered again since last asked.
    pub fn quiet(&mut self, query: &Query) -> bool {
        self.answers(query).is_empty()
    }

    pub fn close(&mut self, query: Query) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&query.request),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve(None);
    }

    /// What a query that the view opens now is answered with first; it is closed again.
    pub fn now(&mut self, text: &str) -> serde_json::Value {
        let query = self.open(text);
        let answer = self.latest(&query);
        self.close(query);
        answer
    }

    /// The reads since last asked.
    pub fn reads_taken(&mut self) -> Vec<String> {
        std::mem::take(&mut self.reads)
    }

    pub fn subscribed_taken(&mut self) -> Vec<String> {
        std::mem::take(&mut self.subscribed)
    }

    pub fn table_len(&self, table: &str) -> usize {
        self.store.len(table)
    }

    /// The transactions the plugin opened with the host and has neither sent nor dropped.
    pub fn open_transactions(&self) -> usize {
        self.txs.len()
    }

    /// Every transaction the plugin ever opened with the host: sent, dropped, or still open.
    pub fn transactions_opened(&self) -> u64 {
        self.next_tx - 1
    }
}

/// The model's action for one of the service's, by its method and packed arguments.
pub fn model_action(method: &str, data: &[u8]) -> Result<Action, String> {
    fn args<
        T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
    >(
        data: &[u8],
    ) -> Result<T, String> {
        psio::from_pssz(data).map_err(|_| "the arguments do not unpack".to_string())
    }
    Ok(match method {
        "open" => Action::Open {
            token: args::<(u32,)>(data)?.0,
        },
        "createMarket" => {
            // (The two short names are the action's last two fields, each optional and bounded to 8 bytes, as
            // the service declares them: absent is none, and the five older arguments alone are read so.)
            type Name = Option<psio::pssz::BoundedString<8>>;
            let (base, quote, base_amount, quote_amount, fee_ppm, base_name, quote_name) =
                args::<(u32, u32, u64, u64, u32, Name, Name)>(data)?;
            let text = |name: Name| name.map(|n| n.into_inner()).unwrap_or_default();
            Action::CreateMarket {
                base,
                quote,
                base_amount,
                quote_amount,
                fee_ppm,
                base_name: text(base_name),
                quote_name: text(quote_name),
            }
        }
        "enterPool" => {
            let (market, base, quote, at_least) = args::<(u32, u64, u64, u64)>(data)?;
            Action::EnterPool {
                market,
                base,
                quote,
                at_least,
            }
        }
        "exitPool" => {
            let (market, shares, at_least) = args::<(u32, u64, APair)>(data)?;
            Action::ExitPool {
                market,
                shares,
                at_least: Pair {
                    base: at_least.base,
                    quote: at_least.quote,
                },
            }
        }
        "placeLimit" => {
            let (o,) = args::<(AOrder,)>(data)?;
            Action::PlaceLimit(OrderInput {
                market: o.market,
                mode: o.mode,
                side: o.side,
                amount: o.amount,
                limit: Ratio {
                    quote: o.limit.quote,
                    base: o.limit.base,
                },
                kind: o.kind,
            })
        }
        "cancel" => Action::Cancel {
            order: args::<(u64,)>(data)?.0,
        },
        "cancelAll" => Action::CancelAll {
            market: args::<(u32,)>(data)?.0,
        },
        "claim" => Action::Claim {
            order: args::<(u64,)>(data)?.0,
        },
        "take" => {
            let (market, mode, side, amount, worst, at_least) =
                args::<(u32, u8, u8, u64, ARatio, u64)>(data)?;
            Action::Take {
                market,
                mode,
                side,
                amount,
                worst_price: Ratio {
                    quote: worst.quote,
                    base: worst.base,
                },
                at_least,
            }
        }
        "toMargin" | "toSpot" => {
            let (market, token, amount) = args::<(u32, u32, u64)>(data)?;
            match method {
                "toMargin" => Action::ToMargin {
                    market,
                    token,
                    amount,
                },
                _ => Action::ToSpot {
                    market,
                    token,
                    amount,
                },
            }
        }
        other => return Err(format!("ex has no action {other}")),
    })
}

/// WHAT AN ACTION OF THE EXCHANGE ANSWERED, AS THE SERVICE PACKS IT, from what the model answered of it:
/// every action that names a market but a claim and a move into or out of a margin account answers
/// `Outcome<T>` (done with its own answer, or a collection only with its count); `claim`, the moves,
/// `open` and the rest answer nothing of what became of them (no bytes; `createMarket`'s number is not
/// read by the plugin and is left out here).
pub fn packed_answer(action: &Action, out: &ex_model::Outcome) -> Vec<u8> {
    use ex_client_plugin::wire::{
        CancelledAll, Entered, Outcome as Said, Packed, Pair as WPair, Placed, PriceW, Taken,
    };
    use ex_model::Answer;
    fn said<T: Packed>(out: &ex_model::Outcome, done: Option<T>) -> Vec<u8> {
        match (&out.result, done) {
            (Answer::Collected(count), _) => psio::to_pssz(&Said::<T>::Collected(*count)),
            (_, Some(done)) => psio::to_pssz(&Said::Done(done)),
            (other, None) => panic!("an answer of another action: {other:?}"),
        }
    }
    let pair = |p: &Pair| WPair {
        base: p.base,
        quote: p.quote,
    };
    let lent = out.more.lent.unwrap_or_default();
    let covers = out.more.covers.map_or(0, |c| c.covers);
    match action {
        Action::Take { .. } => {
            let done = match &out.result {
                Answer::Take(t) => Some(Taken {
                    base: t.base,
                    quote: t.quote,
                    fee: t.fee,
                    levels: t.levels,
                    stopped: out.more.take.map_or(0, |m| m.stopped),
                    surcharge: out.more.take.map_or(0, |m| m.surcharge),
                    borrowed: lent.borrowed,
                    repaid: lent.repaid,
                    covers,
                }),
                _ => None,
            };
            said(out, done)
        }
        Action::PlaceLimit(_) => {
            let done = match &out.result {
                Answer::Place(p) => Some(Placed {
                    order: p.order,
                    base: p.base,
                    quote: p.quote,
                    fee: p.fee,
                    rests_at: p.rests_at.map(|at| PriceW { m: at.m, x: at.x }),
                    rested: p.rested,
                    returned: p.returned,
                    borrowed: lent.borrowed,
                    repaid: lent.repaid,
                    covers,
                }),
                _ => None,
            };
            said(out, done)
        }
        Action::CancelAll { .. } => {
            let done = match &out.result {
                Answer::CancelAll(c) => Some(CancelledAll {
                    cancelled: c.cancelled,
                    more: c.more,
                }),
                _ => None,
            };
            said(out, done)
        }
        Action::EnterPool { .. } => {
            let done = match &out.result {
                Answer::Enter(e) => Some(Entered {
                    shares: e.shares,
                    sold: pair(&e.sold),
                    bought: pair(&e.bought),
                    fee: e.fee,
                    paid_in: pair(&e.paid_in),
                    returned: pair(&e.returned),
                    levels: e.levels,
                }),
                _ => None,
            };
            said(out, done)
        }
        Action::Cancel { .. } | Action::ExitPool { .. } => said(out, Some(())),
        _ => Vec::new(),
    }
}

/// A limit order of the model.
pub fn limit(market: u32, side: u8, amount: u64, quote: u64, base: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market,
        mode: 0,
        side,
        amount,
        limit: Ratio { quote, base },
        kind: 0,
    })
}

pub fn take(market: u32, side: u8, amount: u64, quote: u64, base: u64) -> Action {
    Action::Take {
        market,
        mode: 0,
        side,
        amount,
        worst_price: Ratio { quote, base },
        at_least: 0,
    }
}

fn next_request() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(100);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub struct Query {
    pub request: u64,
    pub prepared: Prepared,
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(api::live::SCHEMA).expect("the published schema");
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

    pub fn request(&self, variables: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(variables).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}

/// The first place where the picture the plugin holds and a fresh read of
/// the same (the list, market 1 open, the person's part) part. One
/// comparison for the plugin's own stream test and for the join on a chain.
pub fn agrees(held: &Picture, fresh: &Picture) -> Result<(), String> {
    let (hb, fb) = (
        held.base.as_ref().ok_or("no list")?,
        fresh.base.as_ref().unwrap(),
    );
    if hb.max_levels != fb.max_levels {
        return Err("maxLevels".into());
    }
    if hb.markets.keys().ne(fb.markets.keys()) {
        return Err("which markets exist".into());
    }
    for (id, f) in &fb.markets {
        let h = &hb.markets[id];
        if (h.x, h.y, h.t, h.fx, h.fy) != (f.x, f.y, f.t, f.fx, f.fy) {
            return Err(format!(
                "the list: the pool of market {id}: {:?} != {:?}",
                (h.x, h.y, h.t, h.fx, h.fy),
                (f.x, f.y, f.t, f.fx, f.fy)
            ));
        }
        // The product the pool keeps is not in any event: the picture keeps
        // it by the rule (set where the shares change), a fresh read asks it.
        if h.k != f.k {
            return Err(format!(
                "the list: the kept product of market {id}: {} != {}",
                h.k, f.k
            ));
        }
        if (h.last, h.prev_close, h.day) != (f.last, f.prev_close, f.day) {
            return Err(format!(
                "the list: last, prevClose, day of market {id}: {:?} != {:?}",
                (h.last, h.prev_close, h.day),
                (f.last, f.prev_close, f.day)
            ));
        }
    }
    let (ho, fo) = (
        held.open.get(&1).ok_or("market 1 is not open")?,
        &fresh.open[&1],
    );
    let (h, f) = (&ho.market, &fo.market);
    if (h.x, h.y, h.t, h.fx, h.fy) != (f.x, f.y, f.t, f.fx, f.fy) {
        return Err("the open market's pool".into());
    }
    if h.k != f.k {
        return Err(format!(
            "the open market's kept product: {} != {}",
            h.k, f.k
        ));
    }
    if (h.last, h.prev_close, h.day) != (f.last, f.prev_close, f.day) {
        return Err(format!(
            "the open market's last, prevClose, day: {:?} != {:?}",
            (h.last, h.prev_close, h.day),
            (f.last, f.prev_close, f.day)
        ));
    }
    for side in 0..2 {
        if ho.sides[side] != fo.sides[side] {
            return Err(format!(
                "the book, side {side}: {:?} != {:?}",
                ho.sides[side], fo.sides[side]
            ));
        }
        if ho.best(side as u8) != [f.best_bid, f.best_ask][side] {
            return Err(format!("the best price of side {side}"));
        }
    }
    // Stage 2: the parts open, the clock, the parameters, the surcharge pots, the debts.
    if ho.two != fo.two {
        return Err(format!(
            "the open market's stage 2 rows: {:?} != {:?}",
            ho.two, fo.two
        ));
    }
    // The tape: the plugin holds the newest 500, the fresh read the newest 100.
    let newest: Vec<_> = ho.tape.values().rev().take(fo.tape.len()).rev().collect();
    if newest != fo.tape.values().collect::<Vec<_>>() {
        return Err(format!(
            "the tape: {} held, {} fresh",
            ho.tape.len(),
            fo.tape.len()
        ));
    }
    let (hm, fm) = (
        held.mine.as_ref().ok_or("no person's part")?,
        fresh.mine.as_ref().unwrap(),
    );
    if hm.unknown != 0 {
        return Err("an order arrived before its level's figures".into());
    }
    if hm.orders != fm.orders {
        let odd = fm
            .orders
            .iter()
            .find(|(id, o)| hm.orders.get(id) != Some(o))
            .map(|(id, o)| format!("{:?} != {o:?}", hm.orders.get(id)));
        let gone = hm.orders.keys().find(|id| !fm.orders.contains_key(id));
        return Err(format!(
            "the person's orders: {odd:?}; held and not there: {gone:?}"
        ));
    }
    if hm.by_market != fm.by_market {
        return Err("the index of the person's orders by market".into());
    }
    if hm.owes != fm.owes {
        return Err(format!(
            "what the person owes: {:?} != {:?}",
            hm.owes, fm.owes
        ));
    }
    if hm.ratio != fm.ratio {
        return Err(format!(
            "what a cover wrote on the person's group: {:?} != {:?}",
            hm.ratio, fm.ratio
        ));
    }
    if hm.behind != fm.behind {
        return Err(format!(
            "the covers the margin account has not handed over for: {:?} != {:?}",
            hm.behind, fm.behind
        ));
    }
    if !hm.stale.is_empty() {
        return Err(format!(
            "a loan was to be read again and was not: {:?}",
            hm.stale
        ));
    }
    // (The person's balances are no part of the picture: the wallet says them. A test holds them to the rows.)
    Ok(())
}
