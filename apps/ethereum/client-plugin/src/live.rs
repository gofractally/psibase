//! The Ethereum bridge's live schema: what a view reads of the bridge, as
//! queries that are answered again when their answer changes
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
//! (`ethbridge::ui::BridgeUi`), which the plugin follows for a signed-in
//! account, each put into what is kept WITH NO READ ([`took`]; the fold
//! itself is `queries.rs`'s, which the service's tests run too):
//! - `Terms`, `Coin` (to everybody): the bridge's terms, and a coin as it
//!   is now (what is in the vault of it, and what of that is locked).
//! - `Batch` (to everybody): the batch as it is now, with what it pays,
//!   first among the batches or in place of what was held of it. Whether
//!   the signers have published their signatures is the signing app's,
//!   which tells the bridge nothing: a batch's detail (`batch(nonce)`) is
//!   READ EACH TIME A VIEW OPENS a query that selects it, and read again
//!   at this word. Between the two it is as of when it was read.
//! - `Credited` (to the account alone): the deposit, first among its
//!   deposits.
//! - `Request` (to the account alone): its withdrawal as it is now, whole.
//!
//! EVERY COIN IS SHOWN, EACH AS ITSELF. The bridge's coins are ETH and
//! every ERC20 coin the vault registered (`coins`, the first 50 by their
//! tokens); a deposit, a withdrawal, a payment and a sum each carry their
//! coin, whose `places` an amount is written with. A row of a coin the
//! plugin does not hold (one past those 50) is left out: never shown as
//! another coin's.
//! An event of a block that what is kept was read at or after says
//! nothing new, and is dropped.
//!
//! WHAT A COIN IS CALLED is the token service's word, which the wallet's
//! app says: the plugin's one live query of the wallet's plugin asks
//! `tokens(ids)` for every coin's token at once, and a coin's `name` and
//! `label` are that answer (again when the token is named, as the
//! wallet's app hears it). Until the wallet's app has said, and for a
//! token it names nothing for, a coin is `eth.#<token>`; ETH's own token
//! is `eth`, the name the bridge's service gave it when it made it. WHAT A
//! COIN'S CONTRACT CALLS ITSELF is never taken for its name: it is shown
//! only as `said`, from the list of the account's own Ethereum wallet
//! here, and only to this app's own view.
//!
//! WHAT THE USER DID AND THE CHAIN HAS NOT SAID YET is the plugin's
//! ([`Pending`]): a withdrawal asked for here shows first among the
//! account's withdrawals at once, and one cancelled here shows as
//! cancelled, each marked `pending` (and the answer `Live.pending`). The
//! entry is dropped when the service says the request, and when the
//! transaction is refused.
//!
//! WHAT THE BRIDGE HOLDS FOR THE ACCOUNT of each coin is a row of the
//! token service, which the account may take from without the bridge
//! being called: the bridge's events do not say it. The plugin keeps ONE
//! live query of the wallet's plugin open (`heldBy` for every coin's
//! token, what this app holds for the signed-in account: no grant is
//! needed; opened again when the bridge has another coin), and while the
//! wallet is kept current its word is what `mine.held` says of each coin.
//! Otherwise the figures are one read of the bridge's own
//! `held(owner, tokens)`, made again after an event that moves one.
//!
//! WHAT THE VAULT KEEPS for an address (`mine.kept`) is Ethereum's to say
//! and the bridge's service does not know it: it is what an Ethereum node
//! answered when a view last called `wallet_read`, for the addresses the
//! account's paid withdrawals went to. Nothing is asked to answer a
//! query.
//!
//! THE ETHEREUM RELAY (`relay`) is another app's, which says it itself:
//! the plugin keeps ONE live query of the relay's plugin open (anybody's
//! to ask) while a view selects the field. This plugin follows no events
//! but its own service's.
//!
//! Everything is read again when the subscription was lost and made again
//! (events may have been missed), when another account signed in, and,
//! while the node sends this plugin NO events (a visitor), when a query is
//! opened anew and after the plugin's own command.
//!
//! WHO MAY OPEN ONE: anybody may open what is the bridge's own (it is
//! public). What is one account's (`user`, `mine`) is for this app's own
//! view: opened by anybody else, those fields fail.
//!
//! THE ACCOUNT'S OWN ETHEREUM WALLET (`wallet`, `servers`) is answered
//! from what `wallet.rs` holds: what is kept on the device (read from the
//! host's tables once, when a view first selects either) and what the last
//! read of an Ethereum node said. NOTHING IS ASKED OF A NODE OR OF THE
//! VAULT TO ANSWER A QUERY: those are asked only inside the wallet's
//! intents, which a view calls, and each answers again here when it
//! changed what is held. Both fields are for this app's own view.
//!
//! A read that failed FAILS ITS FIELD: it is null and its reason is among
//! the answer's errors, in the plugin's words. The failure is KEPT, and
//! the read is made again when the view opens the query anew (its "Try
//! again"), or when something is said to have changed.

use crate::api::live::MAX_IDS;
use crate::api::{self, status};
use crate::queries;
use ethbridge::ui::BridgeUi;
use psibase::UiEvents;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The most headers of the relay's that are shown (the relay's own bound).
pub const MAX_HEADERS: usize = 100;
/// The wallet's app: whose plugin says what this app holds for an account.
pub const WALLET: &str = "tokens";
/// The Ethereum relay's app: whose plugin says the relay's state.
pub const RELAY: &str = "ethrelay";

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
    /// How many live queries were opened: a batch's detail that was read
    /// before a query was opened is read again for it.
    static OPENS: Cell<u64> = const { Cell::new(0) };
    /// The relay's word: its plugin's live query, kept open. (Not part
    /// of what is kept for an account: it is the same for everybody.)
    static RELAY_WATCH: RefCell<Option<Relay>> = const { RefCell::new(None) };
    /// The relay's plugin said something (or its query ended).
    static RELAY_SAID: Signal = Signal::new();
    /// The wallet's list on the device could not be read: the coins are
    /// shown without what their contracts say of themselves, until a
    /// query is opened anew.
    static NO_LIST: Cell<bool> = const { Cell::new(false) };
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
    OPENS.with(|n| n.set(0));
    RELAY_WATCH.with(|r| *r.borrow_mut() = None);
    NO_LIST.with(|no| no.set(false));
    crate::wallet::reset();
}

/// One read of the bridge's query service that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// What is everybody's: the bridge's terms and totals, and the batches.
    Public,
    /// What is the signed-in account's own.
    Mine,
    /// What the bridge holds for the signed-in account of each of these
    /// coins, by their tokens.
    Held(Vec<u32>),
    /// What this batch pays and how it is signed.
    Batch(u64),
    /// Whether each of these deposits of the vault's is credited.
    Credited(Vec<u64>),
}

/// What a read answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Public(queries::Public),
    Mine(queries::Mine),
    /// Units, in the order of the tokens asked.
    Held(Vec<u64>),
    Batch(Option<queries::BatchDetail>),
    Credited(Vec<bool>),
}

/// A read as it is kept: the count of changes and the block it is as of,
/// and its value or the failure's words.
struct Read {
    count: u64,
    block: u32,
    /// How many live queries had been opened when it was made.
    opened: u64,
    value: std::result::Result<Value, String>,
}

/// What the user did here that the chain has not said yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Did {
    /// Asked the bridge to pay `amount` units of the coin `token` to
    /// `address`, for `fee`.
    Withdraw {
        token: u32,
        address: String,
        amount: u64,
        fee: u64,
    },
    /// Cancelled the withdrawal `request`.
    Cancel { request: u64 },
}

