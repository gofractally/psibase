//! Everything of the plugin that needs no host: the text of the queries
//! and the reading of their answers (the ONE module that knows what an
//! answer looks like), amounts as people write them, and the Ethereum
//! calls the plugin describes but never sends.

use crate::api::{self, status, Batch, Deposit, EthCall, Payment, Signer, Summary, Withdrawal};
use psibase_client_plugin::page::{Connection, Edge, Page, PageInfo, MAX_PAGE};
use psibase_client_plugin::{Error, Result};
use serde::Deserialize;

/// The token's decimal places: one unit is 10 gwei.
pub const DECIMALS: usize = 8;
/// Wei in one unit of the token.
pub const WEI_PER_UNIT: u128 = 10_000_000_000;

// ---------------------------------------------------------------- amounts

/// Units as a person writes them: `1.50000000 ETH`.
pub fn eth(units: u64) -> String {
    format!("{}.{:08} ETH", units / 100_000_000, units % 100_000_000)
}

fn digits(text: &str) -> u64 {
    text.parse().unwrap_or(0)
}

/// A decimal a person typed, in units. At most eight places; more than
/// nothing; within what the token can hold.
pub fn units(text: &str) -> Result<u64> {
    let text = text.trim();
    let text = text
        .strip_suffix("ETH")
        .or_else(|| text.strip_suffix("eth"))
        .unwrap_or(text)
        .trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || !plain(whole)
        || !plain(fraction)
        || (text.contains('.') && fraction.is_empty())
    {
        return Err(Error::new("an amount is a number of ETH, like 0.1"));
    }
    if fraction.len() > DECIMALS {
        return Err(Error::new(
            "an amount has at most eight decimal places (one unit is 10 gwei)",
        ));
    }
    let too_much = || Error::new("that is more than the bridge's token can hold");
    let whole: u64 = whole.parse().map_err(|_| too_much())?;
    let fraction: u64 = format!("{fraction:0<8}").parse().map_err(|_| too_much())?;
    let units = whole
        .checked_mul(100_000_000)
        .and_then(|n| n.checked_add(fraction))
        .ok_or_else(too_much)?;
    if units == 0 {
        return Err(Error::new("an amount is more than nothing"));
    }
    Ok(units)
}

/// A number of at most 64 bits as digits.
pub fn id(text: &str) -> Result<u64> {
    let text = text.trim();
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::new(format!("{text:?} is not a number")));
    }
    text.parse()
        .map_err(|_| Error::new(format!("{text} is too large")))
}

/// An Ethereum address a person typed: 40 hex digits, with or without
/// `0x`. Answers the 40 digits in lower case.
pub fn address(text: &str) -> Result<String> {
    let text = text.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if hex.len() != 40 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new("an Ethereum address is 0x and 40 hex digits"));
    }
    Ok(hex.to_lowercase())
}

/// An account's name, as far as a query's text needs: nothing that could
/// end the string it is written into.
pub fn account(text: &str) -> Result<&str> {
    let ok = !text.is_empty()
        && text.len() <= 18
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'+');
    ok.then_some(text)
        .ok_or_else(|| Error::new(format!("{text:?} is not an account")))
}

// ---------------------------------------------------------------- queries

const STATE: &str = "state { config { chainId vault token feeBps publisherBps withdrawalFee batchSize active reserve liability escrow paused } \
     custody { index provider address } relay { finalizedSlot paused reason } depositSelector claimSelector now }";

/// The bridge's state and, for a signed-in user, the number their account
/// is on Ethereum's side (the deposit's recipient).
pub fn state_query(user: &str) -> String {
    match account(user) {
        Ok(user) => format!("{{ {STATE} accountNumber(account: \"{user}\") }}"),
        Err(_) => format!("{{ {STATE} }}"),
    }
}

fn page_args(page: &Page) -> Result<String> {
    let (size, forward) = page.size()?;
    let size = size.min(MAX_PAGE as usize);
    let cursor = |c: &Option<String>| -> Result<Option<u64>> { c.as_deref().map(id).transpose() };
    Ok(match forward {
        true => match cursor(&page.after)? {
            Some(after) => format!("first: {size}, after: \"{after}\""),
            None => format!("first: {size}"),
        },
        false => match cursor(&page.before)? {
            Some(before) => format!("last: {size}, before: \"{before}\""),
            None => format!("last: {size}"),
        },
    })
}

const PAGE_INFO: &str = "pageInfo { hasNextPage hasPreviousPage startCursor endCursor }";
const DEPOSIT: &str = "id owner amount credited fee bounty publisher block";
const WITHDRAWAL: &str = "id owner address amount fee created status batch";
const BATCH: &str =
    "nonce payments { address amount } digest total published gathered calldata status block";

/// `owner`'s own rows: the service answers them to `owner` and lists
/// nobody else's, so there is no query without an owner.
fn owner_arg(owner: &str) -> Result<String> {
    Ok(format!("owner: \"{}\", ", account(owner)?))
}

pub fn deposits_query(owner: &str, page: &Page) -> Result<String> {
    Ok(format!(
        "{{ deposits({}{}) {{ edges {{ cursor node {{ {DEPOSIT} }} }} {PAGE_INFO} }} }}",
        owner_arg(owner)?,
        page_args(page)?
    ))
}

pub fn deposit_query(id: u64) -> String {
    format!("{{ deposit(id: \"{id}\") {{ {DEPOSIT} }} }}")
}

