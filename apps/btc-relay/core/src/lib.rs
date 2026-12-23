//! Shared, deterministic Bitcoin policy. No network, clock, secret storage or Psibase imports.
pub use bitcoin;
pub use hex;

pub type Result<T> = std::result::Result<T, String>;

pub mod signet;
pub use signet::{signet_sighash, signet_txs, verify_signet_block, SignetParams, SignetTxs};

use bitcoin::{
    absolute,
    bip32::{ChildNumber, Xpriv, Xpub},
    block::Header,
    consensus::{deserialize, serialize, Params},
    hashes::{sha256, sha256d, Hash},
    opcodes::all::OP_CHECKMULTISIG,
    pow::{CompactTarget, Target, Work},
    script::Builder,
    secp256k1::{ecdsa::Signature, Message, PublicKey, Secp256k1},
    sighash::SighashCache,
    transaction::Version,
    Address, Amount, BlockHash, EcdsaSighashType, Network, OutPoint, ScriptBuf, Sequence,
    Transaction, TxIn, TxOut, Txid, Witness,
};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn decode<T: bitcoin::consensus::Decodable>(s: &str, max_bytes: usize) -> Result<T> {
    if s.len() > max_bytes * 2 {
        return Err("Bitcoin payload exceeds limit".into());
    }
    deserialize(&hex::decode(s).map_err(err)?).map_err(err)
}
pub fn network(s: &str) -> Result<Network> {
    match s {
        "regtest" => Ok(Network::Regtest),
        "signet" => Ok(Network::Signet),
        "bitcoin" => Ok(Network::Bitcoin),
        _ => Err("Only bitcoin, signet and isolated regtest are supported".into()),
    }
}
/// Parameters of the networks whose difficulty is recalculated every 2016 blocks; regtest never retargets.
/// Signet uses Bitcoin's retarget arithmetic with its own proof-of-work limit and has no minimum-difficulty
/// exception. Its block signature is committed in the coinbase transaction, so the header rules here
/// prove only signet's very low proof of work: a signet header must also pass `verify_signet_block`.
fn retarget_params(net: Network) -> Option<Params> {
    match net {
        Network::Bitcoin => Some(Params::MAINNET),
        Network::Signet => Some(Params::SIGNET),
        _ => None,
    }
}
/// The block-signature parameters of a network whose blocks are signed: `"signet"` is the default
/// signet, with Bitcoin Core's default challenge. Other signets have no network name here.
pub fn signet_params(net: &str) -> Result<Option<SignetParams>> {
    Ok(match network(net)? {
        Network::Signet => Some(SignetParams::default_signet()),
        _ => None,
    })
}
/// How many confirmations a proof needs may be changed after initialization, within the range
/// initialization accepts. On mainnet it may only be raised: a depth users relied on is not
/// lowered afterwards. Test networks (signet, regtest) may set any value in range.
pub fn check_required_change(net: &str, current: u32, new: u32) -> Result<()> {
    let net = network(net)?;
    if !(1..=144).contains(&new) {
        return Err("Confirmation policy range".into());
    }
    if net == Network::Bitcoin && new < current {
        return Err("Confirmation depth cannot be lowered on mainnet".into());
    }
    Ok(())
}
const RETARGET_INTERVAL: u32 = 2016;
/// Highest height at which trusted checkpoint context may begin: eleven timestamps for the median-time
/// rule and, on a retargeting network, the first header of the checkpoint's difficulty epoch.
pub fn context_start(net: &str, checkpoint_height: u32) -> Result<u32> {
    let times = checkpoint_height.saturating_sub(10);
    Ok(match retarget_params(network(net)?) {
        Some(_) => (checkpoint_height / RETARGET_INTERVAL * RETARGET_INTERVAL).min(times),
        None => times,
    })
}
pub fn header(s: &str) -> Result<Header> {
    decode(s, 80)
}
pub fn hash(s: &str) -> Result<BlockHash> {
    s.parse().map_err(err)
}
pub fn work(s: &str) -> Result<Work> {
    let bytes: [u8; 32] = hex::decode(s)
        .map_err(err)?
        .try_into()
        .map_err(|_| "Invalid chainwork")?;
    Ok(Work::from_be_bytes(bytes))
}
pub fn work_hex(w: Work) -> String {
    hex::encode(w.to_be_bytes())
}
pub fn check_pow(h: &Header, net: &str) -> Result<()> {
    let bits = h.bits.to_consensus();
    let size = bits >> 24;
    let mantissa = bits & 0x007fffff;
    let invalid = mantissa == 0
        || (bits & 0x00800000) != 0
        || size > 34
        || (mantissa > 0xff && size > 33)
        || (mantissa > 0xffff && size > 32);
    let limit = match network(net)? {
        Network::Regtest => Target::MAX_ATTAINABLE_REGTEST,
        Network::Signet => Target::MAX_ATTAINABLE_SIGNET,
        _ => Target::MAX_ATTAINABLE_MAINNET,
    };
    if invalid || h.target() == Target::ZERO || h.target() > limit {
        return Err("Invalid proof-of-work target".into());
    }
    h.validate_pow(h.target()).map_err(err)?;
    Ok(())
}
/// `history` is chronological, ending at parent, with the current epoch boundary included.
pub fn validate_header(
    raw: &str,
    height: u32,
    history: &[Header],
    net: &str,
    now: u64,
) -> Result<Header> {
    let parent = *history.last().ok_or("Missing parent")?;
    let times: Vec<_> = history.iter().rev().take(11).map(|h| h.time).collect();
    let epoch = if retarget_params(network(net)?).is_some() && height % RETARGET_INTERVAL == 0 {
        if history.len() < 2016 {
            return Err("Missing difficulty epoch context".into());
        }
        history[history.len() - 2016].time
    } else {
        parent.time
    };
    validate_next_header(raw, height, &parent, &times, epoch, net, now)
}
/// All context is cached per validated parent, so retarget validation requires constant database work.
pub fn validate_next_header(
    raw: &str,
    height: u32,
    parent: &Header,
    times: &[u32],
    epoch_start: u32,
    net: &str,
    now: u64,
) -> Result<Header> {
    let h = header(raw)?;
    check_pow(&h, net)?;
    let network = network(net)?;
    // Signet and regtest bury the block-version rules from their first block.
    let minimum_version = if network != Network::Bitcoin {
        4
    } else if height >= 388381 {
        4
    } else if height >= 363725 {
        3
    } else if height >= 227931 {
        2
    } else {
        1
    };
    if h.version.to_consensus() < minimum_version {
        return Err("Obsolete Bitcoin header version".into());
    }
    if h.prev_blockhash != parent.block_hash() {
        return Err("Header parent mismatch".into());
    }
    if times.len() != 11.min(height as usize) {
        return Err("Missing median-time context".into());
    }
    let mut times = times.to_vec();
    times.sort_unstable();
    if h.time <= times[times.len() / 2] || h.time as u64 > now.saturating_add(7200) {
        return Err("Invalid header timestamp".into());
    }
    let expected = match retarget_params(network) {
        Some(params) if height % RETARGET_INTERVAL == 0 => {
            let span = (parent.time as i64 - epoch_start as i64).clamp(302400, 4838400) as u64;
            CompactTarget::from_next_work_required(parent.bits, span, params)
        }
        _ => parent.bits,
    };
    if h.bits != expected {
        return Err("Incorrect difficulty transition".into());
    }
    Ok(h)
}

