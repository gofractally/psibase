//! The Bitcoin app's live schema: what its own page reads of the bridge,
//! as queries that are answered again when their answer changes
//! (gofractally/psibase#2583).
//!
//! A view prepares its queries against the schema this module's [`Root`]
//! publishes (`api/schema.bin`; the same as text, with every field's
//! description, is `api/schema.graphql`), opens each with `live`, and is
//! handed the first answer at once and the next whenever what the query
//! selects changed. It keeps no event handler, no timer, and never decides
//! when to read again.
//!
//! HOW AN ANSWER IS MADE. A resolver never waits and asks nobody. Each
//! field is answered from a read of the bridge's own query service: the
//! resolver NOTES the read it needs ([`Need`]) and answers null for the
//! moment; [`evaluate`] makes the noted reads and runs the query once more
//! over what they answered, until nothing is missing: an answer is given
//! whole. What was read is kept FOR EVERY OPEN QUERY (one read however
//! many views show it), with the block it was read at.
//!
//! WHEN IT IS MADE AGAIN, AND WHAT IS READ FOR IT. Nothing is read because
//! time passed. What says that something changed is THE BRIDGE'S UI EVENTS
//! (`btcbridge::ui::BridgeUi`), which the plugin follows for a signed-in
//! account, each put into what is kept WITH NO READ ([`took`]):
//! - `Address` (to the account alone): its new deposit address, first
//!   among its addresses.
//! - `Credited` (to the account alone): the Bitcoin output is credited
//!   from here on.
//! - `Request` (to the account alone): its withdrawal as it is now, whole
//!   (asked, in a batch, set aside); one that is paid or cancelled leaves
//!   the list.
//! - `Signed` (to the accounts a batch pays): the batch's Bitcoin
//!   transaction (its id) and how many signatures it has. The transaction
//!   itself, whole once two have signed, is too large to be said: a view
//!   that selects it (`payout`) has it read, and read again at this word.
//! - `Terms` (to everybody): the bridge's own figures, and whether it is
//!   stopped.
//! An event of a block that what is kept was read at or after says
//! nothing new, and is dropped.
//!
//! WHAT THE BRIDGE HOLDS FOR THE ACCOUNT is a row of the token service,
//! which the account may take from without the bridge being called: the
//! bridge's events do not say it. The plugin keeps ONE live query of the
//! wallet's plugin open (`heldBy`, what this app holds for the signed-in
//! account: no grant is needed), and while the wallet is kept current its
//! word is what `mine.held` says. Otherwise the figure is as of when the
//! bridge was read, and is read again after an event that moves it.
//!
//! THE BITCOIN RELAY'S FIGURES in `bridge` (`required`, `relayHeight`,
//! `relayTime`, `relayPaused`) are another app's, which says them itself:
//! the plugin keeps ONE live query of the relay's plugin open (`relay`
//! and `headers`, anybody's to ask), and while the relay's plugin is kept
//! current its word is what `bridge` says of the relay. Otherwise they are
//! as of when the bridge was read. The same answer is what the `relay`
//! field shows: the relay's state and the newest blocks it has, each with
//! whether a proof may name it yet. This plugin follows no events but its
//! own service's.
//!
//! Everything is read again when the subscription was lost and made again
//! (events may have been missed), when another account signed in, and,
//! while the node sends this plugin NO events, when a query is opened
//! anew and after the plugin's own command.
//!
//! WHO MAY OPEN ONE: this app's own view, and nobody else.
//!
//! A read that failed FAILS ITS FIELD: it is null and its reason is among
//! the answer's errors, in the plugin's words. The failure is KEPT, and
//! the read is made again when the view opens the query anew (its "Try
//! again"), or when something is said to have changed.

use crate::api::live::MAX_OUTPOINTS;
use crate::api::{Bridge, DepositAddress, Mine, RelayBlock, Withdrawal};
use btcbridge::ui::{status, BridgeUi};
use psibase::UiEvents;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The most deposit addresses, and withdrawals, of one account that are
/// kept (the query service's own bound).
pub const MAX_ROWS: usize = 50;
/// The most blocks of the relay's that are shown (the relay's own bound).
pub const MAX_BLOCKS: usize = 100;
/// The wallet's app: whose plugin says what this app holds for an account.
pub const WALLET: &str = "tokens";
/// The Bitcoin relay's app: whose plugin says the relay's newest block.
pub const RELAY: &str = "btcrelay";

thread_local! {
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// What was read, for every open query.
    static KEPT: RefCell<Kept> = RefCell::default();
    /// The node sends this plugin its service's events now.
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// The newest block anything kept is known to be as of.
    static BLOCK: Cell<u32> = const { Cell::new(0) };
    /// How many events were taken, and the block of the newest: a read
    /// that was on its way meanwhile may lack them, and is made again.
    static FOLDS: Cell<u64> = const { Cell::new(0) };
    static EVENT_BLOCK: Cell<u32> = const { Cell::new(0) };
    /// The one subscription is being kept.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// The reads that are on their way, and the word that one of them
    /// came back: a query that selects one of them waits for it, and
    /// does not make it again.
    static READING: RefCell<BTreeSet<Need>> = const { RefCell::new(BTreeSet::new()) };
    static READ: Signal = Signal::new();
    /// The relay's word: its plugin's live query, kept open. (Not part
    /// of what is kept for an account: it is the same for everybody.)
    static RELAY_WATCH: RefCell<Option<Relay>> = const { RefCell::new(None) };
}

/// A new client: nothing is kept, followed or on its way. For this
/// crate's tests, which start more than one client on a thread.
#[doc(hidden)]
pub fn reset() {
    KEPT.with(|kept| *kept.borrow_mut() = Kept::default());
    FOLLOWED.with(|f| f.set(false));
    BLOCK.with(|b| b.set(0));
    FOLDS.with(|n| n.set(0));
    EVENT_BLOCK.with(|b| b.set(0));
    LISTENING.with(|l| l.set(false));
    READING.with(|r| r.borrow_mut().clear());
    RELAY_WATCH.with(|r| *r.borrow_mut() = None);
    crate::start::reset();
}

