//! Native token-backed Bitcoin custody bridge. All spending templates are objective chain state.
//!
//! The token is a `tokens` token the bridge issues. Where funds are:
//!
//! - `btc.<account>.16`: what the bridge HOLDS FOR an account. The
//!   bridge offers this escrow (its beneficiary may withdraw from it, the
//!   bridge takes a withdrawal's allowance out of it, any part may leave),
//!   so a user puts an allowance into it with one `tokens.transfer`, and
//!   everything the bridge pays anybody (a deposit's credit, the treasury's
//!   fee, the publisher's bounty, a cancelled or unused allowance) is paid
//!   INTO it: a trustee's deposit into its own escrow lands whatever the
//!   account has said about the token, so no payment waits to be accepted
//!   and none can make a proof fail.
//! - `btc.btc` (the bridge's own balance): exactly the
//!   allowances LOCKED for withdrawals that were asked for
//!   (`Config::escrow`). The bridge rejects the token for its own balance,
//!   so nobody else can put anything there; what it mints leaves in the
//!   same action.
use btcbridge_core as btc;
use psibase::services::tokens::{self, Address, Wrapper as Tokens};
use psibase::*;

/// The type of the escrow the bridge holds for an account
/// (`btc.<account>.16`): the first a trustee may give a meaning.
pub const HELD: tokens::Kind = tokens::Kind::FIRST_FREE;
/// The terms of the bridge's offer for it: the account (its beneficiary)
/// may withdraw what is not locked, the bridge (its trustee) takes a
/// withdrawal's allowance out of it, and any part may leave. Its trustee
/// and its beneficiary deposit into it; nobody else does.
pub const HELD_TERMS: tokens::Terms =
    tokens::Terms::TRUSTEE_WITHDRAWS.with(tokens::Terms::BENEFICIARY_WITHDRAWS);
/// The token's name: with the bridge's account `btc` as its issuer the
/// token is called `btc` (a name that is its issuer's account name is
/// shown alone).
pub const TOKEN_NAME: &str = "btc";
/// What the bridge holds for `account`.
pub fn held_for(account: AccountNumber) -> Address {
    Address::held(SERVICE, account, HELD)
}
pub mod tables;
pub use tables::tables::*;

/// THE BRIDGE'S UI EVENTS (gofractally/psibase#2583): what the app's client
/// plugin is sent as it happens, so that an open page need not ask again.
/// Declarations only: the service emits a value, the plugin decodes the
/// same value, and what each does with it is its own code. The node keeps
/// nothing of them.
///
/// Every event says what something IS NOW, whole (a request's row, a
/// batch's count of signatures, the bridge's terms): taking one twice
/// changes nothing, and a reader that missed one is put right by the next.
///
/// To whom: what is one account's (its deposit address, its deposit's
/// credit, its withdrawal) goes to that account and to nobody else; the
/// bridge's terms, which anybody reads by its queries, go to everybody.
/// WHAT THE BRIDGE HOLDS FOR AN ACCOUNT is not said here: it is a row of
/// the token service (`btc.<account>.16`), which the account itself may
/// take from without the bridge being called. The token service says its
/// changes; a reader asks the wallet's plugin (its live `heldBy`).
pub mod ui {
    use psibase::AccountNumber;
    use psio::pssz::BoundedString;

    /// The most bytes of a Bitcoin address (the longest is 90).
    pub const MAX_ADDRESS: usize = 100;
    /// The most bytes of the sentence that says why the bridge stopped.
    pub const MAX_REASON: usize = 160;
    /// The most bytes of a Bitcoin network's name as the relay names it.
    pub const MAX_NETWORK: usize = 16;
    /// A Bitcoin transaction's id as Bitcoin shows it: 64 hex digits.
    pub const TXID: usize = 64;