/// The reporting window, in Bitcoin blocks. A deposit in block `h` must be reported before the
/// relay's canonical tip reaches `h + report_blocks`. The relay's accepted blocks are both the
/// clock and the proof of life: if the relay stops, no window closes.
pub const DEFAULT_REPORT_BLOCKS: u32 = 1000;
/// A guard record is retired only this many blocks after its window closed. The relay follows
/// no reorganization deeper than 128 blocks (it pauses for good), so its tip height can fall by
/// at most that, and nothing retired can still be reorganized.
pub const REORG_MARGIN: u32 = 144;
/// The window is never shorter than the relay's largest confirmation depth (144) plus the margin.
pub const MIN_REPORT_BLOCKS: u32 = 144 + REORG_MARGIN;
pub const MAX_REPORT_BLOCKS: u32 = 52_560;
/// The closed frontier under the relay's canonical tip: every block at or below it has a closed
/// window. It is stored and only rises, so that closing is final whatever happens to the tip
/// (a reorganization) or to `report_blocks` (lengthened later).
pub fn advance_frontier(frontier: u32, tip: u32, report_blocks: u32) -> u32 {
    frontier.max(tip.saturating_sub(report_blocks))
}
/// THE predicate for admitting a deposit proof: its block is above the closed frontier, which is
/// `tip < height + report_blocks` for the highest tip the bridge has acted under.
pub fn window_open(frontier: u32, height: u32) -> bool {
    height > frontier
}
/// The same measure for retiring the record that guards a block: its window closed, and the
/// margin beyond. There is no height at which a proof is acceptable and its record gone.
pub fn guard_retirable(frontier: u32, height: u32) -> bool {
    height
        .checked_add(REORG_MARGIN)
        .is_some_and(|limit| limit <= frontier)
}
fn default_report_blocks() -> u32 {
    DEFAULT_REPORT_BLOCKS
}
fn is_default_report_blocks(blocks: &u32) -> bool {
    *blocks == DEFAULT_REPORT_BLOCKS
}
/// The smallest payment a batch may carry, whatever the policy: above every standard script's
/// dust threshold. A policy's `min_withdrawal` (the admission rule for new requests) is at least this.
pub const MIN_PAYMENT: u64 = 1000;
/// Weight units `build_plan` budgets for one custody input: 41 bytes of input and a 2-of-3
/// witness of two 73-byte signatures and the 105-byte script (105 virtual bytes).
pub const INPUT_WEIGHT: u64 = 41 * 4 + 256;
/// What spending one custody input costs at the policy's fee rate, in satoshis.
pub fn input_cost(fee_rate: u64) -> u64 {
    (INPUT_WEIGHT * fee_rate).div_ceil(4)
}
/// A policy's smallest deposit is at least this many times what spending its coin costs at the
/// policy's fee rate. The factor is the room for a fee raised later (`bump`): up to this many
/// times the policy's rate, the smallest deposit's coin is still worth more than it costs to move.
pub const MIN_DEPOSIT_FACTOR: u64 = 4;
/// How many of the bridge's smallest coins one batch takes along (`build_plan`), so that small
/// coins do not pile up.
pub const SWEEP_INPUTS: usize = 8;
/// The least a coin is worth for a batch to take it along at `fee_rate`: `MIN_DEPOSIT_FACTOR`
/// times what spending it costs. Every deposit is worth that (`Policy::validate`); a batch's
/// change may be worth less, and is then spent only when the larger coins are used up.
/// (At most 4 * 105,000: a policy's `fee_rate` is at most 1000.)
pub fn worth_spending(fee_rate: u64) -> u64 {
    MIN_DEPOSIT_FACTOR * input_cost(fee_rate)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub network: String,
    pub xpubs: Vec<String>,
    pub fee_rate: u64,
    pub max_fee_rate: u64,
    pub service_fee: u64,
    pub min_withdrawal: u64,
    pub min_deposit: u64,
    pub dust: u64,
    pub batch_seconds: u32,
    pub batch_size: u32,
    pub max_inputs: u32,
    /// The reporting window in Bitcoin blocks. A policy stored before this existed reads as the
    /// default, and the default is not written: the stored JSON, and so the policy id that
    /// batches carry, are byte for byte what they were.
    #[serde(
        default = "default_report_blocks",
        skip_serializing_if = "is_default_report_blocks"
    )]
    pub report_blocks: u32,
}
impl Policy {
    /// A policy a bridge may be set up with, or changed to: the limits, and a smallest deposit
    /// worth `MIN_DEPOSIT_FACTOR` times what spending its coin costs at the policy's fee rate.
    pub fn validate(&self) -> Result<()> {
        self.validate_limits()?;
        if self.min_deposit < worth_spending(self.fee_rate) {
            return Err("Minimum deposit is under 4 times the cost of spending it".into());
        }
        Ok(())
    }
    /// The limits every policy a batch is planned under keeps. A replacement's policy (`bump`)
    /// is the bridge's with a higher `fee_rate`: it keeps these, and not the bound on the
    /// smallest deposit, which is about the rate deposits were taken at.
    pub fn validate_limits(&self) -> Result<()> {
        let net = network(&self.network)?;
        if self.xpubs.len() != 3
            || self.fee_rate == 0
            || self.fee_rate > self.max_fee_rate
            || self.max_fee_rate > 1000
            || self.service_fee > 1_000_000
            || self.min_deposit < 1000
            || self.min_withdrawal < MIN_PAYMENT
            || !(330..=10000).contains(&self.dust)
            || self.batch_size == 0
            || self.batch_size > 32
            || self.max_inputs == 0
            || self.max_inputs > 64
            || !(1..=3600).contains(&self.batch_seconds)
            || !(MIN_REPORT_BLOCKS..=MAX_REPORT_BLOCKS).contains(&self.report_blocks)
        {
            return Err("Unsafe bridge policy limits".into());
        }
        let mut keys = Vec::new();
        for s in &self.xpubs {
            let key = Xpub::from_str(s).map_err(err)?;
            if key.network != net.into() {
                return Err("Extended key network mismatch".into());
            }
            keys.push(key.public_key.serialize());
        }
        keys.sort();
        keys.dedup();
        if keys.len() != 3 {
            return Err("Three independent custody public keys are required".into());
        }
        Ok(())
    }
    pub fn id(&self) -> String {
        sha256::Hash::hash(&serde_json::to_vec(self).unwrap()).to_string()
    }
}

