//! The plugin's state: tables, as a service has them, and the task that
//! keeps them current.
//!
//! Transient tables mirror the service's rows for the signed-in user. They
//! are filled from the answer to one query on the event socket and kept
//! current by the events that follow it; nothing here polls. `Watched` is
//! persistent: kept by the host, for this device.
//!
//! The fold itself (`View`, `apply_bodies`) is the legacy plugin's
//! `logic.rs`. After every step the view is written out as rows
//! (`logic::wallet`), compared with what the tables hold, and only what
//! changed is written and told to the views.

use crate::api::{self, events, sync};
use crate::logic::{self, WalletData};
use crate::picture;
use crate::plugin::{read_as_of, AsOf};
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, host, table, Batch, Notify, Page, Result, Signal, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use tokens_core::view::View;

// ---------------------------------------------------------------------
// Tables

/// THE NUMBER A KEY HOLDS AN ACCOUNT AS. A row's members hold an account
/// as text (a spelling, or the `#` text of a hashed account's number: two
/// texts of one account); its KEY holds the account's number, so that a
/// row is found whichever text names the account. 0: no account.
pub fn key_account(account: &str) -> u64 {
    kept::number_of(account).unwrap_or(0)
}

/// A token something of the user's mentions, or that is watched.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Token {
    pub id: u32,
    pub info: api::TokenInfo,
}
table!(Token, transient, u32, |row| row.id);

/// The user's figures for one token. Amounts are decimal text.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Balance {
    pub token_id: u32,
    pub amount: String,
    pub held_for_me: String,
    pub held_for_others: String,
    pub state: String,
    pub frozen: bool,
    /// The user has accepted the token: this is a balance, not only a
    /// line for something that waits or is held.
    pub accepted: bool,
}
table!(Balance, transient, u32, |row| row.token_id);

/// A transfer that waits to be accepted: sent to the user, or by the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    pub token_id: u32,
    pub creditor: String,
    pub debitor: String,
    pub tag: u64,
    pub amount: String,
    pub memo: String,
    pub frozen: bool,
}
// (Keyed by the two accounts' numbers: `key_account`.)
table!(Waiting, transient, (u32, u64, u64, u64), |row| (
    row.token_id,
    key_account(&row.creditor),
    key_account(&row.debitor),
    row.tag
));

/// What another account holds for the user (not a waiting transfer).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HeldRow {
    pub token_id: u32,
    pub custodian: String,
    pub kind: u8,
    pub tag: u64,
    pub amount: String,
    pub withdrawable: bool,
    pub whole_only: bool,
    pub frozen: bool,
}
// (Keyed by the keeper's number: `key_account`.)
table!(HeldRow as "Held", transient, (u32, u64, u8, u64), |row| (
    row.token_id,
    key_account(&row.custodian),
    row.kind,
    row.tag
));

/// One row: whether what the tables say is current.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sync {
    pub id: u8,
    pub user: String,
    pub block: u32,
    /// `api::sync::*`
    pub status: String,
    pub reason: String,
}
table!(Sync, transient, u8, |row| row.id);

/// What the user asked for and what became of it. Keyed so that the newest
/// comes first.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RequestRow {
    pub newest_first: u64,
    pub request: api::Request,
}
table!(RequestRow as "Request", transient, u64, |row| row.newest_first);

impl RequestRow {
    pub fn of(request: api::Request) -> RequestRow {
        RequestRow {
            newest_first: u64::MAX - request.id,
            request,
        }
    }
}

/// Tokens shown though none is held. Kept by the host, for this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Watched {
    pub token: u32,
}
table!(Watched, persistent, u32, |row| row.token);

/// A token the user issues: one it created (a token's issuer never
/// changes). The list changes only by the user's own `create`: it is read
/// once, and again when the service says the user created a token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Issued {
    pub token_id: u32,
    pub info: api::TokenInfo,
}
table!(Issued, transient, u32, |row| row.token_id);

/// A standing permission: the legacy plugin's `Permission` (its rules are
/// `standing.rs`, reused), packed. Kept by the host, for this device and
/// this user: the chain holds nothing of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StandingRow {
    pub app: String,
    pub token_id: u32,
    pub permission: Vec<u8>,
}
table!(StandingRow as "Standing", persistent, (String, u32), |row| (row.app.clone(), row.token_id));

/// THE READ GRANT (`../APP-READ-GRANT.md`): an app one user was asked about
/// reading their balances and which tokens they have accepted or
/// rejected, and the answer. One row for a user and an app: what one
/// account of this device allowed says nothing for another.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reader {
    pub user: String,
    pub app: String,
    pub allowed: bool,
}
// (Keyed by the numbers of the user and of the app: `key_account`.)
table!(Reader, persistent, (u64, u64), |row| (
    key_account(&row.user),
    key_account(&row.app)
));

/// What this device recorded of a sub-account when it was made here, by
/// its tag: its type, which the chain forgets when the sub-account is
/// emptied and gone. (Its name is not kept: the tag is the name's code,
/// `api::tag_of_name`, and the name is read back from it.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SubName {
    pub tag: u64,
    pub kind: u8,
}
table!(SubName, persistent, u64, |row| row.tag);

/// What another app asked that the user decides in the wallet's own view.
/// Kept by the host, so that it is still there if the program (or a
/// browser's page) is not the same when the user decides, and when the
/// app that asked comes back for the answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub id: String,
    pub app: String,
    pub origin: String,
    /// `api::what::*`
    pub what: String,
    /// `api::decision::*`
    pub status: String,
    pub token_id: u32,
    pub each: String,
    pub total: String,
    pub days: u32,
    pub asked_at: u64,
    // (Added later: trailing optionals. A row written before has neither.)
    /// The account it was asked of.
    pub user: Option<String>,
    /// Until when it can be decided, seconds since 1970.
    pub decide_by: Option<u64>,
    /// For `what::PAYMENT`: exactly what was asked.
    pub payment: Option<PaymentAsked>,
    /// The limits of the standing permission the USER gave with the
    /// decision, as the permission holds them: never what was asked
    /// (`each` / `total` / `days` above, `payment.standing`), which stays
    /// as asked because the asker's retry is matched against it.
    pub given: Option<api::Limits>,
    /// For a request that is no payment (`what::ACCEPT`): where the user
    /// returns after deciding (a payment keeps its own).
    pub back: Option<String>,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// An address as a row keeps it: the chain's text for each part.
#[derive(Debug, Clone, Default, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Place {
    pub trustee: String,
    pub beneficiary: String,
    pub kind: u8,
    pub tag: u64,
}

/// The same place: by the NUMBERS of its accounts.
impl PartialEq for Place {
    fn eq(&self, other: &Place) -> bool {
        api::same_account(&self.trustee, &other.trustee)
            && api::same_account(&self.beneficiary, &other.beneficiary)
            && (self.kind, self.tag) == (other.kind, other.tag)
    }
}
impl Eq for Place {}

impl Place {
    /// One text for a key: "trustee.beneficiary.kind.tag" (the tag in
    /// decimal digits, 0 for none). The accounts are SPELLINGS: a place
    /// is made only of names an app gave as spellings
    /// (`plugin::place_name` refuses the `#` text of a number), and a
    /// spelling is the one text a person approves.
    pub fn key(&self) -> String {
        format!(
            "{}.{}.{}.{}",
            self.trustee, self.beneficiary, self.kind, self.tag
        )
    }
}

