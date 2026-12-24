//! THE RIG: the real chain (the token service, `ex`, `ex+1`, `ex+2`) and
//! the mock the plugin's own tests run on (`ex-mock-backends`, driven by the
//! model), kept IN STEP: the same tokens under the same numbers, the same
//! action applied to both, the same block numbers and times. And the host
//! of the exchange's client plugin, played over the REAL chain.
//!
//! What is held, at every block: the model and the service agree on whether
//! an action is done; the events the chain emitted are, byte for byte, the
//! ones the mock packs. What a test asks for: a query's answer from both
//! ([`Rig::both`], every difference kept in [`Rig::differences`]).
//!
//! ONE TRANSACTION A BLOCK. Every push is followed by [`Rig::roll`]: the
//! block is finished, its events are taken, the next block is opened. So
//! what the plugin reads is always as of a finished block (the open one is
//! empty), as on a node, and `Update.block`, `Stamped.block` and
//! `Applied.block` are that block's number.
//!
//! WHAT IS PLAYED, not real: the host itself (no supervisor, no broker
//! between modules, no signature: the tester pushes with the sender's name);
//! the wallet's plugin (`played::wallet_answer`: `request_payment` as the
//! real plugin answers another app's; the payment it adds is the real
//! `tokens.transfer`, in the same transaction as the plugin's own actions;
//! its live query's `heldBy`: the rows read from the REAL token service by
//! the query the wallet's plugin sends, [`Rig::held_of`], answered again at
//! the end of every block; its live query's `userBalances`: the person's
//! own balance read from the REAL token service by the query the wallet's
//! plugin reads one with, [`Rig::own_of`], the same; its live query's
//! `transfersWith`: a page of the person's own history read from the REAL
//! token service by the query the wallet's plugin sends, of which the
//! exchange's transfers are kept as the wallet keeps them,
//! [`Rig::with_of`], answered once); the device's tables (the runtime's
//! own `Store`).

use super::super::bench::*;
use super::super::driver::TEXTS;
use super::played::{self, Prepared, Query, Step, Wallet};
use ex_client_plugin::__dispatcher as plugin;
use ex_client_plugin::api::Receipt;
use ex_mock_backends::MockEx;
use ex_model as model;
use ex_model::ledger::{flags, terms, Token};
use psibase::services::tokens::{self, Address, Kind, Tag, Terms, TransferFlags};
use psibase::*;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use serde_json::Value;
use std::collections::BTreeMap;
use tokens_client_api::{AppTransfer, HeldByRow, OneBalance};

pub const VIEW: &str = "ex/view";
pub const ISSUER: &str = "mint1";

pub struct Rig {
    pub b: Bench,
    pub mock: MockEx,
    /// What the test says the plugin's NEXT transaction means, as the
    /// model's actions: the mock is given these, and the chain the bytes
    /// the plugin built. None: the mock is given what the harness unpacks
    /// from those bytes.
    pub meant: Option<Vec<model::Action>>,
    /// Every difference between an answer of the real query service and
    /// the mock's, by where it is: the first example of each.
    pub differences: BTreeMap<String, String>,
    /// The queries both refused: which, the service's words, the mock's.
    pub refusals: Vec<(String, String, String)>,
    // ---- the plugin's host
    pub store: Store,
    pub user: String,
    pub wallet: Wallet,
    subs: BTreeMap<u64, String>,
    pub subscribed: Vec<String>,
    pub reads: Vec<String>,
    /// The block each of those reads asked to be as of, at the least (0: it named none).
    pub reads_as_of: Vec<u32>,
    /// The plugin's reads that asked for a block the chain has not finished yet (`read_at`): held until it
    /// has, as by a client that asks the node for that block and is answered then. (The request, the
    /// block, the query's text.)
    late_reads: Vec<(u64, u32, String)>,
    pub applied: Vec<Vec<Step>>,
    pub refused: Vec<String>,
    txs: BTreeMap<u64, Vec<Step>>,
    next_tx: u64,
    sleepers: Vec<(u64, u64)>,
    pub slept: Vec<u32>,
    /// The words of every transaction sent under a permission given before (`submit_under`).
    pub under: Vec<String>,
    /// What the host's gate did not send, in its words.
    pub unsent: Vec<String>,
    pub other: Vec<String>,
    pub items: BTreeMap<u64, Vec<Live>>,
    replies: BTreeMap<u64, Envelope>,
    logins: BTreeMap<(String, AccountNumber), String>,
}

/// The token service's kind of a transfer that waits (`tokens_core::kind::WAITING`): no holding.
const WAITING_KIND: u64 = 1;
/// The token service's bit of a frozen row among its orders (`tokens_core::orders::FROZEN`).
const ORDER_FROZEN: u64 = 0x04;

/// The chain's address of a model's.
pub fn real(a: &model::Address) -> Address {
    Address {
        trustee: acct(&a.trustee),
        beneficiary: acct(&a.beneficiary),
        kind: Kind(a.kind),
        tag: Tag(a.tag),
    }
}

fn failure(kind: &str, text: &str) -> Vec<u8> {
    psio::to_pssz(&format!("{kind}: {text}"))
}

/// A value as it is compared: every integer its digits (a u64 is a number
/// or its decimal string, as the SDK writes it).
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => Value::String(n.to_string()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        other => other.clone(),
    }
}