pub fn withdrawals_query(owner: &str, page: &Page) -> Result<String> {
    Ok(format!(
        "{{ withdrawals({}{}) {{ edges {{ cursor node {{ {WITHDRAWAL} }} }} {PAGE_INFO} }} }}",
        owner_arg(owner)?,
        page_args(page)?
    ))
}

pub fn batches_query(page: &Page) -> Result<String> {
    Ok(format!(
        "{{ batches({}) {{ edges {{ cursor node {{ {BATCH} }} }} {PAGE_INFO} }} }}",
        page_args(page)?
    ))
}

pub fn batch_query(nonce: u64) -> String {
    format!("{{ batch(nonce: \"{nonce}\") {{ {BATCH} }} }}")
}

/// What the bridge holds for `user`: told to that user only.
pub fn held_query(user: &str) -> Result<String> {
    Ok(format!("{{ heldFor(owner: \"{}\") }}", account(user)?))
}

// ---------------------------------------------------------------- answers

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

fn data<T: for<'a> Deserialize<'a>>(body: &[u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(body)
        .map_err(|e| Error::new(format!("the bridge's answer: {e}")))?;
    match (answer.data, answer.errors) {
        (Some(data), _) => Ok(data),
        (None, errors) => Err(Error::new(format!(
            "the bridge refused the query: {}",
            errors.unwrap_or_default()
        ))),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPageInfo {
    has_next_page: bool,
    has_previous_page: bool,
    start_cursor: Option<String>,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct RawEdge<T> {
    cursor: String,
    node: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawConnection<T> {
    edges: Vec<RawEdge<T>>,
    page_info: RawPageInfo,
}

fn connection<R, T>(raw: RawConnection<R>, block: u32, node: impl Fn(R) -> T) -> Connection<T> {
    Connection {
        edges: raw
            .edges
            .into_iter()
            .map(|e| Edge {
                node: node(e.node),
                cursor: e.cursor,
            })
            .collect(),
        page_info: PageInfo {
            has_next_page: raw.page_info.has_next_page,
            has_previous_page: raw.page_info.has_previous_page,
            start_cursor: raw.page_info.start_cursor.unwrap_or_default(),
            end_cursor: raw.page_info.end_cursor.unwrap_or_default(),
        },
        block,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawConfig {
    chain_id: String,
    vault: String,
    token: u32,
    fee_bps: u32,
    publisher_bps: u32,
    withdrawal_fee: String,
    batch_size: u32,
    active: Option<String>,
    reserve: String,
    liability: String,
    escrow: String,
    paused: bool,
}

#[derive(Deserialize)]
struct RawCustody {
    index: u32,
    provider: String,
    address: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRelay {
    finalized_slot: String,
    paused: bool,
    reason: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawState {
    config: Option<RawConfig>,
    custody: Vec<RawCustody>,
    relay: Option<RawRelay>,
    deposit_selector: String,
    claim_selector: String,
    now: String,
}

/// The bridge as read: what a [`Summary`] is made of, and what the
/// Ethereum calls need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub summary: Summary,
    /// 8 hex digits each.
    pub deposit_selector: String,
    pub claim_selector: String,
    /// The signed-in account as a number: the deposit's recipient. 0: nobody.
    pub account_number: u64,
}

fn with_0x(hex: &str) -> String {
    if hex.is_empty() {
        String::new()
    } else {
        format!("0x{hex}")
    }
}

/// The answer to [`state_query`].
pub fn state_from_json(body: &[u8], user: &str, block: u32) -> Result<State> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        state: RawState,
        account_number: Option<String>,
    }
    let Data {
        state,
        account_number,
    } = data(body)?;
    let mut summary = Summary {
        user: user.to_string(),
        sync: api::sync::READ.to_string(),
        block,
        now: state.now,
        ..Summary::default()
    };
    if let Some(c) = state.config {
        summary.initialized = true;
        summary.paused = c.paused;
        summary.chain_id = c.chain_id;
        summary.vault = with_0x(&c.vault);
        summary.token = c.token;
        summary.fee_bps = c.fee_bps;
        summary.publisher_bps = c.publisher_bps;
        summary.withdrawal_fee_text = eth(digits(&c.withdrawal_fee));
        summary.withdrawal_fee = c.withdrawal_fee;
        summary.batch_size = c.batch_size;
        summary.active_batch = c.active.unwrap_or_default();
        summary.reserve_text = eth(digits(&c.reserve));
        summary.reserve = c.reserve;
        summary.liability_text = eth(digits(&c.liability));
        summary.escrow_text = eth(digits(&c.escrow));
    }
    if let Some(r) = state.relay {
        summary.finalized_slot = r.finalized_slot;
        summary.relay_paused = r.paused;
        summary.relay_reason = r.reason;
    }
    summary.signers = state
        .custody
        .into_iter()
        .map(|k| Signer {
            index: k.index,
            provider: k.provider,
            address: with_0x(&k.address),
        })
        .collect();
    Ok(State {
        summary,
        deposit_selector: state.deposit_selector,
        claim_selector: state.claim_selector,
        // Nobody signed in: nobody a deposit could be credited to, whatever the answer says.
        account_number: if user.is_empty() {
            0
        } else {
            account_number.as_deref().map(digits).unwrap_or(0)
        },
    })
}

#[derive(Deserialize)]
struct RawDeposit {
    id: String,
    owner: String,
    amount: String,
    credited: String,
    fee: String,
    bounty: String,
    publisher: String,
    block: String,
}

fn deposit(raw: RawDeposit) -> Deposit {
    Deposit {
        id: raw.id,
        owner: raw.owner,
        amount_text: eth(digits(&raw.amount)),
        amount: raw.amount,
        credited_text: eth(digits(&raw.credited)),
        fee_text: eth(digits(&raw.fee)),
        bounty_text: eth(digits(&raw.bounty)),
        publisher: raw.publisher,
        block: raw.block,
    }
}

pub fn deposits_from_json(body: &[u8], block: u32) -> Result<Connection<Deposit>> {
    #[derive(Deserialize)]
    struct Data {
        deposits: RawConnection<RawDeposit>,
    }
    Ok(connection(data::<Data>(body)?.deposits, block, deposit))
}

pub fn deposit_from_json(body: &[u8]) -> Result<Option<Deposit>> {
    #[derive(Deserialize)]
    struct Data {
        deposit: Option<RawDeposit>,
    }
    Ok(data::<Data>(body)?.deposit.map(deposit))
}

#[derive(Deserialize)]
struct RawWithdrawal {
    id: String,
    owner: String,
    address: String,
    amount: String,
    fee: String,
    created: String,
    status: u32,
    batch: Option<String>,
}

pub fn withdrawals_from_json(
    body: &[u8],
    user: &str,
    block: u32,
) -> Result<Connection<Withdrawal>> {
    #[derive(Deserialize)]
    struct Data {
        withdrawals: RawConnection<RawWithdrawal>,
    }
    Ok(connection(data::<Data>(body)?.withdrawals, block, |raw| {
        Withdrawal {
            can_cancel: raw.status == status::QUEUED && !user.is_empty() && raw.owner == user,
            id: raw.id,
            owner: raw.owner,
            address: with_0x(&raw.address),
            amount_text: eth(digits(&raw.amount)),
            amount: raw.amount,
            fee_text: eth(digits(&raw.fee)),
            created: raw.created,
            status: raw.status,
            status_text: status::text(raw.status).to_string(),
            batch: raw.batch.unwrap_or_default(),
        }
    }))
}

#[derive(Deserialize)]
struct RawPayment {
    address: String,
    amount: String,
}

#[derive(Deserialize)]
struct RawBatch {
    nonce: String,
    payments: Vec<RawPayment>,
    digest: String,
    total: String,
    published: Vec<bool>,
    gathered: Vec<bool>,
    calldata: String,
    status: u32,
    block: String,
}

/// What a batch waits for, in words.
pub fn stage(finalized: bool, ready: bool, published: &[bool], gathered: &[bool]) -> String {
    if finalized {
        return "finalized: its execution on Ethereum was proved here".to_string();
    }
    if ready {
        return "signed: anybody can execute it on Ethereum; then its proof finalizes it here"
            .to_string();
    }
    let have = gathered.iter().filter(|g| **g).count();
    let waiting = published
        .iter()
        .zip(gathered)
        .filter(|(p, g)| **p && !**g)
        .count();
    match waiting {
        0 => format!("{have} of 2 signatures gathered: waiting for the signing providers"),
        n => format!("{have} of 2 signatures gathered: {n} more published and ready to gather"),
    }
}

fn batch(raw: RawBatch) -> (Batch, String) {
    let (finalized, ready) = (raw.status == 1, !raw.calldata.is_empty());
    let batch = Batch {
        nonce: raw.nonce,
        total_text: eth(digits(&raw.total)),
        payments: raw
            .payments
            .into_iter()
            .map(|p| Payment {
                address: with_0x(&p.address),
                amount_text: eth(digits(&p.amount)),
            })
            .collect(),
        digest: raw.digest,
        stage: stage(finalized, ready, &raw.published, &raw.gathered),
        published: raw.published,
        gathered: raw.gathered,
        ready,
        finalized,
        block: raw.block,
    };
    (batch, raw.calldata)
}

pub fn batches_from_json(body: &[u8], block: u32) -> Result<Connection<Batch>> {
    #[derive(Deserialize)]
    struct Data {
        batches: RawConnection<RawBatch>,
    }
    Ok(connection(data::<Data>(body)?.batches, block, |raw| {
        batch(raw).0
    }))
}

/// One batch, and the call's data that executes it (empty: not signed).
pub fn batch_from_json(body: &[u8]) -> Result<Option<(Batch, String)>> {
    #[derive(Deserialize)]
    struct Data {
        batch: Option<RawBatch>,
    }
    Ok(data::<Data>(body)?.batch.map(batch))
}

/// The answer to [`held_query`], in units.
pub fn held_from_json(body: &[u8]) -> Result<u64> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        held_for: String,
    }
    Ok(digits(&data::<Data>(body)?.held_for))
}

// ---------------------------------------------------------------- events

/// One of the bridge's events, as a subscriber is sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// To its owner: a deposit of theirs was credited (net of the fee).
    DepositCredited { id: u64, credited: u64 },
    /// To its owner: a withdrawal request was made or changed.
    WithdrawalChanged {
        id: u64,
        status: u32,
        batch: Option<u64>,
    },
    /// To everybody.
    BatchChanged {
        nonce: u64,
        status: u32,
        signatures: u32,
        ready: bool,
    },
    /// To everybody: the bridge's totals.
    StateChanged {
        reserve: u64,
        escrow: u64,
        active: Option<u64>,
        paused: bool,
    },
}

/// The audience an event names first (it is an argument like the rest).
#[derive(psio::PsszPack, psio::PsszUnpack, Debug, Clone, Default)]
pub struct Audience {
    pub readers: Vec<u64>,
    pub everyone: bool,
}

// The events' argument records, in the service's order of declaration
// (`apps/ethereum/service/src/lib.rs`): the number of each is the bit of the
// body's type. An account is its number.
#[derive(psio::PsszPack, psio::PsszUnpack, Debug, Clone, Default)]
pub struct DepositCreditedArgs {
    pub who: Audience,
    pub id: u64,
    pub owner: u64,
    pub credited: u64,
}
#[derive(psio::PsszPack, psio::PsszUnpack, Debug, Clone, Default)]
pub struct WithdrawalChangedArgs {
    pub who: Audience,
    pub id: u64,
    pub owner: u64,
    pub status: u8,
    pub batch: Option<u64>,
}
#[derive(psio::PsszPack, psio::PsszUnpack, Debug, Clone, Default)]
pub struct BatchChangedArgs {
    pub who: Audience,
    pub nonce: u64,
    pub status: u8,
    pub signatures: u8,
    pub ready: bool,
}
#[derive(psio::PsszPack, psio::PsszUnpack, Debug, Clone, Default)]
pub struct StateChangedArgs {
    pub who: Audience,
    pub reserve: u64,
    pub escrow: u64,
    pub active: Option<u64>,
    pub paused: bool,
}

pub const DEPOSIT_CREDITED: u8 = 0;
pub const WITHDRAWAL_CHANGED: u8 = 1;
pub const BATCH_CHANGED: u8 = 2;
pub const STATE_CHANGED: u8 = 3;

/// A body as the node sends it: `u16` the size of its fixed part (18),
/// the emitting service, the type (the low 56 bits one bit: which event;
/// the top 8 the kind), `u16` where the data starts; the data of a
/// service's declared event is its name's number (8 bytes) and then its
/// arguments, packed. None: not one of this plugin's (a later version of
/// the service may emit more: skipped, and the state is read again).
pub fn event(body: &[u8]) -> Option<Event> {
    let u16_at =
        |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?) as usize);
    let fixed = u16_at(0)?;
    let head = body.get(2..2 + fixed)?;
    let ty = u64::from_le_bytes(head.get(8..16)?.try_into().ok()?) & ((1 << 56) - 1);
    let data_at = 2 + u16::from_le_bytes(head.get(16..18)?.try_into().ok()?) as usize;
    if ty.count_ones() != 1 || data_at < 2 + fixed {
        return None;
    }
    let args = body.get(data_at..)?.get(8..)?;
    Some(match ty.trailing_zeros() as u8 {
        DEPOSIT_CREDITED => {
            let a: DepositCreditedArgs = psio::from_pssz(args).ok()?;
            Event::DepositCredited {
                id: a.id,
                credited: a.credited,
            }
        }
        WITHDRAWAL_CHANGED => {
            let a: WithdrawalChangedArgs = psio::from_pssz(args).ok()?;
            Event::WithdrawalChanged {
                id: a.id,
                status: a.status as u32,
                batch: a.batch,
            }
        }
        BATCH_CHANGED => {
            let a: BatchChangedArgs = psio::from_pssz(args).ok()?;
            Event::BatchChanged {
                nonce: a.nonce,
                status: a.status as u32,
                signatures: a.signatures as u32,
                ready: a.ready,
            }
        }
        STATE_CHANGED => {
            let a: StateChangedArgs = psio::from_pssz(args).ok()?;
            Event::StateChanged {
                reserve: a.reserve,
                escrow: a.escrow,
                active: a.active,
                paused: a.paused,
            }
        }
        _ => return None,
    })
}

/// A body as the node sends it, for event `index` with these packed
/// arguments: for tests (this crate's, and a scripted host's).
pub fn body_of(index: u8, args: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&18u16.to_le_bytes());
    out.extend_from_slice(&0x1234u64.to_le_bytes());
    // The kind (1: history) in the top byte, as the node writes it.
    out.extend_from_slice(&((1u64 << 56) | (1u64 << index)).to_le_bytes());
    out.extend_from_slice(&18u16.to_le_bytes());
    out.extend_from_slice(&0xfeedu64.to_le_bytes());
    out.extend_from_slice(&args);
    out
}