/// A payment another app asked for: what the user is shown, what an
/// approval covers, and what the wallet's action will carry.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PaymentAsked {
    /// With the token's places, and in the smallest unit.
    pub amount: String,
    pub units: u64,
    pub from: Place,
    pub to: Place,
    pub memo: String,
    /// The standing permission asked for with it.
    pub standing: Option<api::Limits>,
    /// Where the user returns: a path on the asker's origin, or empty.
    pub back: String,
}

/// A standing permission given on a payment request: for one app, one
/// token and one destination (`to`: `Place::key`). The rules and the
/// packing are `StandingRow`'s (`standing.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StandingTo {
    pub app: String,
    pub token_id: u32,
    pub to: String,
    pub place: Place,
    pub permission: Vec<u8>,
}
table!(StandingTo, persistent, (String, u32, String), |row| (
    row.app.clone(),
    row.token_id,
    row.to.clone()
));

/// That the user approved something here for (asker, sender, destination),
/// and when they first did. Written ONLY by an approval given in the
/// wallet's own view, in the same write as the decision: never by a
/// request, a decline, or a screen being opened. It is what an approval
/// screen's "you have not approved anything for <name> on this device
/// before" is read from.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Approved {
    pub user: String,
    pub asker: String,
    pub sender: String,
    /// `Place::key` of the destination; empty for a request without one.
    pub to: String,
    /// Seconds since 1970.
    pub first: u64,
}
// (Keyed by the numbers of the user, the asker and the sender:
// `key_account`. The destination is `Place::key`, a text: a place holds
// spellings only, never the `#` text of a number, which is refused where
// an app gives it (`plugin::place_name`); so it is one text for one
// place.)
table!(Approved, persistent, (u64, u64, u64, String), |row| (
    key_account(&row.user),
    key_account(&row.asker),
    key_account(&row.sender),
    row.to.clone()
));

pub fn decisions_changed() {
    emit().decisions_changed();
}

// ---------------------------------------------------------------------
// What is held outside the tables: the fold's own state

#[derive(Default)]
struct State {
    started: bool,
    /// The view the events are folded into. `None` until the first answer.
    view: Option<View>,
    /// WHO BILLS ON THE NETWORK, as the answer the view was read from
    /// said it (the same query, the same block: `logic::snapshot_query`).
    /// What the rows of the tables are WORDED with ([`bills`]): which
    /// escrow is the account's fuel. NO EVENT SAYS THAT THE SETTING
    /// CHANGED (only the account `transact` changes it): this is as of
    /// the last answer, and is read again when the subscription is opened
    /// again or the plugin is loaded anew. UNTIL THEN, AFTER A CHANGE OF
    /// THE SETTING, the rows of the tables are worded by the account that
    /// billed before. Nothing reads it on a timer.
    ///
    /// (Who may CALL is not decided from this: the refill and the first
    /// fuel ask the chain at each call, `plugin::billing_app_only`. And a
    /// page that reads the node itself words its rows by its own answer:
    /// a token's groups, a page of history.)
    bills: logic::WhoBills,
    /// What the senders of the view's waiting transfers said: in no row,
    /// read from the history when the view is read, and from each
    /// transfer's own event after that.
    memos: logic::Memos,
    /// THE PICTURE BEYOND THE WALLET: the details of tokens a query asked
    /// for (`pql`) that nothing of the user's mentions. They are not the
    /// wallet's (no table has them, no view is told of them); they are
    /// kept current by the same events, and are gone with the view when
    /// the subscription is read again.
    more: View,
    /// The view as rows, as the tables now hold it.
    shown: Option<WalletData>,
    status: &'static str,
    reason: String,
    /// Announced whenever the tables have been brought up to a block.
    synced: Signal,
    open_requests: u32,
    next_request: u64,
    /// THE WAITING TRANSFERS IN A TRANSACTION THIS PLUGIN SENT (`accept_all`)
    /// that the picture still holds: (token, sender, receiver, tag). A row
    /// is said `settling` while it is here ([`is_settling`]); it leaves
    /// when its transaction was not applied ([`settling_over`]). Once the
    /// events have taken the row away its mark is never read again (a
    /// waiting transfer's tag is its own, and does not come back); it is
    /// a few bytes that stay until the plugin is loaded anew.
    settling: std::collections::BTreeSet<(u32, String, String, u64)>,
    /// The tokens the user issues are to be read again.
    issued_stale: bool,
    /// They were read at least once.
    issued_read: bool,
    /// The user issues more tokens than the first page, which the table holds.
    issued_more: bool,
    /// The block the read of the tokens the user issues is for, from when
    /// it is first asked until the node answers it at that block or later
    /// ([`refresh_issued`]). `None`: no read of it is owed.
    issued_for: Option<u32>,
    /// The tokens the service said the user created whose details the
    /// node has not answered as of their block yet: each with the block
    /// of its event ([`issued_set`]).
    issued_owed: Vec<(u32, u32)>,
    /// The highest block the subscription brought, and when it last
    /// brought anything, by this device's clock (ms; 0: never).
    head: u32,
    heard_ms: u64,
    /// The liveness the views were last told (`api::live::*`).
    told: &'static str,
    /// The task that waits for a silence is running.
    watching: bool,
    /// The plugin's FLOOR: the block below which what the tables say is
    /// known to be behind the chain, because one of the user's own
    /// commands was applied in it (`applied`). 0: none yet.
    floor: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { status: sync::STARTING, told: api::live::STARTING, ..State::default() });
}

/// The state as a newly loaded module has it: what a RELOAD of the plugin
/// does to it. For a test that starts the plugin more than once in one
/// program (a chain test runs its cases one after another in one module,
/// where a native test has a thread, and so a state, of its own for each).
#[doc(hidden)]
pub fn as_new() {
    client_picture::as_new();
    kept::as_new();
    STATE.with(|s| {
        *s.borrow_mut() = State {
            status: sync::STARTING,
            told: api::live::STARTING,
            ..State::default()
        }
    });
}

/// What the views are told. Whatever is said here is also why an open
/// live query is answered again (`live::announce`): something of the
/// chain or of the user's settings changed.
fn emit() -> events::api::Proxy<Notify> {
    crate::live::announce(true);
    tell()
}

/// The views, told what is no change of the chain's or of the user's
/// settings (the block the tables came to, how current they are): an open
/// live query is evaluated again for it and makes no read.
fn tell() -> events::api::Proxy<Notify> {
    crate::live::announce(false);
    events::api::Proxy(Notify::views())
}

/// The account of the service that bills, for the words of the tables'
/// rows (`State::bills`, `logic::WhoBills::account`): what the answer
/// the tables were filled from said; empty where nobody bills, and where
/// no answer has said.
pub fn bills() -> String {
    STATE.with(|s| s.borrow().bills.account().to_string())
}

/// Whether the wallet's subscription has been answered a first time: what
/// `ready` waits for, asked without waiting. Fails as `ready` does where
/// the node refused the wallet's query and nothing was ever read.
pub fn answered() -> Result<bool> {
    STATE.with(|s| {
        let s = s.borrow();
        if s.shown.is_none() && s.status == sync::FAILED {
            return Err(pcp::Error::of(pcp::kind::REFUSED, s.reason.clone()));
        }
        Ok(s.shown.is_some())
    })
}

