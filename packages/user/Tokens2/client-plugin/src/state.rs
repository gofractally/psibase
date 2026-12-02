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
use psibase_client_plugin::{self as pcp, host, table, Batch, Notify, Page, Result, Signal, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use tokens2_core::view::View;

// ---------------------------------------------------------------------
// Tables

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
}
table!(Balance, transient, u32, |row| row.token_id);

/// A transfer that waits to be accepted: sent to the user, or by the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    pub token_id: u32,
    pub creditor: String,
    pub debitor: String,
    pub tag: String,
    pub amount: String,
    pub memo: String,
}
table!(Waiting, transient, (u32, String, String, String), |row| (
    row.token_id,
    row.creditor.clone(),
    row.debitor.clone(),
    row.tag.clone()
));

/// What another account holds for the user (not a waiting transfer).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HeldRow {
    pub token_id: u32,
    pub custodian: String,
    pub kind: u8,
    pub tag: String,
    pub amount: String,
    pub withdrawable: bool,
    pub whole_only: bool,
}
table!(HeldRow as "Held", transient, (u32, String, u8, String), |row| (
    row.token_id,
    row.custodian.clone(),
    row.kind,
    row.tag.clone()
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
        RequestRow { newest_first: u64::MAX - request.id, request }
    }
}

/// Tokens shown though none is held. Kept by the host, for this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Watched {
    pub token: u32,
}
table!(Watched, persistent, u32, |row| row.token);

// ---------------------------------------------------------------------
// What is held outside the tables: the fold's own state

#[derive(Default)]
struct State {
    started: bool,
    /// The view the events are folded into. `None` until the first answer.
    view: Option<View>,
    /// The view as rows, as the tables now hold it.
    shown: Option<WalletData>,
    status: &'static str,
    reason: String,
    /// Announced whenever the tables have been brought up to a block.
    synced: Signal,
    open_requests: u32,
    next_request: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { status: sync::STARTING, ..State::default() });
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

pub fn token_info(details: &logic::TokenDetails) -> api::TokenInfo {
    api::TokenInfo {
        id: details.id,
        precision: details.precision,
        symbol: details.symbol.clone(),
        unrecallable: details.unrecallable,
        issued: details.issued.clone(),
        burned: details.burned.clone(),
        max_issued: details.max_issued.clone(),
        icon_hash: details.icon_hash.clone(),
    }
}

pub fn state_name(state: tokens2_core::State) -> &'static str {
    match state {
        tokens2_core::State::Ask => api::state::ASK,
        tokens2_core::State::Accept => api::state::ACCEPT,
        tokens2_core::State::Reject => api::state::REJECT,
    }
}

fn balance_row(line: &logic::BalanceLine) -> Balance {
    Balance {
        token_id: line.token_id,
        amount: line.amount.clone(),
        held_for_me: line.held_for_me.clone(),
        held_for_others: line.held_for_others.clone(),
        state: state_name(line.state).to_string(),
    }
}

fn waiting_row(line: &logic::PendingLine) -> Waiting {
    Waiting {
        token_id: line.token_id,
        creditor: line.creditor.clone(),
        debitor: line.debitor.clone(),
        tag: line.tag.clone(),
        amount: line.amount.clone(),
        memo: line.memo.clone(),
    }
}

fn held_row(line: &logic::HeldLine) -> HeldRow {
    HeldRow {
        token_id: line.token_id,
        custodian: line.custodian.clone(),
        kind: line.kind,
        tag: line.tag.clone(),
        amount: line.amount.clone(),
        withdrawable: line.withdrawable,
        whole_only: line.whole_only,
    }
}

pub fn balance_line(balance: &Balance, token: api::TokenInfo) -> api::BalanceLine {
    api::BalanceLine {
        token,
        amount: balance.amount.clone(),
        held_for_me: balance.held_for_me.clone(),
        held_for_others: balance.held_for_others.clone(),
        state: balance.state.clone(),
    }
}

