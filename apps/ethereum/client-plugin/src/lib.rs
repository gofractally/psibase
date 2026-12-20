//! The ETH bridge's client plugin: `ethbridge`'s `/client-plugin.wasm`.
//!
//! What it holds of the chain is one row, the bridge's state, tagged with
//! the block it is as of. For a signed-in user it is LIVE: one
//! subscription answers the state at a block and then carries the
//! bridge's events, which are folded in (`stateChanged`) or passed on as
//! "read that list again" (`depositCredited`, `withdrawalChanged`,
//! `batchChanged`). Lists (the user's deposits and withdrawals, the
//! batches) are read from the node a page at a time, at a block, and are
//! not kept. Nothing polls.
//!
//! What is the user's own (their deposits, their withdrawals, what the
//! bridge holds for them, who they are) is answered to this app's own
//! view and to nobody else (`commanding`, `for_caller`): another app that
//! calls this plugin is told only what the bridge tells anybody.
//!
//! What no event of the bridge's says (a subscription carries ONE
//! service's events): that a signing provider published its signature
//! (`signhash`), and that Ethereum's finality moved (`ethrelay`). Both are
//! read when asked for (a batch that is opened; `refresh`).
//!
//! A proof of what happened on Ethereum (finality, a deposit, a batch's
//! execution) is published by `prove`: one transaction of the bridge's
//! action WITH ITS EVIDENCE (`host.submit_with`), the claim checked by
//! the relay's validator (`ethrelay+255`). The plugin is handed the proof; it has no source of one.
//!
//! It holds no Ethereum key and sends nothing to Ethereum: see
//! `ethbridge_client_api::EthCall`.

pub use ethbridge_client_api as api;
pub mod logic;

use api::{events, ApiHandler, Batch, Deposit, EthCall, Held, Receipt, Summary, Withdrawal};
use logic::{Event, State};
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, stamp, table, Connection, Error, Notify, Page, Remote,
    Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// The type of the escrow the bridge holds for an account at the token
/// service (`ethbridge.<account>.16`), which a withdrawal is taken from.
pub const HELD_KIND: u8 = 16;

/// The bridge's state as held, as a row: a table that is written says to
/// the client that this app's card may have changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HeldState {
    pub key: u8,
    pub summary: Summary,
}
table!(HeldState as "State", transient, u8, |row| row.key);

#[derive(Default)]
struct Memory {
    state: Option<State>,
    /// The block the state is as of.
    stamp: Option<stamp::Stamp>,
    /// Followed: events keep it current.
    live: bool,
    /// Why what is held can no longer be trusted, if so.
    stale: Option<String>,
    /// The first read has come back, with an answer or a failure.
    read_once: bool,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(Memory::default());
    /// Announced when the first read has come back.
    static FIRST_READ: pcp::Signal = pcp::Signal::new();
}

/// Until the first read has come back: a read asked for before then waits
/// for it instead of answering "nothing yet" (or asking the node twice).
async fn first_read() {
    if !MEMORY.with(|m| m.borrow().read_once) {
        FIRST_READ.with(|s| s.wait()).await;
    }
}

fn read_came_back() {
    MEMORY.with(|m| m.borrow_mut().read_once = true);
    FIRST_READ.with(|s| s.notify_all());
}

/// Forgets what is held: a new instance, for a test that starts the
/// plugin twice in one thread (an instance lives in a module's memory).
pub fn forget_for_tests() {
    MEMORY.with(|m| *m.borrow_mut() = Memory::default());
}

struct Bridge;

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// What a caller is told of the bridge's state: who is signed in is said
/// to this app's own view and to nobody else (the rest is the bridge's
/// own, the same for everybody).
fn for_caller(mut summary: Summary) -> Summary {
    if !own_view() {
        summary.user.clear();
    }
    summary
}