/// Every place where two answers part, field by field: `out` gets the
/// path (list positions as `[]`) and what each side has there. The first
/// is the real service's; the second the mock's (or, where a test says so,
/// the plugin's own figure).
pub fn parted(path: &str, real: &Value, mock: &Value, out: &mut Vec<(String, String)>) {
    match (real, mock) {
        (Value::Object(r), Value::Object(m)) => {
            for (key, value) in r {
                match m.get(key) {
                    Some(other) => parted(&format!("{path}.{key}"), value, other, out),
                    None => out.push((
                        format!("{path}.{key}"),
                        format!("the service has {value}, the other has no such field"),
                    )),
                }
            }
            for (key, value) in m {
                if !r.contains_key(key) {
                    out.push((
                        format!("{path}.{key}"),
                        format!("the other has {value}, the service has no such field"),
                    ));
                }
            }
        }
        (Value::Array(r), Value::Array(m)) => {
            if r.len() != m.len() {
                out.push((
                    format!("{path}[]"),
                    format!(
                        "the service has {} rows, the other {}: {real} != {mock}",
                        r.len(),
                        m.len()
                    ),
                ));
                return;
            }
            for (a, b) in r.iter().zip(m) {
                parted(&format!("{path}[]"), a, b, out);
            }
        }
        _ => {
            if norm(real) != norm(mock) {
                out.push((
                    path.to_string(),
                    format!("the service says {real}, the other {mock}"),
                ));
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn next_request() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(100);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Rig {
    /// A chain with Tokens and Ex, and the mock at the same block and time.
    pub fn new(mut chain: Chain) -> Rig {
        chain.set_auto_block_start(false);
        let b = Bench::issued_by(chain, ISSUER);
        // (The mock's token service names no party it answers a pair's transfers for: as the chain's.)
        let mock = MockEx::new(model::Ledger::default());
        let mut rig = Rig {
            b,
            mock,
            meant: None,
            differences: BTreeMap::new(),
            refusals: Vec::new(),
            store: Store::default(),
            user: String::new(),
            wallet: played::Wallet::shown(),
            subs: BTreeMap::new(),
            subscribed: Vec::new(),
            reads: Vec::new(),
            reads_as_of: Vec::new(),
            late_reads: Vec::new(),
            applied: Vec::new(),
            refused: Vec::new(),
            txs: BTreeMap::new(),
            next_tx: 1,
            sleepers: Vec::new(),
            slept: Vec::new(),
            under: Vec::new(),
            unsent: Vec::new(),
            other: Vec::new(),
            items: BTreeMap::new(),
            replies: BTreeMap::new(),
            logins: BTreeMap::new(),
        };
        // The issuer's account was made in the block that is open: it ends,
        // and the mock's first block is the chain's next.
        rig.b.chain.finish_block();
        rig.b.chain.take_events();
        rig.b.chain.start_block();
        rig.mock.block = rig.b.block() - 1;
        rig.mock.next_block(rig.b.now());
        rig
    }

    // ------------------------------------------------------- the world

    pub fn person(&mut self, name: &str) -> AccountNumber {
        let account = self.b.account(name);
        self.roll();
        account
    }

    /// A listable token of the issuer, under the same number in both.
    pub fn token(&mut self, precision: u8) -> u32 {
        let id = self.b.token(precision, true);
        self.roll();
        self.mock
            .model
            .ledger
            .create(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: ISSUER.into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        id
    }

    /// `amount` in the person's own balance, in both.
    pub fn give(&mut self, who: &str, token: u32, amount: u64) {
        self.b.give(acct(who), token, amount).unwrap();
        self.roll();
        self.mock
            .model
            .ledger
            .issue(&model::Address::wallet(who), token, amount, terms::OWN)
            .unwrap();
    }

    /// The person's own deposit as its two steps, each a block: `ex.open`
    /// and the transfer.
    pub fn deposit(&mut self, who: &str, token: u32, amount: u64) {
        for action in [
            model::Action::Open { token },
            model::Action::TokensTransfer {
                token,
                from: model::Address::wallet(who),
                to: model::Address::spot(who),
                amount,
            },
        ] {
            if let Err(why) = self.act(who, &action) {
                panic!("the deposit of {amount} of token {token} by {who}: {action:?}: {why}");
            }
        }
    }

    /// The number of the last finished block: what a read is as of.
    pub fn head(&self) -> u32 {
        self.mock.block - 1
    }

    fn stamp(&self) -> Stamp {
        Stamp {
            number: self.head(),
            id: format!("{:08x}", self.head()),
        }
    }

    /// One of the model's actions as the chain's: pushed by `sender`.
    fn push_action(&mut self, sender: AccountNumber, action: &model::Action) -> Option<String> {
        use model::Action as A;
        let b = &mut self.b;
        let done = match action {
            A::Open { token } => b.open(sender, *token),
            A::CreateMarket {
                base,
                quote,
                base_amount,
                quote_amount,
                fee_ppm,
                base_name,
                quote_name,
            } => {
                // The model writes no name as the empty text.
                b.create_market_named(
                    sender,
                    *base,
                    *quote,
                    *base_amount,
                    *quote_amount,
                    *fee_ppm,
                    (!base_name.is_empty()).then_some(base_name.as_str()),
                    (!quote_name.is_empty()).then_some(quote_name.as_str()),
                )
            }
            A::EnterPool {
                market,
                base,
                quote,
                at_least,
            } => b.enter_pool(sender, *market, *base, *quote, *at_least),
            A::ExitPool {
                market,
                shares,
                at_least,
            } => b.exit_pool(
                sender,
                *market,
                *shares,
                crate::Pair {
                    base: at_least.base,
                    quote: at_least.quote,
                },
            ),
            A::PlaceLimit(o) => b.place_limit(
                sender,
                crate::OrderInput {
                    market: o.market,
                    mode: o.mode,
                    side: o.side,
                    amount: o.amount,
                    limit: ratio(o.limit.quote, o.limit.base),
                    kind: o.kind,
                },
            ),
            A::Cancel { order } => b.cancel(sender, *order),
            A::CancelAll { market } => b.cancel_all(sender, *market),
            A::Claim { order } => b.claim(sender, *order),
            A::Take {
                market,
                mode,
                side,
                amount,
                worst_price,
                at_least,
            } => b.take(
                sender,
                *market,
                *mode,
                *side,
                *amount,
                ratio(worst_price.quote, worst_price.base),
                *at_least,
            ),
            A::SetMaxLevels { n } => b.set_max_levels(sender, *n),
            A::SetMinTake { n } => b.set_min_take(sender, *n),
            A::TokensTransfer {
                token,
                from,
                to,
                amount,
            } => return b.transfer(sender, *token, real(from), real(to), *amount),
            A::Two(model::stage2::Action2::SetOpen { bits }) => b.set_open(sender, *bits),
            A::Two(model::stage2::Action2::Poke { market }) => b.poke(sender, *market),
            A::Two(model::stage2::Action2::SetParams { market, params }) => {
                b.set_params(sender, *market, crate::MarginParams::of(params))
            }
            other => panic!("the rig does not play {other:?}"),
        };
        done.refused
    }

    /// Holds the model's word and the service's of one action against each
    /// other: both did it, or both refused (in `ex`'s own words, the same).
    fn agreed(
        what: &dyn std::fmt::Debug,
        said: Result<(), String>,
        refused: Option<String>,
    ) -> Result<(), String> {
        match (said, refused) {
            (Ok(()), None) => Ok(()),
            (Err(model), Some(service)) => {
                assert!(
                    !TEXTS.contains(&model.as_str()) || model == service,
                    "{what:?}: the model refuses with {model:?}, the service with {service:?}"
                );
                Err(service)
            }
            (Ok(()), Some(service)) => {
                panic!("{what:?}: the model does it, the service refuses: {service}")
            }
            (Err(model), None) => {
                panic!("{what:?}: the service does it, the model refuses: {model}")
            }
        }
    }

    /// Somebody's action, in both; then the block ends.
    pub fn act(&mut self, who: &str, action: &model::Action) -> Result<model::Outcome, String> {
        let done = self.act_open(who, action);
        self.roll();
        done
    }

    /// The same, and THE BLOCK STAYS OPEN: what is asked next is asked in the action's own block.
    pub fn act_open(
        &mut self,
        who: &str,
        action: &model::Action,
    ) -> Result<model::Outcome, String> {
        let said = self.mock.act(who, action);
        let refused = self.push_action(acct(who), action);
        let done = Rig::agreed(
            &(who, action),
            said.as_ref().map(|_| ()).map_err(String::clone),
            refused,
        );
        done.and(said)
    }

    /// The open block ends and the next opens a second later.
    pub fn roll(&mut self) {
        self.roll_after(1);
    }

    /// The open block ends: its events must be the mock's, byte for byte;
    /// the next opens `seconds` later; every subscription is sent the
    /// events its reader may read, and the plugin comes to rest.
    pub fn roll_after(&mut self, seconds: u32) {
        let time = self.ends(seconds);
        self.serve(None);
        // The device's clock goes to the new block's time: every sleep the plugin asked for is answered at
        // its own time on the way, and what the plugin asks for then is served before the clock goes on.
        let until = time as u64 * 1000;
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

    fn roll_quiet(&mut self, seconds: u32) {
        let time = self.ends(seconds);
        broker::set_now(time as u64 * 1000);
    }

    /// The open block ends and the next opens `seconds` later: its time. (The device's clock is the caller's.)
    fn ends(&mut self, seconds: u32) -> u32 {
        let block = self.mock.block;
        assert_eq!(
            self.b.block(),
            block,
            "the chain's open block and the mock's"
        );
        self.b.chain.finish_block();
        let emitted = self.b.chain.take_events();
        let ours: Vec<&EmittedEvent> = emitted
            .iter()
            .filter(|e| e.service == EX && e.kind == 0)
            .collect();
        // THE EVENTS, BYTE FOR BYTE: audience and body as the node holds them.
        let said = &self
            .mock
            .blocks
            .last()
            .expect("the mock's open block")
            .events;
        let packed: Vec<Vec<u8>> = said.iter().map(ex_mock_backends::ex::packed).collect();
        // (Stage 1's alone first, 0 to 6, against the list the mock's index reads: where
        // these differ the cause is stage 1's, and it is said as that. Event 7 is a forced
        // cover's no-chase row, not stage 1's: it is held with all the rest below.)
        let stage1: Vec<&&EmittedEvent> = ours
            .iter()
            .filter(|e| {
                event_wire::unpack(&e.event)
                    .and_then(|(_, body)| event_wire::unpack_body(body))
                    .is_some_and(|(_, index, _)| index < crate::ui::CHASE_CHANGED)
            })
            .collect();
        if packed.len() != stage1.len() || packed.iter().zip(&stage1).any(|(p, e)| *p != e.event) {
            let theirs: Vec<String> = stage1.iter().map(|e| hex(&e.event)).collect();
            let mine: Vec<String> = said
                .iter()
                .zip(&packed)
                .map(|(e, p)| format!("{e:?} = {}", hex(p)))
                .collect();
            panic!("block {block}: the chain's events are not the model's.\nthe chain: {theirs:#?}\nthe model: {mine:#?}");
        }
        // ALL THAT THE BLOCK SENT, BYTE FOR BYTE: the protections', the margin's and the forced covers'
        // events among stage 1's, each action's in the fixed order of one action, as the mock sends them
        // to the plugin's own tests (`Block::sent`). (The exit queue's two, 12 and 14, neither sends.)
        let sent: Vec<Vec<u8>> = self
            .mock
            .blocks
            .last()
            .expect("the mock's open block")
            .sent
            .iter()
            .filter_map(ex_mock_backends::ex::packed_sent)
            .collect();
        if sent.len() != ours.len() || sent.iter().zip(&ours).any(|(p, e)| *p != e.event) {
            let number = |packed: &[u8]| {
                event_wire::unpack(packed)
                    .and_then(|(_, body)| event_wire::unpack_body(body))
                    .map(|(_, index, _)| index)
            };
            let theirs: Vec<String> = ours
                .iter()
                .map(|e| format!("{:?} = {}", number(&e.event), hex(&e.event)))
                .collect();
            let mine: Vec<String> = sent
                .iter()
                .map(|p| format!("{:?} = {}", number(p), hex(p)))
                .collect();
            panic!("block {block}: what the chain sent is not what the mock sends.\nthe chain: {theirs:#?}\nthe mock: {mine:#?}");
        }
        assert!(
            ours.iter().all(|e| e.blockNum == block),
            "an event of another block than {block}"
        );
        let time = self.mock.time + seconds;
        self.b.chain.start_block_at(BlockTime::from_ticks(time));
        assert_eq!(self.b.now(), time, "the chain's time and the mock's");
        // (Before a jump in time the tester puts in a block of its own.)
        let open = self.b.block();
        while self.mock.block + 1 < open {
            self.mock.next_block(time - 1);
        }
        self.mock.next_block(time);
        self.mock.blocks.retain(|b| b.number + 8 > open);
        let reader = (!self.user.is_empty()).then(|| acct(&self.user).value);
        let bodies: Vec<Vec<u8>> = ours
            .iter()
            .filter_map(|e| {
                let (audience, body) = event_wire::unpack(&e.event)?;
                audience.includes(reader).then(|| body.to_vec())
            })
            .collect();
        for id in self.subs.keys() {
            broker::reply(
                plugin,
                *id,
                NEXT,
                psio::to_pssz(&Update {
                    block,
                    answer: None,
                    events: bodies.clone(),
                }),
            );
        }
        self.wallet_lives_again();
        // The block a read of the plugin's waited for is finished: the chain is asked now.
        let head = self.head();
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.late_reads)
            .into_iter()
            .partition(|(_, at_least, _)| *at_least <= head);
        self.late_reads = later;
        for (id, _, text) in now {
            let (method, body) = self.answer_read(&text);
            broker::reply(plugin, id, method, body);
        }
        time
    }

    /// A read of the plugin's, answered by the chain as it is now: as of the last finished block.
    fn answer_read(&mut self, text: &str) -> (&'static str, Vec<u8>) {
        let (status, body) = self.asked(self.reader().as_deref(), text);
        match status {
            200 => (
                OK,
                psio::to_pssz(&Stamped {
                    body: body.into_bytes(),
                    block: Some(self.stamp()),
                }),
            ),
            _ => (ERROR, played::refused_query(status, body.as_bytes())),
        }
    }

    /// How many of the plugin's reads wait for a block the chain has not finished yet.
    pub fn reads_waiting(&self) -> usize {
        self.late_reads.len()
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

    // ------------------------------------------------------ the queries

    fn login(&mut self, user: &str) -> String {
        self.login_at(user, EX)
    }

    /// The person's session with one service's host.
    fn login_at(&mut self, user: &str, service: AccountNumber) -> String {
        let key = (user.to_string(), service);
        if let Some(token) = self.logins.get(&key) {
            return token.clone();
        }
        let token = self
            .b
            .chain
            .login(acct(user), service)
            .unwrap_or_else(|e| panic!("login of {user} at {service}: {e}"));
        self.logins.insert(key, token.clone());
        token
    }

    // ------------------------------------------------ the wallet's rows

    /// WHAT `ex` HOLDS FOR `user` OF ONE TOKEN, AS THE WALLET'S PLUGIN SAYS
    /// IT (`heldBy`): read from the REAL token service by the query the
    /// wallet's plugin sends for it (`Tokens/plugin/src/logic.rs`,
    /// `mine_within_query`: the person's list within one token and ONE
    /// trustee, with the person's session at the token service's host), and
    /// made the wallet's rows as its `held_by` makes them
    /// (`Tokens/client-plugin/src/plugin.rs`): the asking app the trustee,
    /// the person the beneficiary, no row that waits (kind 1), the amount
    /// in the token's places. (`changed` is the wallet's own memory of what
    /// it heard since it started: not played, and not asked.)
    pub fn held_of(&mut self, user: &str, token: u32) -> Vec<HeldByRow> {
        let text = format!(
            "query {{ mine(user: \"{user}\", tokenId: {token}, trustee: \"ex\", first: 100) \
             {{ edges {{ node {{ tokenId trustee beneficiary kind tag amount terms orders token {{ id precision }} }} }} pageInfo {{ hasNextPage }} }} headBlock }}"
        );
        let session = self.login_at(user, TOKENS);
        let reply = self
            .b
            .chain
            .post_auth(TOKENS, "/graphql", HttpBody::graphql(&text), &session)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        let said: Value =
            serde_json::from_slice(&reply.body).unwrap_or_else(|e| panic!("{text}: not JSON: {e}"));
        let list = &said["data"]["mine"];
        let edges = list["edges"]
            .as_array()
            .unwrap_or_else(|| panic!("{text}: the token service says {said}"));
        assert_eq!(
            list["pageInfo"]["hasNextPage"], false,
            "more rows of one token than a page: {said}"
        );
        let digits = |v: &Value| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or_else(|| panic!("a number: {v} in {said}"))
        };
        // (An account is its NUMBER: the token service writes one as the text of its number, which for a
        // hashed name is not the spelling the person is named by here.)
        let account = |v: &Value| v.as_str().map(acct);
        edges
            .iter()
            .map(|edge| &edge["node"])
            .filter(|row| {
                row["tokenId"] == token
                    && account(&row["trustee"]) == Some(EX)
                    && account(&row["beneficiary"]) == Some(acct(user))
                    && digits(&row["kind"]) != WAITING_KIND
            })
            .map(|row| HeldByRow {
                token_id: token,
                kind: digits(&row["kind"]) as u8,
                tag: digits(&row["tag"]),
                // (As `tokens_core::decimal::format` writes it.)
                amount: ex_mock_backends::tokens::decimal(
                    digits(&row["amount"]),
                    digits(&row["token"]["precision"]) as u8,
                ),
                terms: digits(&row["terms"]) as u8,
                frozen: digits(&row["orders"]) & ORDER_FROZEN != 0,
                changed: None,
            })
            .collect()
    }

    /// THE PERSON'S OWN BALANCE of `token`, read from the REAL token service
    /// with the person's session, by the query the wallet's plugin reads
    /// one balance with (`Tokens/plugin/src/logic.rs`, `balance_query`: the
    /// address whose trustee and beneficiary are the person, kind 0, no
    /// tag), as the wallet says it to an app (`OneBalance`: nothing where
    /// the person has no record of the token). None: no such token.
    pub fn own_of(&mut self, user: &str, token: u32) -> Option<OneBalance> {
        let text = format!("query {{ address(tokenId: {token}, trustee: \"{user}\", beneficiary: \"{user}\", kind: 0, tag: \"0\") {{ amount }} token(tokenId: {token}) {{ precision }} }}");
        let session = self.login_at(user, TOKENS);
        let reply = self
            .b
            .chain
            .post_auth(TOKENS, "/graphql", HttpBody::graphql(&text), &session)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        let said: Value =
            serde_json::from_slice(&reply.body).unwrap_or_else(|e| panic!("{text}: not JSON: {e}"));
        let digits = |v: &Value| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        };
        let precision = digits(&said["data"]["token"]["precision"])?;
        let units = match &said["data"]["address"] {
            Value::Null => 0,
            row => digits(&row["amount"])
                .unwrap_or_else(|| panic!("{text}: the token service says {said}")),
        };
        Some(OneBalance {
            units,
            text: ex_mock_backends::tokens::decimal(units, precision as u8),
            // (Nothing waits for the person to accept in the join's plays.)
            waiting: Some(0),
            waiting_text: Some("0".to_string()),
        })
    }

    /// A PAGE OF THE PERSON'S TRANSFERS WITH THE EXCHANGE, read from the REAL token service with the person's
    /// session by the query the wallet's plugin sends (`Tokens/plugin/src/logic.rs`, `app_history_query`: the
    /// person's own history, `first` entries after the entry `after`), and made the wallet's page as its
    /// `transfers_with` makes it (`Tokens/client-plugin/src/plugin.rs`; `logic.rs`, `with_app`): of the
    /// entries read, the transfers in which the exchange is a party of either address (by NUMBER), newest
    /// first, each as the log holds it, its accounts as the token service writes them. Older entries remain
    /// where the service says a page comes before this one; the page then goes on from the last entry the
    /// service READ. (`amount`, the units as decimal text, needs the token's places, which the wallet reads
    /// besides: the exchange's plugin does not select it and it is left empty here.)
    pub fn with_of(&mut self, user: &str, first: u32, after: Option<u64>) -> played::WithPage {
        let mut args = format!("user: \"{user}\", last: {}", first.clamp(1, 100));
        if let Some(after) = after {
            args += &format!(", before: \"{after}\"");
        }
        let text = format!(
            "query {{ history({args}) {{ edges {{ cursor node {{ seq transfer {{ time tokenId from to amount flags memo by data waited {{ memo }} }} }} }} \
             pageInfo {{ hasPreviousPage endCursor }} }} headBlock }}"
        );
        let session = self.login_at(user, TOKENS);
        let reply = self
            .b
            .chain
            .post_auth(TOKENS, "/graphql", HttpBody::graphql(&text), &session)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        let said: Value =
            serde_json::from_slice(&reply.body).unwrap_or_else(|e| panic!("{text}: not JSON: {e}"));
        let list = &said["data"]["history"];
        let edges = list["edges"]
            .as_array()
            .unwrap_or_else(|| panic!("{text}: the token service says {said}"));
        let digits = |v: &Value| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or_else(|| panic!("a number: {v} in {said}"))
        };
        let words = |v: &Value| {
            v.as_str()
                .unwrap_or_else(|| panic!("a text: {v} in {said}"))
                .to_string()
        };
        let place = |v: &Value| tokens_client_api::Address {
            trustee: words(&v["trustee"]),
            beneficiary: words(&v["beneficiary"]),
            kind: digits(&v["kind"]) as u8,
            tag: digits(&v["tag"]),
            name: String::new(),
        };
        let with_ex =
            |a: &tokens_client_api::Address| acct(&a.trustee) == EX || acct(&a.beneficiary) == EX;
        // (A transfer's data in an answer written as text: the list of its bytes' numbers, `[]` for none,
        // as the token service's text answer writes bytes.)
        let bytes = |v: &Value| -> Vec<u8> {
            v.as_array()
                .unwrap_or_else(|| panic!("a transfer's data, a list of bytes: {v} in {said}"))
                .iter()
                .map(|byte| digits(byte) as u8)
                .collect()
        };
        let rows: Vec<AppTransfer> = edges
            .iter()
            // (An entry that is no movement of funds, a token's change or a sweep, has no transfer.)
            .filter(|edge| !edge["node"]["transfer"].is_null())
            .map(|edge| {
                let (seq, t) = (digits(&edge["cursor"]), &edge["node"]["transfer"]);
                AppTransfer {
                    seq,
                    time: (seq >> 32) as u32,
                    token_id: digits(&t["tokenId"]) as u32,
                    from: place(&t["from"]),
                    to: place(&t["to"]),
                    units: digits(&t["amount"]),
                    amount: String::new(),
                    // (An answer may leave the flags out where none is set.)
                    flags: t["flags"].as_u64().unwrap_or(0) as u8,
                    by: words(&t["by"]),
                    memo: words(&t["memo"]),
                    data: bytes(&t["data"]),
                    sent_memo: String::new(),
                }
            })
            .filter(|t| with_ex(&t.from) || with_ex(&t.to))
            .collect();
        let more = list["pageInfo"]["hasPreviousPage"] == true;
        let end = match more {
            true => Some(digits(&list["pageInfo"]["endCursor"])),
            false => rows.last().map(|t| t.seq),
        };
        played::WithPage { rows, end, more }
    }

    /// What the wallet's plugin answers a live query of `userBalances` now (the person let the exchange read).
    fn own_answer(&mut self, query: &[u8]) -> Vec<u8> {
        let user = self.user.clone();
        let tokens = played::wallet_own_tokens(query).expect("a query of userBalances");
        let own: BTreeMap<u32, OneBalance> = tokens
            .into_iter()
            .filter_map(|token| self.own_of(&user, token).map(|one| (token, one)))
            .collect();
        let own = if self.wallet.read == Some(true) {
            Ok(own)
        } else {
            Err(played::NOT_GRANTED.to_string())
        };
        played::wallet_own_answer(query, !user.is_empty(), Some(own))
    }

    /// What the wallet's plugin answers a live query of `heldBy` now.
    fn held_answer(&mut self, query: &[u8]) -> Vec<u8> {
        let user = self.user.clone();
        let rows: BTreeMap<u32, Vec<HeldByRow>> = played::wallet_live_tokens(query)
            .into_iter()
            .map(|token| (token, self.held_of(&user, token)))
            .collect();
        // (Where the wallet cannot say the rows, `fail_held`, it says so in its words: issue 3015.)
        let rows = match &self.wallet.fail_held {
            Some(words) => Err(words.clone()),
            None => Ok(rows),
        };
        played::wallet_live_answer(query, !user.is_empty(), Some(rows))
    }

    /// A live query on the wallet's plugin, as the real one serves it: its
    /// first answer comes before the wallet has read (the field null), the
    /// next when it has.
    fn wallet_live(&mut self, id: u64, body: &[u8]) {
        let (query,): (Vec<u8>,) = psio::from_pssz(body).unwrap();
        self.wallet.calls.push("live".into());
        let block = self.head();
        let said = |answer: Vec<u8>| {
            psio::to_pssz(&Live {
                block,
                pending: false,
                followed: true,
                answer,
            })
        };
        if let Some((_, first, after)) = played::wallet_with_asked(&query) {
            // `transfersWith`: not read yet, then the page as the token service has it now. (The exchange's
            // plugin takes the first page said and lets go of the query: nothing is answered again here.)
            self.wallet.with_opened.push(after);
            let user = self.user.clone();
            broker::reply(
                plugin,
                id,
                NEXT,
                said(played::wallet_with_answer(&query, !user.is_empty(), None)),
            );
            let page = match user.is_empty() {
                true => Err("not-signed-in".to_string()),
                false => Ok(self.with_of(&user, first, after)),
            };
            let answer = played::wallet_with_answer(&query, !user.is_empty(), Some(page));
            broker::reply(plugin, id, NEXT, said(answer.clone()));
            self.wallet.with_lives.insert(id, (query, answer));
            return;
        }
        match played::wallet_own_tokens(&query) {
            Some(tokens) => {
                self.wallet.own_opened.push(tokens);
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    said(played::wallet_own_answer(
                        &query,
                        !self.user.is_empty(),
                        None,
                    )),
                );
                let answer = self.own_answer(&query);
                broker::reply(plugin, id, NEXT, said(answer.clone()));
                self.wallet.own_lives.insert(id, (query, answer));
            }
            None => {
                self.wallet.opened.push(played::wallet_live_tokens(&query));
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    said(played::wallet_live_answer(
                        &query,
                        !self.user.is_empty(),
                        None,
                    )),
                );
                let answer = self.held_answer(&query);
                broker::reply(plugin, id, NEXT, said(answer.clone()));
                self.wallet.lives.insert(id, (query, answer));
            }
        }
    }

    /// A block ended: the wallet's plugin heard the token service's events
    /// of it, and each live query whose answer is another now is answered
    /// again.
    fn wallet_lives_again(&mut self) {
        let block = self.head();
        let ids: Vec<u64> = self.wallet.lives.keys().copied().collect();
        for id in ids {
            let query = self.wallet.lives[&id].0.clone();
            let answer = self.held_answer(&query);
            if answer != self.wallet.lives[&id].1 {
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    psio::to_pssz(&Live {
                        block,
                        pending: false,
                        followed: true,
                        answer: answer.clone(),
                    }),
                );
                self.wallet.lives.get_mut(&id).unwrap().1 = answer;
            }
        }
        let ids: Vec<u64> = self.wallet.own_lives.keys().copied().collect();
        for id in ids {
            let query = self.wallet.own_lives[&id].0.clone();
            let answer = self.own_answer(&query);
            if answer != self.wallet.own_lives[&id].1 {
                broker::reply(
                    plugin,
                    id,
                    NEXT,
                    psio::to_pssz(&Live {
                        block,
                        pending: false,
                        followed: true,
                        answer: answer.clone(),
                    }),
                );
                self.wallet.own_lives.get_mut(&id).unwrap().1 = answer;
            }
        }
    }

    /// A query of the REAL `ex+1`, as a host sends the plugin's: the text
    /// POSTed to `ex`'s host with `reader`'s session (none: nobody is
    /// signed in). The response's body.
    pub fn ask(&mut self, reader: Option<&str>, text: &str) -> String {
        self.asked(reader, text).1
    }

    /// The same with the answer's status (200, or the node's 500 where a
    /// service the query called refused).
    pub fn asked(&mut self, reader: Option<&str>, text: &str) -> (u16, String) {
        let token = reader.map(|user| self.login(user)).unwrap_or_default();
        let reply = self
            .b
            .chain
            .post_auth(EX, "/graphql", HttpBody::graphql(text), &token)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        (
            reply.status,
            String::from_utf8(reply.body.to_vec()).expect("an answer in UTF-8"),
        )
    }

    /// The same query of the real service and of the mock: both responses'
    /// bodies. Every place their `data` parts is kept in `differences`; a
    /// query one answers and the other refuses is a difference too; one
    /// both refuse is kept in `refusals` with each one's words.
    pub fn both(&mut self, what: &str, reader: Option<&str>, text: &str) -> (String, String) {
        let (real_body, mock_body) = (self.ask(reader, text), self.mock.answer(reader, text));
        let real: Value = serde_json::from_str(&real_body)
            .unwrap_or_else(|e| panic!("{text}: not JSON: {e}: {real_body}"));
        let mock: Value = serde_json::from_str(&mock_body).unwrap();
        // A refusal: the query's own (`errors`), or the node's word that a service ended the request
        // (`cause`, `text`: what another service the query called refused it with).
        let refused = |v: &Value| match v.get("cause") {
            Some(_) => Some(v["text"].as_str().unwrap_or("").to_string()),
            None => v
                .get("errors")
                .and_then(Value::as_array)
                .and_then(|e| e.first())
                .map(|e| e["message"].as_str().unwrap_or("").to_string()),
        };
        match (refused(&real), refused(&mock)) {
            (None, None) => {
                let mut out = Vec::new();
                parted(what, &real["data"], &mock["data"], &mut out);
                for (path, how) in out {
                    self.differences
                        .entry(path)
                        .or_insert_with(|| format!("block {}: {how}", self.mock.block));
                }
            }
            (Some(service), Some(mock)) => self.refusals.push((what.to_string(), service, mock)),
            (r, m) => {
                let said: String = real_body.chars().take(300).collect();
                self.differences
                    .entry(format!("{what}: answered or refused"))
                    .or_insert_with(|| {
                        format!(
                            "block {}: the service: {r:?} ({said}); the mock: {m:?}; {text}",
                            self.mock.block
                        )
                    });
            }
        }
        (real_body, mock_body)
    }

    // ----------------------------------------------- the plugin's host

    /// The module as new, for `user`, over the same device and chain.
    pub fn sign_in(&mut self, user: &str) {
        broker::reset();
        ex_client_plugin::start_again_for_tests();
        broker::set_now(self.mock.time as u64 * 1000);
        self.subs.clear();
        self.sleepers.clear();
        self.late_reads.clear();
        self.txs.clear();
        self.items.clear();
        self.replies.clear();
        self.wallet.lives.clear();
        self.wallet.own_lives.clear();
        self.wallet.with_lives.clear();
        self.user = user.to_string();
        broker::login(plugin, user, "ex", "c0ffee");
        self.serve(None);
    }

    fn reader(&self) -> Option<String> {
        (!self.user.is_empty()).then(|| self.user.clone())
    }

    /// The plugin's transaction on the chain as ONE transaction of the
    /// person's (its own actions with the bytes it built; the wallet's
    /// payment as the real `tokens.transfer`), and in the model.
    fn push_both(&mut self, steps: &[Step]) -> Result<(), String> {
        let user = self.user.clone();
        let before = self.mock.clone();
        let said: Result<(), String> = match self.meant.take() {
            Some(actions) => actions
                .iter()
                .try_for_each(|a| self.mock.act(&user, a).map(|_| ())),
            None => steps.iter().try_for_each(|step| match step {
                Step::Pay {
                    token,
                    from,
                    to,
                    amount,
                    memo,
                } => self.mock.transfer(&user, *token, from, to, *amount, memo),
                Step::Ex(method, data) => played::model_action(method, data)
                    .and_then(|action| self.mock.act(&user, &action).map(|_| ())),
            }),
        };
        if said.is_err() {
            self.mock = before;
        }
        let sender = acct(&user);
        let actions: Vec<Action> = steps
            .iter()
            .map(|step| match step {
                Step::Ex(method, data) => Action {
                    sender,
                    service: EX,
                    method: MethodNumber::from(method.as_str()),
                    rawData: data.clone().into(),
                },
                Step::Pay {
                    token,
                    from,
                    to,
                    amount,
                    memo: text,
                } => tokens::Wrapper::pack_from(sender).transfer(
                    *token,
                    real(from),
                    real(to),
                    (*amount).into(),
                    memo(text),
                    vec![],
                    TransferFlags(0),
                    Terms(0),
                ),
            })
            .collect();
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        self.b.chain.fill_tapos(&mut trx, 2);
        let trace = self.b.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        Rig::agreed(&(user, steps), said, refusal(&trace))
    }

    fn submit(&mut self, id: u64, steps: Vec<Step>) {
        let block = self.mock.block;
        match self.push_both(&steps) {
            Ok(()) => {
                self.applied.push(steps);
                let done = Applied {
                    id: format!("{:04x}", self.applied.len()),
                    block: Some(Stamp {
                        number: block,
                        id: format!("{block:08x}"),
                    }),
                };
                broker::reply(plugin, id, OK, psio::to_pssz(&done));
                // The block it is in ends: its events follow.
                self.roll_quiet(1);
            }
            Err(why) => {
                self.refused.push(why.clone());
                broker::reply(plugin, id, ERROR, failure("chain", &why));
            }
        }
    }

    pub fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..4000 {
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
                    let (method, body) = played::wallet_answer(
                        &mut self.wallet,
                        &self.mock,
                        &self.user,
                        &mut self.txs,
                        &envelope,
                    );
                    broker::reply(plugin, id, method, body);
                    continue;
                }
                if envelope.to == HOST && envelope.method == CANCEL {
                    let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                    self.wallet.lives.remove(&gone);
                    self.wallet.own_lives.remove(&gone);
                    self.wallet.with_lives.remove(&gone);
                    self.subs.remove(&gone);
                    self.sleepers.retain(|(_, id)| *id != gone);
                    continue;
                }
                if envelope.to != HOST || id == 0 {
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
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
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        let text = String::from_utf8(a.request.body).unwrap();
                        self.subscribed.push(text.clone());
                        // ONE SUBSCRIPTION A SERVICE, as both real hosts keep it: the older one is over.
                        for (old, _) in std::mem::take(&mut self.subs) {
                            broker::reply(plugin, old, ERROR, failure("host", played::REPLACED));
                        }
                        let (status, answer) = self.asked(self.reader().as_deref(), &text);
                        if status != 200 {
                            broker::reply(
                                plugin,
                                id,
                                ERROR,
                                played::refused_query(status, answer.as_bytes()),
                            );
                            continue;
                        }
                        let answer = answer.into_bytes();
                        broker::reply(
                            plugin,
                            id,
                            NEXT,
                            psio::to_pssz(&Update {
                                block: self.head(),
                                answer: Some(answer),
                                events: Vec::new(),
                            }),
                        );
                        self.subs.insert(id, text);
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
                        self.reads_as_of.push(at_least);
                        // A READ AS OF A BLOCK THE CHAIN HAS NOT FINISHED waits for it (`ends`).
                        if at_least > self.head() {
                            self.late_reads.push((id, at_least, text));
                            continue;
                        }
                        self.answer_read(&text)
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
                        // THE TERMINAL'S OWN GATE (rust/clpsi/src/driver.rs) on a transaction no view's
                        // call accounts for: `submit` would have to ask and nobody is there;
                        // `submit_under` is signed on the plugin's word.
                        if envelope.on_behalf_of.is_none() && envelope.method == "submit" {
                            let text = "no-terminal: a transaction that crosses apps needs your approval, and nobody is here to be asked";
                            self.unsent.push(text.to_string());
                            broker::reply(plugin, id, ERROR, failure("needs-user", text));
                            continue;
                        }
                        self.submit(
                            id,
                            actions
                                .into_iter()
                                .map(|action| Step::Ex(action.method, action.data))
                                .collect(),
                        );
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
                        self.submit(id, steps);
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
                        // (Both real hosts answer a sleep after a minute at the most, whatever was asked.)
                        self.sleepers.push((
                            psibase_client_plugin::now_ms() + a.ms.min(60_000) as u64,
                            id,
                        ));
                        continue;
                    }
                    other => {
                        self.other.push(other.to_string());
                        (OK, Vec::new())
                    }
                };
                broker::reply(plugin, id, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    // -------------------------------------------------------- the view

    pub fn send(&mut self, method: &str, body: Vec<u8>) -> u64 {
        let request = next_request();
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: VIEW.to_string(),
                origin: Some("ex".to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        self.serve(None);
        request
    }

    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let request = self.send(method, body);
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

    /// An intent of the exchange's own view: its receipt.
    pub fn intent(&mut self, method: &str, body: Vec<u8>) -> Receipt {
        psio::from_pssz(
            &self
                .view(method, body)
                .unwrap_or_else(|e| panic!("{method}: {e}")),
        )
        .unwrap()
    }

    /// A view's own prepared request, opened as a live query: its number.
    pub fn watch(&mut self, request: Vec<u8>) -> u64 {
        self.send("live", psio::to_pssz(&(request,)))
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

    /// The view opens a live query (prepared against the published schema).
    pub fn open(&mut self, text: &str, variables: &str) -> Query {
        let prepared = Prepared::new(text);
        let request = self.send("live", psio::to_pssz(&(prepared.request(variables),)));
        Query { request, prepared }
    }

    /// The newest answer of a live query since last asked: the whole
    /// response (`data`, and `errors` where a field failed).
    pub fn latest(&mut self, query: &Query) -> Value {
        self.serve(None);
        let items = self.items.remove(&query.request).unwrap_or_default();
        query
            .prepared
            .read(&items.last().expect("an answer").answer)
    }

    /// The newest answer of a live query, left where it is: none yet: null.
    pub fn newest(&mut self, query: &Query) -> Value {
        self.serve(None);
        self.items
            .get(&query.request)
            .and_then(|items| items.last())
            .map_or(Value::Null, |item| query.prepared.read(&item.answer))
    }

    /// What a query the view opens now is answered with, once everything
    /// it wants is held; it is closed again.
    pub fn now(&mut self, text: &str, variables: &str) -> Value {
        let query = self.open(text, variables);
        let answer = self.latest(&query);
        self.unwatch(query.request);
        answer
    }

    pub fn reads_taken(&mut self) -> Vec<String> {
        self.reads_as_of.clear();
        std::mem::take(&mut self.reads)
    }

    /// The same, each with the block it asked to be as of (0: none).
    pub fn reads_taken_as_of(&mut self) -> Vec<(String, u32)> {
        let blocks = std::mem::take(&mut self.reads_as_of);
        std::mem::take(&mut self.reads)
            .into_iter()
            .zip(blocks)
            .collect()
    }

    pub fn subscribed_taken(&mut self) -> Vec<String> {
        std::mem::take(&mut self.subscribed)
    }
}