/// The bridge's totals as an event says them, written into what is held.
pub fn apply_state(
    summary: &mut Summary,
    reserve: u64,
    escrow: u64,
    active: Option<u64>,
    paused: bool,
) {
    summary.reserve = reserve.to_string();
    summary.reserve_text = eth(reserve);
    // The reserve and what was issued against it move together (the
    // service's own audit).
    summary.liability_text = eth(reserve);
    summary.escrow_text = eth(escrow);
    summary.active_batch = active.map(|n| n.to_string()).unwrap_or_default();
    summary.paused = paused;
}

/// What the user would want to be told of an event, in words.
pub fn notice(event: &Event) -> Option<String> {
    match event {
        // Not "in your balance": a credit is held for the account by the
        // bridge, and the account takes it from there (or withdraws it).
        Event::DepositCredited { id, credited } => Some(format!(
            "Your deposit {id} was credited: the bridge holds {} for you",
            eth(*credited)
        )),
        Event::WithdrawalChanged {
            id,
            status: status::ALLOCATED,
            ..
        } => Some(format!("Your withdrawal {id} is allocated on Ethereum")),
        _ => None,
    }
}

// ---------------------------------------------------------------- Ethereum calls

fn cast(to: &str, data: &str, value_wei: u128) -> String {
    match value_wei {
        0 => format!("cast send {to} {data} --rpc-url $ETH_RPC_URL --interactive"),
        wei => format!("cast send {to} {data} --value {wei} --rpc-url $ETH_RPC_URL --interactive"),
    }
}