// ---------------------------------------------------------------------
// Liveness: from what the host gives (the subscription's updates), and a
// local clock for how long ago. Nothing is asked of the node for it.

/// The liveness now, in words.
pub fn liveness() -> api::Liveness {
    STATE.with(|s| {
        let s = s.borrow();
        crate::show::liveness(
            s.status,
            &s.reason,
            s.head,
            s.view.as_ref().map_or(0, |v| v.block),
            s.heard_ms,
            pcp::now_ms(),
        )
    })
}

/// THE BASIS OF A REFUSAL BEFORE SIGNING. The block the tables are current
/// as of, when a form may refuse on what they say (a balance, what an
/// account holds): only while the subscription is LIVE (followed by
/// events and heard from within `api::live::STALL_MS`), the tables hold
/// everything it has brought (`head`), and that is at or past the floor
/// (the block of the user's own last applied command). `None` otherwise
/// (not yet answered, ended and being asked for again, a snapshot, open
/// and silent, behind its own last command): what is held is only what
/// was HEARD, nothing is refused on it, and the chain's refusal is the truth.
pub fn basis() -> Option<u32> {
    STATE.with(|s| {
        let s = s.borrow();
        let block = s.shown.as_ref().map_or(0, |shown| shown.block);
        let quiet = if s.heard_ms == 0 {
            0
        } else {
            pcp::now_ms().saturating_sub(s.heard_ms)
        };
        let live = crate::show::live_state(s.status, quiet, s.heard_ms != 0) == api::live::LIVE;
        (live && block > 0 && block >= s.head && block >= s.floor).then_some(block)
    })
}

/// One of the user's own commands was applied: nothing is refused on the
/// tables until they are as of its block. Where the host named no block
/// the tables must at least have moved on from where they are now (the
/// contract says no more: the host's own floor is then the reply's stamp,
/// which a plugin is not told).
pub fn applied(block: Option<u32>) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let at = block
            .filter(|b| *b > 0)
            .unwrap_or_else(|| s.head.saturating_add(1));
        s.floor = s.floor.max(at);
    });
    // What the command changed may be something no event tells this
    // account (another account's balance the issuer froze, a holder it
    // recorded): what an open live query read of the node is read again,
    // once, now that the command is applied.
    crate::live::announce(true);
}

/// Tells the views the liveness if its state is not the one they were
/// last told (never for a block alone).
fn tell_liveness() {
    let now = liveness();
    let changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let state = crate::show::live_state(s.status, now.quiet_ms, s.heard_ms != 0);
        std::mem::replace(&mut s.told, state) != state
    });
    if changed {
        // (How current the wallet is, and nothing of the chain: an open
        // live query is evaluated again and makes no read for it.)
        tell().liveness_changed(now);
    }
}

/// The subscription brought something of `block`. A silence is waited
/// for by ONE sleeping task (the host's clock: nothing is asked of the
/// node), which ends when it has told of one and starts again with the
/// next news.
fn heard(block: u32) {
    let watch = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.head = s.head.max(block);
        s.heard_ms = pcp::now_ms();
        !std::mem::replace(&mut s.watching, true)
    });
    if watch {
        pcp::spawn(watch_for_silence());
    }
}

async fn watch_for_silence() -> Result<()> {
    loop {
        let (heard, quiet) = STATE.with(|s| {
            let s = s.borrow();
            (s.heard_ms, pcp::now_ms().saturating_sub(s.heard_ms))
        });
        // ONE-SHOT PER NEWS ARRIVAL, never a timer: each sleep below is for news that came (the first, or
        // news that arrived during the sleep before); when a sleep ends and nothing came, the task ENDS.
        let slept = quiet <= api::live::STALL_MS
            && host::sleep((api::live::STALL_MS - quiet + 100) as u32)
                .await
                .is_ok();
        let news = slept && STATE.with(|s| s.borrow().heard_ms != heard);
        if !news {
            // Silent for a stall's length (or a host without a clock to
            // wait by: a view's own clock says). Told once; the next news
            // starts the one wait again (`heard`).
            let live = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.watching = false;
                s.status == sync::LIVE
            });
            if live {
                tell_liveness();
            }
            return Ok(());
        }
    }
}

/// What the tables hold, as rows: the first page of each of the user's
/// lists, current as of `block()`. `None` before the first answer.
pub fn shown() -> Option<WalletData> {
    STATE.with(|s| s.borrow().shown.clone())
}

/// Every row the view holds, by token: its address as text and its
/// amount as the token writes it. For the three figures of each token
/// (`figures`); the rows are the first page of each of the user's lists,
/// kept current by events.
pub fn rows_by_token() -> BTreeMap<u32, Vec<(api::Address, String)>> {
    STATE.with(|s| {
        let s = s.borrow();
        let mut rows: BTreeMap<u32, Vec<(api::Address, String)>> = BTreeMap::new();
        let Some(view) = &s.view else { return rows };
        for ((token, addr), row) in &view.rows {
            let precision = view.tokens.get(token).map_or(0, |info| info.precision);
            let address = api::Address {
                trustee: logic::account_name(addr.trustee),
                beneficiary: logic::account_name(addr.beneficiary),
                kind: addr.kind,
                tag: addr.tag,
                name: String::new(),
            };
            rows.entry(*token)
                .or_default()
                .push((address, tokens_core::decimal::format(row.amount, precision)));
        }
        rows
    })
}

/// The decimal places and the label of every token the view holds, for a
/// notice's words (`logic::precisions`, the labels by their issuers'
/// spellings: `names::called`).
fn called_precisions(view: &View) -> BTreeMap<u32, (u8, String)> {
    view.tokens
        .iter()
        .map(|(id, info)| {
            let called = crate::names::called(token_info(&logic::token_details(*id, info)));
            (*id, (info.precision, called.label))
        })
        .collect()
}

/// A token as the tables and the events hold it. ITS LABEL IS MADE OF THE
/// TEXT OF ITS ISSUER'S NUMBER (`logic::token_label`), never of a
/// spelling: what a person reads is worded from it where it is read
/// (`names::called`).
pub fn token_info(details: &logic::TokenDetails) -> api::TokenInfo {
    api::TokenInfo {
        id: details.id,
        precision: details.precision,
        name: details.name.clone(),
        unrecallable: details.unrecallable,
        issued: details.issued.clone(),
        retired: details.retired.clone(),
        max_issued: details.max_issued.clone(),
        icon: details.icon.clone(),
        unfreezable: details.unfreezable,
        issuer: details.issuer.clone(),
        approves_holders: details.approves_holders,
        open_to_all: details.open_to_all,
        issuer_sees_all: details.issuer_sees_all,
        uncancellable: details.uncancellable,
        proxies: details.proxies,
        may_proxy: details.may_proxy,
        cancelled: details.cancelled,
        label: details.label.clone(),
        keeps_history: details.keeps_history,
    }
}

pub fn state_name(state: tokens_core::State) -> &'static str {
    match state {
        tokens_core::State::Ask => api::state::ASK,
        tokens_core::State::Accept => api::state::ACCEPT,
        tokens_core::State::Reject => api::state::REJECT,
    }
}