/// `setTestMins`: the policy with the two minimums replaced, on a test network only.
///
/// * Refused on mainnet (the network is parsed here, not compared as text elsewhere).
/// * Nothing else changes; the result passes `Policy::validate`, so both are at least 1,000 sat
///   and `min_deposit` is at least `MIN_DEPOSIT_FACTOR` times what spending the deposit's own
///   custody output costs at the fee rate.
///
/// The network fee is not taken from the withdrawn amount: the recipient output is the amount,
/// which is at least `MIN_PAYMENT`, and the requester's separate allowance pays the fee. So a
/// withdrawal at the minimum can complete and `min_withdrawal` needs no fee term.
pub fn with_test_minimums(
    current: &Policy,
    min_deposit: u64,
    min_withdrawal: u64,
) -> Result<Policy> {
    if network(&current.network)? == Network::Bitcoin {
        return Err("Limits are fixed on mainnet".into());
    }
    let new = Policy {
        min_deposit,
        min_withdrawal,
        ..current.clone()
    };
    new.validate()?;
    Ok(new)
}
/// `setReportBlocks`: the policy with another reporting window. Within bounds everywhere; on
/// mainnet it may be lengthened, never shortened. (Lengthening never reopens a closed block:
/// the frontier is stored and only rises.)
pub fn with_report_blocks(current: &Policy, report_blocks: u32) -> Result<Policy> {
    if network(&current.network)? == Network::Bitcoin && report_blocks < current.report_blocks {
        return Err("The reporting window cannot be shortened on mainnet".into());
    }
    let new = Policy {
        report_blocks,
        ..current.clone()
    };
    new.validate()?;
    Ok(new)
}
/// Weight units of a batch transaction as `build_plan` budgets it: `inputs` custody inputs,
/// payments to scripts of the given lengths, and the change output.
pub fn budgeted_weight(inputs: u64, payment_scripts: &[usize]) -> u64 {
    let outputs: u64 = payment_scripts.iter().map(|n| 9 + *n as u64).sum::<u64>() + 43;
    // Version, counts and locktime; the two witness-flag bytes count once.
    4 * (10 + outputs) + 2 + INPUT_WEIGHT * inputs
}
/// The least network fee a request paying to a script of this length can be charged under the
/// policy: a full batch spending one input, the other payments to the shortest standard script
/// (22 bytes), shared equally. A request whose fee allowance is below this can never be paid at
/// the policy's fee rate.
pub fn least_fee_share(policy: &Policy, script_len: usize) -> u64 {
    let requests = policy.batch_size.max(1) as usize;
    let mut scripts = vec![22; requests];
    scripts[0] = script_len;
    budgeted_weight(1, &scripts).div_ceil(4) * policy.fee_rate / requests as u64
}