fn ready(state: &State) -> Result<()> {
    if !state.summary.initialized {
        return Err(Error::new("the bridge is not initialized"));
    }
    if state.summary.paused || state.summary.relay_paused {
        return Err(Error::new("the bridge is paused"));
    }
    Ok(())
}

/// `vault.deposit(uint64 recipient)` with `units` of ETH: the recipient is
/// the signed-in account's number, so the credit can go to nobody else.
pub fn deposit_call(state: &State, units: u64) -> Result<EthCall> {
    ready(state)?;
    if state.account_number == 0 {
        return Err(Error::new(
            "sign in first: a deposit is credited to the account that is signed in",
        ));
    }
    let wei = units as u128 * WEI_PER_UNIT;
    let data = format!("0x{}{:064x}", state.deposit_selector, state.account_number);
    Ok(EthCall {
        what: format!(
            "Deposit {} into the vault, to be credited to {}",
            eth(units),
            state.summary.user
        ),
        chain_id: state.summary.chain_id.clone(),
        command: cast(&state.summary.vault, &data, wei),
        to: state.summary.vault.clone(),
        value_wei: wei.to_string(),
        value_text: eth(units),
        data,
    })
}

/// `vault.execute(...)` for a batch that has two signatures.
pub fn execute_call(state: &State, batch: &Batch, calldata: &str) -> Result<EthCall> {
    ready(state)?;
    if batch.finalized {
        return Err(Error::new("that batch is finalized already"));
    }
    if calldata.is_empty() {
        return Err(Error::new("that batch does not have two signatures yet"));
    }
    let data = format!("0x{calldata}");
    Ok(EthCall {
        what: format!(
            "Execute batch {}: {} to {} recipient(s)",
            batch.nonce,
            batch.total_text,
            batch.payments.len()
        ),
        chain_id: state.summary.chain_id.clone(),
        command: cast(&state.summary.vault, &data, 0),
        to: state.summary.vault.clone(),
        value_wei: "0".to_string(),
        value_text: String::new(),
        data,
    })
}