/// One read of the bridge's query service that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The bridge's figures and the relay's.
    Bridge,
    /// What is the signed-in account's own.
    Mine,
    /// Whether each of these outputs (`<txid>:<index>`) is credited.
    Credited(Vec<String>),
    /// This batch's Bitcoin transaction, whole, once two have signed.
    Payout(u32),
}

/// What a read answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bridge(Bridge),
    Mine(Mine),
    Credited(Vec<bool>),
    Payout(Option<String>),
}

/// A read as it is kept: the count of changes and the block it is as of,
/// and its value or the failure's words.
struct Read {
    count: u64,
    block: u32,
    value: std::result::Result<Value, String>,
}

/// The wallet's word on what the bridge holds for the account: its live
/// query, kept open, and what it last answered.
struct Wallet {
    user: String,
    token: u32,
    /// (Kept: dropped, the query is withdrawn.)
    _watch: pcp::live::Watch,
    last: Option<Vec<u8>>,
    /// In satoshis; none: the wallet has not said, or said nothing usable.
    held: Option<u64>,
    /// The wallet is kept current by its own service's events.
    followed: bool,
    /// The wallet ended the query: it is opened again with the next query
    /// a view opens.
    ended: bool,
}

/// What the relay's plugin says of the relay: its state, and the newest
/// blocks of the chain it selected (newest first).
#[derive(Clone, Debug, PartialEq, Eq)]
struct RelaySaid {
    network: String,
    required: u32,
    first: u32,
    height: u32,
    time: u32,
    paused: bool,
    reason: String,
    blocks: Vec<RelayBlock>,
}

/// The relay's figures that `bridge` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RelayFigures {
    required: u32,
    height: u32,
    time: u32,
    paused: bool,
}

/// The relay's word: its plugin's live query, kept open, and what it last
/// answered.
struct Relay {
    /// (Kept: dropped, the query is withdrawn.)
    _watch: pcp::live::Watch,
    last: Option<Vec<u8>>,
    /// None: the relay's plugin has not said, said that the relay is not
    /// set up, or said nothing usable.
    said: Option<RelaySaid>,
    /// The relay's plugin is kept current by its own service's events.
    followed: bool,
    /// The relay's plugin ended the query: it is opened again with the
    /// next query a view opens.
    ended: bool,
}

/// The relay's word, where it is in force: its plugin is kept current and
/// has said the relay's state.
fn relay_held() -> Option<RelayFigures> {
    RELAY_WATCH
        .try_with(|relay| {
            relay
                .borrow()
                .as_ref()
                .filter(|r| r.followed && !r.ended)
                .and_then(|r| r.said.as_ref())
                .map(|said| RelayFigures {
                    required: said.required,
                    height: said.height,
                    time: said.time,
                    paused: said.paused,
                })
        })
        .ok()
        .flatten()
}

/// What the `relay` field is answered from.
enum RelayShown {
    /// The relay's plugin has not answered yet, or the relay is not set up.
    Nothing,
    /// The relay's plugin ended the query.
    Ended,
    /// What it last said, and whether it is kept current.
    Said(bool, RelaySaid),
}

fn relay_shown() -> RelayShown {
    RELAY_WATCH
        .try_with(|relay| match relay.borrow().as_ref() {
            Some(r) if r.ended => RelayShown::Ended,
            Some(r) => match &r.said {
                Some(said) => RelayShown::Said(r.followed, said.clone()),
                None => RelayShown::Nothing,
            },
            None => RelayShown::Nothing,
        })
        .unwrap_or(RelayShown::Nothing)
}

#[derive(Default)]
struct Kept {
    /// Who the reads were made for.
    user: String,
    reads: BTreeMap<Need, Read>,
    /// Whether an output is credited, as far as it was read or said.
    credited: BTreeMap<String, bool>,
    /// How many times each was said to need reading: everything, and what
    /// is the account's own.
    all: u64,
    mine: u64,
    /// ... and the bridge's own row (the relay's figures in it, when the
    /// relay's word is no longer in force).
    bridge: u64,
    wallet: Option<Wallet>,
}

impl Kept {
    /// The count of changes a read of `need` is as of.
    fn count(&self, need: &Need) -> u64 {
        self.all
            + match need {
                Need::Mine => self.mine,
                Need::Bridge => self.bridge,
                Need::Credited(_) | Need::Payout(_) => 0,
            }
    }

    /// The wallet's word, where it is in force: the wallet is kept
    /// current and has said what is held for this account.
    fn wallet_held(&self) -> Option<u64> {
        self.wallet
            .as_ref()
            .filter(|w| w.user == self.user && w.followed && !w.ended)
            .and_then(|w| w.held)
    }
}

pub(crate) fn tell() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

fn kept<R>(f: impl FnOnce(&mut Kept) -> R) -> Option<R> {
    KEPT.try_with(|kept| f(&mut kept.borrow_mut())).ok()
}

/// Everything is to be read again by the queries that select it.
pub fn all_changed() {
    kept(|k| {
        k.all += 1;
        k.credited.clear();
    });
    tell();
}

/// The plugin's own command was applied. While the service's events are
/// followed the event says it, and nothing is read; otherwise what is the
/// account's own is read again.
pub fn own_command() {
    if FOLLOWED.try_with(Cell::get).unwrap_or(false) {
        return;
    }
    kept(|k| k.mine += 1);
    tell();
}

/// The plugin's own proof of a deposit was applied. While the service's
/// events are followed the event says which output is credited, and
/// nothing is read; otherwise whether each output is credited is read
/// again (with what is the account's own: [`own_command`]).
pub fn own_proof() {
    if FOLLOWED.try_with(Cell::get).unwrap_or(false) {
        return;
    }
    kept(|k| k.credited.clear());
    tell();
}

/// Whether the node sends the plugin its service's events now.
pub fn followed(now: bool) {
    if FOLLOWED.try_with(|f| f.replace(now)).unwrap_or(now) != now {
        tell();
    }
}