fn balance_row(line: &logic::BalanceLine) -> Balance {
    Balance {
        token_id: line.token_id,
        amount: line.amount.clone(),
        held_for_me: line.held_for_me.clone(),
        held_for_others: line.held_for_others.clone(),
        state: state_name(line.state).to_string(),
        frozen: line.frozen,
        accepted: line.accepted,
    }
}

fn waiting_row(line: &logic::PendingLine) -> Waiting {
    Waiting {
        token_id: line.token_id,
        creditor: line.creditor.clone(),
        debitor: line.debitor.clone(),
        tag: line.tag,
        amount: line.amount.clone(),
        memo: line.memo.clone(),
        frozen: line.frozen,
    }
}

fn held_row(line: &logic::HeldLine) -> HeldRow {
    HeldRow {
        token_id: line.token_id,
        custodian: line.custodian.clone(),
        kind: line.kind,
        tag: line.tag,
        amount: line.amount.clone(),
        withdrawable: line.withdrawable,
        whole_only: line.whole_only,
        frozen: line.frozen,
    }
}

pub fn balance_line(balance: &Balance, token: api::TokenInfo) -> api::BalanceLine {
    api::BalanceLine {
        token,
        amount: balance.amount.clone(),
        held_for_me: balance.held_for_me.clone(),
        held_for_others: balance.held_for_others.clone(),
        state: balance.state.clone(),
        frozen: balance.frozen,
        accepted: balance.accepted,
    }
}

/// The signed-in account as the chain numbers it; 0 for nobody.
pub fn me() -> Result<u64> {
    Ok(kept::me())
}

/// Rows of one kind by their key, to compare two states of the view.
fn keyed<R: pcp::Row + Clone>(rows: impl Iterator<Item = R>) -> BTreeMap<Vec<u8>, R> {
    rows.map(|row| (psio::to_key(&row.key()), row)).collect()
}

/// Queues the writes that turn `old` into `new`. Returns the rows that are
/// new or different, and those that are gone.
fn changes<R: pcp::Row + Clone + PartialEq>(
    batch: Batch,
    old: &BTreeMap<Vec<u8>, R>,
    new: &BTreeMap<Vec<u8>, R>,
) -> (Batch, Vec<R>, Vec<R>) {
    let mut batch = batch;
    let (mut changed, mut gone) = (Vec::new(), Vec::new());
    for (key, row) in new {
        if old.get(key) != Some(row) {
            batch = batch.put(row);
            changed.push(row.clone());
        }
    }
    for (key, row) in old {
        if !new.contains_key(key) {
            batch = batch.erase::<R>(&row.key());
            gone.push(row.clone());
        }
    }
    (batch, changed, gone)
}

/// Writes the view out to the tables: what changed since the last time, as
/// one group of writes, then the events that say so.
async fn publish(block: u32) -> Result<()> {
    let Some((new, old)) = STATE.with(|s| {
        let s = s.borrow();
        s.view
            .as_ref()
            .map(|view| (logic::wallet(view, &s.memos), s.shown.clone()))
    }) else {
        return Ok(());
    };
    // Nothing shown yet: an empty wallet of the same user. (The rest by
    // default, so that a member added to the record needs nothing here.)
    let old = old.unwrap_or_else(|| WalletData {
        user: new.user.clone(),
        ..WalletData::default()
    });
    let tokens = |data: &WalletData| {
        keyed(data.tokens.iter().map(|t| Token {
            id: t.id,
            info: token_info(t),
        }))
    };
    let (batch, tokens_changed, _) = changes(Batch::new(), &tokens(&old), &tokens(&new));
    // The spellings of the issuers of the tokens that are new or changed,
    // asked of the host together and before any view is told of them: a
    // view calls a token by its issuer's spelling (`names::called`), and
    // so do the events below. (The rows keep the label as it is.)
    kept::learn_of(
        tokens_changed
            .iter()
            .filter_map(|token| kept::number_of(&token.info.issuer)),
    )
    .await?;
    let balances = |data: &WalletData| keyed(data.balances.iter().map(balance_row));
    let (batch, balances_changed, balances_gone) = changes(batch, &balances(&old), &balances(&new));
    let waiting = |data: &WalletData| keyed(data.pending.iter().map(waiting_row));
    let (batch, waiting_changed, waiting_gone) = changes(batch, &waiting(&old), &waiting(&new));
    let held = |data: &WalletData| keyed(data.held_for_me.iter().map(held_row));
    let (batch, held_changed, held_gone) = changes(batch, &held(&old), &held(&new));
    // (The block the tables are current as of is bookkeeping: written with
    // every block, and not by itself a change anybody is told of.)
    let batch = batch.put_bookkeeping(&Sync {
        id: 0,
        user: host::user(),
        block,
        status: sync::LIVE.to_string(),
        reason: String::new(),
    });
    batch.commit().await?;

    let info = |id: u32| {
        new.tokens
            .iter()
            .chain(old.tokens.iter())
            .find(|t| t.id == id)
            .map(|t| crate::names::called(token_info(t)))
            .unwrap_or_else(|| api::TokenInfo {
                id,
                ..api::TokenInfo::default()
            })
    };
    // The wallet took a movement: the history may have changed.
    let moved = (old.since, old.moves) != (new.since, new.moves);
    // (The list of the tokens the user issues changes only when the user
    // creates one, `issued_set`; a token's changed details are put into
    // its row here, with no read.)
    let mut issued = false;
    for token in &tokens_changed {
        if let Some(mut row) = Table::<Issued>::new().get(&token.id).await? {
            if row.info != token.info {
                row.info = token.info.clone();
                Table::<Issued>::new().put(&row).await?;
                issued = true;
            }
        }
    }
    // (Said ONCE, with every row written: the event names no token and a
    // view reads the list again for it, however many rows changed. So
    // `issued_set`, `issued_gone` and `refresh_issued` say it.)
    if issued {
        emit().issued_changed();
    }
    let _ = moved;
    if moved && old.block != 0 {
        // (An open live query's newest page of history is read again;
        // nothing else a query selects changed by this alone.)
        crate::live::announce_moves();
        tell().history_changed(new.since, new.moves);
    }
    // THE MOST OF A KIND (`events::MAX_OF_A_KIND`): where more of a kind
    // changed in this step than that, ONE event that names none is said
    // in place of the single ones of that kind, and a view reads again;
    // up to it, each is said. So the step says at most
    // `events::MOST_OF_A_STEP` events however much changed: whoever
    // carries them to a view may refuse to begin more than a set number
    // at a time, and what is not carried is not said again.
    if tokens_changed.len() > events::MAX_OF_A_KIND {
        emit().many_tokens_changed();
    } else {
        for token in tokens_changed {
            emit().token_changed(crate::names::called(token.info));
        }
    }
    // (A line that changed and a line that went are the same event: one
    // count for both.)
    if balances_changed.len() + balances_gone.len() > events::MAX_OF_A_KIND {
        emit().many_balances_changed();
    } else {
        for balance in &balances_changed {
            emit().balance_changed(balance_line(balance, info(balance.token_id)));
        }
        for balance in &balances_gone {
            let zero = Balance {
                amount: "0".into(),
                held_for_me: "0".into(),
                held_for_others: "0".into(),
                frozen: false,
                ..balance.clone()
            };
            emit().balance_changed(balance_line(&zero, info(balance.token_id)));
        }
    }
    let escrow_tokens: BTreeSet<u32> = waiting_changed
        .iter()
        .chain(&waiting_gone)
        .map(|w| w.token_id)
        .chain(held_changed.iter().chain(&held_gone).map(|h| h.token_id))
        .collect();
    if escrow_tokens.len() > events::MAX_OF_A_KIND {
        emit().many_escrows_changed();
    } else {
        for token_id in escrow_tokens {
            emit().escrow_changed(token_id);
        }
    }
    let synced = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.shown = Some(new);
        s.status = sync::LIVE;
        s.reason.clear();
        s.synced.clone()
    });
    // (The tables and the view are whole now: an open live query that
    // was answered while they were being written is answered once more.)
    crate::live::settled();
    tell().synced(block);
    tell_liveness();
    synced.notify_all();
    Ok(())
}

