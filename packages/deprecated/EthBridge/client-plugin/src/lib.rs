//! The ETH bridge's client plugin: `ethbridge`'s `/client-plugin.wasm`.
//!
//! What it holds of the chain is one row, the bridge's state, tagged with
//! the block it was read at. Lists (deposits, withdrawals, batches) are
//! read from the node a page at a time, at a block, and are not kept.
//!
//! NOTHING HERE IS LIVE, and that is a gap in the SERVICES: `ethbridge`,
//! `ethrelay` and `signing` emit no event, so there is nothing to follow.
//! The state is read when the plugin starts, after each of the user's own
//! commands (whose effects only the service can compute), and when a view
//! asks (`refresh`). Nothing polls.
//!
//! It holds no Ethereum key and sends nothing to Ethereum: see
//! `ethbridge_client_api::EthCall`.

pub use ethbridge_client_api as api;
pub mod logic;

use api::{events, ApiHandler, Batch, Deposit, EthCall, Receipt, Summary, Withdrawal};
use logic::State;
use psibase_client_plugin::{self as pcp, envelope, host, kind, stamp, table, Connection, Error, Notify, Page, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// The bridge's state as held, as a row: a table that is written says to
/// the client that this app's card may have changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Held {
    pub key: u8,
    pub summary: Summary,
}
table!(Held as "State", transient, u8, |row| row.key);

#[derive(Default)]
struct Memory {
    state: Option<State>,
    /// The block the state is as of.
    stamp: Option<stamp::Stamp>,
    /// Why the last read failed, if it did.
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

struct Bridge;

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// A command is this app's own view's to give, for a signed-in user.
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

/// A read of this app's own service, with the block the answer is of.
/// (A client without that service: the plain query, which says no block.)
async fn read(query: String) -> Result<stamp::Stamped> {
    match host::read(query.clone()).await {
        Ok(read) => Ok(read),
        Err(error) if error.is_unknown_method() => Ok(stamp::Stamped { body: host::query(query).await?.into_bytes(), block: None }),
        Err(error) => Err(error),
    }
}

fn block_of(read: &stamp::Stamped) -> u32 {
    read.block.as_ref().map_or(0, |b| b.number)
}

fn summary() -> Summary {
    MEMORY.with(|m| {
        let m = m.borrow();
        let mut summary = match &m.state {
            Some(state) => state.summary.clone(),
            None => Summary { user: host::user(), sync: api::sync::STARTING.to_string(), ..Summary::default() },
        };
        if let Some(reason) = &m.stale {
            summary.sync = api::sync::STALE.to_string();
            summary.reason = reason.clone();
        }
        summary
    })
}

/// Reads the bridge's state and keeps it, unless what is held is of a
/// later block (an answer that was on its way while a newer one arrived).
async fn read_state() -> Result<()> {
    let user = host::user();
    let answer = match read(logic::state_query(&user)).await.and_then(|read| Ok((logic::state_from_json(&read.body, &user, block_of(&read))?, read.block))) {
        Ok(answer) => answer,
        Err(error) => {
            MEMORY.with(|m| m.borrow_mut().stale = Some(error.text().to_string()));
            read_came_back();
            emit().stale(error.text().to_string());
            return Err(error);
        }
    };
    let (state, block) = answer;
    let kept = MEMORY.with(|m| {
        let mut m = m.borrow_mut();
        m.stale = None;
        if stamp::apply_if_newer(&mut m.stamp, block.as_ref()) == stamp::Order::Older && m.state.is_some() {
            return None;
        }
        // The same state at a later block is not a change: only its tag moves.
        let same = |a: &Summary, b: &Summary| Summary { block: 0, now: String::new(), ..a.clone() } == Summary { block: 0, now: String::new(), ..b.clone() };
        let changed = !m.state.as_ref().is_some_and(|held| same(&held.summary, &state.summary));
        m.state = Some(state.clone());
        Some(changed)
    });
    read_came_back();
    let Some(changed) = kept else { return Ok(()) };
    if changed {
        Table::<Held>::new().put(&Held { key: 0, summary: state.summary.clone() }).await?;
        emit().state_changed();
    }
    emit().synced(state.summary.block);
    Ok(())
}

/// The state: what is held, or read now if the first read failed.
async fn state() -> Result<State> {
    first_read().await;
    if let Some(state) = MEMORY.with(|m| m.borrow().state.clone()) {
        return Ok(state);
    }
    read_state().await?;
    MEMORY.with(|m| m.borrow().state.clone()).ok_or_else(|| Error::new("the bridge's state could not be read"))
}

/// One transaction of one action of this service. What it changed only
/// the service can say (it emits no event), so the state is read again:
/// the host answers no read of this session with a block before the one
/// the transaction was applied in.
async fn command(method: &str, args: Vec<u8>, text: String) -> Result<Receipt> {
    let mut transaction = host::transaction();
    transaction.add(method, args);
    let applied = transaction.submit().await?;
    let _ = read_state().await;
    emit().activity_changed();
    Ok(Receipt { transaction: applied.id, block: applied.block.map_or(0, |b| b.number), text })
}

impl ApiHandler for Bridge {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // The first read. A failure is said by `stale` and in the summary.
        let _ = read_state().await;
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        first_read().await;
        let s = summary();
        let mut card = pcp::card::Card { title: "ETH Bridge".to_string(), ..Default::default() };
        if s.sync == api::sync::STARTING {
            card.lines.push("Reading the bridge…".to_string());
        } else if !s.initialized {
            card.lines.push("The bridge is not set up on this network".to_string());
        } else {
            card.lines.push(format!("{} in the vault  ·  Ethereum chain {}", s.reserve_text, s.chain_id));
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
        Ok(summary())
    }