/// A block something kept is as of.
pub fn at_block(block: u32) {
    let _ = BLOCK.try_with(|b| b.set(b.get().max(block)));
}

/// The account's newest deposit address as it is kept; `None`: what is the
/// account's own is not kept (it is to be read).
pub fn newest_address() -> Option<Option<String>> {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        if k.user != user {
            return None;
        }
        match k.reads.get(&Need::Mine) {
            Some(Read {
                count,
                value: Ok(Value::Mine(mine)),
                ..
            }) if *count == k.count(&Need::Mine) => {
                Some(mine.addresses.first().map(|a| a.address.clone()))
            }
            _ => None,
        }
    })
}

/// The earliest time the bridge named for a withdrawal among these that
/// waits for its batch (`due`); 0: none waits.
pub fn earliest_due(mine: &Mine) -> u64 {
    mine.withdrawals
        .iter()
        .filter(|w| w.status == status::QUEUED && w.due != 0)
        .map(|w| w.due)
        .min()
        .unwrap_or(0)
}

/// The bridge is set up, and neither it nor its relay is stopped: as far
/// as is kept (the relay's own word where it is in force).
fn open() -> bool {
    let bridge = KEPT.with(|kept| match kept.borrow().reads.get(&Need::Bridge) {
        Some(Read {
            value: Ok(Value::Bridge(bridge)),
            ..
        }) => Some(bridge.clone()),
        _ => None,
    });
    bridge.is_some_and(|bridge| {
        bridge.ready
            && !bridge.paused
            && !relay_held().map_or(bridge.relay_paused, |relay| relay.paused)
    })
}

/// A withdrawal of `user`'s still waits for a batch, the earliest from
/// `due`, at a bridge that is open: as far as is kept.
pub(crate) fn waits(user: &str, due: u64) -> bool {
    open()
        && KEPT.with(|kept| {
            let k = kept.borrow();
            k.user == user
                && matches!(
                    k.reads.get(&Need::Mine),
                    Some(Read { value: Ok(Value::Mine(mine)), .. }) if earliest_due(mine) == due
                )
        })
}

/// Whether a withdrawal in this state may still be cancelled: the
/// service's own rule (`cancel`), in no batch yet.
pub fn can_cancel(state: u8) -> bool {
    matches!(
        state,
        status::QUEUED | status::FEE_TOO_LOW | status::WAITING_FOR_RESERVE
    )
}

/// An output as the bridge is asked about it, and as an event names it.
pub fn outpoint(txid: &str, vout: u32) -> String {
    format!("{}:{vout}", txid.to_ascii_lowercase())
}