/// What the senders of these waiting transfers said: ONE query of the
/// history for all of them. Nothing for a transfer whose sending event
/// could not be read.
pub async fn sent_memos(user: &str, waiting: &[logic::Waiting]) -> logic::Memos {
    let Ok(Some(query)) = logic::sent_memos_query(user, waiting) else {
        return logic::Memos::new();
    };
    match host::query(query).await {
        Ok(answer) => logic::sent_memos_from_json(&answer, waiting).unwrap_or_default(),
        Err(error) => {
            pcp::log(&format!(
                "the memos of the waiting transfers could not be read: {error}"
            ));
            logic::Memos::new()
        }
    }
}

/// Reads the details of the tokens the view has come to mention and does
/// not hold. (A separate query: they may be of a later block than the view.)
async fn supply_missing() -> Result<()> {
    let missing = STATE.with(|s| {
        s.borrow()
            .view
            .as_ref()
            .map(|v| v.missing_tokens())
            .unwrap_or_default()
    });
    if missing.is_empty() {
        return Ok(());
    }
    let answer = host::query(logic::tokens_query(&missing)).await?;
    let tokens = logic::tokens_from_json(&answer)?;
    STATE.with(|s| {
        if let Some(view) = s.borrow_mut().view.as_mut() {
            for (id, info) in tokens {
                view.supply_token(id, info);
            }
        }
    });
    Ok(())
}

/// The tokens the user chose to watch, from the host's storage.
async fn watch_list() -> Result<Vec<u32>> {
    let mut ids = Vec::new();
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let rows = Table::<Watched>::new().range(page).await?;
        ids.extend(rows.nodes().map(|w| w.token));
        if !rows.page_info.has_next_page || ids.len() >= logic::MAX_IDS {
            break;
        }
        page = Page::after(pcp::page::MAX_PAGE, rows.page_info.end_cursor);
    }
    Ok(logic::watch_list(&ids)?)
}

/// THE NOTICE THAT STANDS FOR THE NOTICES THAT WERE NOT SAID: `n` of them,
/// past the most of one update's events (`events::MAX_OF_A_KIND`). The
/// text of a notice like any other, with nothing before it: a notice is
/// one text, and none has a title of its own. IT IS READ BY ITSELF: a
/// client that shows one notice at a time shows this one, the last, and
/// none of those before it; so it names what it counts and leans on no
/// notice said before. (The count is of one update's events, which is not
/// always a whole block's: the words name no block.) ONE IS SAID AS ONE:
/// "1 more transfer: the history has it".
fn more_notices(n: usize) -> String {
    match n {
        1 => "1 more transfer: the history has it".to_string(),
        n => format!("{n} more transfers: the history has them"),
    }
}

/// One subscription, from its query's answer to its end. Returns why it
/// ended. `answered` is set once the query was answered.
async fn follow(answered: &mut bool) -> Result<String> {
    let user = host::user();
    let me = me()?;
    let watch = watch_list().await?;
    let query = logic::snapshot_query(Some(user.as_str()).filter(|u| !u.is_empty()), &watch)?;
    let mut updates = host::subscribe(query);
    while let Some(update) = updates.next().await {
        let update = match update {
            Ok(update) => update,
            Err(error) => return Ok(error.to_string()),
        };
        heard(update.block);
        match &update.answer {
            Some(answer) => {
                // The answer is the service's bytes; that they are JSON is
                // `logic`'s to know (the one module of query text and parsing).
                let answer = std::str::from_utf8(answer)
                    .map_err(|_| pcp::Error::new("the wallet's answer is not text"))?;
                // An answer that cannot be read (the service says the
                // query is not one of its: its shape changed) is no answer:
                // the stream is let go of, and the failure is the reason.
                let (view, bills) =
                    logic::wallet_from_snapshot(answer, me, update.block, &watch)
                        .map_err(|e| pcp::Error::of(pcp::kind::REFUSED, e.to_string()))?;
                *answered = true;
                // What the senders of the transfers that already wait
                // said is in no row: ONE query of the history for all of
                // them. A history that cannot be read (its index of
                // addresses is still being built) leaves them without a
                // memo and does not fail the wallet.
                let memos = sent_memos(&user, &logic::waiting_in(&view)).await;
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.more = View {
                        block: view.block,
                        since: view.since,
                        ..View::default()
                    };
                    s.view = Some(view);
                    // (Read with the view: who bills as of the same block.)
                    s.bills = bills;
                    s.memos = memos;
                    // (The list of the tokens the user issues is stale as
                    // of THIS answer: a read of it still owed for an
                    // answer before is now for this one's block.)
                    s.issued_stale = true;
                    s.issued_for = None;
                });
            }
            None => {
                // What somebody else did that concerns the user, in words,
                // from the events as they are (before they are folded in:
                // a view forgets a token nothing mentions any more).
                // (The accounts it names, by their spellings: asked of
                // the host together, once.)
                let told = kept::worded_now(|| {
                    STATE.with(|s| match s.borrow().view.as_ref() {
                        Some(view) => logic::block_events(view, update.block, &update.events)
                            .map(|events| {
                                logic::notices(
                                    me,
                                    &called_precisions(view),
                                    &events,
                                    &kept::written,
                                )
                            })
                            .unwrap_or_default(),
                        None => Vec::new(),
                    })
                })
                .await?;
                // THE MOST OF THEM (`events::MAX_OF_A_KIND`): that many are
                // said, in the order they have; where these events gave
                // more, ONE more notice says how many were not said. Each
                // notice is of a transfer the user is a party of, and the
                // history lists every one of those
                // (`tokens_core::log::accounts`; `history` leaves none
                // out): the last notice says where the rest are.
                let more = told.len().saturating_sub(events::MAX_OF_A_KIND);
                for notice in told.into_iter().take(events::MAX_OF_A_KIND) {
                    emit().notice(if notice.text.is_empty() {
                        notice.title
                    } else {
                        format!("{}: {}", notice.title, notice.text)
                    });
                }
                if more != 0 {
                    emit().notice(more_notices(more));
                }
                // A token the user created is in the list of the tokens
                // they issue from now on: the service says who created it
                // (`TokenCreated`), and the table follows.
                let created: Vec<u32> =
                    STATE.with(|s| match s.borrow().view.as_ref() {
                        Some(view) => logic::block_events(view, update.block, &update.events)
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|event| match event {
                                tokens_core::events::Event::TokenCreated {
                                    token, issuer, ..
                                } if issuer == me && me != 0 => Some(token),
                                _ => None,
                            })
                            .collect(),
                        None => Vec::new(),
                    });
                issued_set(created, update.block).await?;
                // And a token whose record was removed (a cancelled
                // token, swept) leaves that list: the service says so to
                // everybody (`TokenRemoved`).
                let removed: Vec<u32> = STATE.with(|s| match s.borrow().view.as_ref() {
                    Some(view) => logic::block_events(view, update.block, &update.events)
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|event| match event {
                            tokens_core::events::Event::TokenRemoved { token } => Some(token),
                            _ => None,
                        })
                        .collect(),
                    None => Vec::new(),
                });
                issued_gone(removed).await?;
                let complete = STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    let s = &mut *s;
                    let Some(view) = s.view.as_mut() else {
                        return true;
                    };
                    // (A block the view already covers changes nothing.)
                    let Some(events) = logic::block_events(view, update.block, &update.events)
                    else {
                        return true;
                    };
                    #[cfg(feature = "audit-faults")]
                    let events: Vec<_> = events
                        .into_iter()
                        .filter(|event| {
                            !(crate::faults::is(crate::faults::Fault::FoldDropsWaitingTransfers)
                                && matches!(event, tokens_core::events::Event::Transferred { to, .. }
                                    if to.kind == tokens_core::kind::WAITING))
                        })
                        .collect();
                    // (The number of the last transfer at each address,
                    // for a live query that says it: `live::last_change`.)
                    crate::live::note_transfers(&events);
                    let complete = view.apply_block(update.block, &events);
                    // (The same events for the tokens a query asked for:
                    // a view of nobody's takes what is public.)
                    s.more.apply_block(update.block, &events);
                    // A transfer that was just sent says its memo itself.
                    logic::keep_memos(&mut s.memos, view, &events);
                    complete
                });
                if !complete {
                    return Ok("an event took more than the wallet held".to_string());
                }
                #[cfg(feature = "audit-faults")]
                {
                    if crate::faults::is(crate::faults::Fault::ReadsAgainAfterEvents) {
                        let _ = host::query(logic::tokens_query(&[1])).await;
                    }
                    if crate::faults::is(crate::faults::Fault::SubscribesAgain) {
                        return Ok("lost: the fault".to_string());
                    }
                }
            }
        }
        supply_missing().await?;
        let block = STATE.with(|s| s.borrow().view.as_ref().map_or(update.block, |v| v.block));
        publish(block).await?;
        if STATE.with(|s| std::mem::take(&mut s.borrow_mut().issued_stale)) {
            // Not the wallet's own state, and a query of its own: read in
            // a task of its own, so that the events that follow are not
            // kept waiting for it. A failure is tried again at the next
            // change and does not end the subscription.
            // (Nor does an answer of before the block the tables are at:
            // it is not taken, and the read is made again, for the same
            // block, with the next update.)
            pcp::spawn(async {
                match refresh_issued().await {
                    Ok(AsOf::Taken(_)) => {}
                    Ok(AsOf::Behind) => STATE.with(|s| s.borrow_mut().issued_stale = true),
                    Err(error) => {
                        pcp::log(&format!(
                            "the tokens the user issues could not be read: {error}"
                        ));
                        STATE.with(|s| s.borrow_mut().issued_stale = true);
                    }
                }
                Ok(())
            });
        }
    }
    Ok("the subscription ended".to_string())
}