/// The signed-in account as the chain numbers it; 0 for nobody.
pub fn me() -> Result<u64> {
    Ok(logic::account_value(&host::user())?)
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
        s.view.as_ref().map(|view| (logic::wallet(view), s.shown.clone()))
    }) else {
        return Ok(());
    };
    // Nothing shown yet: an empty wallet of the same user. (The rest by
    // default, so that a member added to the record needs nothing here.)
    let old = old.unwrap_or_else(|| WalletData { user: new.user.clone(), ..WalletData::default() });
    let tokens = |data: &WalletData| keyed(data.tokens.iter().map(|t| Token { id: t.id, info: token_info(t) }));
    let (batch, tokens_changed, _) = changes(Batch::new(), &tokens(&old), &tokens(&new));
    let balances = |data: &WalletData| keyed(data.balances.iter().map(balance_row));
    let (batch, balances_changed, balances_gone) = changes(batch, &balances(&old), &balances(&new));
    let waiting = |data: &WalletData| keyed(data.pending.iter().map(waiting_row));
    let (batch, waiting_changed, waiting_gone) = changes(batch, &waiting(&old), &waiting(&new));
    let held = |data: &WalletData| keyed(data.held_for_me.iter().map(held_row));
    let (batch, held_changed, held_gone) = changes(batch, &held(&old), &held(&new));
    let batch = batch.put(&Sync {
        id: 0,
        user: host::user(),
        block,
        status: sync::LIVE.to_string(),
        reason: String::new(),
    });
    batch.commit().await?;

    let info = |id: u32| {
        new.tokens.iter().chain(old.tokens.iter()).find(|t| t.id == id).map(token_info).unwrap_or_else(|| {
            api::TokenInfo { id, ..api::TokenInfo::default() }
        })
    };
    for token in tokens_changed {
        emit().token_changed(token.info);
    }
    for balance in &balances_changed {
        emit().balance_changed(balance_line(balance, info(balance.token_id)));
    }
    for balance in &balances_gone {
        let zero = Balance { amount: "0".into(), held_for_me: "0".into(), held_for_others: "0".into(), ..balance.clone() };
        emit().balance_changed(balance_line(&zero, info(balance.token_id)));
    }
    let escrow_tokens: BTreeSet<u32> = waiting_changed
        .iter()
        .chain(&waiting_gone)
        .map(|w| w.token_id)
        .chain(held_changed.iter().chain(&held_gone).map(|h| h.token_id))
        .collect();
    for token_id in escrow_tokens {
        emit().escrow_changed(token_id);
    }
    let synced = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.shown = Some(new);
        s.status = sync::LIVE;
        s.reason.clear();
        s.synced.clone()
    });
    emit().synced(block);
    synced.notify_all();
    Ok(())
}

/// Reads the details of the tokens the view has come to mention and does
/// not hold. (A separate query: they may be of a later block than the view.)
async fn supply_missing() -> Result<()> {
    let missing = STATE.with(|s| s.borrow().view.as_ref().map(|v| v.missing_tokens()).unwrap_or_default());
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
        match &update.answer {
            Some(answer) => {
                *answered = true;
                let view = logic::view_from_snapshot(answer, me, update.block, &watch)?;
                STATE.with(|s| s.borrow_mut().view = Some(view));
            }
            None => {
                let complete = STATE.with(|s| match s.borrow_mut().view.as_mut() {
                    Some(view) => logic::apply_bodies(view, update.block, &update.events),
                    None => true,
                });
                if !complete {
                    return Ok("an event took more than the wallet held".to_string());
                }
            }
        }
        supply_missing().await?;
        let block = STATE.with(|s| s.borrow().view.as_ref().map_or(update.block, |v| v.block));
        publish(block).await?;
    }
    Ok("the subscription ended".to_string())
}

/// Keeps the tables current for as long as the instance lives: subscribe,
/// follow, and when that can no longer be trusted say so and start again.
/// The host answers the next subscription when the node is reachable, so
/// this waits on the host and never on a timer; only a subscription that
/// failed before it was answered (a query the node refuses) is tried again
/// after a pause, not at once.
async fn keep_current() -> Result<()> {
    loop {
        let mut answered = false;
        let reason = match follow(&mut answered).await {
            Ok(reason) => reason,
            Err(error) => error.to_string(),
        };
        if !answered {
            pcp::log(&format!("the wallet could not be read: {reason}"));
            host::sleep(3_000).await?;
        }
        let had_view = STATE.with(|s| {
            let mut s = s.borrow_mut();
            // Before the first answer there is nothing to call stale.
            if s.view.is_some() {
                s.status = sync::STALE;
            }
            s.reason = reason.clone();
            s.view.is_some()
        });
        if had_view {
            if let Some(mut row) = Table::<Sync>::new().get(&0).await? {
                row.status = sync::STALE.to_string();
                row.reason = reason.clone();
                Table::<Sync>::new().put(&row).await?;
            }
        }
        emit().stale(reason);
    }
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
pub async fn ready() {
    loop {
        let waiting = STATE.with(|s| {
            let s = s.borrow();
            (s.shown.is_none()).then(|| s.synced.wait())
        });
        match waiting {
            Some(waiting) => waiting.await,
            None => return,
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
            for_me = shown.pending.iter().filter(|p| p.debitor == user).count() as u32;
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
        }
    })
}

/// The block the tables are current as of.
pub fn block() -> u32 {
    STATE.with(|s| s.borrow().view.as_ref().map_or(0, |v| v.block))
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
    };
    Table::<RequestRow>::new().put(&RequestRow::of(request.clone())).await?;
    emit().request_changed(request.clone());
    Ok(request)
}

/// Records what became of a command.
pub async fn request_done(mut request: api::Request, outcome: &Result<host::Applied>) -> Result<()> {
    match outcome {
        Ok(applied) => {
            request.status = api::status::CONFIRMED.to_string();
            request.transaction = applied.id.clone();
        }
        Err(error) => {
            request.status = api::status::FAILED.to_string();
            request.error = error.to_string();
        }
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.open_requests = s.open_requests.saturating_sub(1);
    });
    Table::<RequestRow>::new().put(&RequestRow::of(request.clone())).await?;
    emit().request_changed(request);
    Ok(())
}