/// ONE EVENT OF THE SERVICE, as a subscriber is sent it (its type bits and
/// its data), of `block`, for the signed-in `user`: put into what is kept
/// with no read. Whether anything a query may select changed.
pub fn took(user: &str, block: u32, type_bits: u64, data: &[u8]) -> bool {
    let Some(event) = BridgeUi::decode(type_bits, data) else {
        return false;
    };
    at_block(block);
    let _ = FOLDS.try_with(|n| n.set(n.get() + 1));
    let _ = EVENT_BLOCK.try_with(|b| b.set(b.get().max(block)));
    kept(|k| {
        if k.user != user {
            return false;
        }
        // (Sent to the account alone: another's is nobody's here. Told
        // apart BY NUMBER: a number turned to text is not always the
        // account's name, a long name is written "#…" until it is looked
        // up.)
        let me = psibase::AccountNumber::from_exact(user).ok();
        let own = |owner: psibase::AccountNumber| me == Some(owner);
        // What is the account's own, where it is kept and was read
        // BEFORE this event's block: the event changes it.
        let wallet_says = k.wallet_held().is_some();
        let fresh = matches!(
            k.reads.get(&Need::Mine),
            Some(Read { block: read_at, value: Ok(Value::Mine(_)), .. }) if *read_at < block
        );
        // (What is held moved, and the wallet does not say it: the
        // account's rows are read again.)
        let unsaid = fresh && !wallet_says;
        let mine = |k: &mut Kept, change: &dyn Fn(&mut Mine) -> bool| -> bool {
            match k.reads.get_mut(&Need::Mine) {
                Some(Read {
                    block: read_at,
                    value: Ok(Value::Mine(mine)),
                    ..
                }) if *read_at < block => change(mine),
                _ => false,
            }
        };
        match event {
            BridgeUi::Terms {
                token,
                network,
                paused,
                reason,
                min_deposit,
                min_withdrawal,
                service_fee,
                deposit_fee_bps,
                next_fee_bps,
                next_fee_at,
            } => {
                let Some(read) = k.reads.get_mut(&Need::Bridge) else {
                    return false;
                };
                if read.block >= block {
                    return false;
                }
                match &mut read.value {
                    // (The relay's figures are not in the event: they stay
                    // as they were read.)
                    Ok(Value::Bridge(bridge)) if bridge.ready => {
                        let before = bridge.clone();
                        bridge.token = token;
                        bridge.network = network.into_inner();
                        bridge.paused = paused;
                        bridge.reason = reason.into_inner();
                        bridge.min_deposit = min_deposit;
                        bridge.min_withdrawal = min_withdrawal;
                        bridge.service_fee = service_fee;
                        bridge.deposit_fee_bps = deposit_fee_bps as u32;
                        bridge.next_fee_bps = next_fee_bps as u32;
                        bridge.next_fee_at = next_fee_at;
                        *bridge != before
                    }
                    // It was not set up when it was read, or the read
                    // failed: read (the relay's figures are needed too).
                    _ => {
                        k.reads.remove(&Need::Bridge);
                        true
                    }
                }
            }
            BridgeUi::Address {
                owner,
                index,
                address,
            } if own(owner) => mine(k, &|mine| {
                if mine.addresses.iter().any(|a| a.index == index) {
                    return false;
                }
                // (Newest first: the bridge numbers them as it makes them.)
                let place = mine
                    .addresses
                    .iter()
                    .position(|a| a.index < index)
                    .unwrap_or(mine.addresses.len());
                mine.addresses.insert(
                    place,
                    DepositAddress {
                        index,
                        address: address.as_str().to_string(),
                    },
                );
                mine.addresses.truncate(MAX_ROWS);
                true
            }),
            BridgeUi::Credited {
                owner, txid, vout, ..
            } if own(owner) => {
                let changed = k.credited.insert(outpoint(txid.as_str(), vout), true) != Some(true);
                if unsaid {
                    k.mine += 1;
                }
                changed || unsaid
            }
            BridgeUi::Request {
                owner,
                id,
                address,
                amount,
                max_fee,
                service_fee,
                status: state,
                batch,
                due,
                ..
            } if own(owner) => {
                // (Whether the request was among the account's rows before.)
                let known = std::cell::Cell::new(false);
                let changed = mine(k, &|mine| {
                    let at = mine.withdrawals.iter().position(|w| w.id == id);
                    known.set(at.is_some());
                    if matches!(state, status::PAID | status::CANCELLED) {
                        // Settled: no longer on its way.
                        return at.map(|at| mine.withdrawals.remove(at)).is_some();
                    }
                    let row = Withdrawal {
                        id,
                        address: address.as_str().to_string(),
                        amount,
                        max_fee,
                        service_fee,
                        status: state,
                        batch,
                        // (A batch it was not in before: nobody has signed
                        // that one yet, as far as this was told.)
                        signed: at
                            .map(|at| &mine.withdrawals[at])
                            .filter(|was| was.batch == batch)
                            .map_or(0, |was| was.signed),
                        // (The batch's transaction is `Signed`'s to say:
                        // said next, where the batch was just made.)
                        txid: at
                            .map(|at| &mine.withdrawals[at])
                            .filter(|was| was.batch == batch)
                            .map_or_else(String::new, |was| was.txid.clone()),
                        due,
                        can_cancel: can_cancel(state),
                    };
                    match at {
                        Some(at) if mine.withdrawals[at] == row => false,
                        Some(at) => {
                            mine.withdrawals[at] = row;
                            true
                        }
                        None => {
                            // (Newest first.)
                            let place = mine
                                .withdrawals
                                .iter()
                                .position(|w| w.id < id)
                                .unwrap_or(mine.withdrawals.len());
                            mine.withdrawals.insert(place, row);
                            mine.withdrawals.truncate(MAX_ROWS);
                            true
                        }
                    }
                });
                // (Asked, cancelled or paid: what is held moved. Not where
                // a request the account's rows had already still waits, is
                // set aside or is put back: the bridge named it a time or a
                // state, and nothing moved. The rows are not read again
                // for that.)
                let moved = !known.get() || matches!(state, status::PAID | status::CANCELLED);
                let moves = moved && state != status::IN_BATCH && unsaid;
                if moves {
                    k.mine += 1;
                }
                changed || moves
            }
            BridgeUi::Signed {
                batch,
                signed,
                txid,
            } => {
                // The batch's transaction as it was read, where it was
                // read before this block: it may be whole now, or (a
                // raised fee) another. Read again by who selects it.
                let was = k
                    .reads
                    .get(&Need::Payout(batch))
                    .filter(|read| read.block < block)
                    .map(|read| read.value.clone());
                let whole = match (was, signed) {
                    (None, _) => false,
                    // (Not whole before two have signed; and once whole, a
                    // third signature changes nothing of it.)
                    (Some(Ok(Value::Payout(None))), 0 | 1) => false,
                    (Some(Ok(Value::Payout(Some(_)))), 1..) => false,
                    _ => k.reads.remove(&Need::Payout(batch)).is_some(),
                };
                mine(k, &|mine| {
                    let mut changed = false;
                    for w in mine.withdrawals.iter_mut().filter(|w| w.batch == batch) {
                        changed |= std::mem::replace(&mut w.signed, signed) != signed;
                        if w.txid != txid.as_str() {
                            w.txid = txid.as_str().to_string();
                            changed = true;
                        }
                    }
                    changed
                }) || whole
            }
            _ => false,
        }
    })
    .unwrap_or(false)
}

// ------------------------------------------------ what the wallet says

/// The wallet's prepared query of what THIS app holds for the signed-in
/// account in the bridge's token.
mod wallet {
    psio_pql_macros::pql_query! {
        pub mod held,
        schema = "wallet-schema.bin",
        query = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount } more } }",
    }
}

/// An answer of the wallet's plugin to the query above, as it writes one:
/// these rows (token, kind, tag, amount). For this crate's tests, which
/// play the wallet.
#[doc(hidden)]
pub fn wallet_answer(rows: &[(u32, u8, u64, &str)]) -> Vec<u8> {
    let data = psio::to_pssz(&wallet::held::Data {
        held_by: Some(Some(wallet::held::DataHeldBy {
            rows: rows
                .iter()
                .map(|(token, kind, tag, amount)| wallet::held::DataHeldByRows {
                    token_id: *token as _,
                    kind: *kind as _,
                    tag: *tag,
                    amount: amount.to_string(),
                })
                .collect(),
            more: false,
        })),
    });
    let mut answer = vec![0u8];
    answer.extend_from_slice(&(data.len() as u32).to_le_bytes());
    answer.extend_from_slice(&data);
    answer.extend_from_slice(&psio::to_pssz(&Vec::<psio::graphql::FieldError>::new()));
    answer
}