    async fn refresh(&self) -> Result<Summary> {
        read_state().await?;
        emit().activity_changed();
        Ok(summary())
    }

    async fn deposits(&self, mine: bool, page: Page) -> Result<Connection<Deposit>> {
        let user = host::user();
        if mine && user.is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to see your deposits"));
        }
        let read = read(logic::deposits_query(mine.then_some(user.as_str()), &page)?).await?;
        logic::deposits_from_json(&read.body, block_of(&read))
    }

    async fn deposit(&self, id: String) -> Result<Option<Deposit>> {
        let read = read(logic::deposit_query(logic::id(&id)?)).await?;
        logic::deposit_from_json(&read.body)
    }

    async fn withdrawals(&self, mine: bool, page: Page) -> Result<Connection<Withdrawal>> {
        let user = host::user();
        if mine && user.is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to see your withdrawals"));
        }
        let read = read(logic::withdrawals_query(mine.then_some(user.as_str()), &page)?).await?;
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

    async fn deposit_request(&self, amount: String) -> Result<EthCall> {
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

    async fn cancel(&self, request: String) -> Result<Receipt> {
        commanding()?;
        let id = logic::id(&request)?;
        // The service's `cancel(request: u64)`.
        command("cancel", psio::to_pssz(&(id,)), format!("Withdrawal {id} cancelled")).await
    }

    async fn make_batch(&self) -> Result<Receipt> {
        commanding()?;
        // The service's `makeBatch()`.
        command("makeBatch", psio::to_pssz(&()), "A batch was made of the queued withdrawals".to_string()).await
    }

    async fn gather(&self, batch: String, signer: u32) -> Result<Receipt> {
        commanding()?;
        let nonce = logic::id(&batch)?;
        if signer > 2 {
            return Err(Error::new("a signer is 1, 2 or 3"));
        }
        // The service's `gather(batch: u64, signer: u8)`.
        command("gather", psio::to_pssz(&(nonce, signer as u8)), format!("Signer {}'s signature gathered for batch {nonce}", signer + 1)).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Held],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Bridge, &m.method, &m.body).await
    },
}