pub fn custody_keys(policy: &Policy, branch: u32, index: u32) -> Result<Vec<(usize, PublicKey)>> {
    if branch > 1 || index >= 1 << 31 {
        return Err("Invalid public derivation path".into());
    }
    let path = [
        ChildNumber::from_normal_idx(branch).map_err(err)?,
        ChildNumber::from_normal_idx(index).map_err(err)?,
    ];
    let secp = Secp256k1::verification_only();
    let mut keys = Vec::new();
    for (i, s) in policy.xpubs.iter().enumerate() {
        keys.push((
            i,
            Xpub::from_str(s)
                .map_err(err)?
                .derive_pub(&secp, &path)
                .map_err(err)?
                .public_key,
        ));
    }
    keys.sort_by_key(|(_, k)| k.serialize());
    if keys.windows(2).any(|w| w[0].1 == w[1].1) {
        return Err("Duplicate derived custody key".into());
    }
    Ok(keys)
}
pub fn witness_script(policy: &Policy, branch: u32, index: u32) -> Result<ScriptBuf> {
    let mut b = Builder::new().push_int(2);
    for (_, k) in custody_keys(policy, branch, index)? {
        b = b.push_key(&bitcoin::PublicKey::new(k));
    }
    Ok(b.push_int(3).push_opcode(OP_CHECKMULTISIG).into_script())
}
pub fn custody_script(policy: &Policy, branch: u32, index: u32) -> Result<ScriptBuf> {
    Ok(witness_script(policy, branch, index)?.to_p2wsh())
}
pub fn custody_address(policy: &Policy, branch: u32, index: u32) -> Result<String> {
    Address::from_script(
        &custody_script(policy, branch, index)?,
        network(&policy.network)?,
    )
    .map(|a| a.to_string())
    .map_err(err)
}
pub fn destination(policy: &Policy, address: &str) -> Result<ScriptBuf> {
    let addr = Address::from_str(address)
        .map_err(err)?
        .require_network(network(&policy.network)?)
        .map_err(err)?;
    let script = addr.script_pubkey();
    if !(script.is_p2pkh()
        || script.is_p2sh()
        || script.is_p2wpkh()
        || script.is_p2wsh()
        || script.is_p2tr())
    {
        return Err("Unsupported withdrawal destination".into());
    }
    Ok(script)
}