/// Keeps the tables current for as long as the instance lives: subscribe,
/// follow, and when that can no longer be trusted say so and start again.
/// The host answers the next subscription when the node is reachable, so
/// this waits on the host and never on a timer: also when the node refuses
/// the query itself (the state then says `failed` with the node's word,
/// reads that wait for a first answer fail, and the host asks again on its
/// schedule).
async fn keep_current() -> Result<()> {
    loop {
        let mut answered = false;
        let reason = match follow(&mut answered).await {
            Ok(reason) => reason,
            Err(error) => error.to_string(),
        };
        let (kind, text) = pcp::failure_parts(&reason);
        let (kind, text) = (kind.to_string(), text.to_string());
        // How the stream ended is the node's own word (the host passes it
        // on). `no-place`: the node answered and sends no events: what was
        // read stands and is shown, as a snapshot. Anything else: what is
        // held can no longer be trusted to be complete.
        let refused = !answered
            && (kind == pcp::kind::REFUSED
                || ![
                    pcp::kind::NO_PLACE,
                    pcp::kind::LOST,
                    pcp::kind::TOO_SLOW,
                    pcp::kind::RESET,
                    pcp::kind::HOST,
                ]
                .contains(&kind.as_str()));
        let status = if kind == pcp::kind::NO_PLACE && answered {
            sync::ANSWERED
        } else if refused {
            sync::FAILED
        } else {
            sync::STALE
        };
        if refused {
            // Asked again at once: the HOST holds the next subscription
            // back on its schedule (as it does after a lost connection or
            // a full node), for every plugin. Nothing spins, and nothing
            // here keeps a timer.
            pcp::log(&format!("the wallet could not be read: {reason}"));
        }
        let (had_view, waiting) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            // Before the first answer there is nothing to call stale; a
            // query the node refuses is said either way.
            if s.view.is_some() || refused {
                s.status = status;
            }
            s.reason = text.clone();
            (s.view.is_some(), s.synced.clone())
        });
        if refused {
            // The reads that wait for the first answer: there is none.
            waiting.notify_all();
        }
        if had_view {
            if let Some(mut row) = Table::<Sync>::new().get(&0).await? {
                row.status = status.to_string();
                row.reason = text.clone();
                Table::<Sync>::new().put(&row).await?;
            }
        }
        if status == sync::ANSWERED {
            emit().answered(block(), text);
        } else {
            emit().stale(text);
        }
        tell_liveness();
    }
}

/// The most tokens the picture holds the details of beyond the wallet's.
const MORE_TOKENS: usize = 100;

/// A COMPILED QUERY, answered from the picture or, if the picture does not
/// hold all it selects, by the query service (see `picture`).
///
/// From memory only while the picture is live: read, and followed by the
/// service's events without a break. Otherwise the query goes to the
/// service as it is, and nothing is learned from it.
pub async fn pql(query: Vec<u8>) -> Result<Vec<u8>> {
    // (A wallet the node refuses to read has no picture: the query is the
    // service's to answer or refuse.)
    let read = ready().await.is_ok();
    #[cfg(feature = "audit-faults")]
    let read = read && !crate::faults::is(crate::faults::Fault::ForwardsWhatItHolds);
    let held = STATE.with(|s| {
        let s = s.borrow();
        match s.view.as_ref() {
            Some(view) if read && s.status == sync::LIVE => Some(picture::answer(
                picture::Held::of(view, &s.more.tokens),
                &query,
                view.block,
            )),
            _ => None,
        }
    });
    let missed = match held {
        Some(Ok(answer)) => return Ok(answer),
        Some(Err(missed)) => Some(missed),
        None => None,
    };
    // THE WHOLE QUERY, to the service: its answer is the caller's.
    let answer = host::query_as(host::PQL, query).await?;
    // What it showed to be missing is added to the picture: the details
    // of the tokens asked for, each read WHOLE (not the members this query
    // happened to select: the dispatcher that answers a query has no
    // counterpart that reads an answer back into rows), so that any later
    // selection of them is answered from memory and the events keep them
    // current. A read that fails adds nothing; the next such query asks again.
    if let Some(missed) = missed {
        let wanted: Vec<u32> = STATE.with(|s| {
            let s = s.borrow();
            let room = MORE_TOKENS.saturating_sub(s.more.tokens.len());
            missed
                .tokens
                .into_iter()
                .filter(|id| !s.more.tokens.contains_key(id))
                .take(room)
                .collect()
        });
        if !wanted.is_empty() {
            if let Ok(text) = host::query(logic::tokens_query(&wanted)).await {
                if let Ok(tokens) = logic::tokens_from_json(&text) {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        for (id, info) in tokens {
                            s.more.watch(id);
                            s.more.supply_token(id, info);
                        }
                    });
                }
            }
        }
    }
    Ok(answer)
}