/// An amount as the wallet writes it ("0.00990000", the token's eight
/// places) in satoshis.
pub fn satoshis(amount: &str) -> Option<u64> {
    let (whole, part) = amount.split_once('.').unwrap_or((amount, ""));
    if whole.is_empty()
        || part.len() > 8
        || !whole
            .bytes()
            .chain(part.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let part: u64 = format!("{part:0<8}").parse().ok()?;
    whole
        .parse::<u64>()
        .ok()?
        .checked_mul(100_000_000)?
        .checked_add(part)
}

/// What an answer of the wallet's query says the bridge holds for the
/// account: the row of the kind the bridge holds by (`btc.<account>.16`);
/// no such row is nothing held. `None`: the answer says nothing usable.
fn held_said(answer: &[u8], token: u32) -> Option<u64> {
    let Ok(wallet::held::Answer::Data {
        data: Some(wallet::held::Data {
            held_by: Some(Some(held)),
        }),
        ..
    }) = wallet::held::read(answer)
    else {
        return None;
    };
    let kind = btcbridge::HELD.value() as u64;
    match held
        .rows
        .iter()
        .find(|row| row.token_id as u64 == token as u64 && row.kind as u64 == kind && row.tag == 0)
    {
        Some(row) => satoshis(&row.amount),
        None => Some(0),
    }
}

/// An answer of the wallet's live query, or its end.
fn wallet_said(user: &str, token: u32, item: Result<Live>) {
    let changed = kept(|k| {
        let was = k.wallet_held();
        let Some(wallet) = k
            .wallet
            .as_mut()
            .filter(|w| w.user == user && w.token == token)
        else {
            return false;
        };
        match item {
            Ok(item) => {
                wallet.followed = item.followed;
                if wallet.last.as_ref() != Some(&item.answer) {
                    wallet.held = held_said(&item.answer, token);
                    wallet.last = Some(item.answer);
                }
            }
            // (Ended: nothing retries on a clock. It is opened again with
            // the next query a view opens.)
            Err(_) => {
                wallet.ended = true;
                wallet.held = None;
            }
        }
        let now = k.wallet_held();
        if now.is_none() && was.is_some() {
            // The wallet's word is no longer in force: the figure is read.
            k.mine += 1;
        }
        now != was
    })
    .unwrap_or(false);
    if changed {
        tell();
    }
}

/// KEEPS THE WALLET'S LIVE ANSWER OF WHAT THE BRIDGE HOLDS open for the
/// signed-in account (once), where the bridge's token is known.
fn watch_wallet() {
    let user = host::user();
    if user.is_empty() {
        return;
    }
    let token = KEPT.with(|kept| {
        let k = kept.borrow();
        match k.reads.get(&Need::Bridge) {
            Some(Read {
                value: Ok(Value::Bridge(bridge)),
                ..
            }) if k.user == user && bridge.ready => Some(bridge.token),
            _ => None,
        }
    });
    let Some(token) = token else {
        return;
    };
    // (One that ended stays ended until a view opens a query anew
    // ([`serve`]): an end is not answered by asking again at once.)
    let open = KEPT.with(|kept| {
        kept.borrow()
            .wallet
            .as_ref()
            .is_some_and(|w| w.user == user && w.token == token)
    });
    if open {
        return;
    }
    let Ok(request) = (wallet::held::Variables {
        tokens: vec![token as _],
    })
    .request() else {
        return;
    };
    let of = user.clone();
    let watch = pcp::live::watch(WALLET, request, move |item| wallet_said(&of, token, item));
    KEPT.with(|kept| {
        kept.borrow_mut().wallet = Some(Wallet {
            user,
            token,
            _watch: watch,
            last: None,
            held: None,
            followed: false,
            ended: false,
        })
    });
}

// -------------------------------------------------- what the relay says

/// The relay's prepared query of its own state and of the newest blocks
/// it has, against the schema the relay's plugin publishes.
mod relay {
    psio_pql_macros::pql_query! {
        pub mod state,
        schema = "relay-schema.bin",
        query = "{ relay { ready network height time required first paused reason } headers { height id time confirmations provable } }",
    }
}

/// The relay's trusted block in the answers this crate's tests play.
#[doc(hidden)]
pub const PLAYED_FIRST: u32 = 11;

/// An answer of the relay's plugin to the query above, as it writes one:
/// a relay on regtest whose trusted block is [`PLAYED_FIRST`], with the
/// blocks from it to `height` (newest first, ten minutes apart). For this
/// crate's tests, which play the relay's plugin.
#[doc(hidden)]
pub fn relay_answer(ready: bool, height: u32, time: u32, required: u32, paused: bool) -> Vec<u8> {
    let headers = (PLAYED_FIRST.min(height)..=height)
        .rev()
        .map(|h| {
            let confirmations = height + 1 - h;
            relay::state::DataHeaders {
                height: h as _,
                id: format!("{h:064x}"),
                time: time.saturating_sub((height - h) * 600) as _,
                confirmations: confirmations as _,
                provable: confirmations >= required,
            }
        })
        .collect();
    let data = psio::to_pssz(&relay::state::Data {
        relay: Some(Some(relay::state::DataRelay {
            ready,
            network: "regtest".to_string(),
            height: height as _,
            time: time as _,
            required: required as _,
            first: PLAYED_FIRST as _,
            paused,
            reason: if paused {
                "stopped for a test".to_string()
            } else {
                String::new()
            },
        })),
        headers: Some(headers),
    });
    let mut answer = vec![0u8];
    answer.extend_from_slice(&(data.len() as u32).to_le_bytes());
    answer.extend_from_slice(&data);
    answer.extend_from_slice(&psio::to_pssz(&Vec::<psio::graphql::FieldError>::new()));
    answer
}

/// What an answer of the relay's query says. `None`: the relay is not set
/// up, or the answer says nothing usable.
fn relay_state(answer: &[u8]) -> Option<RelaySaid> {
    let Ok(relay::state::Answer::Data {
        data:
            Some(relay::state::Data {
                relay: Some(Some(relay)),
                headers,
            }),
        ..
    }) = relay::state::read(answer)
    else {
        return None;
    };
    relay.ready.then(|| RelaySaid {
        network: relay.network,
        required: relay.required as u32,
        first: relay.first as u32,
        height: relay.height as u32,
        time: relay.time as u32,
        paused: relay.paused,
        reason: relay.reason,
        blocks: headers
            .unwrap_or_default()
            .into_iter()
            .take(MAX_BLOCKS)
            .map(|h| RelayBlock {
                height: h.height as u32,
                id: h.id,
                time: h.time as u32,
                confirmations: h.confirmations as u32,
                provable: h.provable,
            })
            .collect(),
    })
}

/// An answer of the relay's live query, or its end.
fn relay_said(item: Result<Live>) {
    let was = relay_held();
    // (What the `relay` field shows: whether it is kept current, that it
    // ended, and what it said.)
    let shown = |r: &Relay| (r.followed, r.ended, r.said.clone());
    let changed = RELAY_WATCH
        .try_with(|watch| {
            let mut watch = watch.borrow_mut();
            let Some(relay) = watch.as_mut() else {
                return false;
            };
            let before = shown(relay);
            match item {
                Ok(item) => {
                    relay.followed = item.followed;
                    if relay.last.as_ref() != Some(&item.answer) {
                        relay.said = relay_state(&item.answer);
                        relay.last = Some(item.answer);
                    }
                }
                // (Ended: nothing retries on a clock. It is opened again with
                // the next query a view opens.)
                Err(_) => {
                    relay.ended = true;
                    relay.said = None;
                }
            }
            shown(relay) != before
        })
        .unwrap_or(false);
    let now = relay_held();
    if now.is_none() && was.is_some() {
        // The relay's word is no longer in force: the bridge is read.
        kept(|k| k.bridge += 1);
    }
    if changed || now != was {
        tell();
    }
}

/// KEEPS THE RELAY'S LIVE ANSWER open (once), where the bridge is set up.
fn watch_relay() {
    let ready = KEPT.with(|kept| {
        matches!(
            kept.borrow().reads.get(&Need::Bridge),
            Some(Read {
                value: Ok(Value::Bridge(bridge)),
                ..
            }) if bridge.ready
        )
    });
    // (One that ended stays ended until a view opens a query anew
    // ([`serve`]): an end is not answered by asking again at once.)
    if !ready || RELAY_WATCH.with(|relay| relay.borrow().is_some()) {
        return;
    }
    let Ok(request) = (relay::state::Variables {}).request() else {
        return;
    };
    let watch = pcp::live::watch(RELAY, request, relay_said);
    RELAY_WATCH.with(|relay| {
        *relay.borrow_mut() = Some(Relay {
            _watch: watch,
            last: None,
            said: None,
            followed: false,
            ended: false,
        })
    });
}

// ------------------------------------------------------- what is selected

/// What one run of a query is answered from.
#[derive(Default)]
pub struct Root {
    /// What this run selected and is not kept.
    needs: RefCell<Vec<Need>>,
}

impl Root {
    /// The read's value; `None`: it is not kept (noted, and made before
    /// the next run).
    fn get(&self, need: Need) -> std::result::Result<Option<Value>, String> {
        let held = KEPT.with(|kept| {
            kept.borrow()
                .reads
                .get(&need)
                .map(|read| read.value.clone())
        });
        match held {
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }
}

/// An output as a view names it (`<txid>:<index>`, the id as Bitcoin
/// shows it), as the bridge is asked about it.
pub fn outpoint_asked(text: &str) -> std::result::Result<String, String> {
    text.split_once(':')
        .filter(|(txid, vout)| {
            txid.len() == 64
                && txid.bytes().all(|b| b.is_ascii_hexdigit())
                && !vout.is_empty()
                && vout.len() <= 10
                && vout.bytes().all(|b| b.is_ascii_digit())
        })
        .and_then(|(txid, vout)| Some(outpoint(txid, vout.parse().ok()?)))
        .ok_or_else(|| "an output is <txid>:<index>".to_string())
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`. EVERY FIELD IS FOR THE APP'S OWN VIEW.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The account this answer is of: who is signed in where the plugin
    /// runs; empty for nobody. A view that shows what is one account's
    /// (`mine`) selects it with what it shows, and shows nothing of an
    /// answer that names another.
    fn user(&self) -> String {
        host::user()
    }

    /// The bridge: whether it is set up on this network, the Bitcoin
    /// network it holds bitcoin on, its token, its smallest amounts and
    /// its fees, and whether it is stopped. Anybody's to see. Answered
    /// again when the bridge is set up or stopped and when its own
    /// account changes a figure (the service says each to everybody; no
    /// read). The relay's figures in it (`required`, `relayHeight`,
    /// `relayTime`, `relayPaused`) follow the relay's own word as the
    /// relay takes each Bitcoin block (its plugin's live answer; no
    /// read), while the relay's plugin is kept current.
    fn bridge(&self) -> std::result::Result<Option<Bridge>, String> {
        Ok(match self.get(Need::Bridge)? {
            Some(Value::Bridge(mut bridge)) => {
                // (The relay's figures are the relay's to say.)
                if let Some(relay) = relay_held().filter(|_| bridge.ready) {
                    bridge.required = relay.required;
                    bridge.relay_height = relay.height;
                    bridge.relay_time = relay.time;
                    bridge.relay_paused = relay.paused;
                }
                Some(bridge)
            }
            _ => None,
        })
    }

    /// What is the signed-in account's own at the bridge: what the bridge
    /// holds for it (`held`, satoshis), its deposit addresses (newest
    /// first) and its withdrawals that are not settled yet (newest
    /// first). Nobody signed in: nothing held, no rows. Answered again
    /// when the account is given a deposit address, and as a withdrawal
    /// of its own is asked for, put into a batch, signed, paid or
    /// cancelled, here or on another device (the service says each to
    /// the account; no read); `held` follows the wallet's word on what
    /// this app holds for the account, as it changes.
    fn mine(&self) -> std::result::Result<Option<Mine>, String> {
        if host::user().is_empty() {
            return Ok(Some(Mine::default()));
        }
        // (What is held is a row of the bridge's token, which the wallet
        // is asked to follow: the token is the bridge's to say. A failure
        // of that read is the bridge field's, not this one's.)
        let _ = self.get(Need::Bridge);
        Ok(match self.get(Need::Mine)? {
            Some(Value::Mine(mut mine)) => {
                if let Some(held) = KEPT.with(|kept| kept.borrow().wallet_held()) {
                    mine.held = held;
                }
                // (The start of the next batch is the plugin's own to say:
                // by its clock, its client's word and what it sent.)
                (mine.startable, mine.background, mine.start_said) =
                    crate::start::shown(&host::user(), earliest_due(&mine), open());
                Some(mine)
            }
            _ => None,
        })
    }

    /// The Bitcoin relay the bridge reads, as the relay's own app says
    /// it: the network it follows, its newest block, the confirmations a
    /// proof needs, its trusted block (the first a proof may name),
    /// whether it is stopped, and the newest blocks it has (at most 100,
    /// newest first), each with whether a proof may name it yet.
    /// Anybody's to see. Null until the relay's app has answered, and
    /// where the bridge or the relay is not set up; this field's failure
    /// when the relay's app stopped answering. Answered again as the
    /// relay takes each Bitcoin block (the relay's app's live answer; no
    /// read).
    fn relay(&self) -> std::result::Result<Option<crate::api::Relay>, String> {
        // (The relay is asked where the bridge is set up: the bridge is
        // read. A failure of that read is the bridge field's.)
        let _ = self.get(Need::Bridge);
        match relay_shown() {
            RelayShown::Nothing => Ok(None),
            RelayShown::Ended => Err("the Bitcoin relay's app stopped answering".to_string()),
            RelayShown::Said(current, said) => Ok(Some(crate::api::Relay {
                current,
                network: said.network,
                height: said.height,
                time: said.time,
                required: said.required,
                first: said.first,
                paused: said.paused,
                reason: said.reason,
                blocks: said.blocks,
            })),
        }
    }

    /// For each Bitcoin output (`<txid>:<index>`, the id as Bitcoin shows
    /// it), in the order given: whether the bridge has credited it. At
    /// most 32; more, or one that is no output's name, is this field's
    /// failure. The bridge's outputs are public on Bitcoin; this says
    /// nothing of whose they are. Answered again when a deposit to one of
    /// the signed-in account's addresses is credited (the service says it
    /// to the account; no read).
    fn credited(&self, outpoints: Vec<String>) -> std::result::Result<Option<Vec<bool>>, String> {
        if outpoints.len() > MAX_OUTPOINTS {
            return Err(format!("at most {MAX_OUTPOINTS} outputs at a time"));
        }
        let asked = outpoints
            .iter()
            .map(|text| outpoint_asked(text))
            .collect::<std::result::Result<Vec<String>, String>>()?;
        let known = KEPT.with(|kept| {
            let k = kept.borrow();
            asked
                .iter()
                .map(|outpoint| k.credited.get(outpoint).copied())
                .collect::<Vec<Option<bool>>>()
        });
        let mut missing: Vec<String> = asked
            .iter()
            .zip(&known)
            .filter(|(_, known)| known.is_none())
            .map(|(outpoint, _)| outpoint.clone())
            .collect();
        if missing.is_empty() {
            return Ok(Some(known.into_iter().flatten().collect()));
        }
        missing.sort();
        missing.dedup();
        // (Noted; or, if the read of them failed, the field's failure.)
        self.get(Need::Credited(missing))?;
        Ok(None)
    }

    /// The Bitcoin transaction of the bridge's batch `batch` as it is
    /// now, whole (hex), once two of the three signers have signed it:
    /// what anybody may send to Bitcoin, and what pays every withdrawal
    /// in the batch. Null until then, and for no batch. Anybody's to
    /// see: it is public on Bitcoin once sent. Read when a view selects
    /// it, and again when the bridge says the batch was signed or its
    /// fee raised (to the accounts the batch pays).
    fn payout(&self, batch: u32) -> std::result::Result<Option<String>, String> {
        Ok(match self.get(Need::Payout(batch))? {
            Some(Value::Payout(raw)) => raw,
            _ => None,
        })
    }
}

/// The most rounds of reads one answer takes: the three reads, and one
/// more for each made again because an event came while it was on its way.
const MAX_ROUNDS: u32 = 8;

/// Before a query is run: another account's reads are nobody's now, and
/// what was read before the last change is read again if a query selects
/// it.
fn settle_kept() {
    let user = host::user();
    KEPT.with(|kept| {
        let mut k = kept.borrow_mut();
        if k.user != user {
            *k = Kept {
                user,
                ..Kept::default()
            };
        }
        let stale: Vec<Need> = k
            .reads
            .iter()
            .filter(|(need, read)| read.count != k.count(need))
            .map(|(need, _)| need.clone())
            .collect();
        for need in stale {
            k.reads.remove(&need);
        }
    });
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when something was said
/// to have changed it.
pub async fn evaluate(query: &[u8]) -> Result<Live> {
    for _ in 0..MAX_ROUNDS {
        // (Each round: who is signed in may have changed while a read was on its way.)
        settle_kept();
        let (answer, needs) = {
            let root = Root::default();
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.take())
        };
        watch_wallet();
        watch_relay();
        if needs.is_empty() {
            return Ok(Live {
                block: BLOCK.with(Cell::get),
                // (Nothing is shown before the chain has said it.)
                pending: false,
                followed: FOLLOWED.with(Cell::get),
                answer,
            });
        }
        // (Made before anything is asked: a read that comes back while this
        // run's own are on their way is not missed.)
        let came_back = READ.with(Signal::wait);
        let mut waits = false;
        for need in needs {
            if KEPT.with(|kept| kept.borrow().reads.contains_key(&need)) {
                continue;
            }
            // Another open query is reading it: its answer is waited for.
            if !READING.with(|reading| reading.borrow_mut().insert(need.clone())) {
                waits = true;
                continue;
            }
            let _reading = Reading(need.clone());
            // (The counts as they were before the read was asked: a change
            // said while it is on its way makes it be read again.)
            let (count, folds) = (
                KEPT.with(|kept| kept.borrow().count(&need)),
                FOLDS.with(Cell::get),
            );
            let asked_for = host::user();
            let read = crate::read(&need, &asked_for).await;
            let (block, value) = match read {
                Ok((value, block)) => (block, Ok(value)),
                Err(e) => (0, Err(e.text().to_string())),
            };
            // An event was taken meanwhile that this read may lack (it is
            // of a later block than the read, or the node did not say the
            // read's block): it is made again in the next round.
            let lacks = match block {
                0 => folds != FOLDS.with(Cell::get),
                block => block < EVENT_BLOCK.with(Cell::get) && folds != FOLDS.with(Cell::get),
            };
            if lacks && value.is_ok() {
                continue;
            }
            at_block(block);
            KEPT.with(|kept| {
                let mut k = kept.borrow_mut();
                // (An answer for an account that has since signed out is nobody's.)
                if k.user != asked_for || host::user() != asked_for {
                    return;
                }
                match (&need, value) {
                    // Whether an output is credited is kept by output: a
                    // view that asks about one more is read that one.
                    (Need::Credited(outpoints), Ok(Value::Credited(credited))) => {
                        for (outpoint, credited) in outpoints.iter().zip(credited) {
                            // (An event may have said it meanwhile.)
                            let known = k.credited.entry(outpoint.clone()).or_insert(false);
                            *known |= credited;
                        }
                    }
                    (_, value) => {
                        k.reads.insert(
                            need,
                            Read {
                                count,
                                block,
                                value,
                            },
                        );
                    }
                }
            });
        }
        if waits {
            came_back.await;
        }
    }
    Err(pcp::Error::new("what the query selects could not be read"))
}

/// A read that is on its way: no longer so when this is dropped (the read
/// came back, or the query that made it was let go), and whoever waits
/// for it is told.
struct Reading(Need);

impl Drop for Reading {
    fn drop(&mut self) {
        let _ = READING.try_with(|reading| reading.borrow_mut().remove(&self.0));
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Who may open a live query: this app's own view.
pub fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the newest block the plugin knew of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    if !own_view() {
        return Err(pcp::Error::new(
            "a live query is opened by the Bitcoin app's own view",
        ));
    }
    // OPENED (ANEW): a read that failed is made again (this is what a
    // view's "Try again" does; nothing else retries), and a wallet's
    // query that ended is opened again. While the node sends no events,
    // opening is also the one moment anything is read again.
    let followed = FOLLOWED.with(Cell::get);
    KEPT.with(|kept| {
        let mut k = kept.borrow_mut();
        k.reads.retain(|_, read| read.value.is_ok());
        if k.wallet.as_ref().is_some_and(|w| w.ended) {
            k.wallet = None;
        }
        RELAY_WATCH.with(|relay| {
            let mut relay = relay.borrow_mut();
            if relay.as_ref().is_some_and(|r| r.ended) {
                *relay = None;
            }
        });
        if !followed && !k.reads.is_empty() {
            k.all += 1;
            k.credited.clear();
        }
    });
    tell();
    start();
    let changed = CHANGED.with(Signal::clone);
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let mut item = evaluate(&query).await?;
        let mut last = last.borrow_mut();
        if let Some(was) = last.as_ref() {
            if (was.pending, was.followed, &was.answer)
                == (item.pending, item.followed, &item.answer)
            {
                item.block = was.block;
            }
        }
        *last = Some(item.clone());
        Ok(item)
    })
    .await
}

// ------------------------------------------------- the service's events

/// The type bits and the data of a UI event of the service in what a
/// subscriber is sent (a packed body: the service, the type, the data),
/// if that is what the body is: a UI event is the kind bit 56.
pub fn ui_event(body: &[u8]) -> Option<(u64, &[u8])> {
    let u16_at =
        |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?) as usize);
    if u16_at(0)? < 18 {
        return None;
    }
    let service = u64::from_le_bytes(body.get(2..10)?.try_into().ok()?);
    if psibase::AccountNumber::from_exact(&host::service())
        .ok()
        .map(|s| s.value)
        != Some(service)
    {
        return None;
    }
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty & psibase::UI_EVENT_KIND_BIT == 0 {
        return None;
    }
    Some((
        ty & psibase::UI_EVENT_TYPE_BITS,
        body.get(2 + u16_at(18)?..)?,
    ))
}

/// One subscription to the service as `user`: every event it is sent is
/// put into what is kept. Returns when the stream ends.
async fn listen(user: &str, again: bool) -> Result<()> {
    // (The query is what a subscription starts with, and the least the
    // bridge answers: what the open queries select is read by itself.)
    let mut updates = host::subscribe("query { bridge { ready } }");
    let mut first = true;
    while let Some(update) = updates.next().await {
        let update = update?;
        // (Another account signed in: this subscription is the one before's.)
        if host::user() != user {
            return Ok(());
        }
        at_block(update.block);
        if std::mem::take(&mut first) {
            // FOLLOWED from here on. After a subscription that was lost,
            // events may have been missed: everything is read again.
            followed(true);
            if again {
                all_changed();
            }
        }
        let mut changed = false;
        for body in &update.events {
            if let Some((type_bits, data)) = ui_event(body) {
                changed |= took(user, update.block, type_bits, data);
            }
        }
        if changed {
            tell();
        }
    }
    Ok(())
}

/// Follows the service's events for as long as somebody is signed in:
/// subscribe, listen, and when the stream ends subscribe again (the host
/// holds the next subscription until the node can be asked; nothing here
/// pauses, and nothing here reads because time passed).
async fn follow() -> Result<()> {
    let mut again = false;
    loop {
        let user = host::user();
        if user.is_empty() {
            LISTENING.with(|l| l.set(false));
            followed(false);
            return Ok(());
        }
        let heard = listen(&user, again).await;
        // (The stream ended: nothing is sent until it is made again.)
        followed(false);
        again = true;
        if let Err(error) = heard {
            pcp::log(&format!("the bridge's events are not being heard: {error}"));
            // Refused (the query is not this node's): nothing to listen
            // to until the next sign-in or the next query opened.
            if error.kind() == pcp::kind::REFUSED {
                LISTENING.with(|l| l.set(false));
                return Ok(());
            }
        }
    }
}

/// Starts following the service's events, once, where somebody is signed
/// in. A visitor follows nothing.
pub fn start() {
    if host::user().is_empty() {
        return;
    }
    if !LISTENING.with(|l| l.replace(true)) {
        pcp::spawn(follow());
    }
}