/// `vault.claimFor(address recipient)`.
pub fn claim_call(state: &State, recipient: &str) -> Result<EthCall> {
    ready(state)?;
    let recipient = address(recipient)?;
    let data = format!("0x{}{recipient:0>64}", state.claim_selector);
    Ok(EthCall {
        what: format!("Collect what batches allocated to 0x{recipient}"),
        chain_id: state.summary.chain_id.clone(),
        command: cast(&state.summary.vault, &data, 0),
        to: state.summary.vault.clone(),
        value_wei: "0".to_string(),
        value_text: String::new(),
        data,
    })
}

// ---------------------------------------------------------------- proofs

/// The chain's verify service that checks Ethereum evidence: an account
/// of the bridge's own package (a host lets a plugin name no other).
pub const VERIFY_SERVICE: &str = "ethrelay+255";
/// The most bytes of a step's text (a witness, a fact and what names them).
pub const MAX_STEP: usize = 262_144;
/// The most bytes of what `prove` is handed (what a terminal's client
/// hands a view of a file, `term::MAX_FILE`).
pub const MAX_STEPS_TEXT: usize = 512 * 1024;
/// The most steps in what `prove` is handed: a finality update, the
/// headers back to a receipt's block (a proof source walks at most 128),
/// and the receipts.
pub const MAX_STEPS: usize = 136;
/// The most bytes of a fact, as the bridge's service takes it.
pub const MAX_FACT: usize = 32_768;

/// One proof step, ready to send: the bridge's action and the evidence
/// its transaction carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    /// The bridge's action: `relay`, `deposit` or `complete`.
    pub method: &'static str,
    /// Its arguments, packed as the service takes them.
    pub args: Vec<u8>,
    /// The claim the relay's validator (`ethrelay+255`) checks: the fact's commitment, 32 bytes.
    pub claim: Vec<u8>,
    /// The proof for it: the witness, as JSON.
    pub proof: Vec<u8>,
    /// What was published, in words.
    pub text: String,
}

/// Reads what `prove` is handed into its steps, in order: one step, a
/// list of steps, or a proof source's answer (`{"steps": [...]}`, whose
/// other members are the source's own; one that says `"pending": true`
/// has nothing to publish yet and says why in `message`).
pub fn proofs(text: &str) -> Result<Vec<Proof>> {
    if text.len() > MAX_STEPS_TEXT {
        return Err(Error::new(format!(
            "what is published at once is at most {MAX_STEPS_TEXT} bytes: this is {}",
            text.len()
        )));
    }
    let not_steps = |e: String| {
        Error::new(format!(
            "this is not a proof step (a fact and its witness, as JSON): {e}"
        ))
    };
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| not_steps(e.to_string()))?;
    let steps = match value {
        serde_json::Value::Array(steps) => steps,
        serde_json::Value::Object(mut answer)
            if answer.contains_key("steps") || answer.contains_key("pending") =>
        {
            if answer.get("pending").and_then(|p| p.as_bool()) == Some(true) {
                let why = answer
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("nothing to publish yet");
                return Err(Error::new(format!(
                    "the proof source says it is not ready: {}",
                    why.chars().take(200).collect::<String>()
                )));
            }
            match answer.remove("steps") {
                Some(serde_json::Value::Array(steps)) => steps,
                _ => return Err(not_steps("`steps` is a list".to_string())),
            }
        }
        step => vec![step],
    };
    if steps.is_empty() {
        return Err(Error::new("there is nothing to publish: the proof source gave no step (what it proves may be on the chain already)"));
    }
    if steps.len() > MAX_STEPS {
        return Err(Error::new(format!(
            "at most {MAX_STEPS} steps are published at once: these are {}",
            steps.len()
        )));
    }
    let count = steps.len();
    steps
        .into_iter()
        .enumerate()
        .map(|(n, step)| {
            proof(step).map_err(|e| {
                if count == 1 {
                    e
                } else {
                    Error::new(format!("step {} of {count}: {}", n + 1, e.text()))
                }
            })
        })
        .collect()
}