/// From `login`: starts the task that keeps the tables current. Once.
pub fn start() {
    let first = STATE.with(|s| !std::mem::replace(&mut s.borrow_mut().started, true));
    if first {
        pcp::spawn(keep_current());
    }
}

/// Returns once the tables have been filled a first time: a read that
/// arrives before the first answer simply awaits it.
///
/// Fails (`refused`, with the node's word) if the node refused the
/// wallet's query and nothing was ever read: there is no answer to wait
/// for. (The query is asked again, on the client's schedule; a read made
/// after it was answered succeeds.)
pub async fn ready() -> Result<()> {
    loop {
        let waiting = STATE.with(|s| {
            let s = s.borrow();
            if s.shown.is_none() && s.status == sync::FAILED {
                return Err(pcp::Error::of(pcp::kind::REFUSED, s.reason.clone()));
            }
            Ok((s.shown.is_none()).then(|| s.synced.wait()))
        })?;
        match waiting {
            Some(waiting) => waiting.await,
            None => return Ok(()),
        }
    }
}

/// Returns once the tables are current as of `block` or later.
pub async fn reached(block: u32) {
    loop {
        let waiting = STATE.with(|s| {
            let s = s.borrow();
            (s.view.as_ref().map_or(0, |v| v.block) < block).then(|| s.synced.wait())
        });
        match waiting {
            Some(waiting) => waiting.await,
            None => return,
        }
    }
}

pub fn summary() -> api::Summary {
    STATE.with(|s| {
        let s = s.borrow();
        let user = host::user();
        let (mut balances, mut for_me, mut from_me, mut held) = (0, 0, 0, 0);
        if let Some(shown) = &s.shown {
            balances = shown.balances.len() as u32;
            for_me = shown
                .pending
                .iter()
                .filter(|p| api::same_account(&p.debitor, &user))
                .count() as u32;
            from_me = shown.pending.len() as u32 - for_me;
            held = shown.held_for_me.len() as u32;
        }
        api::Summary {
            user,
            block: s.view.as_ref().map_or(0, |v| v.block),
            status: s.status.to_string(),
            reason: s.reason.clone(),
            balances,
            waiting_for_me: for_me,
            waiting_from_me: from_me,
            held_for_me: held,
            open_requests: s.open_requests,
            // The tables hold the first page of each list: where the
            // service said there are more, the counts are of that page.
            more_balances: s.shown.as_ref().map_or(false, |w| w.more_balances),
            more_waiting: s.shown.as_ref().map_or(false, |w| w.more_pending),
            more_held: s.shown.as_ref().map_or(false, |w| w.more_held),
        }
    })
}

/// The block the tables are current as of.
pub fn block() -> u32 {
    STATE.with(|s| s.borrow().view.as_ref().map_or(0, |v| v.block))
}

/// THE FLOOR OF A READ OF THE NODE made because something changed: the
/// block its answer must be of, or later. The block of the last event the
/// tables took (what they are current as of), or of the user's own last
/// applied command where that is later (`applied`): an answer of before
/// it does not have the change the read was made for. 0: none.
pub fn read_floor() -> u32 {
    STATE.with(|s| {
        let s = s.borrow();
        s.view.as_ref().map_or(0, |v| v.block).max(s.floor)
    })
}

/// Shows a token though none is held, from now on and after a restart.
pub async fn watch(token: u32, on: bool) -> Result<()> {
    if on {
        Table::<Watched>::new().put(&Watched { token }).await?;
    } else {
        Table::<Watched>::new().erase(&token).await?;
    }
    let changed = STATE.with(|s| match s.borrow_mut().view.as_mut() {
        Some(view) => {
            if on {
                view.watch(token)
            } else {
                view.unwatch(token)
            }
            true
        }
        None => false,
    });
    if changed {
        supply_missing().await?;
        publish(block()).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------
// The pending state of waiting transfers

/// These waiting transfers are in a transaction that was just sent: each
/// is `settling` from now, and the views are told (they read the list
/// again from the plugin; nothing is asked of the node).
pub fn settling_begins(rows: &[(u32, String, String, u64)]) {
    STATE.with(|s| s.borrow_mut().settling.extend(rows.iter().cloned()));
    told_of(rows);
}

/// Their transaction was not applied: they are as they were.
pub fn settling_over(rows: &[(u32, String, String, u64)]) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        for row in rows {
            s.settling.remove(row);
        }
    });
    told_of(rows);
}

/// Whether this waiting transfer is in a transaction this plugin sent.
pub fn is_settling(row: &Waiting) -> bool {
    STATE.with(|s| {
        s.borrow().settling.contains(&(
            row.token_id,
            row.creditor.clone(),
            row.debitor.clone(),
            row.tag,
        ))
    })
}

fn told_of(rows: &[(u32, String, String, u64)]) {
    let mut tokens: Vec<u32> = rows.iter().map(|row| row.0).collect();
    tokens.sort_unstable();
    tokens.dedup();
    for token in tokens {
        emit().escrow_changed(token);
    }
}

// ---------------------------------------------------------------------
// Requests

/// Records a command as asked. Returns its row.
pub async fn request_asked(what: String) -> Result<api::Request> {
    let id = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.next_request += 1;
        s.open_requests += 1;
        s.next_request
    });
    let request = api::Request {
        id,
        what,
        status: api::status::ASKED.to_string(),
        error: String::new(),
        transaction: String::new(),
        at: pcp::now_ms(),
        kind: String::new(),
    };
    Table::<RequestRow>::new()
        .put(&RequestRow::of(request.clone()))
        .await?;
    // (A command was given: nothing a live query selects changed yet.)
    tell().request_changed(request.clone());
    Ok(request)
}

/// A transaction's id as a record of the wallet's holds it: hex, and
/// nothing where the host states none.
pub fn id_text(applied: &host::Applied) -> String {
    applied.id.map(psio::to_hex_lower).unwrap_or_default()
}