/// One of them, as it is kept.
struct Pending {
    key: u64,
    did: Did,
    /// The block its transaction was applied in, once it was and the
    /// node said: a read of that block or a later one has it.
    applied: Option<u32>,
}

/// The wallet's word on the bridge's coins: its live query, kept open,
/// and what it last answered of what the bridge holds for the account and
/// of what each coin's token is called.
struct Wallet {
    user: String,
    /// The coins it was asked about: each token with its places.
    coins: Vec<(u32, u8)>,
    /// (Kept: dropped, the query is withdrawn.)
    _watch: pcp::live::Watch,
    last: Option<Vec<u8>>,
    /// By token, in units; none: the wallet has not said, or said nothing
    /// usable.
    held: Option<BTreeMap<u32, u64>>,
    /// By token: the token's name as the token service says it (empty:
    /// it has none) and what the wallet's app calls the token. None: the
    /// wallet has not said. (As of when it last said: a name is not taken
    /// back.)
    names: Option<BTreeMap<u32, (String, String)>>,
    /// The wallet is kept current by its own service's events.
    followed: bool,
    /// The wallet ended the query: it is opened again with the next query
    /// a view opens.
    ended: bool,
}

/// The relay's word: its plugin's live query, kept open, and what it last
/// answered.
struct Relay {
    /// (Kept: dropped, the query is withdrawn.)
    _watch: pcp::live::Watch,
    last: Option<Vec<u8>>,
    /// None: the relay's plugin has not said, said that the relay is not
    /// set up, or said nothing usable. (`current` is not kept here.)
    said: Option<api::Relay>,
    /// The relay's plugin is kept current by its own service's events.
    followed: bool,
    /// The relay's plugin ended the query: it is opened again with the
    /// next query a view opens.
    ended: bool,
}

/// What the `relay` field is answered from.
enum RelayShown {
    /// The relay's plugin has not answered yet, or the relay is not set up.
    Nothing,
    /// The relay's plugin ended the query.
    Ended,
    /// What it last said, and whether it is kept current.
    Said(bool, api::Relay),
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
    /// Whether a deposit is credited, as far as it was read or said.
    credited: BTreeMap<u64, bool>,
    /// How many times each was said to need reading: everything, and what
    /// the bridge holds for the account.
    all: u64,
    held: u64,
    wallet: Option<Wallet>,
    /// What the user did here and the chain has not said, oldest first.
    pending: Vec<Pending>,
    next_pending: u64,
}

impl Kept {
    /// The count of changes a read of `need` is as of.
    fn count(&self, need: &Need) -> u64 {
        self.all
            + match need {
                Need::Held(_) => self.held,
                Need::Public | Need::Mine | Need::Batch(_) | Need::Credited(_) => 0,
            }
    }

    /// The wallet's word on what is held, where it is in force: the wallet
    /// is kept current and has said what is held for this account, of
    /// each coin it was asked about.
    fn wallet_held(&self) -> Option<&BTreeMap<u32, u64>> {
        self.wallet
            .as_ref()
            .filter(|w| w.user == self.user && w.followed && !w.ended)
            .and_then(|w| w.held.as_ref())
    }

    /// What the bridge holds for the account of the coin `token`, as far
    /// as it is kept: the wallet's word where it is in force, else as the
    /// bridge was last read (where nothing moved it since).
    fn holds(&self, token: u32) -> Option<u64> {
        if let Some(held) = self.wallet_held() {
            if let Some(units) = held.get(&token) {
                return Some(*units);
            }
        }
        self.reads
            .iter()
            .find_map(|(need, read)| match (need, &read.value) {
                (Need::Held(tokens), Ok(Value::Held(held))) if read.count == self.count(need) => {
                    let at = tokens.iter().position(|t| *t == token)?;
                    held.get(at).copied()
                }
                _ => None,
            })
    }

    /// What each token is called, as the wallet last said.
    fn names(&self) -> Option<&BTreeMap<u32, (String, String)>> {
        self.wallet
            .as_ref()
            .filter(|w| w.user == self.user)
            .and_then(|w| w.names.as_ref())
    }

    /// What is held of what is everybody's, where it was read.
    fn public(&self) -> Option<&queries::Public> {
        match self.reads.get(&Need::Public) {
            Some(Read {
                value: Ok(Value::Public(public)),
                ..
            }) => Some(public),
            _ => None,
        }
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
/// followed the events say it, and nothing is read; otherwise everything
/// is read again (a command may change what is everybody's and what is
/// the account's own).
pub fn own_command() {
    if FOLLOWED.try_with(Cell::get).unwrap_or(false) {
        return;
    }
    all_changed();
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

/// The bridge's terms and ETH's totals as they are kept for the signed-in
/// account; `None`: nothing is kept of them (they are to be read), or
/// the bridge is not set up.
pub fn bridge_kept() -> Option<queries::OfEth> {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        (k.user == user)
            .then(|| k.public().and_then(|public| public.of_eth()))
            .flatten()
    })
}

/// Whether what is everybody's is kept for the signed-in account.
pub fn public_kept() -> bool {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        k.user == user && k.public().is_some()
    })
}

/// What is kept of batch `nonce`: its row among the batches, and its
/// detail where a view had it read.
pub fn batch_kept(nonce: u64) -> (Option<queries::Batch>, Option<queries::BatchDetail>) {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        if k.user != user {
            return (None, None);
        }
        let row = k
            .public()
            .and_then(|public| public.batches.iter().find(|b| b.nonce == nonce).cloned());
        let detail = match k.reads.get(&Need::Batch(nonce)) {
            Some(Read {
                value: Ok(Value::Batch(detail)),
                ..
            }) => detail.clone(),
            _ => None,
        };
        (row, detail)
    })
}

/// What the bridge holds for the signed-in account of the coin `token`,
/// as far as it is kept: the wallet's word where it is in force, else as
/// the bridge was read. `None`: nothing is kept (it is to be read).
pub fn held_kept(token: u32) -> Option<u64> {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        if k.user != user {
            return None;
        }
        k.holds(token)
    })
}

/// The bridge's coins as they are kept for the signed-in account, each as
/// it is shown (with what its token is called); none: nothing is kept of
/// them. What a contract says of itself is not part of it.
pub fn coins_kept() -> Option<Vec<api::Coin>> {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        (k.user == user)
            .then(|| k.public().map(|public| coins_shown(&k, public, false)))
            .flatten()
    })
}

/// The coins of `public` as they are shown, for a caller that read it
/// itself: with what each token is called as far as the wallet has said.
pub fn coins_of(public: &queries::Public) -> Vec<api::Coin> {
    KEPT.with(|kept| coins_shown(&kept.borrow(), public, false))
}

/// The Ethereum addresses the signed-in account's PAID withdrawals went
/// to, each with its coin's contract (hex; empty for ETH), as they are
/// kept: the newest first, each pair once, at most `most`. What the
/// vault may be keeping something for.
pub fn paid_kept(most: usize) -> Vec<(String, String)> {
    let user = host::user();
    KEPT.with(|kept| {
        let k = kept.borrow();
        let (
            Some(public),
            Some(Read {
                value: Ok(Value::Mine(mine)),
                ..
            }),
        ) = (k.public(), k.reads.get(&Need::Mine))
        else {
            return vec![];
        };
        if k.user != user {
            return vec![];
        }
        let mut found: Vec<(String, String)> = Vec::new();
        for w in mine.withdrawals.iter().filter(|w| w.status == status::PAID) {
            let Some(coin) = public.coins.iter().find(|coin| coin.token == w.token) else {
                continue;
            };
            let pair = (
                if coin.is_eth() {
                    String::new()
                } else {
                    coin.contract.clone()
                },
                w.receiver.clone(),
            );
            if !found.contains(&pair) {
                found.push(pair);
            }
            if found.len() == most {
                break;
            }
        }
        found
    })
}