pub fn prove_transaction(
    raw: &str,
    block: &Header,
    siblings: &[String],
    mut position: u32,
) -> Result<Transaction> {
    let tx: Transaction = decode(raw, 400_000)?;
    if tx.input.is_empty() || tx.output.is_empty() || tx.is_coinbase() {
        return Err("Coinbase/empty deposits unsupported".into());
    }
    let stripped = tx.base_size();
    // Bitcoin's tree has no domain separation. A 64-byte leaf can be confused with an internal node.
    if stripped == 64 || siblings.len() > 32 {
        return Err("Ambiguous or oversized Merkle proof".into());
    }
    let mut node = tx.compute_txid().to_byte_array();
    for sibling in siblings {
        let other = Txid::from_str(sibling).map_err(err)?.to_byte_array();
        let mut pair = [0u8; 64];
        let (left, right) = if position & 1 == 0 {
            (node, other)
        } else {
            (other, node)
        };
        pair[..32].copy_from_slice(&left);
        pair[32..].copy_from_slice(&right);
        node = sha256d::Hash::hash(&pair).to_byte_array();
        position >>= 1;
    }
    if position != 0 || node != block.merkle_root.to_byte_array() {
        return Err("Merkle proof does not match header".into());
    }
    Ok(tx)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub txid: String,
    pub vout: u32,
    pub value: u64,
    pub branch: u32,
    pub index: u32,
    pub height: u32,
    /// What was paid, when this coin became the bridge's, towards the fee of spending it: by its
    /// depositor, or for a change output by the batch that made it. The batch that spends the
    /// coin is charged that much less.
    pub prepaid: u64,
}
impl Input {
    pub fn id(&self) -> String {
        format!("{}:{:08x}", self.txid, self.vout)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Payment {
    pub id: u64,
    pub script: String,
    pub amount: u64,
    pub max_fee: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub policy_id: String,
    pub batch: u32,
    pub inputs: Vec<Input>,
    pub payments: Vec<Payment>,
    /// What each payment is charged, in the order of `payments`. Together: `fee`, less what the
    /// inputs bring (`Input::prepaid`), plus `change_prepaid`.
    pub fees: Vec<u64>,
    /// The Bitcoin transaction's fee.
    pub fee: u64,
    pub change: u64,
    /// What this batch pays towards spending its own change output later: the `prepaid` of the
    /// coin the change becomes.
    pub change_prepaid: u64,
    pub unsigned: String,
    pub txid: String,
}
impl Plan {
    /// What the batch's payments are charged together.
    pub fn charged(&self) -> u64 {
        self.fees.iter().sum()
    }
}
fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or("Satoshi arithmetic overflow".into())
}
/// The batch that pays `requests` out of `candidates`, the bridge's available coins.
///
/// WHICH COINS PAY. Not the oldest: how small coins are arranged must not decide what the bridge
/// can pay (issue 3167).
///
/// * `sweeps`: the smallest coins worth at least `worth_spending` at the policy's rate (every
///   deposit is) and less than `min_withdrawal`, at most `SWEEP_INPUTS` of them, and no more than
///   there are places left after the payers. They go along with a batch, so small coins do not
///   pile up. Each adds four times the fee it adds, so taking them never makes a batch unpayable.
/// * `payers`: the fewest of the largest other coins that, with the sweeps, cover the payments,
///   the fee and `dust` of change. `max_inputs` coins in all at most. AT LEAST ONE, whenever
///   there is a coin that is not one of the sweeps: small coins pay alone only when the bridge
///   has no other coin, so whoever deposits small coins does not decide what a payment's change
///   is (a batch left with `dust` of change cannot have its fee raised).
/// * THE LAST RESORT, when none of those pays: the largest coins of all, small ones among them,
///   any number up to `max_inputs`. (The sweeps are the SMALLEST small coins; when the payers
///   leave few places, larger small coins could pay more than they do.) So if the bridge says
///   it cannot pay, no `max_inputs` of its coins can.
///
/// It is a function of the SET of candidates, whatever order they are given in.
///
/// WHO IS CHARGED. Each coin brings what was paid towards spending it (`Input::prepaid`), and the
/// batch pays `change_prepaid` towards spending its own change. The payments are charged the
/// transaction's fee less what the coins bring, plus `change_prepaid`, in equal shares.
pub fn build_plan(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
) -> Result<Plan> {
    build_plan_inner(policy, batch, candidates, requests, change_prepaid, true)
}
/// Quote the exact deterministic transaction before rejecting insufficient individual fee allowances.
pub fn quote_plan(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
) -> Result<Plan> {
    build_plan_inner(policy, batch, candidates, requests, change_prepaid, false)
}
/// The batch that pays `requests` by spending EXACTLY `inputs`, every one of them: what a plan
/// made earlier is checked against (`check_plan`), and what a replacement at a higher fee rate is
/// (`bump`: the same coins, the same payments). No coin is chosen here.
pub fn plan_spending(
    policy: &Policy,
    batch: u32,
    inputs: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
) -> Result<Plan> {
    policy.validate_limits()?;
    if inputs.is_empty() || inputs.len() > policy.max_inputs as usize {
        return Err("Batch size limit".into());
    }
    let asked = asked(policy, batch, requests)?;
    check_coins(inputs)?;
    spend(
        policy,
        &asked,
        in_order(inputs.to_vec()),
        change_prepaid,
        true,
    )?
    .ok_or_else(|| INSUFFICIENT.into())
}
/// A batch's coins in the one order a transaction spends them in: largest first, ties by
/// outpoint. A function of the set.
fn in_order(mut inputs: Vec<Input>) -> Vec<Input> {
    inputs.sort_by(|a, b| (b.value, &a.txid, a.vout).cmp(&(a.value, &b.txid, b.vout)));
    inputs
}
/// The coins a batch may take: `sweeps` (smallest first), and the other coins, largest first
/// (`payers` are a prefix of these).
fn sweeps_and_payers(policy: &Policy, candidates: &[Input]) -> (Vec<Input>, Vec<Input>) {
    let mut others = in_order(candidates.to_vec());
    let sweeps: Vec<Input> = others
        .iter()
        .rev()
        .filter(|i| i.value >= worth_spending(policy.fee_rate) && i.value < policy.min_withdrawal)
        .take(SWEEP_INPUTS)
        .cloned()
        .collect();
    others.retain(|i| !sweeps.contains(i));
    (sweeps, others)
}
/// How many payers a batch may have at most, and with `payers` of them how many sweeps go along:
/// all of them while there are places, fewer when the payers need the places. (So small coins
/// never lower how many large coins a batch can spend.)
fn most_payers(policy: &Policy, others: &[Input]) -> usize {
    others.len().min(policy.max_inputs as usize)
}
/// The fewest payers a batch may have: one, unless there is no coin besides the sweeps.
fn least_payers(others: &[Input]) -> usize {
    usize::from(!others.is_empty())
}
fn sweeps_with(policy: &Policy, sweeps: &[Input], payers: usize) -> usize {
    sweeps.len().min(policy.max_inputs as usize - payers)
}
/// The requests of a batch, checked: in the order of their numbers, with their outputs and what
/// they ask for together.
struct Asked {
    batch: u32,
    payments: Vec<Payment>,
    output: Vec<TxOut>,
    total: u64,
    change_script: ScriptBuf,
}
fn asked(policy: &Policy, batch: u32, requests: &[Payment]) -> Result<Asked> {
    if batch >= 1 << 31 || requests.is_empty() || requests.len() > policy.batch_size as usize {
        return Err("Batch size limit".into());
    }
    let mut payments = requests.to_vec();
    payments.sort_by_key(|r| r.id);
    if payments.windows(2).any(|w| w[0].id == w[1].id) {
        return Err("Duplicate withdrawal request".into());
    }
    let mut output = Vec::new();
    let mut total = 0;
    for p in &payments {
        // `min_withdrawal` is the admission rule for new requests. A request admitted under an
        // earlier, lower minimum is still paid: only the hard floor applies here.
        if p.amount < MIN_PAYMENT || p.amount > bitcoin::Amount::MAX_MONEY.to_sat() {
            return Err("Withdrawal amount limit".into());
        }
        let script = ScriptBuf::from_bytes(hex::decode(&p.script).map_err(err)?);
        if !(script.is_p2pkh()
            || script.is_p2sh()
            || script.is_p2wpkh()
            || script.is_p2wsh()
            || script.is_p2tr())
        {
            return Err("Unsupported withdrawal script".into());
        }
        total = add(total, p.amount)?;
        output.push(TxOut {
            value: Amount::from_sat(p.amount),
            script_pubkey: script,
        });
    }
    Ok(Asked {
        batch,
        payments,
        output,
        total,
        change_script: custody_script(policy, 1, batch)?,
    })
}
fn check_coins(coins: &[Input]) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for i in coins {
        if i.value == 0 || i.value > Amount::MAX_MONEY.to_sat() || !seen.insert(i.id()) {
            return Err("Invalid/duplicate custody input".into());
        }
        Txid::from_str(&i.txid).map_err(err)?;
        if i.branch > 1 || i.index >= 1 << 31 {
            return Err("Invalid custody input derivation".into());
        }
    }
    Ok(())
}
/// The transaction that spends `inputs`, all of them and in that order, to pay `asked`, with the
/// rest as change; `None` when they do not cover the payments, the fee and `dust` of change.
fn spend(
    policy: &Policy,
    asked: &Asked,
    inputs: Vec<Input>,
    change_prepaid: u64,
    enforce_caps: bool,
) -> Result<Option<Plan>> {
    let mut value = 0;
    for input in &inputs {
        value = add(value, input.value)?;
    }
    let mut tx = Transaction {
        version: Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input: inputs
            .iter()
            .map(|i| {
                Ok(TxIn {
                    previous_output: OutPoint {
                        txid: i.txid.parse().map_err(err)?,
                        vout: i.vout,
                    },
                    script_sig: ScriptBuf::new(),
                    sequence: Sequence::ENABLE_RBF_NO_LOCKTIME,
                    // Every registered input uses the same 105-byte sorted 2-of-3
                    // compressed-key script. Its contents affect the sighash, but only its
                    // size affects this conservative fee quote.
                    witness: Witness::from_slice(&[vec![], vec![0; 73], vec![0; 73], vec![0; 105]]),
                })
            })
            .collect::<Result<_>>()?,
        output: asked.output.clone(),
    };
    // Always require an economical change output. Never silently donate dust to miners.
    tx.output.push(TxOut {
        value: Amount::ZERO,
        script_pubkey: asked.change_script.clone(),
    });
    let fee = (tx.vsize() as u64)
        .checked_mul(policy.fee_rate)
        .ok_or("Fee overflow")?;
    if value < add(add(asked.total, fee)?, policy.dust)? {
        return Ok(None);
    }
    let change = value - asked.total - fee;
    tx.output.last_mut().unwrap().value = Amount::from_sat(change);
    for input in &mut tx.input {
        input.witness = Witness::new();
    }
    let mut brought = 0;
    for input in &inputs {
        brought = add(brought, input.prepaid)?;
    }
    // (Coins never bring more than their own part of the fee: each paid for 105 virtual bytes at
    // the policy's rate, and a fee is never planned below that rate.)
    let charged = add(fee, change_prepaid)?
        .checked_sub(brought)
        .ok_or("The coins' prepaid cost exceeds the batch's fee")?;
    let count = asked.payments.len() as u64;
    let fees: Vec<_> = (0..count)
        .map(|i| charged / count + u64::from(i < charged % count))
        .collect();
    if enforce_caps
        && asked
            .payments
            .iter()
            .zip(&fees)
            .any(|(p, f)| *f > p.max_fee)
    {
        return Err("Withdrawal network fee cap exceeded".into());
    }
    Ok(Some(Plan {
        policy_id: policy.id(),
        batch: asked.batch,
        inputs,
        payments: asked.payments.clone(),
        fees,
        fee,
        change,
        change_prepaid,
        txid: tx.compute_txid().to_string(),
        unsigned: hex::encode(serialize(&tx)),
    }))
}
fn build_plan_inner(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
    enforce_caps: bool,
) -> Result<Plan> {
    policy.validate_limits()?;
    if candidates.len() > 256 {
        return Err("Batch size limit".into());
    }
    let asked = asked(policy, batch, requests)?;
    check_coins(candidates)?;
    let (sweeps, others) = sweeps_and_payers(policy, candidates);
    for payers in least_payers(&others)..=most_payers(policy, &others) {
        let inputs = others[..payers]
            .iter()
            .chain(&sweeps[..sweeps_with(policy, &sweeps, payers)])
            .cloned()
            .collect();
        if let Some(plan) = spend(
            policy,
            &asked,
            in_order(inputs),
            change_prepaid,
            enforce_caps,
        )? {
            return Ok(plan);
        }
    }
    // The last resort.
    let largest = in_order(candidates.to_vec());
    for count in 1..=most_payers(policy, &largest) {
        if let Some(plan) = spend(
            policy,
            &asked,
            largest[..count].to_vec(),
            change_prepaid,
            enforce_caps,
        )? {
            return Ok(plan);
        }
    }
    Err(INSUFFICIENT.into())
}
/// The planner's answer when the offered custody outputs cannot pay the payments, their fee and
/// the change the bridge keeps.
pub const INSUFFICIENT: &str =
    "Insufficient confirmed UTXOs (including economical change and fees)";