/// Records what became of a command.
pub async fn request_done(
    mut request: api::Request,
    outcome: &Result<host::Applied>,
) -> Result<()> {
    match outcome {
        Ok(applied) => {
            request.status = api::status::CONFIRMED.to_string();
            request.transaction = id_text(applied);
        }
        Err(error) => {
            request.status = api::status::FAILED.to_string();
            request.error = error.text().to_string();
            request.kind = error.kind().to_string();
        }
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.open_requests = s.open_requests.saturating_sub(1);
    });
    Table::<RequestRow>::new()
        .put(&RequestRow::of(request.clone()))
        .await?;
    tell().request_changed(request);
    Ok(())
}

// ---------------------------------------------------------------------
// The tokens the user issues

async fn all_rows<R: pcp::Row + Clone>() -> Result<Vec<R>> {
    let mut rows = Vec::new();
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let got = Table::<R>::new().range(page).await?;
        rows.extend(got.nodes().cloned());
        if !got.page_info.has_next_page || rows.len() >= 10_000 {
            return Ok(rows);
        }
        page = Page::after(pcp::page::MAX_PAGE, got.page_info.end_cursor);
    }
}

/// Reads the tokens the user issues from the node and brings the `Issued`
/// table to it. True if anything changed (and the views were told).
///
/// THE BLOCK IT IS READ FOR: the block the tables are at when the read is
/// first asked ([`read_floor`]: the block the wallet's subscription was
/// answered at, which is what makes the list stale), kept until the node
/// answers at that block or later (`plugin::read_as_of`). An answer of
/// before it is not taken ([`AsOf::Behind`]): the table stays as it is,
/// the list does not count as read, and whoever asked makes the read
/// again, for the same block, when the plugin is next told something.
pub(crate) async fn refresh_issued() -> Result<AsOf<bool>> {
    let user = host::user();
    if user.is_empty() {
        return Ok(AsOf::Taken(false));
    }
    let floor = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let at = s.view.as_ref().map_or(0, |v| v.block).max(s.floor);
        *s.issued_for.get_or_insert(at)
    });
    // The first page: what the table holds. What is after it is read
    // from the node when a view asks for it (`issued_page`).
    let AsOf::Taken((answer, _)) = read_as_of(logic::issued_tokens_query(&user)?, floor).await?
    else {
        return Ok(AsOf::Behind);
    };
    let page = logic::issued_page_from_json(&answer)?;
    let new = keyed(page.tokens.into_iter().map(issued_row));
    let old = keyed(all_rows::<Issued>().await?.into_iter());
    let more_changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.issued_read = true;
        s.issued_for = None;
        std::mem::replace(&mut s.issued_more, page.more) != page.more
    });
    let (batch, changed, gone) = changes(Batch::new(), &old, &new);
    if changed.is_empty() && gone.is_empty() {
        if more_changed {
            emit().issued_changed();
        }
        return Ok(AsOf::Taken(false));
    }
    batch.commit().await?;
    emit().issued_changed();
    Ok(AsOf::Taken(true))
}

fn issued_row((token_id, info): (u32, tokens_core::view::TokenInfo)) -> Issued {
    Issued {
        token_id,
        info: token_info(&logic::token_details(token_id, &info)),
    }
}

/// Whether the user issues more tokens than the table holds.
pub fn issued_more() -> bool {
    STATE.with(|s| s.borrow().issued_more)
}

/// A page of the tokens the user issues after the token `after`, from the
/// node: a read at a block, not kept.
pub async fn issued_page(first: usize, after: &str) -> Result<(Vec<Issued>, bool)> {
    let answer = host::query(logic::issued_tokens_page_query(
        &host::user(),
        first as u32,
        after,
    )?)
    .await?;
    let page = logic::issued_page_from_json(&answer)?;
    Ok((page.tokens.into_iter().map(issued_row).collect(), page.more))
}

/// Whether the service said the user has more rows of a list than the
/// tables hold.
pub fn more_of(list: logic::List) -> bool {
    held_through(list).is_some()
}

/// The service's cursor of the last key the plugin's view holds of a
/// list; none if it holds the list whole (or holds nothing yet).
pub fn held_through(list: logic::List) -> Option<String> {
    STATE.with(|s| {
        s.borrow()
            .view
            .as_ref()
            .and_then(|view| logic::held_through(view, list))
    })
}

pub fn balance_of(line: &logic::BalanceLine) -> Balance {
    balance_row(line)
}
pub fn waiting_of(line: &logic::PendingLine) -> Waiting {
    waiting_row(line)
}
pub fn held_of(line: &logic::HeldLine) -> HeldRow {
    held_row(line)
}

/// Tells the views a standing permission was given, changed, used or
/// taken back.
pub fn permission_changed(app: &str, token: u32) {
    emit().permission_changed(app.to_string(), token);
}

/// Takes removed tokens out of the list of the tokens the user issues,
/// where they are in it, and tells the views.
async fn issued_gone(removed: Vec<u32>) -> Result<()> {
    if removed.is_empty() || !STATE.with(|s| s.borrow().issued_read) {
        return Ok(());
    }
    let table = Table::<Issued>::new();
    let mut changed = false;
    for token_id in removed {
        if table.get(&token_id).await?.is_some() {
            table.erase(&token_id).await?;
            changed = true;
        }
    }
    if changed {
        emit().issued_changed();
    }
    Ok(())
}

/// Puts the tokens the service said the user created (`TokenCreated`
/// with the user as the issuer) into the table of the tokens the user
/// issues. Nothing else changes that list: a token's issuer is the account
/// that created it, for good, so no row ever leaves it and nothing is read
/// again on a timer.
///
/// `block`: the block the events are of. Each new token is asked of the
/// node for its details BECAUSE of that event, so the read is for that
/// block (`plugin::read_as_of`). An answer of an earlier block, which does
/// not know a token made in this one, is not taken: the token stays OWED
/// with its block, and is asked for again, for that block, with the next
/// update of the subscription (this is called with every one). Before the
/// list was read a first time the tokens are owed too: its first read may
/// be of before their block.
async fn issued_set(created: Vec<u32>, block: u32) -> Result<()> {
    let owed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.issued_owed
            .extend(created.into_iter().map(|token| (token, block)));
        match s.issued_read {
            true => std::mem::take(&mut s.issued_owed),
            false => Vec::new(),
        }
    });
    let table = Table::<Issued>::new();
    let (mut changed, mut still) = (false, Vec::new());
    for (token_id, of) in owed {
        if table.get(&token_id).await?.is_some() {
            continue;
        }
        let AsOf::Taken((answer, _)) = read_as_of(logic::token_query(token_id), of).await? else {
            still.push((token_id, of));
            continue;
        };
        match logic::token_from_json(&answer)? {
            Some((id, info)) => table.put(&issued_row((id, info))).await?,
            None => {
                pcp::log(&format!("token {token_id} was created by the user in block {of}, and the node does not know it as of that block"));
                continue;
            }
        }
        changed = true;
    }
    if !still.is_empty() {
        STATE.with(|s| s.borrow_mut().issued_owed.extend(still));
    }
    if changed {
        emit().issued_changed();
    }
    Ok(())
}

/// The tokens the user issues, read a first time if they were not yet.
/// [`AsOf::Behind`]: the node answered that read from before the block
/// it is for ([`refresh_issued`]).
pub(crate) async fn issued_ready() -> Result<AsOf<()>> {
    if !STATE.with(|s| s.borrow().issued_read) {
        return Ok(refresh_issued().await?.map(|_| ()));
    }
    Ok(AsOf::Taken(()))
}