    /// A withdrawal's `status` (the `Withdrawal` row's, and
    /// [`BridgeUi::Request`]'s).
    pub mod status {
        /// Waiting for the next batch.
        pub const QUEUED: u8 = 0;
        /// In a batch: the bridge fixed the Bitcoin transaction that pays it.
        pub const IN_BATCH: u8 = 1;
        /// Its payment is proven: settled.
        pub const PAID: u8 = 2;
        /// Cancelled: what was set aside for it is held for its owner again.
        pub const CANCELLED: u8 = 3;
        /// Set aside: its fee allowance is too low for now.
        pub const FEE_TOO_LOW: u8 = 4;
        /// Waiting until the bridge's own bitcoin can pay it.
        pub const WAITING_FOR_RESERVE: u8 = 5;
    }

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum BridgeUi {
        /// THE BRIDGE'S TERMS ARE NOW THESE: it was set up (`init`), its
        /// smallest amounts were changed on a test network
        /// (`setTestMins`), a deposit fee was set or announced
        /// (`setDepFees`), or it STOPPED (`reportSpend`: `paused`, and
        /// why). To everybody. Amounts are satoshis. `deposit_fee_bps`:
        /// the share of a deposit kept as its fee now, in hundredths of a
        /// percent. A fee that was announced and does not apply yet:
        /// `next_fee_bps` from `next_fee_at` (seconds since 1970); none
        /// announced: `next_fee_at` is 0. Nothing is said when the
        /// announced fee begins to apply: a reader has its time.
        #[bit(0)]
        Terms {
            token: u32,
            network: BoundedString<MAX_NETWORK>,
            paused: bool,
            reason: BoundedString<MAX_REASON>,
            min_deposit: u64,
            min_withdrawal: u64,
            service_fee: u64,
            deposit_fee_bps: u16,
            next_fee_bps: u16,
            next_fee_at: u64,
        },
        /// `owner` WAS GIVEN A DEPOSIT ADDRESS (`newAddress`): its number
        /// and the address. To that account only. A reader puts it first
        /// among the account's addresses.
        #[bit(1)]
        Address {
            owner: AccountNumber,
            index: u32,
            address: BoundedString<MAX_ADDRESS>,
        },
        /// A DEPOSIT TO ONE OF `owner`'S ADDRESSES WAS PROVEN AND CREDITED
        /// (`deposit`): the Bitcoin output `txid`:`vout` of `value`
        /// satoshis, of which `credited` are now held for the account (the
        /// rest is the deposit's fee). To that account only. A reader
        /// knows the output as credited from here on.
        #[bit(2)]
        Credited {
            owner: AccountNumber,
            txid: BoundedString<TXID>,
            vout: u32,
            value: u64,
            credited: u64,
        },
        /// `owner`'S WITHDRAWAL `id` IS NOW THIS, whole: asked for
        /// (`withdraw`: [`status::QUEUED`]), put into `batch` or set aside
        /// (`makeBatch`), paid by the Bitcoin transaction `txid`
        /// (`complete`: [`status::PAID`]), or cancelled (`cancel`:
        /// [`status::CANCELLED`]). To that account only. A reader replaces
        /// what it holds of the request; one that is paid or cancelled is
        /// settled, and no longer on its way.
        #[bit(3)]
        Request {
            owner: AccountNumber,
            id: u64,
            address: BoundedString<MAX_ADDRESS>,
            amount: u64,
            max_fee: u64,
            service_fee: u64,
            status: u8,
            batch: u32,
            txid: BoundedString<TXID>,
            /// While it is asked for and in no batch yet
            /// ([`status::QUEUED`]): from when (seconds since 1970)
            /// anybody may have its batch made (`makeBatch`). Otherwise 0.
            due: u64,
        },
        /// THE BRIDGE NOW HAS `signed` OF THE THREE SIGNERS' SIGNATURES
        /// for `batch`'s Bitcoin transaction `txid` (`gather`); 0: the
        /// batch was made (`makeBatch`), or its fee was raised, which is
        /// a new transaction to sign (`bump`). To the accounts whose
        /// withdrawals the batch pays. `txid` is the transaction's id as
        /// Bitcoin shows it, which no signature changes: with two
        /// signatures the transaction is whole (`findRevision`), and
        /// anybody may send it to Bitcoin and prove it here (`complete`).
        #[bit(4)]
        Signed {
            batch: u32,
            signed: u8,
            txid: BoundedString<TXID>,
        },
    }
}
use ui::BridgeUi;
/// A text of an event, which is bounded: one that does not fit is left
/// out (none the service stores is that long).
fn said<const N: usize>(text: &str) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(text.to_string())
        .unwrap_or_else(|_| psio::pssz::BoundedString::new())
}
/// Says the bridge's terms as they are now, to everybody.
fn say_terms(c: &Config) {
    let p = policy(c);
    let (fee, next_fee_bps, next_fee_at) = deposit_fee_said(now());
    BridgeUi::Terms {
        token: c.token,
        network: said(&p.network),
        paused: c.paused,
        reason: said(&c.reason),
        min_deposit: p.min_deposit,
        min_withdrawal: p.min_withdrawal,
        service_fee: p.service_fee,
        deposit_fee_bps: fee,
        next_fee_bps,
        next_fee_at,
    }
    .emit_public();
}
/// Says a withdrawal as it is now (`status`: the row's, or what it left
/// as), to its owner.
fn say_request(r: &Withdrawal, status: u8) {
    BridgeUi::Request {
        owner: r.owner,
        id: r.id,
        address: said(&r.address),
        amount: r.amount,
        max_fee: r.max_fee,
        service_fee: r.service_fee,
        status,
        batch: r.batch,
        txid: said(&r.txid),
        due: if status == ui::status::QUEUED {
            due(r)
        } else {
            0
        },
    }
    .emit(&[r.owner]);
}
/// From when a queued withdrawal's batch may be made, as `makeBatch` rules
/// it: once as many are queued as a batch takes, at once; otherwise when
/// the request has waited the policy's time. (An older request in the queue
/// makes the batch due sooner than this says; never later.)
pub fn due(r: &Withdrawal) -> u64 {
    let p = policy(&config());
    let queued = RequestTable::read()
        .get_index_by_status()
        .range((0, 0)..=(0, u64::MAX))
        .take(p.batch_size as usize)
        .count();
    if queued >= p.batch_size as usize {
        r.created
    } else {
        r.created + p.batch_seconds as u64
    }
}
/// Says how many signatures the bridge has for a batch's transaction
/// `txid`, to the accounts whose withdrawals it pays (a batch pays at most
/// 32).
fn say_signed(b: &Batch, signed: u8, txid: &str) {
    let mut owners: Vec<AccountNumber> = b
        .requests
        .iter()
        .filter_map(|id| RequestTable::read().get_index_pk().get(id))
        .map(|r| r.owner)
        .collect();
    owners.sort_by_key(|a| a.value);
    owners.dedup();
    BridgeUi::Signed {
        batch: b.id,
        signed,
        txid: said(txid),
    }
    .emit(&owners);
}
fn must<T>(r: btc::Result<T>) -> T {
    r.unwrap_or_else(|e| abort_message(&e))
}
pub fn config() -> Config {
    ConfigTable::read()
        .get_index_pk()
        .get(&())
        .expect("Bridge not initialized")
}
pub fn policy(c: &Config) -> btc::Policy {
    serde_json::from_str(&c.policy).expect("Stored custody policy")
}
pub fn deposit_fees(at: u64) -> FeeTerms {
    let Some(p) = DepositFeesTable::read().get_index_pk().get(&()) else {
        return FeeTerms::default();
    };
    if p.activates_at <= at {
        p.pending.unwrap_or(p.current)
    } else {
        p.current
    }
}
/// The deposit fee as a page is told it at `at`: the share that applies,
/// and the one that was announced and does not apply yet with when it will
/// (none announced: the share that applies, and 0).
pub fn deposit_fee_said(at: u64) -> (u16, u16, u64) {
    let fee = deposit_fees(at).fee_bps;
    match DepositFeesTable::read().get_index_pk().get(&()) {
        Some(fees) if fees.activates_at > at => (
            fee,
            fees.pending.as_ref().map_or(fee, |next| next.fee_bps),
            fees.activates_at,
        ),
        _ => (fee, fee, 0),
    }
}
/// The chain's time, in seconds.
pub fn now() -> u64 {
    psibase::services::transact::Wrapper::call()
        .currentBlock()
        .time
        .floor::<psibase::psio::time::Seconds>()
        .ticks() as u64
}
fn live() -> Config {
    let c = config();
    assert!(!c.paused, "Bitcoin bridge paused");
    btcrelay::Wrapper::call().assertLive();
    audit(&c);
    c
}
fn plus(a: u64, b: u64) -> u64 {
    a.checked_add(b).expect("Satoshi overflow")
}
fn save(c: &Config) {
    audit(c);
    ConfigTable::read_write().put(c).unwrap();
}
fn audit(c: &Config) {
    assert_eq!(c.reserve, c.liability, "Tracked Bitcoin reserve mismatch");
    // The bridge's own balance is the locked allowances and nothing else.
    assert_eq!(
        Tokens::call().getBalance(c.token, SERVICE).value,
        c.escrow,
        "Native withdrawal escrow changed"
    );
    let t = Tokens::call()
        .getToken(c.token)
        .expect("Bitcoin bridge token");
    assert!(
        t.issued - t.retired <= c.liability,
        "Unbacked native token supply"
    );
}
/// Pays `amount` out of the bridge's own balance into what it holds for
/// `owner`: it lands whatever `owner` has said about the token, and is
/// theirs to withdraw.
fn credit(token: u32, owner: AccountNumber, amount: u64, memo: &str) {
    if amount > 0 {
        Tokens::call().transfer(
            token,
            Address::own(SERVICE),
            held_for(owner),
            amount.into(),
            memo.into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
    }
}
fn outpoint(txid: &str, vout: u32) -> String {
    format!("{}:{:08x}", txid, vout)
}
fn proof(
    raw: &str,
    block: &str,
    siblings: &[String],
    position: u32,
) -> (btc::bitcoin::Transaction, btcrelay::HeaderRow) {
    let h = btcrelay::Wrapper::call().check(block.to_string());
    let tx = must(btc::prove_transaction(
        raw,
        &must(btc::header(&h.raw)),
        siblings,
        position,
    ));
    (tx, h)
}
/// How many signatures `makeBatch` and `bump` ask the signing app for in
/// their own transaction, and how many more are asked for each time the
/// signing app says one was published (a batch of many inputs is asked for
/// in steps; `requestSigs` asks for the rest at once for whoever sends it).
const ASK_AT_ONCE: u32 = 16;
const ASK_WHEN_TOLD: u32 = 4;
/// Asks the signing app for the signatures of `batch`'s revision that have
/// not been asked for, at most `budget` of them: signer by signer (`only`:
/// that signer alone), input by input. How many it asked for.
fn ask_signers(
    batch: u32,
    rev: u32,
    p: &btc::Policy,
    plan: &btc::Plan,
    only: Option<u8>,
    budget: u32,
) -> u32 {
    let mut count = 0;
    for signer in 0..3u8 {
        if only.is_some_and(|only| only != signer) {
            continue;
        }
        let Some(custody) = CustodyKeyTable::read().get_index_pk().get(&signer) else {
            continue;
        };
        for (n, input) in plan.inputs.iter().enumerate() {
            if count >= budget {
                return count;
            }
            if SigningLinkTable::read()
                .get_index_pk()
                .get(&(batch, rev, signer, n as u32))
                .is_some()
            {
                continue;
            }
            let Ok(digest) = btc::sighash(p, plan, n) else {
                return count;
            };
            let request = signing::Wrapper::call().requestHash(
                custody.key,
                vec![input.branch, input.index],
                btc::hex::encode(digest.as_ref()),
            );
            SigningLinkTable::read_write()
                .put(&SigningLink {
                    batch,
                    revision: rev,
                    signer,
                    input: n as u32,
                    request,
                })
                .unwrap();
            SigAskTable::read_write()
                .put(&SigAsk {
                    request,
                    batch,
                    revision: rev,
                    signer,
                })
                .unwrap();
            count += 1;
        }
    }
    count
}
/// What `signer` has published for every input of `batch`'s revision, as
/// the transaction takes signatures; none while one is not asked for or
/// not published yet, or is not this signer's.
fn published(batch: u32, rev: u32, signer: u8, plan: &btc::Plan) -> Option<Vec<String>> {
    let custody = CustodyKeyTable::read().get_index_pk().get(&signer)?;
    let mut signatures = vec![];
    for (n, input) in plan.inputs.iter().enumerate() {
        let link = SigningLinkTable::read()
            .get_index_pk()
            .get(&(batch, rev, signer, n as u32))?;
        let response = signing::Wrapper::call().findRequest(link.request)?;
        if response.key != custody.key || response.path != vec![input.branch, input.index] {
            return None;
        }
        let compact = btc::hex::decode(&response.signature).ok()?;
        let sig = btc::bitcoin::secp256k1::ecdsa::Signature::from_compact(&compact).ok()?;
        let mut bytes = sig.serialize_der().to_vec();
        bytes.push(1);
        signatures.push(btc::hex::encode(bytes));
    }
    Some(signatures)
}
/// A signer's checked signatures are the bridge's from here on: stored,
/// said to whom the batch pays, and with two signers the transaction is
/// made whole. Nothing is written if the transaction cannot be made whole.
fn keep_signatures(
    b: &Batch,
    r: &mut Revision,
    p: &btc::Policy,
    plan: &btc::Plan,
    signer: u8,
    signatures: Vec<String>,
) -> btc::Result<()> {
    let mut responses: Vec<_> = SignatureTable::read()
        .get_index_pk()
        .range((b.id, r.revision, 0)..=(b.id, r.revision, 2))
        .map(|s| (s.signer, s.signatures))
        .collect();
    responses.push((signer, signatures.clone()));
    responses.sort_by_key(|(signer, _)| *signer);
    let whole = if responses.len() >= 2 && r.raw.is_empty() {
        Some(btc::finalize(p, plan, &responses)?)
    } else {
        None
    };
    SignatureTable::read_write()
        .put(&SignerResponse {
            batch: b.id,
            revision: r.revision,
            signer,
            signatures,
        })
        .unwrap();
    say_signed(b, responses.len() as u8, &plan.txid);
    if let Some(raw) = whole {
        r.raw = raw;
        RevisionTable::read_write().put(r).unwrap();
    }
    Ok(())
}
/// THE SIGNING APP SAID THE SIGNATURE OF `request` WAS PUBLISHED. Run in the
/// provider's own transaction, so NOTHING HERE ABORTS: what cannot be done
/// now is left, and `gather` (anybody's to send) does it later. If the
/// request is one of an open batch's current transaction: a few more of
/// its signatures are asked for, if any are not yet; and once this signer
/// has published one for every input they are checked and kept, as
/// `gather` would.
fn told(request: u64) {
    let Some(ask) = SigAskTable::read().get_index_pk().get(&request) else {
        return;
    };
    let Some(c) = ConfigTable::read().get_index_pk().get(&()) else {
        return;
    };
    // As `gather`: nothing is taken while the bridge or the relay is stopped.
    if c.paused
        || btcrelay::Wrapper::call()
            .findState()
            .is_none_or(|relay| relay.paused)
    {
        return;
    }
    let Some(b) = BatchTable::read().get_index_pk().get(&ask.batch) else {
        return;
    };
    if b.status != 0 || b.current_revision != ask.revision {
        return;
    }
    let Some(mut r) = RevisionTable::read()
        .get_index_pk()
        .get(&(ask.batch, ask.revision))
    else {
        return;
    };
    let (Ok(p), Ok(plan)) = (
        serde_json::from_str::<btc::Policy>(&r.policy),
        serde_json::from_str::<btc::Plan>(&r.plan),
    ) else {
        return;
    };
    if btc::check_plan(&p, &plan).is_err() {
        return;
    }
    ask_signers(ask.batch, ask.revision, &p, &plan, None, ASK_WHEN_TOLD);
    if SignatureTable::read()
        .get_index_pk()
        .get(&(ask.batch, ask.revision, ask.signer))
        .is_some()
    {
        return;
    }
    let Some(signatures) = published(ask.batch, ask.revision, ask.signer, &plan) else {
        return;
    };
    let current = psibase::services::transact::Wrapper::call().currentBlock();
    if current.commitNum < r.authorized_block
        || btc::verify_signatures(&p, &plan, ask.signer, &signatures).is_err()
    {
        return;
    }
    let _ = keep_signatures(&b, &mut r, &p, &plan, ask.signer, signatures);
}
fn revision(batch: u32, rev: u32) -> Revision {
    RevisionTable::read()
        .get_index_pk()
        .get(&(batch, rev))
        .expect("Unknown batch revision")
}
fn store_revision(c: &Config, batch: u32, rev: u32, plan: &btc::Plan, p: &btc::Policy) {
    let block = psibase::services::transact::Wrapper::call()
        .currentBlock()
        .blockNum;
    RevisionTable::read_write()
        .put(&Revision {
            batch,
            revision: rev,
            plan: serde_json::to_string(plan).unwrap(),
            policy: serde_json::to_string(p).unwrap(),
            authorized_block: block,
            created: now(),
            raw: String::new(),
        })
        .unwrap();
    TxTable::read_write()
        .put(&TxRecord {
            txid: plan.txid.clone(),
            batch,
            revision: rev,
        })
        .unwrap();
    let script = must(btc::custody_script(p, 1, batch));
    let key = btc::hex::encode(script.as_bytes());
    if ScriptTable::read().get_index_pk().get(&key).is_none() {
        ScriptTable::read_write()
            .put(&CustodyScript {
                script: key,
                branch: 1,
                index: batch,
                owner: Wrapper::SERVICE,
            })
            .unwrap();
    }
    let _ = c;
}
/// A withdrawal request leaves objective state: everything a reader of its history needs goes
/// into the event, and the row is erased. Nothing reads a cancelled request again, and it guards
/// nothing: its funds were returned, and its id is never issued again (`Config.next_request`).
fn retire(r: &Withdrawal, reason: &str) {
    // An event, like an action, carries at most twelve arguments: what history is asked by
    // (id, owner) is at the top, the request itself is one record. Its `status` is the state it
    // was in when it was retired.
    Wrapper::emit().history().withdrawalRetired(
        r.id,
        r.owner,
        reason.to_string(),
        now(),
        r.clone(),
    );
    say_request(r, ui::status::CANCELLED);
    RequestTable::read_write().remove(r);
}
/// A deposit's receipt is history: nothing objective reads it (the processed output in
/// `UtxoTable` is the guard), so it is an event.
fn emit_deposit(d: &Deposit) {
    Wrapper::emit()
        .history()
        .depositCredited(d.id.clone(), d.owner, d.txid.clone(), d.clone());
}
/// The reporting window's closed frontier under the relay's canonical tip as this action sees
/// it. Stored, and only ever raised, so closing is final.
fn closed_frontier(p: &btc::Policy) -> u32 {
    let tip = btcrelay::Wrapper::call().getState().height;
    let stored = WindowTable::read()
        .get_index_pk()
        .get(&())
        .unwrap_or_default()
        .frontier;
    let frontier = btc::advance_frontier(stored, tip, p.report_blocks);
    if frontier != stored {
        WindowTable::read_write().put(&Window { frontier }).unwrap();
    }
    frontier
}
/// At most this many rows are retired by one ordinary action.
const TIDY_ROWS: usize = 4;
/// Passive cleanup. Rows that reached a final state before their action erased them are retired
/// here, a few at a time and oldest first, inside actions that run anyway: nobody has to call a
/// maintenance action. Added cost per call is bounded: one index read per kind and, for at most
/// `TIDY_ROWS` rows in total, one event and one erase. Later kinds join this list.
fn tidy() {
    let mut left = TIDY_ROWS;
    // Requests cancelled before `cancel` erased them (state 3).
    let cancelled: Vec<_> = RequestTable::read()
        .get_index_by_status()
        .range((3, 0)..=(3, u64::MAX))
        .take(left)
        .collect();
    left -= cancelled.len();
    for r in &cancelled {
        retire(r, "cancelled");
    }
    // Deposit receipts written before a receipt was an event.
    let receipts: Vec<_> = DepositTable::read()
        .get_index_pk()
        .iter()
        .take(left)
        .collect();
    for d in &receipts {
        emit_deposit(d);
        DepositTable::read_write().remove(d);
    }
}
/// The columns history is asked for: a request's id and owner, a deposit's outpoint and owner.
fn index_events() {
    use psibase::services::events;
    for (event, column) in [
        ("withdrawalRetired", 0),
        ("withdrawalRetired", 1),
        ("depositCredited", 0),
        ("depositCredited", 1),
    ] {
        events::Wrapper::call().addIndex(
            events::EventDb::HistoryEvent,
            Wrapper::SERVICE,
            MethodNumber::from(event),
            column,
        );
    }
}
#[psibase::service(
    name = "btc",
    tables = "tables::tables",
    ui_events = "crate::ui::BridgeUi"
)]
#[allow(non_snake_case)]
pub mod service {
    use super::*;
    use std::str::FromStr;
    #[action]
    fn createKeys(providers: Vec<AccountNumber>) -> Vec<u32> {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Custody key setup authority"
        );
        assert!(
            CustodyKeyTable::read()
                .get_index_pk()
                .iter()
                .next()
                .is_none(),
            "Custody keys already requested"
        );
        let mut distinct = providers.clone();
        distinct.sort_by_key(|a| a.value);
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            3,
            "Three distinct signing providers required"
        );
        assert_eq!(providers.len(), 3, "Three signing providers required");
        providers
            .into_iter()
            .enumerate()
            .map(|(n, provider)| {
                let key = signing::Wrapper::call().newKey(provider);
                // The bridge is told of each signature under its keys
                // (`sigPublished`).
                signing::Wrapper::call().tellOwner(key, true);
                CustodyKeyTable::read_write()
                    .put(&CustodyKey {
                        signer: n as u8,
                        key,
                        provider,
                    })
                    .unwrap();
                key
            })
            .collect()
    }
    /// A bridge whose keys were asked for before the signing app told a
    /// key's owner of a signature: asks to be told, for each of its keys.
    /// The bridge's own account sends it, once; `createKeys` does the same
    /// for a new bridge.
    #[action]
    fn followSigs() {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Custody key setup authority"
        );
        for custody in CustodyKeyTable::read().get_index_pk().iter() {
            signing::Wrapper::call().tellOwner(custody.key, true);
        }
    }
    /// The signing app's word that the signature of `request` is published
    /// (`signing::owner`): see [`told`]. From the signing app only.
    #[action]
    fn sigPublished(request: u64) {
        assert_eq!(
            get_sender(),
            signing::Wrapper::SERVICE,
            "Only the signing app says a signature was published"
        );
        told(request);
    }
    #[action]
    fn init(policy_json: String, treasury: AccountNumber) -> u32 {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Bridge initialization authority"
        );
        assert!(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "Bridge already initialized"
        );
        let p: btc::Policy = serde_json::from_str(&policy_json).expect("Invalid custody policy");
        must(p.validate());
        for n in 0..3 {
            let custody = CustodyKeyTable::read()
                .get_index_pk()
                .get(&(n as u8))
                .expect("Request custody keys first");
            let key = signing::Wrapper::call().getKey(custody.key);
            assert_eq!(
                key.owner,
                Wrapper::SERVICE,
                "BTC contract must own custody keys"
            );
            assert_eq!(key.provider, custody.provider, "Signing provider changed");
            let mut public = btc::bitcoin::bip32::Xpub::from_str(&key.public_root)
                .expect("Custody public key not ready");
            public.network = must(btc::network(&p.network)).into();
            assert_eq!(
                public.to_string(),
                p.xpubs[n],
                "Policy differs from signing-service public key"
            );
        }
        let relay = btcrelay::Wrapper::call().getState();
        assert_eq!(p.network, relay.network, "Relay network mismatch");
        let t = Tokens::call();
        // The bridge is the token's issuer, for good: it creates it, with
        // its name, and gives up taking funds back by its right as
        // issuer (unrecallable). It routes nothing of the token to
        // itself: the token is an ordinary one that any account may
        // accept, hold and send. Nobody but the bridge puts the token
        // into the bridge's own balance; and the escrow it holds for each
        // account.
        let token = t.createNamed(
            8.try_into().unwrap(),
            u64::MAX.into(),
            tokens::TokenSettings::UNRECALLABLE,
            tokens::Proxies::NONE,
            psibase::services::token_types::TokenName::from_exact(TOKEN_NAME).unwrap(),
        );
        t.setState(token, tokens::STATE_REJECT);
        t.setOffer(token, HELD, Some(HELD_TERMS));
        index_events();
        let config = Config {
            policy: serde_json::to_string(&p).unwrap(),
            token,
            treasury,
            next_address: 0,
            next_request: 1,
            next_batch: 1,
            reserve: 0,
            liability: 0,
            escrow: 0,
            paused: false,
            reason: String::new(),
        };
        ConfigTable::read_write().put(&config).unwrap();
        say_terms(&config);
        token
    }
    #[action]
    fn newAddress() -> DepositAddress {
        let mut c = live();
        let p = policy(&c);
        let index = c.next_address;
        assert!(index < 1 << 31, "Deposit derivation exhausted");
        let owner = get_sender();
        let address = must(btc::custody_address(&p, 0, index));
        let script = btc::hex::encode(must(btc::custody_script(&p, 0, index)).as_bytes());
        assert!(
            ScriptTable::read().get_index_pk().get(&script).is_none(),
            "Custody script already assigned"
        );
        let row = DepositAddress {
            index,
            owner,
            address,
            script: script.clone(),
        };
        AddressTable::read_write().put(&row).unwrap();
        BridgeUi::Address {
            owner,
            index,
            address: said(&row.address),
        }
        .emit(&[owner]);
        ScriptTable::read_write()
            .put(&CustodyScript {
                script,
                branch: 0,
                index,
                owner,
            })
            .unwrap();
        c.next_address += 1;
        save(&c);
        row
    }
    /// On a test network the bridge's own account may change the smallest deposit and
    /// withdrawal: the amounts a test faucet pays are far below what suits mainnet, and a
    /// deployment's first choice should not be final there. Refused on mainnet, where these
    /// are fixed at initialization. Nothing else in the custody policy can be changed.
    /// Requests already queued are still paid: a batch enforces only the fixed floor.
    #[action]
    fn setTestMins(min_deposit: u64, min_withdrawal: u64) {
        assert_eq!(get_sender(), Wrapper::SERVICE, "Bridge policy authority");
        let mut c = config();
        let p = must(btc::with_test_minimums(
            &policy(&c),
            min_deposit,
            min_withdrawal,
        ));
        c.policy = serde_json::to_string(&p).unwrap();
        ConfigTable::read_write().put(&c).unwrap();
        say_terms(&c);
    }
    /// The bridge's own account sets the reporting window, in Bitcoin blocks (288 to 52,560).
    /// On mainnet it can be lengthened, never shortened. A block already closed stays closed.
    #[action]
    fn setReportBlocks(report_blocks: u32) {
        assert_eq!(get_sender(), Wrapper::SERVICE, "Bridge policy authority");
        let mut c = config();
        let p = must(btc::with_report_blocks(&policy(&c), report_blocks));
        c.policy = serde_json::to_string(&p).unwrap();
        ConfigTable::read_write().put(&c).unwrap();
    }
    /// Administration changes are announced a day before becoming effective.
    #[action]
    fn setDepFees(fee_bps: u16, publisher_bps: u16) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Deposit fee policy authority"
        );
        let c = config();
        must(btc::deposit_split(0, fee_bps, publisher_bps));
        let terms = FeeTerms {
            fee_bps,
            publisher_bps,
        };
        let row = if DepositFeesTable::read().get_index_pk().get(&()).is_some() {
            DepositFees {
                current: deposit_fees(now()),
                pending: Some(terms),
                activates_at: plus(now(), 86400),
            }
        } else {
            DepositFees {
                current: terms,
                pending: None,
                activates_at: 0,
            }
        };
        DepositFeesTable::read_write().put(&row).unwrap();
        say_terms(&c);
    }
    /// Hands Bitcoin block headers on to the relay, as they are. It is here so that whoever
    /// proves a payment can bring the headers the proof needs IN THE SAME TRANSACTION, with
    /// nobody else's help: an app's plugin adds actions of its own service only. The relay takes
    /// nobody's word for a header and checks each of these as it checks any, so this adds
    /// nothing to what the relay accepts; a header it already has is passed over.
    #[action]
    fn relayHeaders(headers: Vec<String>) {
        btcrelay::Wrapper::call().headers(headers);
    }
    #[action]
    fn deposit(raw: String, block: String, siblings: Vec<String>, position: u32, vout: u32) {
        let mut c = live();
        tidy();
        let p = policy(&c);
        let (tx, h) = proof(&raw, &block, &siblings, position);
        // A deposit is reported before the relay's tip reaches its block plus the policy's
        // `report_blocks`. A guard record is retired by the same frontier, a margin later, so a
        // late report never finds its record gone.
        assert!(
            btc::window_open(closed_frontier(&p), h.height),
            "The reporting window of this deposit's block has closed"
        );
        let txid = tx.compute_txid().to_string();
        let id = outpoint(&txid, vout);
        assert!(
            UtxoTable::read().get_index_pk().get(&id).is_none(),
            "Bitcoin output already processed"
        );
        assert!(
            TxTable::read().get_index_pk().get(&txid).is_none(),
            "Bridge transaction is not a new deposit"
        );
        assert!(tx.input.len() <= 256, "Deposit input limit");
        for input in &tx.input {
            assert!(
                UtxoTable::read()
                    .get_index_pk()
                    .get(&outpoint(
                        &input.previous_output.txid.to_string(),
                        input.previous_output.vout
                    ))
                    .is_none(),
                "Bridge-originated transaction cannot mint a deposit"
            );
        }
        let output = tx.output.get(vout as usize).expect("Deposit output index");
        let script = btc::hex::encode(output.script_pubkey.as_bytes());
        let binding = ScriptTable::read()
            .get_index_pk()
            .get(&script)
            .expect("Unregistered deposit address");
        assert_eq!(binding.branch, 0, "Change is not a deposit");
        let value = output.value.to_sat();
        assert!(
            value >= p.min_deposit && value <= btc::bitcoin::Amount::MAX_MONEY.to_sat(),
            "Deposit amount limit"
        );
        c.reserve = plus(c.reserve, value);
        c.liability = plus(c.liability, value);
        assert!(
            c.reserve <= btc::bitcoin::Amount::MAX_MONEY.to_sat(),
            "Bitcoin money supply limit"
        );
        UtxoTable::read_write()
            .put(&Utxo {
                id: id.clone(),
                txid: txid.clone(),
                vout,
                value,
                branch: 0,
                index: binding.index,
                height: h.height,
                block: block.clone(),
                status: 0,
                batch: 0,
            })
            .unwrap();
        Tokens::call().mint(c.token, value.into(), "Proven Bitcoin deposit".into());
        let fees = deposit_fees(now());
        let (net, treasury_fee, bounty) =
            must(btc::deposit_split(value, fees.fee_bps, fees.publisher_bps));
        let publisher = get_sender();
        credit(
            c.token,
            binding.owner,
            net,
            "Proven Bitcoin deposit, net of deposit fee",
        );
        credit(
            c.token,
            c.treasury,
            treasury_fee,
            "Bitcoin deposit service fee",
        );
        credit(
            c.token,
            publisher,
            bounty,
            "First valid Bitcoin deposit proof bounty",
        );
        BridgeUi::Credited {
            owner: binding.owner,
            txid: said(&txid),
            vout,
            value,
            credited: net,
        }
        .emit(&[binding.owner]);
        emit_deposit(&Deposit {
            id,
            txid,
            vout,
            owner: binding.owner,
            address_index: binding.index,
            value,
            credited: net,
            fee: value - net,
            bounty,
            publisher: Some(publisher),
            fee_bps: fees.fee_bps,
            publisher_bps: fees.publisher_bps,
            height: h.height,
            block: block.clone(),
            credited_at: now(),
            legacy: false,
        });
        btcrelay::Wrapper::call().protect(block);
        save(&c);
    }
    #[action]
    fn withdraw(address: String, amount: u64, max_fee: u64) -> u64 {
        let mut c = live();
        tidy();
        let p = policy(&c);
        let owner = get_sender();
        assert!(
            amount >= p.min_withdrawal && amount <= btc::bitcoin::Amount::MAX_MONEY.to_sat(),
            "Withdrawal amount limit"
        );
        assert!(
            max_fee > 0 && max_fee <= 10_000_000,
            "Withdrawal fee cap limit"
        );
        let destination = must(btc::destination(&p, &address));
        let script = btc::hex::encode(destination.as_bytes());
        assert!(
            ScriptTable::read().get_index_pk().get(&script).is_none(),
            "Withdraw to an external Bitcoin address"
        );
        // Accepted only if a batch of this request alone, made now from the available confirmed
        // outputs, would pay it within its fee allowance. Otherwise refused with the figure
        // that works: the amount and all fees are settled before anything is set aside.
        let candidates: Vec<_> = UtxoTable::read()
            .get_index_by_status()
            .range((0, 0, String::new())..=(0, u32::MAX, "z".into()))
            .take(256)
            .map(|u| u.input())
            .collect();
        if let Err(refusal) = must(btc::admit_withdrawal(
            &p,
            &candidates,
            &script,
            amount,
            max_fee,
        )) {
            abort_message(&refusal.to_string());
        }
        let locked = plus(plus(amount, max_fee), p.service_fee);
        // Taken here, in the action that records the lock, out of what the
        // sender put up with the bridge: it fails if that is not enough.
        Tokens::call().transfer(
            c.token,
            held_for(owner),
            Address::own(SERVICE),
            locked.into(),
            "Bitcoin withdrawal authorization".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
        c.escrow = plus(c.escrow, locked);
        let id = c.next_request;
        c.next_request = c
            .next_request
            .checked_add(1)
            .expect("Request IDs exhausted");
        let asked = Withdrawal {
            id,
            owner,
            address,
            script,
            amount,
            max_fee,
            service_fee: p.service_fee,
            created: now(),
            status: 0,
            batch: 0,
            paid_fee: 0,
            txid: String::new(),
        };
        RequestTable::read_write().put(&asked).unwrap();
        say_request(&asked, asked.status);
        save(&c);
        id
    }
    #[action]
    fn cancel(request: u64) {
        // Cancellation before commitment remains available if relay data is stale or paused.
        let mut c = config();
        audit(&c);
        tidy();
        let r = RequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown request");
        assert_eq!(r.owner, get_sender(), "Withdrawal owner authority");
        assert!(
            r.status == 0 || r.status == 4 || r.status == 5,
            "Committed withdrawals cannot be cancelled"
        );
        let locked = plus(plus(r.amount, r.max_fee), r.service_fee);
        c.escrow -= locked;
        credit(c.token, r.owner, locked, "Cancelled Bitcoin withdrawal");
        // The row is erased as stored, so that its index entries go with it.
        retire(&r, "cancelled");
        save(&c);
    }
    /// Registers the indexes of this service's events. `init` does it for a new bridge; a bridge
    /// initialized before it emitted events calls this once, under its own authority.
    #[action]
    fn indexEvents() {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "Bridge administration authority"
        );
        index_events();
    }
    #[event(history)]
    pub fn depositCredited(id: String, owner: AccountNumber, txid: String, deposit: Deposit) {}
    /// A withdrawal request left objective state. `reason` is "cancelled"; `request` is the row
    /// as it was (its `status`: 0 queued, 4 fee allowance too low, 5 waiting for the reserve, 3
    /// for a row cancelled before this event existed); `retired` is the chain time.
    #[event(history)]
    pub fn withdrawalRetired(
        id: u64,
        owner: AccountNumber,
        reason: String,
        retired: u64,
        request: Withdrawal,
    ) {
    }
    #[action]
    fn makeBatch() -> u32 {
        let mut c = live();
        tidy();
        let p = policy(&c);
        assert!(
            BatchTable::read()
                .get_index_by_status()
                .range((0, 0)..=(0, u32::MAX))
                .take(16)
                .count()
                < 16,
            "Open batch limit"
        );
        let candidates: Vec<_> = UtxoTable::read()
            .get_index_by_status()
            .range((0, 0, String::new())..=(0, u32::MAX, "z".into()))
            .take(256)
            .map(|u| u.input())
            .collect();
        let id = c.next_batch;
        // Requests waiting for the reserve (status 5) rejoin the queue, in their old place, once
        // the available outputs can pay them. A bounded number is looked at per call.
        let waiting: Vec<_> = RequestTable::read()
            .get_index_by_status()
            .range((5, 0)..=(5, u64::MAX))
            .take(32)
            .collect();
        for mut r in waiting {
            if must(btc::fundable_alone(&p, id, &candidates, &r.payment())) {
                r.status = 0;
                RequestTable::read_write().put(&r).unwrap();
                say_request(&r, r.status);
            }
        }
        let mut requests: Vec<_> = RequestTable::read()
            .get_index_by_status()
            .range((0, 0)..=(0, u64::MAX))
            .take(p.batch_size as usize)
            .collect();
        assert!(!requests.is_empty(), "No pending withdrawals");
        assert!(
            requests.len() >= p.batch_size as usize
                || now() >= requests[0].created + p.batch_seconds as u64,
            "Withdrawal batch is not due"
        );
        // No single request can make this call fail: one the reserve cannot pay waits for the
        // reserve (5), one whose fee allowance is too small is set aside (4), and the batch is
        // made from the others. Both are persisted even when no batch results.
        let payments: Vec<_> = requests.iter().map(|r| r.payment()).collect();
        let choice = must(btc::choose_batch(&p, id, &candidates, &payments));
        for r in &mut requests {
            if choice.unfunded.contains(&r.id) {
                r.status = 5;
            } else if choice.over_fee_cap.contains(&r.id) {
                r.status = 4;
            } else {
                continue;
            }
            RequestTable::read_write().put(r).unwrap();
            say_request(r, r.status);
        }
        let paid: Vec<u64> = choice
            .plan
            .iter()
            .flat_map(|plan| plan.payments.iter().map(|r| r.id))
            .collect();
        // Requests neither set aside nor paid stay queued for the next batch.
        requests.retain(|r| paid.contains(&r.id));
        let plan = match choice.plan {
            Some(plan)
                if requests.len() >= p.batch_size as usize
                    || now() >= requests[0].created + p.batch_seconds as u64 =>
            {
                plan
            }
            _ => {
                save(&c);
                return 0;
            }
        };
        for input in &plan.inputs {
            let mut u = UtxoTable::read().get_index_pk().get(&input.id()).unwrap();
            assert_eq!(u.status, 0, "UTXO already reserved");
            u.status = 1;
            u.batch = id;
            UtxoTable::read_write().put(&u).unwrap();
        }
        for mut r in requests.clone() {
            r.status = 1;
            r.batch = id;
            RequestTable::read_write().put(&r).unwrap();
            say_request(&r, r.status);
        }
        let batch = Batch {
            id,
            status: 0,
            created: now(),
            current_revision: 0,
            requests: requests.iter().map(|r| r.id).collect(),
            txid: String::new(),
        };
        BatchTable::read_write().put(&batch).unwrap();
        store_revision(&c, id, 0, &plan, &p);
        // (The transaction is fixed, and nobody has signed it yet: whoever
        // it pays knows its id from here on.)
        say_signed(&batch, 0, &plan.txid);
        // The signers are asked here, by the bridge: nobody has to send
        // `requestSigs` for a batch to be signed.
        must(btc::check_plan(&p, &plan));
        ask_signers(id, 0, &p, &plan, None, ASK_AT_ONCE);
        c.next_batch = c.next_batch.checked_add(1).expect("Batch IDs exhausted");
        save(&c);
        id
    }
    #[action]
    fn bump(batch: u32, fee_rate: u64) {
        let c = live();
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown batch");
        assert_eq!(b.status, 0, "Batch already completed");
        assert!(b.current_revision < 8, "Fee revision limit");
        let old = revision(batch, b.current_revision);
        assert!(
            now() >= old.created + 300,
            "Wait five minutes before replacing fees"
        );
        let mut p = policy(&c);
        let old_policy: btc::Policy = serde_json::from_str(&old.policy).unwrap();
        assert!(
            fee_rate > old_policy.fee_rate && fee_rate <= p.max_fee_rate,
            "Replacement fee rate limit"
        );
        p.fee_rate = fee_rate;
        let previous: btc::Plan = serde_json::from_str(&old.plan).unwrap();
        let plan = must(btc::build_plan(
            &p,
            batch,
            &previous.inputs,
            &previous.payments,
        ));
        assert_eq!(
            plan.inputs, previous.inputs,
            "Replacement must retain every input"
        );
        // Minimum incremental relay fee: conservatively at least one sat/vbyte of the old template.
        let tx: btc::bitcoin::Transaction = must(btc::decode(&previous.unsigned, 100000));
        assert!(
            plan.fee >= previous.fee + tx.vsize() as u64,
            "Insufficient replacement fee increment"
        );
        b.current_revision += 1;
        store_revision(&c, batch, b.current_revision, &plan, &p);
        BatchTable::read_write().put(&b).unwrap();
        // (A new transaction: nobody has signed it yet, and the signers
        // are asked for it.)
        say_signed(&b, 0, &plan.txid);
        must(btc::check_plan(&p, &plan));
        ask_signers(batch, b.current_revision, &p, &plan, None, ASK_AT_ONCE);
    }
    fn sign(batch: u32, rev: u32, signer: u8, signatures: Vec<String>) {
        let _c = live();
        let b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown batch");
        assert_eq!(b.status, 0, "Batch already completed");
        assert_eq!(rev, b.current_revision, "Superseded revision");
        let mut r = revision(batch, rev);
        let current = psibase::services::transact::Wrapper::call().currentBlock();
        assert!(
            current.commitNum >= r.authorized_block,
            "Batch authorization is not irreversible"
        );
        let p: btc::Policy = serde_json::from_str(&r.policy).unwrap();
        let plan: btc::Plan = serde_json::from_str(&r.plan).unwrap();
        must(btc::verify_signatures(&p, &plan, signer, &signatures));
        assert!(
            SignatureTable::read()
                .get_index_pk()
                .get(&(batch, rev, signer))
                .is_none(),
            "Signer already submitted"
        );
        must(keep_signatures(&b, &mut r, &p, &plan, signer, signatures));
    }
    #[action]
    fn requestSigs(batch: u32, rev: u32, signer: u8, max_requests: u32) {
        live();
        assert!(
            signer < 3 && (1..=16).contains(&max_requests),
            "Signing request work limit"
        );
        let b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown batch");
        assert_eq!(
            (b.status, b.current_revision),
            (0, rev),
            "Batch is complete or revision superseded"
        );
        let r = revision(batch, rev);
        let p: btc::Policy = serde_json::from_str(&r.policy).unwrap();
        let plan: btc::Plan = serde_json::from_str(&r.plan).unwrap();
        must(btc::check_plan(&p, &plan));
        ask_signers(batch, rev, &p, &plan, Some(signer), max_requests);
    }
    #[action]
    fn gather(batch: u32, rev: u32, signer: u8) {
        assert!(signer < 3, "Signer index");
        let r = revision(batch, rev);
        let plan: btc::Plan = serde_json::from_str(&r.plan).unwrap();
        let mut signatures = vec![];
        let custody = CustodyKeyTable::read().get_index_pk().get(&signer).unwrap();
        for (n, input) in plan.inputs.iter().enumerate() {
            let link = SigningLinkTable::read()
                .get_index_pk()
                .get(&(batch, rev, signer, n as u32))
                .expect("Hash request not created");
            let response = signing::Wrapper::call().getRequest(link.request);
            assert_eq!(response.key, custody.key, "Signature key mismatch");
            assert_eq!(
                response.path,
                vec![input.branch, input.index],
                "Signature derivation mismatch"
            );
            let sig = btc::bitcoin::secp256k1::ecdsa::Signature::from_compact(&must(
                btc::hex::decode(&response.signature).map_err(|e| e.to_string()),
            ))
            .expect("Signature not ready");
            let mut bytes = sig.serialize_der().to_vec();
            bytes.push(1);
            signatures.push(btc::hex::encode(bytes));
        }
        sign(batch, rev, signer, signatures);
    }
    #[action]
    fn complete(raw: String, block: String, siblings: Vec<String>, position: u32) {
        let mut c = live();
        tidy();
        let (tx, h) = proof(&raw, &block, &siblings, position);
        let txid = tx.compute_txid().to_string();
        let reference = TxTable::read()
            .get_index_pk()
            .get(&txid)
            .expect("Not an authorized bridge transaction");
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&reference.batch)
            .unwrap();
        assert_eq!(b.status, 0, "Batch already completed");
        let r = revision(b.id, reference.revision);
        let plan: btc::Plan = serde_json::from_str(&r.plan).unwrap();
        assert_eq!(txid, plan.txid, "Wrong withdrawal transaction");
        let p: btc::Policy = serde_json::from_str(&r.policy).unwrap();
        must(btc::check_plan(&p, &plan));
        for input in &plan.inputs {
            let mut u = UtxoTable::read().get_index_pk().get(&input.id()).unwrap();
            assert_eq!((u.status, u.batch), (1, b.id), "Reserved UTXO mismatch");
            u.status = 2;
            UtxoTable::read_write().put(&u).unwrap();
        }
        let index = plan.payments.len() as u32;
        UtxoTable::read_write()
            .put(&Utxo {
                id: outpoint(&txid, index),
                txid: txid.clone(),
                vout: index,
                value: plan.change,
                branch: 1,
                index: b.id,
                height: h.height,
                block: block.clone(),
                status: 0,
                batch: 0,
            })
            .unwrap();
        let mut burned = 0;
        for (payment, fee) in plan.payments.iter().zip(&plan.fees) {
            let mut w = RequestTable::read()
                .get_index_pk()
                .get(&payment.id)
                .unwrap();
            assert_eq!(
                (w.status, w.batch),
                (1, b.id),
                "Withdrawal reservation mismatch"
            );
            let locked = plus(plus(w.amount, w.max_fee), w.service_fee);
            c.escrow -= locked;
            let burn = plus(w.amount, *fee);
            Tokens::call().burn(
                c.token,
                burn.into(),
                "Confirmed Bitcoin withdrawal and miner fee".into(),
            );
            burned = plus(burned, burn);
            credit(
                c.token,
                w.owner,
                w.max_fee - *fee,
                "Unused Bitcoin network fee allowance",
            );
            credit(
                c.token,
                c.treasury,
                w.service_fee,
                "Bitcoin bridge service fee",
            );
            w.status = 2;
            w.txid = txid.clone();
            w.paid_fee = *fee;
            RequestTable::read_write().put(&w).unwrap();
            say_request(&w, w.status);
        }
        c.reserve -= burned;
        c.liability -= burned;
        b.status = 1;
        b.txid = txid;
        BatchTable::read_write().put(&b).unwrap();
        btcrelay::Wrapper::call().protect(block);
        save(&c);
    }
    #[action]
    fn reportSpend(raw: String, block: String, siblings: Vec<String>, position: u32) {
        let mut c = live();
        let (tx, _h) = proof(&raw, &block, &siblings, position);
        assert!(
            TxTable::read()
                .get_index_pk()
                .get(&tx.compute_txid().to_string())
                .is_none(),
            "Use complete for an authorized batch"
        );
        assert!(tx.input.len() <= 256, "Spend report input limit");
        let mut found = false;
        for input in &tx.input {
            if UtxoTable::read()
                .get_index_pk()
                .get(&outpoint(
                    &input.previous_output.txid.to_string(),
                    input.previous_output.vout,
                ))
                .is_some()
            {
                found = true;
            }
        }
        assert!(found, "Transaction spends no tracked bridge output");
        c.paused = true;
        c.reason = format!("Unexpected Bitcoin spend {}", tx.compute_txid());
        ConfigTable::read_write().put(&c).unwrap();
        say_terms(&c);
        btcrelay::Wrapper::call().protect(block);
    }
    /// The bridge's state; fails before `init`.
    #[action]
    fn getState() -> Config {
        config()
    }
    /// A batch's revision (its plan and, once two providers have signed,
    /// the complete Bitcoin transaction in `raw`), or none. For whoever
    /// broadcasts it and proves it, and for another app's query service.
    #[action]
    fn findRevision(batch: u32, rev: u32) -> Option<Revision> {
        RevisionTable::read().get_index_pk().get(&(batch, rev))
    }
    /// What the bridge holds for `account`, in the token's units. For the
    /// bridge's own query service, which answers it to that account only.
    #[action]
    fn heldFor(account: AccountNumber) -> u64 {
        assert_eq!(
            Some(get_sender()),
            AccountNumber::from_exact("btc+1").ok(),
            "For the bridge's query service"
        );
        let Some(c) = ConfigTable::read().get_index_pk().get(&()) else {
            return 0;
        };
        Tokens::call()
            .getEscrow(c.token, held_for(account))
            .amount
            .value
    }
}

#[cfg(test)]
mod tests;