/// Whether a withdrawal in this state may still be cancelled: the
/// service's own rule (`cancel`), in no batch yet.
pub fn can_cancel(state: u8) -> bool {
    state == status::QUEUED
}

// --------------------------------------- what the user did, not yet said

/// THE USER DID THIS HERE: it shows at once, as not yet said by the chain.
/// Answers the entry's key, for [`refused`] and [`applied`].
pub fn begin(did: Did) -> u64 {
    let key = kept(|k| {
        k.next_pending += 1;
        let key = k.next_pending;
        k.pending.push(Pending {
            key,
            did,
            applied: None,
        });
        key
    })
    .unwrap_or(0);
    tell();
    key
}

/// Its transaction was refused: the entry is dropped, and what is shown
/// goes back.
pub fn refused(key: u64) {
    kept(|k| k.pending.retain(|p| p.key != key));
    tell();
}

/// Its transaction was applied (in `block`, where the node said). While
/// the service's events are followed the entry stays until the service
/// says the request (it may have already), or a read as of that block or
/// a later one is kept; otherwise it is dropped now and what it changed
/// is read ([`own_command`]).
pub fn applied(key: u64, block: Option<u32>) {
    let followed = FOLLOWED.try_with(Cell::get).unwrap_or(false);
    kept(|k| {
        let read_at = match k.reads.get(&Need::Mine) {
            Some(Read {
                block,
                value: Ok(Value::Mine(_)),
                ..
            }) => *block,
            _ => 0,
        };
        let has_it = block.is_some_and(|block| block != 0 && block <= read_at);
        if !followed || has_it {
            k.pending.retain(|p| p.key != key);
        } else if let Some(entry) = k.pending.iter_mut().find(|p| p.key == key) {
            entry.applied = block;
        }
    });
    tell();
    own_command();
}

/// THE SERVICE SAID THE REQUEST `id` (as `state`, of the coin `token`, to
/// `address` of `amount`): what the user did here about it is no longer
/// pending. A request that was not held and waits for a batch is the one
/// asked for here, where one of that coin, address and amount was.
fn said_request(
    k: &mut Kept,
    held: bool,
    id: u64,
    token: u32,
    address: &str,
    amount: u64,
    state: u8,
) -> bool {
    let before = k.pending.len();
    k.pending.retain(|p| p.did != Did::Cancel { request: id });
    if !held && state == status::QUEUED {
        if let Some(at) = k.pending.iter().position(|p| {
            matches!(&p.did, Did::Withdraw { token: t, address: a, amount: n, .. } if *t == token && a == address && *n == amount)
        }) {
            k.pending.remove(at);
        }
    }
    k.pending.len() != before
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
        // apart BY NUMBER: `queries.rs`.)
        let Ok(me) = psibase::AccountNumber::from_exact(user) else {
            return false;
        };
        match &event {
            BridgeUi::Terms { .. } | BridgeUi::Coin { .. } | BridgeUi::Batch { .. } => {
                // What is everybody's, where it is kept and was read
                // BEFORE this event's block: the event changes it.
                let mut changed = match k.reads.get_mut(&Need::Public) {
                    Some(Read {
                        block: read_at,
                        value: Ok(Value::Public(public)),
                        ..
                    }) if *read_at < block => public.take(&event),
                    _ => false,
                };
                if let BridgeUi::Batch { nonce, .. } = &event {
                    // The batch's detail as it was read before this
                    // block: its call may be whole now, and the signers
                    // may have published. Read again by who selects it.
                    let need = Need::Batch(*nonce);
                    if k.reads.get(&need).is_some_and(|read| read.block < block) {
                        k.reads.remove(&need);
                        changed = true;
                    }
                }
                changed
            }
            BridgeUi::Credited { owner, id, .. } | BridgeUi::Request { owner, id, .. }
                if *owner == me =>
            {
                // What is the account's own, where it is kept and was
                // read BEFORE this event's block: the event changes it.
                let wallet_says = k.wallet_held().is_some();
                // (What is held, where it was read of the bridge before
                // this event's block: the event may have moved it.)
                let held_before = k.reads.iter().any(|(need, read)| {
                    matches!(need, Need::Held(_)) && read.value.is_ok() && read.block < block
                });
                let fresh = match k.reads.get_mut(&Need::Mine) {
                    Some(Read {
                        block: read_at,
                        value: Ok(Value::Mine(mine)),
                        ..
                    }) if *read_at < block => Some(mine),
                    _ => None,
                };
                let held = fresh
                    .as_ref()
                    .is_some_and(|mine| mine.withdrawals.iter().any(|w| w.id == *id));
                let mut changed = fresh.is_some_and(|mine| mine.take(me, &event));
                // (What is held of a coin moved, and the wallet does not
                // say it: what is held is read again.)
                let unsaid = held_before && !wallet_says;
                let moves = match &event {
                    BridgeUi::Credited { .. } => {
                        changed |= k.credited.insert(*id, true) != Some(true);
                        unsaid
                    }
                    BridgeUi::Request {
                        token,
                        receiver,
                        amount,
                        status: state,
                        ..
                    } => {
                        changed |= said_request(
                            k,
                            held,
                            *id,
                            *token,
                            &queries::hex(receiver),
                            *amount,
                            *state,
                        );
                        // (Asked, cancelled or paid: what is held moved.
                        // Put into a batch: it did not.)
                        *state != status::IN_BATCH && unsaid
                    }
                    _ => false,
                };
                if moves {
                    k.held += 1;
                }
                changed || moves
            }
            _ => false,
        }
    })
    .unwrap_or(false)
}

// ------------------------------------------------ what the wallet says

/// The wallet's prepared query of the bridge's coins: what THIS app holds
/// for the signed-in account in each coin's token, and what each token is
/// called (the token service's word).
mod wallet {
    psio_pql_macros::pql_query! {
        pub mod said,
        schema = "wallet-schema.bin",
        query = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount } more } tokens(ids: $tokens) { id name label } }",
    }
}

/// An answer of the wallet's plugin to the query above, as it writes one:
/// these rows of what is held (token, kind, tag, amount) and these tokens
/// (number, name, label). For this crate's tests, which play the wallet.
#[doc(hidden)]
pub fn wallet_answer_named(rows: &[(u32, u8, u64, &str)], tokens: &[(u32, &str, &str)]) -> Vec<u8> {
    let data = psio::to_pssz(&wallet::said::Data {
        held_by: Some(Some(wallet::said::DataHeldBy {
            rows: rows
                .iter()
                .map(|(token, kind, tag, amount)| wallet::said::DataHeldByRows {
                    token_id: *token as _,
                    kind: *kind as _,
                    tag: *tag,
                    amount: amount.to_string(),
                })
                .collect(),
            more: false,
        })),
        tokens: Some(
            tokens
                .iter()
                .map(|(id, name, label)| {
                    Some(wallet::said::DataTokens {
                        id: *id as _,
                        name: name.to_string(),
                        label: label.to_string(),
                    })
                })
                .collect(),
        ),
    });
    let mut answer = vec![0u8];
    answer.extend_from_slice(&(data.len() as u32).to_le_bytes());
    answer.extend_from_slice(&data);
    answer.extend_from_slice(&psio::to_pssz(&Vec::<psio::graphql::FieldError>::new()));
    answer
}

/// The same, of what is held alone: the wallet names no token.
#[doc(hidden)]
pub fn wallet_answer(rows: &[(u32, u8, u64, &str)]) -> Vec<u8> {
    wallet_answer_named(rows, &[])
}