/// A command, and anything that is the user's own, is this app's own
/// view's to ask for, for a signed-in user.
fn commanding() -> Result<String> {
    if !own_view() {
        return Err(Error::new("this is for the ETH bridge's own view"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// A read of this app's own service, with the block the answer is of,
/// and never of a block before the one the state is as of: what an event
/// of block N said is in an answer of N or later, and a node can answer
/// a moment behind its own events.
///
/// A host may lack the newer services (they are additions: a browser
/// host has no `read_at` yet, an older one no `read`), and says so in its
/// own words, so any failure falls through to the service before it: the
/// plain read, then the plain query, which says no block. The last
/// failure is the caller's.
async fn read(query: String) -> Result<stamp::Stamped> {
    let known = MEMORY.with(|m| m.borrow().stamp.as_ref().map_or(0, |s| s.number));
    if known > 0 {
        if let Ok(answer) = host::read_at(query.clone(), known).await {
            return Ok(answer);
        }
    }
    if let Ok(answer) = host::read(query.clone()).await {
        return Ok(answer);
    }
    Ok(stamp::Stamped {
        body: host::query(query).await?.into_bytes(),
        block: None,
    })
}

fn block_of(read: &stamp::Stamped) -> u32 {
    read.block.as_ref().map_or(0, |b| b.number)
}

fn summary() -> Summary {
    MEMORY.with(|m| {
        let m = m.borrow();
        let mut summary = match &m.state {
            Some(state) => state.summary.clone(),
            None => Summary {
                user: host::user(),
                sync: api::sync::STARTING.to_string(),
                ..Summary::default()
            },
        };
        if m.state.is_some() {
            summary.sync = if m.live {
                api::sync::LIVE
            } else {
                api::sync::READ
            }
            .to_string();
        }
        if let Some(reason) = &m.stale {
            summary.sync = api::sync::STALE.to_string();
            summary.reason = reason.clone();
        }
        summary
    })
}

fn went_stale(reason: &str) {
    MEMORY.with(|m| {
        let mut m = m.borrow_mut();
        m.stale = Some(reason.to_string());
        m.live = false;
    });
    read_came_back();
    emit().stale(reason.to_string());
}

/// Keeps a state that was read, unless what is held is of a later block
/// (an answer that was on its way while a newer one arrived). `fresh`: it
/// is the answer of a new subscription, which stands whatever its block
/// (what was held is from before a reset or a gap) and is followed.
async fn keep(state: State, block: Option<stamp::Stamp>, fresh: bool) -> Result<()> {
    let kept = MEMORY.with(|m| {
        let mut m = m.borrow_mut();
        m.stale = None;
        if fresh {
            m.live = true;
            m.stamp = block.clone();
        } else if stamp::apply_if_newer(&mut m.stamp, block.as_ref()) == stamp::Order::Older
            && m.state.is_some()
        {
            return None;
        }
        // The same state at a later block is not a change: only its tag moves.
        let same = |a: &Summary, b: &Summary| {
            Summary {
                block: 0,
                now: String::new(),
                ..a.clone()
            } == Summary {
                block: 0,
                now: String::new(),
                ..b.clone()
            }
        };
        let changed = !m
            .state
            .as_ref()
            .is_some_and(|held| same(&held.summary, &state.summary));
        m.state = Some(state.clone());
        Some(changed)
    });
    read_came_back();
    let Some(changed) = kept else { return Ok(()) };
    if changed {
        Table::<HeldState>::new()
            .put(&HeldState {
                key: 0,
                summary: state.summary.clone(),
            })
            .await?;
        emit().state_changed();
    }
    emit().synced(state.summary.block);
    Ok(())
}

/// Reads the bridge's state once, at a block.
async fn read_state() -> Result<()> {
    let user = host::user();
    match read(logic::state_query(&user)).await.and_then(|read| {
        Ok((
            logic::state_from_json(&read.body, &user, block_of(&read))?,
            read.block,
        ))
    }) {
        Ok((state, block)) => keep(state, block, false).await,
        Err(error) => {
            went_stale(error.text());
            Err(error)
        }
    }
}

/// One block of the bridge's events, folded into what is held.
async fn fold(block: u32, bodies: &[Vec<u8>]) -> Result<()> {
    let mut state_changed = false;
    let mut activity = false;
    let mut unknown = false;
    for body in bodies {
        match logic::event(body) {
            Some(Event::StateChanged {
                reserve,
                escrow,
                active,
                paused,
            }) => {
                MEMORY.with(|m| {
                    if let Some(state) = m.borrow_mut().state.as_mut() {
                        logic::apply_state(&mut state.summary, reserve, escrow, active, paused);
                    }
                });
                state_changed = true;
            }
            Some(event) => {
                if let Some(text) = logic::notice(&event) {
                    emit().notice(text);
                }
                activity = true;
            }
            // An event a later version of the service emits: what it
            // changed is not known here, so the state is read again.
            None => {
                pcp::log(&format!(
                    "an event of the bridge's this plugin does not know: {}",
                    body.iter().map(|b| format!("{b:02x}")).collect::<String>()
                ));
                unknown = true;
            }
        }
    }
    let summary = MEMORY.with(|m| {
        let mut m = m.borrow_mut();
        let number = m.stamp.as_ref().map_or(0, |s| s.number).max(block);
        m.stamp = Some(stamp::Stamp {
            number,
            id: String::new(),
        });
        m.state.as_mut().map(|state| {
            state.summary.block = number;
            state.summary.clone()
        })
    });
    if state_changed {
        if let Some(summary) = summary {
            Table::<HeldState>::new()
                .put(&HeldState { key: 0, summary })
                .await?;
        }
        emit().state_changed();
    }
    if activity || state_changed {
        emit().activity_changed();
    }
    emit().synced(block);
    if unknown {
        let _ = read_state().await;
    }
    Ok(())
}

/// One subscription, from its query's answer to its end. Returns why it
/// ended.
async fn follow() -> Result<String> {
    let user = host::user();
    let mut updates = host::subscribe(logic::state_query(&user));
    while let Some(update) = updates.next().await {
        let update = match update {
            Ok(update) => update,
            Err(error) => return Ok(error.to_string()),
        };
        match &update.answer {
            Some(answer) => {
                // An answer that cannot be read is no answer: the stream
                // is let go of, and the failure is the reason.
                let state = logic::state_from_json(answer, &user, update.block)
                    .map_err(|e| Error::of(kind::REFUSED, e.text()))?;
                keep(
                    state,
                    Some(stamp::Stamp {
                        number: update.block,
                        id: String::new(),
                    }),
                    true,
                )
                .await?;
            }
            None => fold(update.block, &update.events).await?,
        }
    }
    Ok("the subscription ended".to_string())
}

/// Keeps the state current for as long as the instance lives: subscribe,
/// follow, and when that can no longer be trusted say so and start again
/// AT ONCE. The host answers the next subscription when the node can be
/// asked (and paces one that came to nothing): this waits on the host and
/// never on a timer.
async fn keep_current() -> Result<()> {
    loop {
        let reason = match follow().await {
            Ok(reason) => reason,
            Err(error) => error.to_string(),
        };
        let (failure, text) = pcp::failure_parts(&reason);
        if failure == kind::NO_PLACE && MEMORY.with(|m| m.borrow().state.is_some()) {
            // Answered and not followed: what was read stands, as of its block.
            MEMORY.with(|m| m.borrow_mut().live = false);
            read_came_back();
            emit().state_changed();
        } else {
            went_stale(if text.is_empty() { &reason } else { text });
        }
    }
}

/// The state: what is held, or read now if the first read failed.
async fn state() -> Result<State> {
    first_read().await;
    if let Some(state) = MEMORY.with(|m| m.borrow().state.clone()) {
        return Ok(state);
    }
    read_state().await?;
    MEMORY
        .with(|m| m.borrow().state.clone())
        .ok_or_else(|| Error::new("the bridge's state could not be read"))
}

fn receipt(applied: host::Applied, text: String) -> Receipt {
    Receipt {
        transaction: applied.id,
        block: applied.block.map_or(0, |b| b.number),
        text,
    }
}

/// After a command of the user's own was applied: where the state is
/// followed its effect arrives by the bridge's events; where it is not
/// (`read`) the state is read again once (the host answers no read of
/// this session with a block before the one the transaction was applied
/// in).
async fn after_command() {
    if !MEMORY.with(|m| m.borrow().live) {
        let _ = read_state().await;
        emit().activity_changed();
    }
}

/// One transaction of one action of this service.
async fn command(method: &str, args: Vec<u8>, text: String) -> Result<Receipt> {
    let mut transaction = host::transaction();
    transaction.add(method, args);
    let applied = transaction.submit().await?;
    after_command().await;
    Ok(receipt(applied, text))
}

async fn held_units(user: &str) -> Result<(u64, u32)> {
    let read = read(logic::held_query(user)?).await?;
    Ok((logic::held_from_json(&read.body)?, block_of(&read)))
}

impl ApiHandler for Bridge {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        if user.is_empty() {
            // Nobody is signed in: a host sends no subscription of a
            // service's query for a guest. Read once; `refresh` reads again.
            let _ = read_state().await;
        } else {
            pcp::spawn(keep_current());
        }
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        first_read().await;
        let s = summary();
        let mut card = pcp::card::Card {
            title: "ETH Bridge".to_string(),
            ..Default::default()
        };
        if s.sync == api::sync::STARTING {
            card.lines.push("Reading the bridge…".to_string());
        } else if !s.initialized {
            card.lines
                .push("The bridge is not set up on this network".to_string());
        } else {
            card.lines.push(format!(
                "{} in the vault  ·  Ethereum chain {}",
                s.reserve_text, s.chain_id
            ));
            card.lines.push(match s.active_batch.is_empty() {
                true => "No batch is outstanding".to_string(),
                false => format!("Batch {} is outstanding", s.active_batch),
            });
            if s.paused || s.relay_paused {
                card.notice = "The bridge is paused".to_string();
            }
        }
        Ok(card)
    }

    async fn summary(&self) -> Result<Summary> {
        first_read().await;
        Ok(for_caller(summary()))
    }

    async fn refresh(&self) -> Result<Summary> {
        read_state().await?;
        emit().activity_changed();
        Ok(for_caller(summary()))
    }

    async fn deposits(&self, page: Page) -> Result<Connection<Deposit>> {
        // The user's own rows: for this app's own view, nobody else. (The
        // service answers them to nobody but the user either.)
        let user = commanding()?;
        let read = read(logic::deposits_query(&user, &page)?).await?;
        logic::deposits_from_json(&read.body, block_of(&read))
    }

    async fn deposit(&self, id: String) -> Result<Option<Deposit>> {
        commanding()?;
        let read = read(logic::deposit_query(logic::id(&id)?)).await?;
        logic::deposit_from_json(&read.body)
    }

    async fn withdrawals(&self, page: Page) -> Result<Connection<Withdrawal>> {
        let user = commanding()?;
        let read = read(logic::withdrawals_query(&user, &page)?).await?;
        logic::withdrawals_from_json(&read.body, &user, block_of(&read))
    }

    async fn batches(&self, page: Page) -> Result<Connection<Batch>> {
        let read = read(logic::batches_query(&page)?).await?;
        logic::batches_from_json(&read.body, block_of(&read))
    }

    async fn batch(&self, nonce: String) -> Result<Option<Batch>> {
        let read = read(logic::batch_query(logic::id(&nonce)?)).await?;
        Ok(logic::batch_from_json(&read.body)?.map(|(batch, _)| batch))
    }

    async fn held(&self) -> Result<Held> {
        // The user's own figure: for this app's own view, nobody else.
        let user = commanding()?;
        let (units, block) = held_units(&user).await?;
        Ok(Held {
            units: units.to_string(),
            text: logic::eth(units),
            block,
        })
    }

    async fn deposit_request(&self, amount: String) -> Result<EthCall> {
        // It names the signed-in account (the deposit's recipient): for
        // this app's own view.
        commanding()?;
        let units = logic::units(&amount)?;
        logic::deposit_call(&state().await?, units)
    }

    async fn batch_call(&self, nonce: String) -> Result<EthCall> {
        let read = read(logic::batch_query(logic::id(&nonce)?)).await?;
        let Some((batch, calldata)) = logic::batch_from_json(&read.body)? else {
            return Err(Error::new(format!("there is no batch {nonce}")));
        };
        logic::execute_call(&state().await?, &batch, &calldata)
    }

    async fn claim_call(&self, recipient: String) -> Result<EthCall> {
        logic::claim_call(&state().await?, &recipient)
    }

    async fn withdraw(&self, address: String, amount: String) -> Result<Receipt> {
        let user = commanding()?;
        let address = logic::address(&address)?;
        let units = logic::units(&amount)?;
        let state = state().await?;
        if !state.summary.initialized || state.summary.paused || state.summary.relay_paused {
            return Err(Error::new("the bridge is not taking withdrawals now"));
        }
        let fee: u64 = state.summary.withdrawal_fee.parse().unwrap_or(0);
        let locked = units
            .checked_add(fee)
            .ok_or_else(|| Error::new("that is more than the bridge's token can hold"))?;
        // What the bridge already holds for the user counts: only what is
        // missing is put in. (Read now; the service TAKES the amount in the
        // action that records the lock, so a figure that moved in between
        // fails the transaction and loses nothing.)
        let (held, _) = held_units(&user).await?;
        let text = format!(
            "Withdrawal of {} to 0x{address} asked for",
            logic::eth(units)
        );
        // The service's `withdraw(address: String, amount: u64)`.
        let args = psio::to_pssz(&(address, units));
        if held >= locked {
            return command("withdraw", args, text).await;
        }
        // One transaction across two apps: the wallet's plugin adds the
        // user's payment into what this app holds for them (its own
        // service's action), then this service's withdraw.
        let transaction = host::open_transaction().await?;
        // (A decision of the user's may be awaited: no limit of this plugin's.)
        let wallet =
            tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE).timeout(0));
        let missing = locked - held;
        // The wallet is ASKED to move what is missing from the user's own
        // balance into what this app holds for them. It decides on the
        // user's permission (or asks them) and adds ITS OWN action; this
        // plugin never builds a transfer. The bridge's token has 8 decimals.
        let amount = format!("{}.{:08}", missing / 100_000_000, missing % 100_000_000);
        let from = tokens_client_api::Address::own(user.clone());
        let to = tokens_client_api::Address {
            trustee: api::SERVICE.to_string(),
            beneficiary: user.clone(),
            kind: HELD_KIND,
            ..Default::default()
        };
        match wallet
            .request_payment(
                transaction.handle(),
                state.summary.token,
                amount,
                from,
                to,
                "ETH withdrawal".to_string(),
                None,
                String::new(),
            )
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                transaction.drop().await?;
                return Err(Error::of(
                    kind::DECLINED,
                    "You declined it in your wallet. Nothing was asked of the bridge.",
                ));
            }
            // `needs-user` with the request's id, or any other failure of
            // the wallet's: as the wallet said it, kind and all.
            Err(error) => {
                transaction.drop().await?;
                return Err(error);
            }
        }
        transaction.add("withdraw", args).await?;
        let applied = transaction.submit().await?;
        after_command().await;
        Ok(receipt(applied, text))
    }

    async fn cancel(&self, request: String) -> Result<Receipt> {
        commanding()?;
        let id = logic::id(&request)?;
        // The service's `cancel(request: u64)`.
        command(
            "cancel",
            psio::to_pssz(&(id,)),
            format!("Withdrawal {id} cancelled: what was locked is held for you again"),
        )
        .await
    }

    async fn make_batch(&self) -> Result<Receipt> {
        commanding()?;
        // The service's `makeBatch()`.
        command(
            "makeBatch",
            psio::to_pssz(&()),
            "A batch was made of the queued withdrawals".to_string(),
        )
        .await
    }

    async fn gather(&self, batch: String, signer: u32) -> Result<Receipt> {
        commanding()?;
        let nonce = logic::id(&batch)?;
        if signer > 2 {
            return Err(Error::new("a signer is 1, 2 or 3"));
        }
        // The service's `gather(batch: u64, signer: u8)`.
        command(
            "gather",
            psio::to_pssz(&(nonce, signer as u8)),
            format!(
                "Signer {}'s signature gathered for batch {nonce}",
                signer + 1
            ),
        )
        .await
    }

    async fn prove(&self, steps: String) -> Result<Vec<Receipt>> {
        commanding()?;
        // Read whole before anything is sent: a step that cannot be
        // published stops all of them.
        let proofs = logic::proofs(&steps)?;
        let count = proofs.len();
        let mut receipts = Vec::with_capacity(count);
        let mut relayed = false;
        let mut failure = None;
        for (n, proof) in proofs.into_iter().enumerate() {
            // One transaction of this service's one action, with the
            // evidence that action requires. The host says which verify
            // services are this app's (from the chain) and holds the
            // bounds; a host that carries no evidence refuses here, in
            // its own words. A step waits for the one before it to be
            // applied: a header is relayed onto what the last one made known.
            let mut transaction = host::transaction();
            transaction.add(proof.method, proof.args);
            transaction.evidence(logic::VERIFY_SERVICE, proof.claim, proof.proof);
            match transaction.submit().await {
                Ok(applied) => {
                    relayed |= proof.method == "relay";
                    receipts.push(receipt(applied, proof.text));
                }
                Err(error) => {
                    // The same kind of failure, saying where it stopped.
                    let said = |text: String| {
                        if error.kind() == kind::PLUGIN {
                            Error::new(text)
                        } else {
                            Error::of(error.kind(), text)
                        }
                    };
                    failure = Some(match (count, n) {
                        (1, _) => error,
                        (_, 0) => said(format!(
                            "step 1 of {count}: {}; nothing was published",
                            error.text()
                        )),
                        _ => said(format!(
                            "step {} of {count}: {}; the {n} before it were published",
                            n + 1,
                            error.text()
                        )),
                    });
                    break;
                }
            }
        }
        if relayed {
            // Ethereum's finality is the relay's and in no event of the
            // bridge's: read once (never of a block before the last one's).
            let _ = read_state().await;
            emit().activity_changed();
        } else if !receipts.is_empty() {
            after_command().await;
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(receipts),
        }
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [HeldState],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bridge, &m.method, &m.body).await
    },
}