/// Why `withdraw` refuses a request, with the figure that would work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The available confirmed outputs cannot pay this amount, even alone. `most` is the
    /// largest amount they can pay to this destination (0 if none) and `fee` what the request
    /// would be charged for that.
    Amount { most: u64, fee: u64 },
    /// The outputs can pay it, but it would be charged `least` alone, above the allowance.
    Allowance { least: u64 },
}
impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Amount { most: 0, .. } => {
                write!(f, "The bridge's confirmed outputs cannot pay a withdrawal now")
            }
            Refusal::Amount { most, fee } => write!(
                f,
                "The bridge can pay at most {most} sat to this address now, with a network fee of {fee} sat"
            ),
            Refusal::Allowance { least } => write!(
                f,
                "The network fee for this withdrawal is {least} sat; the maximum network fee given is below it"
            ),
        }
    }
}
/// Admission of a withdrawal: it is accepted only if a batch made of it alone, now, from the
/// available confirmed outputs, would pay it within its fee allowance. The planner decides
/// (`quote_plan`, as `choose_batch` uses it), so admission and batching cannot disagree.
///
/// What changes after admission (other batches reserving outputs, a different set of inputs)
/// is handled when the batch is made: the request waits for the reserve or is set aside.
pub fn admit_withdrawal(
    policy: &Policy,
    candidates: &[Input],
    script: &str,
    amount: u64,
    max_fee: u64,
    change_prepaid: u64,
) -> Result<std::result::Result<(), Refusal>> {
    let request = |amount| Payment {
        id: 0,
        script: script.to_string(),
        amount,
        max_fee,
    };
    match quote_plan(policy, 0, candidates, &[request(amount)], change_prepaid) {
        Ok(quote) if quote.charged() <= max_fee => Ok(Ok(())),
        Ok(quote) => Ok(Err(Refusal::Allowance {
            least: quote.charged(),
        })),
        Err(e) if e == INSUFFICIENT => {
            // The largest amount the coins a batch may take can pay: the sweeps and some number
            // of the largest others, or the largest coins of all, their value less the budgeted
            // fee and the change the bridge keeps. The planner confirms it.
            let script_len = hex::decode(script).map_err(err)?.len();
            let (sweeps, others) = sweeps_and_payers(policy, candidates);
            let afford = |inputs: usize, value: u64| {
                let fee =
                    budgeted_weight(inputs as u64, &[script_len]).div_ceil(4) * policy.fee_rate;
                value.saturating_sub(fee + policy.dust)
            };
            let (mut most, mut paid) = (0, 0u64);
            for payers in 0..=most_payers(policy, &others) {
                if payers > 0 {
                    paid = add(paid, others[payers - 1].value)?;
                }
                if payers < least_payers(&others) {
                    continue;
                }
                let along = sweeps_with(policy, &sweeps, payers);
                let mut value = paid;
                for input in &sweeps[..along] {
                    value = add(value, input.value)?;
                }
                most = most.max(afford(payers + along, value));
            }
            // (And the last resort: the largest coins of all, any number of them.)
            let largest = in_order(candidates.to_vec());
            let mut value = 0;
            for count in 1..=most_payers(policy, &largest) {
                value = add(value, largest[count - 1].value)?;
                most = most.max(afford(count, value));
            }
            if most < policy.min_withdrawal.max(MIN_PAYMENT) {
                return Ok(Err(Refusal::Amount { most: 0, fee: 0 }));
            }
            let fee =
                quote_plan(policy, 0, candidates, &[request(most)], change_prepaid)?.charged();
            Ok(Err(Refusal::Amount { most, fee }))
        }
        Err(e) => Err(e),
    }
}