/// Reads one step (`{"fact", "witness", "block"?, "batch"?, "child"?}`)
/// into the action and the evidence. The fact is read and written back by
/// the code the bridge's service reads it with (`ethrelay-core`), so the
/// claim here is the claim the action will look for. Nothing of the
/// witness is checked here beyond its kind and size: that is
/// the relay's validator (`ethrelay+255`)'s work, on the chain.
fn proof(step: serde_json::Value) -> Result<Proof> {
    use ethrelay_core::Fact;
    // The witness is carried, not read: only its kind is looked at (its
    // content is the relay's validator (`ethrelay+255`)'s to read, and a typed copy of every
    // witness's shape would be most of this module).
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Step {
        fact: Fact,
        witness: serde_json::Value,
        block: Option<String>,
        batch: Option<u64>,
        child: Option<String>,
    }
    let step: Step = serde_json::from_value(step).map_err(|e| {
        Error::new(format!(
            "this is not a proof step (a fact and its witness, as JSON): {e}"
        ))
    })?;
    let kind =
        match &step.fact {
            Fact::Update(_) => "Update",
            Fact::Header(_) => "Header",
            Fact::Receipt(_) => "Receipt",
            Fact::Bootstrap(_) | Fact::Account(_) => return Err(Error::new(
                "this proof sets the bridge up: it is its operator's to publish, not a client's",
            )),
        };
    if step.witness.get("kind").and_then(|k| k.as_str()) != Some(kind)
        || step.witness.get("witness").is_none()
    {
        return Err(Error::new("the witness is not of the fact's kind"));
    }
    let proof = serde_json::to_vec(&step.witness).map_err(|e| Error::new(e.to_string()))?;
    if proof.len() > ethrelay_core::MAX_WITNESS {
        return Err(Error::new(format!(
            "a witness is at most {} bytes: this one is {}",
            ethrelay_core::MAX_WITNESS,
            proof.len()
        )));
    }
    let fact_json = serde_json::to_string(&step.fact).map_err(|e| Error::new(e.to_string()))?;
    if fact_json.len() > MAX_FACT {
        return Err(Error::new(format!(
            "a fact is at most {MAX_FACT} bytes: this one is {}",
            fact_json.len()
        )));
    }
    if proof.len() + fact_json.len() > MAX_STEP {
        return Err(Error::new(format!(
            "a proof step is at most {MAX_STEP} bytes"
        )));
    }
    let claim = step.fact.commitment().to_vec();
    let hash = |text: &str, what: &str| -> Result<String> {
        let hex = text.strip_prefix("0x").unwrap_or(text);
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::new(format!(
                "{what} is an Ethereum block's hash: 64 hex digits"
            )));
        }
        Ok(hex.to_ascii_lowercase())
    };
    let carried = format!(
        "a proof of {} bytes, checked by {VERIFY_SERVICE}",
        proof.len()
    );
    let (method, args, text) = match &step.fact {
        Fact::Update(update) => {
            if step.block.is_some() || step.batch.is_some() || step.child.is_some() {
                return Err(Error::new(
                    "a finality update names no block, batch or child",
                ));
            }
            // The service's `relay(fact_json: String, child: Option<String>)`.
            (
                "relay",
                psio::to_pssz(&(fact_json, None::<String>)),
                format!(
                    "Ethereum finality published: slot {} ({carried})",
                    update.finalized_slot
                ),
            )
        }
        Fact::Header(header) => {
            if step.block.is_some() || step.batch.is_some() {
                return Err(Error::new("a block header names no block or batch"));
            }
            let child = step
                .child
                .as_deref()
                .map(|child| hash(child, "the child"))
                .transpose()?;
            (
                "relay",
                psio::to_pssz(&(fact_json, child)),
                format!(
                    "Ethereum block {} published ({carried})",
                    header.block_number
                ),
            )
        }
        _ => {
            if step.child.is_some() {
                return Err(Error::new("a receipt names no child"));
            }
            let block = hash(
                step.block.as_deref().ok_or_else(|| {
                    Error::new("a receipt's proof names the Ethereum block it is in")
                })?,
                "the block",
            )?;
            match step.batch {
                // The service's `complete(batch: u64, block: String, fact_json: String)`.
                Some(batch) => (
                    "complete",
                    psio::to_pssz(&(batch, block, fact_json)),
                    format!("Batch {batch}'s execution on Ethereum published ({carried})"),
                ),
                // The service's `deposit(block: String, fact_json: String)`.
                None => (
                    "deposit",
                    psio::to_pssz(&(block, fact_json)),
                    format!("Deposit proof published ({carried})"),
                ),
            }
        }
    };
    Ok(Proof {
        method,
        args,
        claim,
        proof,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::body_of as body;

    #[test]
    fn events_are_read_by_their_number_and_their_packed_arguments() {
        let who = Audience {
            readers: vec![7],
            everyone: false,
        };
        let everyone = Audience {
            readers: vec![],
            everyone: true,
        };
        let credited = body(
            DEPOSIT_CREDITED,
            psio::to_pssz(&DepositCreditedArgs {
                who: who.clone(),
                id: 1,
                owner: 7,
                credited: 999_000,
            }),
        );
        assert_eq!(
            event(&credited),
            Some(Event::DepositCredited {
                id: 1,
                credited: 999_000
            })
        );
        assert_eq!(
            notice(&event(&credited).unwrap()).unwrap(),
            "Your deposit 1 was credited: the bridge holds 0.00999000 ETH for you"
        );
        let changed = body(
            WITHDRAWAL_CHANGED,
            psio::to_pssz(&WithdrawalChangedArgs {
                who,
                id: 3,
                owner: 7,
                status: 1,
                batch: Some(0),
            }),
        );
        assert_eq!(
            event(&changed),
            Some(Event::WithdrawalChanged {
                id: 3,
                status: 1,
                batch: Some(0)
            })
        );
        assert_eq!(notice(&event(&changed).unwrap()), None);
        let batch = body(
            BATCH_CHANGED,
            psio::to_pssz(&BatchChangedArgs {
                who: everyone.clone(),
                nonce: 0,
                status: 0,
                signatures: 2,
                ready: true,
            }),
        );
        assert_eq!(
            event(&batch),
            Some(Event::BatchChanged {
                nonce: 0,
                status: 0,
                signatures: 2,
                ready: true
            })
        );
        let state = body(
            STATE_CHANGED,
            psio::to_pssz(&StateChangedArgs {
                who: everyone,
                reserve: 200_000,
                escrow: 0,
                active: None,
                paused: false,
            }),
        );
        assert_eq!(
            event(&state),
            Some(Event::StateChanged {
                reserve: 200_000,
                escrow: 0,
                active: None,
                paused: false
            })
        );
        // An event this version does not know, a body cut short, garbage: none, never a panic.
        assert_eq!(event(&body(9, vec![1, 2, 3])), None);
        assert_eq!(event(&state[..state.len() - 3]), None);
        assert_eq!(event(&[]), None);
        assert_eq!(event(&[0xff; 40]), None);
        let mut summary = Summary::default();
        apply_state(&mut summary, 200_000, 51_000, Some(4), false);
        assert_eq!(
            (
                summary.reserve_text.as_str(),
                summary.escrow_text.as_str(),
                summary.active_batch.as_str()
            ),
            ("0.00200000 ETH", "0.00051000 ETH", "4")
        );
    }

    #[test]
    fn amounts_are_exact_integers_of_ten_gwei() {
        assert_eq!(units("0.1").unwrap(), 10_000_000);
        assert_eq!(units("1").unwrap(), 100_000_000);
        assert_eq!(units(" 0.00000001 ETH ").unwrap(), 1);
        assert_eq!(units("184467440737.09551615").unwrap(), u64::MAX);
        for bad in [
            "",
            "0",
            "0.0",
            ".5",
            "1.",
            "1.000000001",
            "-1",
            "1e3",
            "184467440737.09551616",
            "0x10",
            "1,5",
        ] {
            assert!(units(bad).is_err(), "{bad}");
        }
        assert_eq!(eth(150_000_000), "1.50000000 ETH");
        assert_eq!(eth(1), "0.00000001 ETH");
    }

    #[test]
    fn an_address_is_forty_hex_digits() {
        assert_eq!(
            address("0xAbCDEFabcdefABCDEF0123456789abcdefABCDEF").unwrap(),
            "abcdefabcdefabcdef0123456789abcdefabcdef"
        );
        assert!(address("abcdefabcdefabcdef0123456789abcdefabcdef").is_ok());
        for bad in [
            "",
            "0x",
            "0x123",
            "0xZZcdefabcdefabcdef0123456789abcdefabcdef",
            "abcdefabcdefabcdef0123456789abcdefabcdef00",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn nothing_a_person_types_can_end_a_querys_string() {
        assert!(account("alice").is_ok());
        for bad in ["", "al\"ice", "alice) { x", "Alice", "a b"] {
            assert!(account(bad).is_err(), "{bad}");
        }
        assert!(deposits_query("x\") { y", &Page::first(5)).is_err());
        assert!(deposits_query("alice", &Page::after(5, "1\"")).is_err());
        // A list is always one account's: there is no query of everybody's.
        assert!(deposits_query("", &Page::first(5)).is_err());
        assert!(withdrawals_query("", &Page::first(5)).is_err());
        assert_eq!(
            withdrawals_query("alice", &Page::first(5))
                .unwrap()
                .split(" {")
                .next()
                .unwrap(),
            "{ withdrawals(owner: \"alice\", first: 5)"
        );
        assert_eq!(page_args(&Page::first(1000)).unwrap(), "first: 100");
        assert_eq!(
            page_args(&Page::before(3, "9")).unwrap(),
            "last: 3, before: \"9\""
        );
        assert!(page_args(&Page::default()).is_err());
    }

    fn state() -> State {
        let body = br#"{"data":{"state":{"config":{"chainId":"1337","vault":"00000000000000000000000000000000000000aa","token":7,"feeBps":10,
            "publisherBps":5000,"withdrawalFee":"1000","batchSize":2,"active":null,"reserve":"99900000","liability":"99900000","escrow":"0","paused":false},
            "custody":[{"index":0,"provider":"prova","address":"11"}],"relay":{"finalizedSlot":"64","paused":false,"reason":""},
            "depositSelector":"13765838","claimSelector":"ddeae033","now":"1700000000"},"accountNumber":"49158"}}"#;
        state_from_json(body, "alice", 12).unwrap()
    }

    #[test]
    fn the_state_is_read_into_a_summary() {
        let s = state();
        assert_eq!(
            (
                s.summary.user.as_str(),
                s.summary.block,
                s.summary.sync.as_str()
            ),
            ("alice", 12, "read")
        );
        assert!(s.summary.initialized && !s.summary.paused);
        assert_eq!(
            s.summary.vault,
            "0x00000000000000000000000000000000000000aa"
        );
        assert_eq!(s.summary.reserve_text, "0.99900000 ETH");
        assert_eq!(s.summary.withdrawal_fee_text, "0.00001000 ETH");
        assert_eq!(s.summary.active_batch, "");
        assert_eq!(s.account_number, 49158);
        // Not initialized: said, not an error.
        let empty = br#"{"data":{"state":{"config":null,"custody":[],"relay":null,"depositSelector":"13765838","claimSelector":"ddeae033","now":"5"}}}"#;
        let s = state_from_json(empty, "", 3).unwrap();
        assert!(!s.summary.initialized);
        assert!(deposit_call(&s, 1).is_err());
        // A refusal is the bridge's word.
        let refused =
            state_from_json(br#"{"data":null,"errors":[{"message":"no"}]}"#, "", 1).unwrap_err();
        assert!(refused.text().contains("refused"), "{refused:?}");
    }

    #[test]
    fn the_deposit_names_the_signed_in_account_and_an_exact_value() {
        let call = deposit_call(&state(), units("0.1").unwrap()).unwrap();
        assert_eq!(call.to, "0x00000000000000000000000000000000000000aa");
        assert_eq!(call.value_wei, "100000000000000000");
        // deposit(uint64): the selector, then the account's number in 32 bytes.
        assert_eq!(call.data, format!("0x13765838{:064x}", 49158));
        assert_eq!(call.chain_id, "1337");
        assert!(call
            .command
            .starts_with("cast send 0x00000000000000000000000000000000000000aa 0x13765838"));
        assert!(call.command.contains("--value 100000000000000000"));
        // Nobody signed in: nobody to credit.
        let mut nobody = state();
        nobody.account_number = 0;
        assert!(deposit_call(&nobody, 1).is_err());
        let mut paused = state();
        paused.summary.relay_paused = true;
        assert!(deposit_call(&paused, 1).is_err());
    }

    #[test]
    fn collecting_and_executing_are_calls_anybody_may_send() {
        let call = claim_call(&state(), "0xAbCDEFabcdefABCDEF0123456789abcdefABCDEF").unwrap();
        assert_eq!(
            call.data,
            "0xddeae033000000000000000000000000abcdefabcdefabcdef0123456789abcdefabcdef"
        );
        assert_eq!(call.value_wei, "0");
        let body = br#"{"data":{"batch":{"nonce":"0","payments":[{"address":"bb","amount":"5000000"}],"digest":"dd","total":"5000000",
            "published":[true,true,false],"gathered":[true,false,false],"calldata":"","status":0,"block":""}}}"#;
        let (batch, calldata) = batch_from_json(body).unwrap().unwrap();
        assert!(!batch.ready && !batch.finalized);
        assert_eq!(
            batch.stage,
            "1 of 2 signatures gathered: 1 more published and ready to gather"
        );
        assert!(execute_call(&state(), &batch, &calldata).is_err());
        let call = execute_call(
            &state(),
            &Batch {
                ready: true,
                ..batch.clone()
            },
            "c0ffee",
        )
        .unwrap();
        assert_eq!(
            (call.data.as_str(), call.value_wei.as_str()),
            ("0xc0ffee", "0")
        );
        assert!(execute_call(
            &state(),
            &Batch {
                finalized: true,
                ..batch
            },
            "c0ffee"
        )
        .is_err());
    }

    #[test]
    fn a_list_is_a_connection_and_only_the_owner_may_cancel() {
        let body = br#"{"data":{"withdrawals":{"edges":[
            {"cursor":"1","node":{"id":"1","owner":"alice","address":"aa","amount":"5000000","fee":"1000","created":"10","status":0,"batch":null}},
            {"cursor":"2","node":{"id":"2","owner":"bob","address":"bb","amount":"1","fee":"1000","created":"11","status":0,"batch":null}},
            {"cursor":"3","node":{"id":"3","owner":"alice","address":"aa","amount":"1","fee":"1000","created":"12","status":1,"batch":"0"}}],
            "pageInfo":{"hasNextPage":true,"hasPreviousPage":false,"startCursor":"1","endCursor":"3"}}}}"#;
        let page = withdrawals_from_json(body, "alice", 40).unwrap();
        assert_eq!(page.block, 40);
        assert!(page.page_info.has_next_page);
        let can: Vec<bool> = page.nodes().map(|w| w.can_cancel).collect();
        assert_eq!(can, [true, false, false]);
        assert_eq!(page.edges[2].node.status_text, "in a batch");
        assert_eq!(page.edges[2].node.batch, "0");
        assert_eq!(page.edges[0].node.amount_text, "0.05000000 ETH");
        // Signed out: nothing can be cancelled.
        assert!(withdrawals_from_json(body, "", 40)
            .unwrap()
            .nodes()
            .all(|w| !w.can_cancel));
    }
}