/// An amount as the wallet writes it ("0.00990000": the token's own
/// places, which are the coin's `places`) in units.
pub fn units_said(amount: &str, places: u8) -> Option<u64> {
    let places = places.min(api::MAX_PLACES) as usize;
    let (whole, part) = amount.split_once('.').unwrap_or((amount, ""));
    if whole.is_empty()
        || part.len() > places
        || !whole
            .bytes()
            .chain(part.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let part: u64 = match places {
        0 => 0,
        _ => format!("{part:0<places$}").parse().ok()?,
    };
    whole
        .parse::<u64>()
        .ok()?
        .checked_mul(10u64.pow(places as u32))?
        .checked_add(part)
}

/// What an answer of the wallet's query says, read.
fn wallet_data(answer: &[u8]) -> Option<wallet::said::Data> {
    match wallet::said::read(answer) {
        Ok(wallet::said::Answer::Data { data, .. }) => data,
        _ => None,
    }
}

/// What an answer of the wallet's query says the bridge holds for the
/// account of each of `coins` (token and places): the row of the kind the
/// bridge holds by (`eth.<account>.16`); no such row is nothing held.
/// `None`: the answer says nothing usable.
fn held_said(data: &wallet::said::Data, coins: &[(u32, u8)]) -> Option<BTreeMap<u32, u64>> {
    let held = data.held_by.as_ref()?.as_ref()?;
    let kind = ethbridge::HELD.value() as u64;
    coins
        .iter()
        .map(|(token, places)| {
            let row = held.rows.iter().find(|row| {
                row.token_id as u64 == *token as u64 && row.kind as u64 == kind && row.tag == 0
            });
            Some((
                *token,
                match row {
                    Some(row) => units_said(&row.amount, *places)?,
                    None => 0,
                },
            ))
        })
        .collect()
}

/// What an answer of the wallet's query says each token is called: its
/// name (empty: none) and its label. `None`: the answer says nothing of
/// the tokens.
fn names_said(data: &wallet::said::Data) -> Option<BTreeMap<u32, (String, String)>> {
    Some(
        data.tokens
            .as_ref()?
            .iter()
            .flatten()
            .map(|token| (token.id as u32, (token.name.clone(), token.label.clone())))
            .collect(),
    )
}

/// An answer of the wallet's live query, or its end.
fn wallet_said(user: &str, coins: &[(u32, u8)], item: Result<Live>) {
    let changed = kept(|k| {
        let was = (k.wallet_held().cloned(), k.names().cloned());
        let Some(wallet) = k
            .wallet
            .as_mut()
            .filter(|w| w.user == user && w.coins == coins)
        else {
            return false;
        };
        match item {
            Ok(item) => {
                wallet.followed = item.followed;
                if wallet.last.as_ref() != Some(&item.answer) {
                    let data = wallet_data(&item.answer);
                    wallet.held = data.as_ref().and_then(|data| held_said(data, coins));
                    // (A name the wallet said stays said: an answer that
                    // says nothing of the tokens takes none back.)
                    if let Some(names) = data.as_ref().and_then(names_said) {
                        wallet.names = Some(names);
                    }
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
        let now = (k.wallet_held().cloned(), k.names().cloned());
        if now.0.is_none() && was.0.is_some() {
            // The wallet's word is no longer in force: the figures are read.
            k.held += 1;
        }
        now != was
    })
    .unwrap_or(false);
    if changed {
        tell();
    }
}

/// KEEPS THE WALLET'S LIVE ANSWER OF THE BRIDGE'S COINS open for the
/// signed-in account (one query, of every coin held here), where the
/// bridge's coins are known. Opened again when the bridge has another
/// coin: what each token was called is kept meanwhile.
fn watch_wallet() {
    let user = host::user();
    if user.is_empty() {
        return;
    }
    let coins: Vec<(u32, u8)> = KEPT.with(|kept| {
        let k = kept.borrow();
        (k.user == user)
            .then(|| k.public())
            .flatten()
            .map(|public| {
                public
                    .coins
                    .iter()
                    .map(|coin| (coin.token, coin.places))
                    .collect()
            })
            .unwrap_or_default()
    });
    if coins.is_empty() {
        return;
    }
    // (One that ended stays ended until a view opens a query anew
    // ([`serve`]): an end is not answered by asking again at once.)
    let open = KEPT.with(|kept| {
        kept.borrow()
            .wallet
            .as_ref()
            .is_some_and(|w| w.user == user && (w.coins == coins || w.ended))
    });
    if open {
        return;
    }
    let Ok(request) = (wallet::said::Variables {
        tokens: coins.iter().map(|(token, _)| *token as _).collect(),
    })
    .request() else {
        return;
    };
    let (of, asked) = (user.clone(), coins.clone());
    let watch = pcp::live::watch(WALLET, request, move |item| wallet_said(&of, &asked, item));
    KEPT.with(|kept| {
        let mut k = kept.borrow_mut();
        // (The query before this one, of fewer coins, is let go of here.
        // Its word on what is held is no longer in force: the figures
        // are read until the new one says them.)
        if k.wallet_held().is_some() {
            k.held += 1;
        }
        let names = k
            .wallet
            .take()
            .filter(|w| w.user == user)
            .and_then(|w| w.names);
        k.wallet = Some(Wallet {
            user,
            coins,
            _watch: watch,
            last: None,
            held: None,
            names,
            followed: false,
            ended: false,
        });
    });
}

// -------------------------------------------------- what the relay says

/// The relay's prepared query of its own state and of the headers it took
/// last, against the schema the relay's plugin publishes.
mod relay {
    psio_pql_macros::pql_query! {
        pub mod state,
        schema = "relay-schema.bin",
        query = "{ relay { ready network slot root time period kept capacity staleAt expiresAt paused reason } headers { number hash } }",
    }
}

/// A relay as the relay's plugin says it, with every figure the test's
/// own: for this crate's tests, which play the relay's plugin.
#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelayPlayed {
    pub slot: u64,
    pub root: String,
    pub period: u64,
    /// How many headers it holds, and how many it can.
    pub kept: u32,
    pub capacity: u32,
    /// When it goes stale (seconds since 1970).
    pub stale_at: u64,
    /// From when it takes no finality any more (seconds since 1970).
    pub expires_at: u64,
    pub paused: bool,
    /// The headers it took last, the newest taken first: each block's
    /// number and its hash (64 hex digits).
    pub headers: Vec<(u64, String)>,
}

/// An answer of the relay's plugin to the query above, as it writes one.
/// For this crate's tests, which play the relay's plugin.
#[doc(hidden)]
pub fn relay_answer_of(ready: bool, played: &RelayPlayed) -> Vec<u8> {
    let headers = played
        .headers
        .iter()
        .map(|(number, hash)| relay::state::DataHeaders {
            number: *number as _,
            hash: hash.clone(),
        })
        .collect::<Vec<_>>();
    let slot = played.slot;
    let data = psio::to_pssz(&relay::state::Data {
        relay: Some(Some(relay::state::DataRelay {
            ready,
            network: "01".repeat(32),
            slot: slot as _,
            root: played.root.clone(),
            time: (1_700_000_000 + slot * 12) as _,
            period: played.period as _,
            kept: played.kept as _,
            capacity: played.capacity as _,
            stale_at: played.stale_at as _,
            expires_at: played.expires_at as _,
            paused: played.paused,
            reason: if played.paused {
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

/// The same of a relay whose finalized slot is `slot`, holding the headers
/// `first` to `last` (the newest first), each with a made-up hash.
#[doc(hidden)]
pub fn relay_answer(ready: bool, slot: u64, first: u64, last: u64, paused: bool) -> Vec<u8> {
    let headers: Vec<(u64, String)> = (first..=last)
        .rev()
        .map(|number| (number, format!("{number:064x}")))
        .collect();
    relay_answer_of(
        ready,
        &RelayPlayed {
            slot,
            root: format!("{slot:064x}"),
            period: slot / 8192,
            kept: headers.len() as u32,
            capacity: 32,
            stale_at: 1_700_000_000 + (slot + 257) * 12,
            expires_at: 1_700_000_000 + (slot + 57344) * 12,
            paused,
            headers,
        },
    )
}

/// What an answer of the relay's query says. `None`: the relay is not set
/// up, or the answer says nothing usable.
fn relay_state(answer: &[u8]) -> Option<api::Relay> {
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
    relay.ready.then(|| api::Relay {
        current: false,
        network: relay.network,
        slot: relay.slot as u64,
        root: relay.root,
        time: relay.time as u64,
        period: relay.period as u64,
        kept: relay.kept as u32,
        capacity: relay.capacity as u32,
        stale_at: relay.stale_at as u64,
        expires_at: relay.expires_at as u64,
        paused: relay.paused,
        reason: relay.reason,
        headers: headers
            .unwrap_or_default()
            .into_iter()
            .take(MAX_HEADERS)
            .map(|h| api::Header {
                number: h.number as u64,
                hash: h.hash,
            })
            .collect(),
    })
}

/// An answer of the relay's live query, or its end.
fn relay_said(item: Result<Live>) {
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
    let _ = RELAY_SAID.try_with(Signal::notify_all);
    if changed {
        tell();
    }
}

/// Whether the bridge has said that it credited the vault's deposit of
/// this number: by its own event to the account it credited, or in
/// answer to a read. What is not known is not credited.
pub(crate) fn credited_said(id: u64) -> bool {
    KEPT.with(|kept| kept.borrow().credited.get(&id) == Some(&true))
}

/// THE RELAY AS ITS OWN APP SHOWS IT NOW, for an intent that a person's
/// press or return caused (their own proof of a deposit is made from the
/// headers it holds): the relay's plugin's live answer, opened here if no
/// view has it open (one that ended is opened anew: the person asked),
/// and waited for until it has answered once. NO NODE IS ASKED: the
/// relay's plugin answers from what its own service's events keep
/// current. `Ok(None)`: the relay is not set up. `Err`: the relay's app
/// gave no answer.
pub(crate) async fn relay_now() -> Result<Option<api::Relay>> {
    RELAY_WATCH.with(|relay| {
        let mut relay = relay.borrow_mut();
        if relay.as_ref().is_some_and(|r| r.ended) {
            *relay = None;
        }
    });
    loop {
        // (Made before looking: an answer that comes meanwhile is not
        // missed.)
        let said = RELAY_SAID.with(Signal::wait);
        watch_relay();
        let now = RELAY_WATCH.with(|relay| {
            relay
                .borrow()
                .as_ref()
                .map(|r| (r.ended, r.last.is_some(), r.said.clone()))
        });
        match now {
            Some((true, _, _)) | None => {
                return Err(pcp::Error::new(
                    "the Ethereum relay's app stopped answering",
                ))
            }
            Some((_, true, said)) => return Ok(said),
            Some(_) => said.await,
        }
    }
}

/// KEEPS THE RELAY'S LIVE ANSWER open (once), from when a view first
/// selects it.
fn watch_relay() {
    // (One that ended stays ended until a view opens a query anew
    // ([`serve`]): an end is not answered by asking again at once.)
    if RELAY_WATCH.with(|relay| relay.borrow().is_some()) {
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
    /// The query was opened by this app's own view: what is one account's
    /// is answered.
    own: bool,
    /// What this run selected and is not kept.
    needs: RefCell<Vec<Need>>,
    /// This run selected the relay's word.
    relay: Cell<bool>,
    /// This run selected the account's own wallet, and what is kept of it
    /// on the device is not held yet.
    wallet: Cell<bool>,
    /// This run shows coins to the account's own view, and the wallet's
    /// list (what a coin's contract says of itself) is not held yet.
    list: Cell<bool>,
    /// This run's answer shows what the chain has not said yet.
    pending: Cell<bool>,
    /// The query was opened as this one (counted from 1): a batch's
    /// detail that was read before is read again for it. 0: not said.
    opened: u64,
}

impl Root {
    /// A root for this app's own view. (For this crate's schema tests.)
    #[doc(hidden)]
    pub fn of_own_view() -> Root {
        Root {
            own: true,
            ..Root::default()
        }
    }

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

    /// What is one account's is for this app's own view.
    fn own(&self) -> std::result::Result<(), String> {
        if self.own {
            Ok(())
        } else {
            Err("this is the account's own: for the Ethereum bridge's own view".to_string())
        }
    }
}

/// THE BRIDGE'S COINS AS THEY ARE SHOWN: each with what the token service
/// calls its token (the wallet's word, where it has said) and, for this
/// app's own view (`own`), what its contract says of itself as the
/// account's own Ethereum wallet here holds it.
fn coins_shown(k: &Kept, public: &queries::Public, own: bool) -> Vec<api::Coin> {
    let names = k.names();
    let chain_id = public.bridge.as_ref().map(|bridge| bridge.chain_id);
    let fee = public
        .bridge
        .as_ref()
        .map_or(0, |bridge| bridge.withdrawal_fee);
    public
        .coins
        .iter()
        .map(|coin| {
            let called = names.and_then(|names| names.get(&coin.token));
            let eth = coin.is_eth();
            api::Coin {
                token: coin.token,
                // THE TOKEN SERVICE'S WORD, and nobody else's.
                name: called
                    .map(|(name, _)| name.clone())
                    .filter(|name| !name.is_empty()),
                label: match called {
                    Some((_, label)) if !label.is_empty() => label.clone(),
                    // (ETH's token: the bridge's service named it itself
                    // when it made it.)
                    _ if eth => ethbridge::TOKEN_NAME.to_string(),
                    _ => format!("{}.#{}", api::SERVICE, coin.token),
                },
                contract: match eth {
                    true => vec![],
                    false => crate::logic::bytes_of(&coin.contract).unwrap_or_default(),
                },
                decimals: coin.decimals,
                places: coin.places,
                reserve: coin.reserve,
                locked: coin.locked,
                // THE SERVICE'S RULE: its fee is in ETH, and is charged on
                // a withdrawal of ETH only.
                withdrawal_fee: match eth {
                    true => fee,
                    false => 0,
                },
                // A STRANGER'S WORD, marked as one: never the name above.
                said: match (own && !eth, chain_id) {
                    (true, Some(chain_id)) => crate::wallet::said_of(chain_id, &coin.contract),
                    _ => None,
                },
            }
        })
        .collect()
}

fn withdrawal_shown(w: queries::Withdrawal, coin: api::Coin) -> api::Withdrawal {
    api::Withdrawal {
        can_cancel: can_cancel(w.status),
        id: w.id,
        coin,
        address: w.receiver,
        amount: w.amount,
        fee: w.fee,
        created: w.created,
        status: w.status,
        batch: w.batch,
        pending: false,
    }
}

/// A batch as it is shown: how many payments it makes, and what it pays
/// of each of `coins` it pays any of, in their order.
fn batch_shown(b: queries::Batch, coins: &[api::Coin]) -> api::Batch {
    api::Batch {
        nonce: b.nonce,
        status: b.status,
        gathered: b.gathered,
        ready: b.ready(),
        count: b.payments.len() as u32,
        sums: coins
            .iter()
            .filter_map(|coin| {
                let (count, total) = b.of(coin.token);
                (count > 0).then(|| api::Sum {
                    coin: coin.clone(),
                    count,
                    total,
                })
            })
            .collect(),
        block: b.block,
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The account this answer is of: who is signed in where the plugin
    /// runs; empty for nobody. FOR THIS APP'S OWN VIEW: asked by anybody
    /// else, this field fails. A view that shows what is one account's
    /// (`mine`) selects it with what it shows, and shows nothing of an
    /// answer that names another.
    fn user(&self) -> std::result::Result<String, String> {
        self.own()?;
        Ok(host::user())
    }

    /// The bridge: its token, the Ethereum network and the vault it is
    /// bound to, whether it is stopped, its fees, its batch size, its
    /// treasury and the vault's three signers (its terms); and what is in
    /// the vault, what of it is locked for withdrawals, and the one batch
    /// outstanding (its totals). Null where the bridge is not set up on
    /// this network. Anybody's to see. Answered again when the bridge is
    /// set up and each time a deposit, a withdrawal, a cancellation or a
    /// batch moves a total (the service says its terms and its totals to
    /// everybody, whole; no read).
    //
    // (The token and the totals are ETH's: every coin's are `coins`.)
    fn bridge(&self) -> std::result::Result<Option<api::Bridge>, String> {
        Ok(match self.get(Need::Public)? {
            Some(Value::Public(public)) => public.of_eth().map(|b| api::Bridge {
                token: b.token,
                chain_id: b.terms.chain_id,
                vault: b.terms.vault,
                paused: b.terms.paused,
                fee_bps: b.terms.fee_bps,
                publisher_bps: b.terms.publisher_bps,
                next_fee_bps: b.terms.next_fee_bps,
                next_publisher_bps: b.terms.next_publisher_bps,
                next_fee_at: b.terms.next_fee_at,
                withdrawal_fee: b.terms.withdrawal_fee,
                batch_size: b.terms.batch_size,
                treasury: b.terms.treasury,
                signers: b
                    .terms
                    .signers
                    .into_iter()
                    .map(|s| api::Signer {
                        index: s.index,
                        provider: s.provider,
                        address: s.address,
                    })
                    .collect(),
                reserve: b.reserve,
                locked: b.locked,
                batch: b.terms.batch,
            }),
            _ => None,
        })
    }

    /// The bridge's coins, by their tokens (ETH, the first made, is
    /// first; at most 50): each with its token, what the token is CALLED
    /// (`name`, the token service's word, null until its token is named;
    /// `label`, what a view shows), its contract on Ethereum, the
    /// decimals the contract said and the places an amount has here, what
    /// is in the vault of it and what of that is locked. `said` (what the
    /// contract calls itself, a stranger's word) is answered to this
    /// app's own view alone, from the account's own wallet's list here;
    /// everything else is anybody's to see. Null until the bridge is
    /// read; empty where it is not set up. Answered again when the vault's
    /// registration of a coin is proven and each time a deposit, a
    /// withdrawal, a cancellation or a batch moves a coin's count (the
    /// service says the coin to everybody, whole; no read); when the
    /// wallet's app says what a token is called (as a token is named);
    /// and when the person changes their wallet's list of coins.
    fn coins(&self) -> std::result::Result<Option<Vec<api::Coin>>, String> {
        Ok(match self.get(Need::Public)? {
            Some(Value::Public(public)) => Some(self.shown(&public)),
            _ => None,
        })
    }

    /// What is the signed-in account's own at the bridge: what the bridge
    /// holds for it of each coin (`held`, one entry for each of the
    /// bridge's coins), its credited deposits (the newest first, at most
    /// 50) and its withdrawals, whatever became of them (the newest
    /// first, at most 50), each with its coin, and what the vault keeps
    /// for the addresses its paid withdrawals went to (`kept`, as an
    /// Ethereum node last said). Nobody signed in: nothing held, no rows.
    /// FOR THIS APP'S OWN VIEW: asked by anybody else, this field fails.
    /// Answered again when a deposit of the account's is credited and as
    /// a withdrawal of its own is asked for, cancelled, put into a batch
    /// or paid, here or on another device (the service says each to the
    /// account, whole; no read); at once, marked `pending`, when the user
    /// asks for or cancels one here; `held` follows the wallet's word on
    /// what this app holds for the account of each coin, as it changes;
    /// `kept` changes only when a view calls `wallet_read`.
    fn mine(&self) -> std::result::Result<Option<api::Mine>, String> {
        self.own()?;
        if host::user().is_empty() {
            return Ok(Some(api::Mine::default()));
        }
        // (Every row carries its coin, as the bridge says its coins: a
        // failure of that read is the `bridge` and `coins` fields', not
        // this one's.)
        let coins = match self.get(Need::Public) {
            Ok(Some(Value::Public(public))) => Some(self.shown(&public)),
            _ => None,
        };
        let mine = match self.get(Need::Mine)? {
            Some(Value::Mine(mine)) => Some(mine),
            _ => None,
        };
        let Some(coins) = coins else {
            return Ok(None);
        };
        let coin_of = |token: u32| coins.iter().find(|coin| coin.token == token).cloned();
        // What is held of each coin: the wallet's word where it is in
        // force for the coin, else one read of the bridge for all of them.
        let tokens: Vec<u32> = coins.iter().map(|coin| coin.token).collect();
        let said: Vec<Option<u64>> = KEPT.with(|kept| {
            let k = kept.borrow();
            let held = k.wallet_held();
            tokens
                .iter()
                .map(|token| held.and_then(|held| held.get(token).copied()))
                .collect()
        });
        let read = match said.iter().all(Option::is_some) || tokens.is_empty() {
            true => None,
            false => match self.get(Need::Held(tokens.clone()))? {
                Some(Value::Held(held)) => Some(held),
                _ => return Ok(None),
            },
        };
        let Some(mine) = mine else {
            return Ok(None);
        };
        let held = coins
            .iter()
            .enumerate()
            .map(|(at, coin)| api::Held {
                coin: coin.clone(),
                amount: said[at]
                    .or_else(|| read.as_ref().and_then(|read| read.get(at).copied()))
                    .unwrap_or(0),
            })
            .collect();
        let pending = KEPT.with(|kept| {
            kept.borrow()
                .pending
                .iter()
                .map(|p| p.did.clone())
                .collect::<Vec<_>>()
        });
        let chain_id = match self.get(Need::Public) {
            Ok(Some(Value::Public(public))) => public.bridge.map(|bridge| bridge.chain_id),
            _ => None,
        };
        let mut shown = api::Mine {
            held,
            // (A row of a coin that is not held here, one past the first
            // 50, is left out: it is never shown as another coin's.)
            deposits: mine
                .deposits
                .into_iter()
                .filter_map(|d| {
                    Some(api::Deposit {
                        coin: coin_of(d.token)?,
                        id: d.id,
                        amount: d.amount,
                        credited: d.credited,
                        fee: d.fee,
                        bounty: d.bounty,
                        publisher: d.publisher,
                        block: d.block,
                    })
                })
                .collect(),
            withdrawals: mine
                .withdrawals
                .into_iter()
                .filter_map(|w| Some(withdrawal_shown(w.clone(), coin_of(w.token)?)))
                .collect(),
            kept: chain_id
                .map(crate::wallet::kept_shown)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(contract, address, amount)| {
                    let coin = coins
                        .iter()
                        .find(|coin| crate::queries::hex(&coin.contract) == contract)?;
                    // (The vault counts in the coin's smallest part; a
                    // unit here is 10^(decimals - places) of them.)
                    let unit =
                        10u128.checked_pow(coin.decimals.saturating_sub(coin.places) as u32)?;
                    let units = crate::evm::small_u128(&amount)? / unit;
                    (units > 0).then(|| api::Kept {
                        coin: coin.clone(),
                        address: crate::logic::bytes_of(&address).unwrap_or_default(),
                        amount: u64::try_from(units).unwrap_or(u64::MAX),
                    })
                })
                .collect(),
        };
        // What the user did here and the chain has not said yet,
        // oldest first: the newest asked for ends up first.
        for did in pending {
            self.pending.set(true);
            match did {
                Did::Withdraw {
                    token,
                    address,
                    amount,
                    fee,
                } => {
                    // (Asked of a coin that is held: `withdraw` refuses
                    // any other.)
                    if let Some(coin) = coin_of(token) {
                        shown.withdrawals.insert(
                            0,
                            api::Withdrawal {
                                id: 0,
                                coin,
                                address,
                                amount,
                                fee,
                                created: 0,
                                status: status::QUEUED,
                                batch: None,
                                can_cancel: false,
                                pending: true,
                            },
                        )
                    }
                }
                Did::Cancel { request } => {
                    if let Some(row) = shown.withdrawals.iter_mut().find(|w| w.id == request) {
                        row.status = status::CANCELLED;
                        row.can_cancel = false;
                        row.pending = true;
                    }
                }
            }
        }
        Ok(Some(shown))
    }

    /// The batches of withdrawals, the newest first (at most 20): each
    /// with its number, whether it is settled, which signers' signatures
    /// are gathered, whether its call can be sent to the vault, how many
    /// payments it makes and what it pays coin by coin (`sums`), and the
    /// Ethereum block whose proof settled it. Anybody's to see: a batch
    /// is what the vault is asked to pay, public on Ethereum. Answered
    /// again when a batch is made, a signature gathered, and a batch's
    /// execution proven (the service says the batch to everybody, whole;
    /// no read).
    fn batches(&self) -> std::result::Result<Option<Vec<api::Batch>>, String> {
        Ok(match self.get(Need::Public)? {
            Some(Value::Public(public)) => {
                let coins = self.shown(&public);
                Some(
                    public
                        .batches
                        .into_iter()
                        .map(|batch| batch_shown(batch, &coins))
                        .collect(),
                )
            }
            _ => None,
        })
    }

    /// What the batch `nonce` pays and how it is signed: its payments as
    /// Ethereum will see them (the coin, the address and the amount;
    /// never whose), the digest the signers sign, for each of the three
    /// signers whether its provider has published its signature, and the
    /// call to the vault once two signatures are gathered. Null for no
    /// batch. Anybody's to see. `published` is the SIGNING APP'S, AS OF
    /// WHEN THE BATCH WAS READ: the bridge is not told when a signature
    /// is published. Read each time a view opens a query that selects it,
    /// and again when the bridge says the batch changed (a signature
    /// gathered, its execution proven); between the two, nothing says a
    /// signature was published.
    fn batch(&self, nonce: u64) -> std::result::Result<Option<api::BatchDetail>, String> {
        // (Read for each query that is opened: what was read before this
        // one was opened is let go of, and noted as needed.)
        let need = Need::Batch(nonce);
        KEPT.with(|kept| {
            let mut k = kept.borrow_mut();
            if k.reads
                .get(&need)
                .is_some_and(|read| read.opened < self.opened)
            {
                k.reads.remove(&need);
            }
        });
        // (Each payment carries its coin, as the bridge says its coins.)
        let coins = match self.get(Need::Public) {
            Ok(Some(Value::Public(public))) => self.shown(&public),
            _ => vec![],
        };
        Ok(match self.get(need)? {
            Some(Value::Batch(detail)) => detail.map(|d| api::BatchDetail {
                nonce: d.batch.nonce,
                // (A payment of a coin that is not held here, one past
                // the first 50, is left out: never shown as another's.)
                payments: d
                    .batch
                    .payments
                    .into_iter()
                    .filter_map(|p| {
                        Some(api::Payment {
                            coin: coins.iter().find(|coin| coin.token == p.token)?.clone(),
                            address: p.receiver,
                            amount: p.units,
                        })
                    })
                    .collect(),
                digest: d.batch.digest,
                published: d.published,
                call: d.call,
            }),
            _ => None,
        })
    }

    /// For each of the vault's deposits (its number on the vault), in the
    /// order given: whether the bridge has credited it. At most 32; more
    /// is this field's failure. The vault's deposits are public on
    /// Ethereum; this says nothing of whose they are. Answered again when
    /// a deposit of the signed-in account's is credited (the service says
    /// it to the account; no read); another account's is as of when it
    /// was read.
    fn credited(&self, ids: Vec<u64>) -> std::result::Result<Option<Vec<bool>>, String> {
        if ids.len() > MAX_IDS {
            return Err(format!("at most {MAX_IDS} deposits at a time"));
        }
        let known = KEPT.with(|kept| {
            let k = kept.borrow();
            ids.iter()
                .map(|id| k.credited.get(id).copied())
                .collect::<Vec<Option<bool>>>()
        });
        let mut missing: Vec<u64> = ids
            .iter()
            .zip(&known)
            .filter(|(_, known)| known.is_none())
            .map(|(id, _)| *id)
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

    /// The Ethereum relay the bridge's proofs are checked against, as the
    /// relay's own app says it: the network it follows, the beacon block
    /// it holds as final, when it goes stale, whether it is stopped, and
    /// the execution headers it took last (at most 100, the newest taken
    /// first). `current`: the relay's app is told each change as it
    /// happens. Anybody's to see. Null until the relay's app has
    /// answered, and where the relay is not set up; this field's failure
    /// when the relay's app stopped answering. Answered again as the
    /// relay's finality moves on and as it takes each header (the relay's
    /// app's live answer; no read).
    fn relay(&self) -> std::result::Result<Option<api::Relay>, String> {
        self.relay.set(true);
        match relay_shown() {
            RelayShown::Nothing => Ok(None),
            RelayShown::Ended => Err("the Ethereum relay's app stopped answering".to_string()),
            RelayShown::Said(current, said) => Ok(Some(api::Relay { current, ..said })),
        }
    }

    /// The signed-in account's own Ethereum wallet on this device, on the
    /// network the bridge is bound to: the vault's state, the wallets in
    /// it and the one shown, its addresses, the coins on the person's
    /// list, what each address holds of each as an Ethereum node last
    /// said, and what the wallet sent. Null for nobody signed in and where
    /// the bridge is not set up. FOR THIS APP'S OWN VIEW: asked by anybody
    /// else, this field fails. WHAT AN ADDRESS HOLDS IS AS OF `asOf`: it is
    /// read only when a view calls `wallet_read`, never because time
    /// passed, and it is the node's word, which nothing here proves.
    /// Answered again when an intent of the wallet's changed what is held:
    /// the vault was asked (`wallet_open`), a read began or ended, a coin
    /// was added or taken off, something was sent.
    fn wallet(&self) -> std::result::Result<Option<api::Wallet>, String> {
        self.own()?;
        Ok(self.chain()?.and_then(|chain_id| {
            let shown = crate::wallet::wallet_shown(chain_id);
            if shown.is_none() {
                self.wallet.set(true);
            }
            shown
        }))
    }

    /// The Ethereum nodes the wallet asks on the network the bridge is
    /// bound to, and the signed-in account's choices about them on this
    /// device: the nodes the app names (none for a network it names none
    /// for) and the person's own if they gave one, which of them is asked
    /// first, whether the next is asked when one does not answer, and
    /// each node's state when it was last asked (allowed or not by the
    /// person, answering or not and why, when it last answered). Null for nobody signed in and where
    /// the bridge is not set up. FOR THIS APP'S OWN VIEW: asked by anybody
    /// else, this field fails. A node's state is as of when the wallet
    /// last asked it: nothing asks one to see whether it answers.
    /// Answered again when a choice is changed and when a read, a quote
    /// or a send asked a node.
    fn servers(&self) -> std::result::Result<Option<api::Servers>, String> {
        self.own()?;
        Ok(self.chain()?.and_then(|chain_id| {
            let shown = crate::wallet::servers_shown(crate::wallet::List::Nodes, chain_id);
            if shown.is_none() {
                self.wallet.set(true);
            }
            shown
        }))
    }

    /// The BEACON nodes a person's own proof of finality is asked of on
    /// the network the bridge is bound to, and the signed-in account's
    /// choices about them on this device: as `servers`, of the other
    /// kind of node (the two lists are apart: a beacon node answers
    /// nothing a wallet asks, and an Ethereum node proves no finality).
    /// Null for nobody signed in and where the bridge is not set up. FOR
    /// THIS APP'S OWN VIEW: asked by anybody else, this field fails. A
    /// node's state is as of when a read of the person's deposits last
    /// asked it: nothing asks one to see whether it answers.
    fn beacons(&self) -> std::result::Result<Option<api::Servers>, String> {
        self.own()?;
        Ok(self.chain()?.and_then(|chain_id| {
            let shown = crate::wallet::servers_shown(crate::wallet::List::Beacons, chain_id);
            if shown.is_none() {
                self.wallet.set(true);
            }
            shown
        }))
    }

    /// THE DEPOSITS THE SIGNED-IN ACCOUNT BRINGS OVER ITSELF, on the
    /// network the bridge is bound to: each one this wallet sent
    /// (`movein_send`) or the person named by its Ethereum transaction's
    /// hash (`deposit_add`), with how far it has come (sent, in a block,
    /// final on Ethereum, its proof ready, credited, or nothing to bring
    /// over), how many steps the press would publish, and what there is
    /// to say of it in words: when to come back, what is sent. KEPT ON
    /// THIS DEVICE ONLY (`kept` says so in words). Null for nobody signed
    /// in and where the bridge is not set up. FOR THIS APP'S OWN VIEW:
    /// asked by anybody else, this field fails. A DEPOSIT'S STATE IS AS
    /// OF THE LAST READ THE PERSON CAUSED (`deposit_read`,
    /// `deposit_add`): nothing reads because time passed. ONE THING IS
    /// SAID WITH NO READ: a deposit the bridge says it credited (its own
    /// event to the account it credited, whoever brought the deposit
    /// over) says credited at once, where its receipt was read here
    /// before. Answered again when one of those intents, `movein_send`,
    /// `deposit_bring` or `deposit_forget` changed what is held, and when
    /// the bridge says so.
    fn moves(&self) -> std::result::Result<Option<api::OwnDeposits>, String> {
        self.own()?;
        Ok(self.chain()?.and_then(|chain_id| {
            let shown = crate::own::moves_shown(chain_id, &credited_said);
            if shown.is_none() {
                self.wallet.set(true);
            }
            shown
        }))
    }
}

impl Root {
    /// The coins of `public` as this run shows them. For this app's own
    /// view of a signed-in account, what a contract says of itself is
    /// the wallet's list on the device, which is read first where it is
    /// not held yet (nobody outside is asked).
    fn shown(&self, public: &queries::Public) -> Vec<api::Coin> {
        let own = self.own && !host::user().is_empty();
        if own && !crate::wallet::loaded() && !NO_LIST.with(Cell::get) {
            self.list.set(true);
        }
        KEPT.with(|kept| coins_shown(&kept.borrow(), public, own))
    }

    /// The Ethereum network the bridge is bound to, for who is signed in.
    /// None: nobody is, the bridge is not set up, or it is being read.
    fn chain(&self) -> std::result::Result<Option<u64>, String> {
        if host::user().is_empty() {
            return Ok(None);
        }
        Ok(match self.get(Need::Public)? {
            Some(Value::Public(public)) => public.bridge.map(|bridge| bridge.chain_id),
            _ => None,
        })
    }
}

/// The most rounds of reads one answer takes: the reads, and one more for
/// each made again because an event came while it was on its way.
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
/// to have changed it. `own`: it was opened by this app's own view.
pub async fn evaluate(query: &[u8], own: bool, opened: u64) -> Result<Live> {
    for _ in 0..MAX_ROUNDS {
        // (Each round: who is signed in may have changed while a read was on its way.)
        settle_kept();
        let (answer, needs, relay, pending, wallet, list) = {
            let root = Root {
                own,
                opened,
                ..Root::default()
            };
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (
                answer,
                root.needs.take(),
                root.relay.get(),
                root.pending.get(),
                root.wallet.get(),
                root.list.get(),
            )
        };
        watch_wallet();
        if relay {
            watch_relay();
        }
        // The account's own Ethereum wallet, where a view selected it and
        // what is kept of it on the device is not held yet: read from the
        // host's tables (nobody outside is asked), and the query is run
        // again over it.
        if wallet && needs.is_empty() {
            crate::wallet::load().await?;
            continue;
        }
        // The same for the coins shown to the account's own view: what a
        // coin's contract says of itself is the wallet's list. A client
        // that keeps no tables shows the coins without it.
        if list && needs.is_empty() {
            if crate::wallet::load().await.is_err() {
                NO_LIST.with(|no| no.set(true));
            }
            continue;
        }
        if needs.is_empty() {
            return Ok(Live {
                block: BLOCK.with(Cell::get),
                pending,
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
            let (count, folds, opens) = (
                KEPT.with(|kept| kept.borrow().count(&need)),
                FOLDS.with(Cell::get),
                OPENS.with(Cell::get),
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
                    // Whether a deposit is credited is kept by deposit: a
                    // view that asks about one more is read that one.
                    (Need::Credited(ids), Ok(Value::Credited(credited))) => {
                        for (id, credited) in ids.iter().zip(credited) {
                            // (An event may have said it meanwhile.)
                            let known = k.credited.entry(*id).or_insert(false);
                            *known |= credited;
                        }
                    }
                    (_, value) => {
                        if matches!(need, Need::Held(_)) {
                            // (What was read of the coins before: the
                            // bridge has another now.)
                            k.reads.retain(|other, _| !matches!(other, Need::Held(_)));
                        }
                        if need == Need::Mine && value.is_ok() {
                            // What the user did here, applied in a block
                            // this read is as of: the read has it.
                            k.pending.retain(|p| {
                                !p.applied
                                    .is_some_and(|applied| applied != 0 && applied <= block)
                            });
                        }
                        k.reads.insert(
                            need,
                            Read {
                                count,
                                block,
                                opened: opens,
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

/// Whether who is calling is this app's own view.
pub fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the newest block the plugin knew of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    // (Said once, as the query is opened: who opened it does not change.)
    let own = own_view();
    // OPENED (ANEW): a read that failed is made again (this is what a
    // view's "Try again" does; nothing else retries), and a wallet's or
    // the relay's query that ended is opened again. While the node sends
    // no events, opening is also the one moment anything is read again.
    let followed = FOLLOWED.with(Cell::get);
    NO_LIST.with(|no| no.set(false));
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
    // (This query's number: see `batch`.)
    let opened = OPENS.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let changed = CHANGED.with(Signal::clone);
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let mut item = evaluate(&query, own, opened).await?;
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
    let mut updates = host::subscribe("query { bridge { token } }");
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