/// Which of the requests offered for one batch are paid by it, and which are set aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchChoice {
    /// The batch, if any request is paid. Its payments are the paid requests.
    pub plan: Option<Plan>,
    /// Requests the available outputs cannot pay even alone: they wait for the reserve.
    pub unfunded: Vec<u64>,
    /// Requests whose share of the fee exceeds their allowance.
    pub over_fee_cap: Vec<u64>,
}
fn funded(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
) -> Result<bool> {
    match quote_plan(policy, batch, candidates, requests, change_prepaid) {
        Ok(_) => Ok(true),
        Err(e) if e == INSUFFICIENT => Ok(false),
        Err(e) => Err(e),
    }
}
/// Whether the available custody outputs can pay this request by itself, whatever its fee allowance.
pub fn fundable_alone(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    request: &Payment,
    change_prepaid: u64,
) -> Result<bool> {
    funded(
        policy,
        batch,
        candidates,
        std::slice::from_ref(request),
        change_prepaid,
    )
}
/// Choose a batch from the oldest queued requests so that no request can hold up the others.
/// (Which COINS pay it is `build_plan`'s rule, and has nothing to do with their age.)
///
/// 1. A request the available outputs cannot pay even alone is set aside (`unfunded`); it did
///    nothing wrong and is offered again when the reserve has grown.
/// 2. Of the rest, in request order, the longest run from the oldest that can be paid together
///    is taken; later ones simply stay queued for the next batch.
/// 3. A request whose share of the fee exceeds its allowance is set aside (`over_fee_cap`) and
///    the others are planned again without it.
///
/// "Can be paid" is the planner's own rule: selected inputs cover the payments, the fee and at
/// least `dust` of change. There is no changeless batch: a remainder below `dust` is neither
/// given to miners nor paid out, so that last part of the reserve stays in custody.
///
/// An error is a defect in the stored data (a malformed request or output), never a property
/// of one request's amount.
pub fn choose_batch(
    policy: &Policy,
    batch: u32,
    candidates: &[Input],
    requests: &[Payment],
    change_prepaid: u64,
) -> Result<BatchChoice> {
    let mut queue = requests.to_vec();
    queue.sort_by_key(|r| r.id);
    let mut choice = BatchChoice {
        plan: None,
        unfunded: vec![],
        over_fee_cap: vec![],
    };
    if !funded(policy, batch, candidates, &queue, change_prepaid)? {
        // Smaller sets need less, so only now can a single request be unpayable.
        let mut payable = vec![];
        for r in queue {
            if fundable_alone(policy, batch, candidates, &r, change_prepaid)? {
                payable.push(r);
            } else {
                choice.unfunded.push(r.id);
            }
        }
        // The longest payable run from the oldest: every one-request run is payable.
        let (mut low, mut high) = (1.min(payable.len()), payable.len());
        while low < high {
            let middle = (low + high + 1) / 2;
            if funded(
                policy,
                batch,
                candidates,
                &payable[..middle],
                change_prepaid,
            )? {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        payable.truncate(low);
        queue = payable;
    }
    while !queue.is_empty() {
        let quote = quote_plan(policy, batch, candidates, &queue, change_prepaid)?;
        let over: Vec<u64> = quote
            .payments
            .iter()
            .zip(&quote.fees)
            .filter(|(r, fee)| **fee > r.max_fee)
            .map(|(r, _)| r.id)
            .collect();
        if over.is_empty() {
            choice.plan = Some(build_plan(
                policy,
                batch,
                candidates,
                &queue,
                change_prepaid,
            )?);
            break;
        }
        queue.retain(|r| !over.contains(&r.id));
        choice.over_fee_cap.extend(over);
    }
    Ok(choice)
}
/// A stored plan is the one transaction that spends its coins to pay its payments at its
/// policy's fee rate (`plan_spending`).
pub fn check_plan(policy: &Policy, plan: &Plan) -> Result<()> {
    let rebuilt = plan_spending(
        policy,
        plan.batch,
        &plan.inputs,
        &plan.payments,
        plan.change_prepaid,
    )?;
    if &rebuilt != plan {
        return Err("Transaction differs from deterministic batch".into());
    }
    Ok(())
}
pub fn sighash(policy: &Policy, plan: &Plan, n: usize) -> Result<Message> {
    let tx: Transaction = decode(&plan.unsigned, 100_000)?;
    let i = plan.inputs.get(n).ok_or("Input index")?;
    let h = SighashCache::new(&tx)
        .p2wsh_signature_hash(
            n,
            &witness_script(policy, i.branch, i.index)?,
            Amount::from_sat(i.value),
            EcdsaSighashType::All,
        )
        .map_err(err)?;
    Ok(Message::from_digest(h.to_byte_array()))
}
pub fn sign_plan(policy: &Policy, plan: &Plan, key: &Xpriv) -> Result<(u8, Vec<String>)> {
    check_plan(policy, plan)?;
    let secp = Secp256k1::new();
    let xpub = Xpub::from_priv(&secp, key).to_string();
    let signer = policy
        .xpubs
        .iter()
        .position(|s| *s == xpub)
        .ok_or("Signer key does not match custody policy")?;
    let mut sigs = Vec::new();
    for (n, i) in plan.inputs.iter().enumerate() {
        let path = [
            ChildNumber::from_normal_idx(i.branch).map_err(err)?,
            ChildNumber::from_normal_idx(i.index).map_err(err)?,
        ];
        let child = key.derive_priv(&secp, &path).map_err(err)?;
        let sig = secp.sign_ecdsa(&sighash(policy, plan, n)?, &child.private_key);
        let mut bytes = sig.serialize_der().to_vec();
        bytes.push(EcdsaSighashType::All as u8);
        sigs.push(hex::encode(bytes));
    }
    Ok((signer as u8, sigs))
}
pub fn verify_signatures(policy: &Policy, plan: &Plan, signer: u8, sigs: &[String]) -> Result<()> {
    if signer >= 3 || sigs.len() != plan.inputs.len() {
        return Err("Wrong signer/signature count".into());
    }
    let secp = Secp256k1::verification_only();
    for (n, i) in plan.inputs.iter().enumerate() {
        let bytes = hex::decode(&sigs[n]).map_err(err)?;
        if bytes.len() < 9
            || bytes.len() > 73
            || *bytes.last().unwrap() != EcdsaSighashType::All as u8
        {
            return Err("Only canonical SIGHASH_ALL signatures accepted".into());
        }
        let sig = Signature::from_der(&bytes[..bytes.len() - 1]).map_err(err)?;
        let mut normalized = sig;
        normalized.normalize_s();
        if normalized != sig {
            return Err("Noncanonical high-S signature".into());
        }
        let key = custody_keys(policy, i.branch, i.index)?
            .into_iter()
            .find(|(s, _)| *s == signer as usize)
            .unwrap()
            .1;
        secp.verify_ecdsa(&sighash(policy, plan, n)?, &sig, &key)
            .map_err(err)?;
    }
    Ok(())
}
pub fn finalize(policy: &Policy, plan: &Plan, signatures: &[(u8, Vec<String>)]) -> Result<String> {
    check_plan(policy, plan)?;
    let mut provided = std::collections::BTreeMap::new();
    for (signer, sigs) in signatures {
        verify_signatures(policy, plan, *signer, sigs)?;
        if provided.insert(*signer, sigs).is_some() {
            return Err("Duplicate signer".into());
        }
    }
    if provided.len() < 2 {
        return Err("Two independent signatures required".into());
    }
    let mut tx: Transaction = decode(&plan.unsigned, 100_000)?;
    for (n, i) in plan.inputs.iter().enumerate() {
        let mut witness = vec![vec![]];
        for (s, _) in custody_keys(policy, i.branch, i.index)? {
            if let Some(sigs) = provided.get(&(s as u8)) {
                witness.push(hex::decode(&sigs[n]).map_err(err)?);
                if witness.len() == 3 {
                    break;
                }
            }
        }
        witness.push(witness_script(policy, i.branch, i.index)?.into_bytes());
        tx.input[n].witness = Witness::from_slice(&witness);
    }
    Ok(hex::encode(serialize(&tx)))
}

/// Split only existing backing; all arithmetic is integer satoshis, rounded down.
pub fn deposit_split(value: u64, fee_bps: u16, publisher_bps: u16) -> Result<(u64, u64, u64)> {
    if fee_bps > 100 || publisher_bps > 10_000 {
        return Err("Deposit fee policy exceeds limits".into());
    }
    let fee = (u128::from(value) * u128::from(fee_bps) / 10_000) as u64;
    let bounty = (u128::from(fee) * u128::from(publisher_bps) / 10_000) as u64;
    Ok((value - fee, fee - bounty, bounty))
}
#[cfg(test)]
mod deposit_fee_tests {
    #[test]
    fn fees_conserve_backing_and_round_down() {
        assert_eq!(
            super::deposit_split(100_000_000, 10, 5000).unwrap(),
            (99_900_000, 50_000, 50_000)
        );
        assert_eq!(super::deposit_split(1000, 10, 5000).unwrap(), (999, 1, 0));
        for value in [0, 1, 999, 1000, 100_000_001, 2_100_000_000_000_000] {
            for fee in [0, 1, 10, 100] {
                for bounty in [0, 1, 5000, 10_000] {
                    let (net, treasury, reward) = super::deposit_split(value, fee, bounty).unwrap();
                    assert_eq!(net + treasury + reward, value);
                }
            }
        }
        assert!(super::deposit_split(1000, 101, 5000).is_err());
        assert!(super::deposit_split(1000, 10, 10_001).is_err());
    }
}
