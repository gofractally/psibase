//! THE STAGE 2 VECTOR DRIVER: the files of `vectors/stage2/` (format:
//! `vectors/README.md`, "Stage 2"; contract: `mocks/trade/build2/vectors-2.md`).
//!
//! What it does that stage 1's driver does not:
//! - A STEP'S TIME IS ITS BLOCK'S TIME, exactly (C1 reads it): steps with
//!   one `time` are pushed into one block, at the vector's time plus
//!   [`SHIFT`]. Nothing is read by a pushed transaction while a block is
//!   being built: the token service is read by the node's own run of the
//!   read ([`Bench::in_block`]).
//! - THE EVENTS OF A STEP ARE COMPARED IN ORDER (the fixed order of
//!   `actions-2.md` section 5). The tester hands events over by finished
//!   block, so between two steps of one block the driver pushes a MARKER
//!   (`ex.setOpen` of the value that stands: one `openChanged`, nothing
//!   else) and cuts the block's events at the markers.
//! - After every accepted step, BEFORE its outcome is compared: stage 1's
//!   audit (I1' to I6), and what `actions-2.md` section 2 adds as far as
//!   the build goes: I9, I10 (the wall), I12 and I5' (the exit queue),
//!   I13 (the transfers of section 6), I14 (the band), C1 (the clock of
//!   the market named, and of no other).
//! - Before step 0: `setParams(0, config.params over the defaults)`, then
//!   `setOpen(config.open)`.
//!
//! A vector that needs a part this build does not have is NOT PLAYED, and
//! says so ([`needs`]).
//!
//! NOT COMPARED, said once per vector: the final queries only the query
//! service of stage 2 answers. Those that are a stored figure (`config {
//! open }`, a market's `clock`, `params` and `queue`, the defaults,
//! `me.position`, `me.margin`, `me.exit`) are compared with the service's
//! own rows instead; what `me.exit` computes (`waiting`, `claimable`) is
//! the service's own `rules::queue::exit_figures`.

use super::bench::*;
use super::driver::{arg, fresh_chain, num, ratio_of, same, setup, Run, SHIFT, TEXTS};
use crate::params::part;
use crate::rules::{KIND_MARGIN, KIND_SPOT, TERMS_MARGIN};
use crate::tables::{ClockRow, ConfigTable, MarketRow, PoolRow};
use crate::{EnterResult, MarginParams, OrderInput, Pair, PlaceResult, TakeResult};
use psibase::services::tokens::{self, Terms, TransferFlags};
use psibase::*;
use serde_json::{json, Value};

/// The refusals stage 2 adds to `ex`'s own (`actions-2.md` section 4).
/// Any other expected text is the token service's: only "refused" is compared.
const TEXTS2: &[&str] = &[
    "margin cannot rest",
    "not this market's token",
    "borrowing not open",
    "lending not open",
    "not open",
    "not built",
    "missing part",
    "bad params",
    "over the margin limit",
    "over the debt limit",
    "debt too small",
    "lender cannot borrow",
    "borrower cannot lend",
    "lend too small",
    "nothing owed",
    "nothing to cover",
    "notice needed",
    "not needed",
    "notice given",
    "no notice",
    "not lendable",
    "pool is lent out",
    "no exit",
    "nothing to claim",
    "exit queue busy",
    "too little to repay",
    "claim filled lend orders first",
];

/// How a step's result is read from its trace.
#[derive(Clone, Copy, PartialEq)]
enum Out {
    Nothing,
    Number,
    /// A u64: the read's answer (rule 4b).
    Amount,
    Take,
    Place,
    Enter,
}

/// One transaction of one action, numbered for its sender so that the
/// same action can be sent again in the same block.
pub(super) fn push(chain: &Chain, action: Action) -> TransactionTrace {
    let sender = action.sender;
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![action],
        claims: vec![],
    };
    chain.fill_tapos_sequenced(&mut trx, chain.next_sequence(sender));
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    })
}

/// What the transaction's one action returned.
pub(super) fn returned<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    trace: &TransactionTrace,
) -> Option<T> {
    let transact = trace.action_traces.last()?;
    if transact.raw_retval.is_empty() {
        return None;
    }
    let mut results = psio::from_pssz::<Vec<Vec<u8>>>(&transact.raw_retval).ok()?;
    if results.is_empty() {
        return None;
    }
    psio::from_pssz::<T>(&results.swap_remove(0)).ok()
}

pub(super) fn take_json(t: &TakeResult) -> Value {
    json!({ "base": t.base, "quote": t.quote, "fee": t.fee, "levels": t.levels, "borrowed": t.borrowed, "repaid": t.repaid, "covers": t.covers, "stopped": t.stopped })
}

/// `MarginParams` with the fields an object states written over `from`.
pub(super) fn params_over(v: &Value, from: MarginParams) -> Result<MarginParams, String> {
    let mut whole = serde_json::to_value(from).map_err(|e| e.to_string())?;
    for (name, value) in v.as_object().ok_or("`params` is not an object")? {
        if whole.get(name).is_none() {
            return Err(format!(
                "`params` names a field {name} that MarginParams does not have"
            ));
        }
        // (A vector may write a number as its digits.)
        whole[name] = if value.is_boolean() {
            value.clone()
        } else {
            json!(num(value))
        };
    }
    serde_json::from_value(whole).map_err(|e| e.to_string())
}

/// The parts a vector needs that `built` lacks (0: it can be played):
/// the parts it opens before step 0, and those of every `setOpen` step
/// that is not expected to answer `not built`.
pub fn needs(vector: &Value, built: u32) -> u32 {
    let mut bits = vector["config"].get("open").map_or(0, num) as u32;
    for step in vector["steps"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        if step["action"] == "setOpen" && step["expect"]["refused"] != "not built" {
            bits |= arg(&step["args"], "bits") as u32;
        }
    }
    bits & !built
}

/// A step of the vector as the transactions that make it (all but the
/// last prepare it and may fail) and how its result is read.
fn actions_of(run: &Run, sender: AccountNumber, action: &str, args: &Value) -> (Vec<Action>, Out) {
    let tk = |name: &str| run.token(arg(args, name));
    let market = || arg(args, "market") as u32;
    let ex = crate::Wrapper::pack_from(sender);
    let one = |a: Action, out: Out| (vec![a], out);
    match action {
        "open" => one(ex.open(tk("token")), Out::Nothing),
        "createMarket" => one(
            ex.createMarket(
                tk("base"),
                tk("quote"),
                arg(args, "baseAmount"),
                arg(args, "quoteAmount"),
                arg(args, "feePpm") as u32,
            ),
            Out::Number,
        ),
        "enterPool" => one(
            ex.enterPool(
                market(),
                arg(args, "base"),
                arg(args, "quote"),
                arg(args, "atLeast"),
            ),
            Out::Enter,
        ),
        "exitPool" => one(
            ex.exitPool(
                market(),
                arg(args, "shares"),
                Pair {
                    base: arg(&args["atLeast"], "base"),
                    quote: arg(&args["atLeast"], "quote"),
                },
            ),
            Out::Nothing,
        ),
        "placeLimit" => {
            let o = args.get("order").unwrap_or(args);
            let order = OrderInput {
                market: arg(o, "market") as u32,
                mode: arg(o, "mode") as u8,
                side: arg(o, "side") as u8,
                amount: arg(o, "amount"),
                limit: ratio_of(&o["limit"]),
                kind: arg(o, "kind") as u8,
            };
            one(ex.placeLimit(order), Out::Place)
        }
        "cancel" => one(ex.cancel(arg(args, "order")), Out::Nothing),
        "cancelAll" => one(ex.cancelAll(market()), Out::Number),
        "claim" => one(ex.claim(arg(args, "order")), Out::Nothing),
        "take" => one(
            ex.take(
                market(),
                arg(args, "mode") as u8,
                arg(args, "side") as u8,
                arg(args, "amount"),
                ratio_of(&args["worstPrice"]),
                arg(args, "atLeast"),
            ),
            Out::Take,
        ),
        "setMaxLevels" => one(ex.setMaxLevels(arg(args, "n") as u32), Out::Nothing),
        "toMargin" => one(
            ex.toMargin(market(), tk("token"), arg(args, "amount")),
            Out::Nothing,
        ),
        "toSpot" => one(
            ex.toSpot(market(), tk("token"), arg(args, "amount")),
            Out::Nothing,
        ),
        "withdrawMargin" => one(
            ex.withdrawMargin(market(), tk("token"), arg(args, "amount")),
            Out::Nothing,
        ),
        "openMargin" => one(ex.openMargin(market(), tk("token")), Out::Nothing),
        "credit" => one(ex.credit(market()), Out::Nothing),
        "poke" => one(ex.poke(market()), Out::Nothing),
        // Rule 4b, the read. (No vector this build plays has it under stage 2: `hold-read-answers` needs
        // covers. It is not among STEPS_CLOCK, so the audit holds it to moving no clock.)
        "inProportion" => one(
            ex.inProportion(market(), tk("token"), arg(args, "amount")),
            Out::Amount,
        ),
        "setOpen" => one(ex.setOpen(arg(args, "bits") as u32), Out::Nothing),
        "setParams" => {
            let params = params_over(&args["params"], MarginParams::DEFAULTS)
                .unwrap_or_else(|e| panic!("a setParams step: {e}"));
            assert_eq!(
                args["params"].as_object().map(|o| o.len()),
                Some(37),
                "a setParams step carries every field"
            );
            one(ex.setParams(market(), params), Out::Nothing)
        }
        "payBack" => one(
            ex.payBack(market(), arg(args, "amount"), ratio_of(&args["worstPrice"])),
            Out::Take,
        ),
        "cover" => one(ex.cover(market(), arg(args, "max") as u32), Out::Number),
        "claimExit" => one(ex.claimExit(market()), Out::Nothing),
        "cancelExit" => one(ex.cancelExit(market()), Out::Nothing),
        // "reject": strangers' deposits into the sender's own balance fail.
        "tokens.setReject" => {
            let t = tokens::Wrapper::pack_from(sender);
            (
                vec![
                    t.accept(tk("token")),
                    t.setState(
                        tk("token"),
                        if args["on"].as_bool().unwrap() { 2 } else { 1 },
                    ),
                ],
                Out::Nothing,
            )
        }
        // A person's own deposit or withdrawal.
        "tokens.transfer" => {
            let (from, to) = (
                address_of(args["from"].as_str().unwrap()),
                address_of(args["to"].as_str().unwrap()),
            );
            one(
                tokens::Wrapper::pack_from(sender).transfer(
                    tk("token"),
                    from,
                    to,
                    arg(args, "amount").into(),
                    memo(""),
                    vec![],
                    TransferFlags(0),
                    Terms(0),
                ),
                Out::Nothing,
            )
        }
        other => panic!("the stage 2 driver does not know the action {other}"),
    }
}

/// The actions that run C1 for the market they name (`actions-2.md` C1
/// and its list of those that do not).
const STEPS_CLOCK: &[&str] = &[
    "enterPool",
    "exitPool",
    "placeLimit",
    "take",
    "toMargin",
    "toSpot",
    "withdrawMargin",
    "credit",
    "poke",
    "setParams",
    "payBack",
    "cover",
    "claimExit",
    "cancelExit",
];
/// The actions that run M1 for their sender (I9: equality after them).
const COUNTS: &[&str] = &["toMargin", "toSpot", "withdrawMargin", "credit"];

/// What a step may leave different, read before it.
struct Before {
    pools: Vec<(MarketRow, PoolRow)>,
    clocks: Vec<Option<ClockRow>>,
    max_levels: u32,
}

fn before(b: &Bench) -> Before {
    let pools: Vec<(MarketRow, PoolRow)> = b
        .markets()
        .into_iter()
        .map(|m| (m.clone(), b.pool(m.id)))
        .collect();
    let clocks = pools.iter().map(|(m, _)| b.clock(m.id)).collect();
    let max_levels = b
        .chain
        .open::<crate::tables::ConfigRow, ConfigTable>()
        .get_index_pk()
        .get(&())
        .map_or(crate::math::DEFAULT_MAX_LEVELS, |c| c.max_levels);
    Before {
        pools,
        clocks,
        max_levels,
    }
}

/// I14, for one market whose pool an action's legs moved: the pool's
/// price is not further from the reference price than `speed_ppm` on the
/// side the legs moved it to. (A pool that began beyond the band and
/// moved toward the reference is on the other side of it: not tested.)
/// The reference price is `2^(slow / 2^48)`; the service's bound is on
/// whole reference reserves and whole reserves, so the test allows what
/// an atom of each can be of the price.
fn band_fault(m: &MarketRow, was: &PoolRow, is: &PoolRow, slow: i64, speed: u32) -> Option<String> {
    if (was.x, was.y) == (is.x, is.y) {
        return None;
    }
    let price = |p: &PoolRow| (p.y as f64 / p.x as f64).log2();
    let (p0, p1, s) = (price(was), price(is), slow as f64 / 2f64.powi(48));
    let k = is.x as f64 * is.y as f64;
    let (rb, rq) = ((k / 2f64.powf(s)).sqrt(), (k * 2f64.powf(s)).sqrt());
    let tol = (2.0 / is.x as f64 + 2.0 / is.y as f64 + 2.0 / rb + 2.0 / rq)
        / std::f64::consts::LN_2
        + 1e-9;
    let up = (1.0 + speed as f64 / 1e6).log2();
    if p1 > p0 && p1 > s + up + tol {
        return Some(format!("I14 market {}: a buy left the pool's price 2^{p1:.9}, beyond the band's upper edge 2^{:.9}", m.id, s + up));
    }
    if p1 < p0 && speed < 1_000_000 {
        let down = -(1.0 - speed as f64 / 1e6).log2();
        if p1 < s - down - tol {
            return Some(format!("I14 market {}: a sell left the pool's price 2^{p1:.9}, beyond the band's lower edge 2^{:.9}", m.id, s - down));
        }
    }
    None
}

/// The checks of one accepted step, each in words when it fails.
fn audit_step(
    b: &Bench,
    was: &Before,
    sender: AccountNumber,
    action: &str,
    args: &Value,
    result: &Value,
    sent: &[Sent],
    block_time: u32,
) -> Vec<String> {
    let mut faults = b.audit();
    faults.extend(b.audit2());
    faults.extend(Bench::s1(
        sender,
        &Done {
            refused: None,
            result: Value::Null,
            sent: sent.to_vec(),
            events: vec![],
        },
    ));
    let margin_mode = action == "take" && arg(args, "mode") != 0;
    let is = |a: &tokens::Address, kind: u8| a.trustee == EX && a.kind.0 == kind;
    for s in sent {
        // (S2, no transfer out of a margin row but in its owner's own action: no action of this build takes
        // from another account's margin row at all, so a check of it here could not be made to fail by a
        // fault in the service. S2's one function has its own test, `rules::tests`; the check belongs here
        // with the cover step, 2d.)
        let (spot, margin) = (
            is(&s.from, KIND_SPOT) || is(&s.to, KIND_SPOT),
            is(&s.from, KIND_MARGIN) || is(&s.to, KIND_MARGIN),
        );
        // I10: an action in margin mode names no spot row.
        if margin_mode && spot {
            faults.push(format!(
                "I10: a take in margin mode names a spot row: {} -> {}",
                address_text(&s.from),
                address_text(&s.to)
            ));
        }
        // I10: a margin row is named only by rule 12's moves and by a take in margin mode.
        if margin && !margin_mode && !["toMargin", "toSpot", "withdrawMargin"].contains(&action) {
            faults.push(format!(
                "I10: {action} names a margin row: {} -> {}",
                address_text(&s.from),
                address_text(&s.to)
            ));
        }
        // I10: nothing moves between a person's spot row and margin account but by rule 12.
        if spot && margin && !["toMargin", "toSpot"].contains(&action) {
            faults.push(format!(
                "I10: {action} moves between a spot row and a margin row: {} -> {}",
                address_text(&s.from),
                address_text(&s.to)
            ));
        }
        // D14: what `ex` pays into a margin row, it pays into a row on 0x25.
        if is(&s.to, KIND_MARGIN) && b.terms(s.token, s.to) != TERMS_MARGIN {
            faults.push(format!(
                "D14: {} is on terms {}",
                address_text(&s.to),
                b.terms(s.token, s.to)
            ));
        }
    }
    let config = b.config2();
    // I13: the transfers of section 6.
    let most = match action {
        "take" if margin_mode => Some(was.max_levels as usize + 5),
        "take" | "payBack" => Some(was.max_levels as usize + 3),
        "toMargin" | "toSpot" | "withdrawMargin" | "credit" => Some(2),
        "poke" | "openMargin" | "setOpen" | "setParams" | "inProportion" => Some(0),
        // Rule 18: the shares; 18b: the two payments and the burn; 18c: and the shares that return.
        "exitPool" if config.open & part::QUEUE != 0 => Some(1),
        "claimExit" => Some(3),
        "cancelExit" => Some(4),
        _ => None,
    };
    if let Some(most) = most.filter(|most| sent.len() > *most) {
        faults.push(format!(
            "I13: {action} sent {} transfers, at most {most}",
            sent.len()
        ));
    }
    // The market the step named: an argument, or `createMarket`'s result.
    let named = match action {
        "createMarket" => result.as_u64().map(|id| id as u32),
        "placeLimit" => args
            .get("order")
            .unwrap_or(args)
            .get("market")
            .map(|m| num(m) as u32),
        _ => args.get("market").map(|m| num(m) as u32),
    }
    .filter(|id| *id != 0);
    for (i, (m, pool)) in was.pools.iter().enumerate() {
        let (clock, now) = (b.clock(m.id), b.pool(m.id));
        // C1: once per market and block time, by an action that names the market, and by no other.
        if named == Some(m.id) && STEPS_CLOCK.contains(&action) {
            if clock.as_ref().map(|c| c.time) != Some(block_time) {
                faults.push(format!(
                    "C1: {action} named market {} at {block_time} and left its clock at {:?}",
                    m.id,
                    clock.as_ref().map(|c| c.time)
                ));
            }
        } else if clock != was.clocks[i] {
            faults.push(format!(
                "C1: {action} did not name market {} and moved its clock from {:?} to {clock:?}",
                m.id, was.clocks[i]
            ));
        }
        if ["take", "placeLimit", "enterPool"].contains(&action) {
            // I6: X * Y never falls in a take.
            if action == "take" && (now.x as u128 * now.y as u128) < pool.x as u128 * pool.y as u128
            {
                faults.push(format!("I6 market {}: X * Y fell in a take", m.id));
            }
            let speed = b.params(m.id).map_or(0, |p| p.speedPpm);
            if let Some(c) = clock.filter(|_| config.open & part::BAND != 0 && speed != 0) {
                faults.extend(band_fault(m, pool, &now, c.slow, speed));
            }
        }
    }
    // I9 with equality: after an action that ran M1 for its sender, its
    // margin rows of the market hold exactly what `ex` has counted.
    if let Some(id) = named.filter(|_| COUNTS.contains(&action) || margin_mode) {
        if let Some((m, _)) = was.pools.iter().find(|(m, _)| m.id == id) {
            let has = b.margin(sender, m);
            let held = b
                .position(sender, id)
                .map_or([0, 0], |p| [p.held_base, p.held_quote]);
            if has != held {
                faults.push(format!("I9: after {action} the margin rows of {sender} in market {id} hold {has:?}, counted {held:?}"));
            }
        }
    }
    faults
}

/// An event as the vector writes it: the vector's numbers of tokens,
/// times without the shift, and a trade's seq with the vector's block.
/// `blocks`: (the chain's block, the vector's).
fn unshifted(run: &Run, e: &Value, blocks: &[(u32, u64)]) -> Value {
    let mut e = e.clone();
    let name = e["name"].as_str().unwrap().to_string();
    let time = |t: &mut Value| {
        let v = num(t);
        if v >= SHIFT as u64 {
            *t = json!(v - SHIFT as u64);
        }
    };
    match name.as_str() {
        "marketCreated" => {
            for i in [1, 2, 4] {
                let t = &mut e["fields"][i];
                *t = json!(run.named(num(t) as u32));
            }
        }
        "traded" => {
            time(&mut e["fields"][8]);
            let q = &mut e["fields"][9];
            *q = json!(seq_of(num(q), blocks).to_string());
        }
        "poolChanged" => time(&mut e["fields"][6]),
        "clockChanged" => time(&mut e["fields"][2]),
        "queueChanged" => time(&mut e["fields"][7]),
        "openChanged" => time(&mut e["fields"][2]),
        _ => {}
    }
    e
}

/// A trade's seq with the chain's block replaced by the vector's.
fn seq_of(seq: u64, blocks: &[(u32, u64)]) -> u64 {
    match blocks.iter().find(|b| b.0 as u64 == seq >> 32) {
        Some(b) => b.1 << 32 | (seq & 0xffff_ffff),
        None => seq,
    }
}

/// What the driver did not compare, said when the vector passes.
#[derive(Default)]
pub struct Tally {
    pub steps: usize,
    pub blocks: usize,
    /// The final queries only stage 2's query service answers.
    pub not_asked: Vec<String>,
}

/// Plays one stage 2 vector on a fresh chain: the first difference, in words.
pub fn run(chain: Chain, vector: &Value) -> Result<Tally, String> {
    // The vector's people under chain names whose account numbers are in the order of the model's names.
    let (vector, people) = super::people::on_chain(vector)?;
    played(chain, &vector).map_err(|why| format!("{why}\n  ({})", people.legend()))
}

fn played(chain: Chain, vector: &Value) -> Result<Tally, String> {
    let mut run = setup(chain, vector)?;
    let config = &vector["config"];
    // Before step 0: the defaults new markets start with, then the parts.
    if let Some(p) = config.get("params") {
        let params = params_over(p, MarginParams::DEFAULTS)?;
        if let Some(e) = crate::Wrapper::push_from(&run.b.chain, EX)
            .setParams(0, params)
            .trace
            .error_text()
        {
            return Err(format!("setup: setParams(0, config.params): {e}"));
        }
    }
    let mut open = num(&config["open"]) as u32;
    if let Some(e) = crate::Wrapper::push_from(&run.b.chain, EX)
        .setOpen(open)
        .trace
        .error_text()
    {
        return Err(format!("setup: setOpen({open}): {e}"));
    }
    run.b.chain.finish_block();
    super::events::taken2(&run.b.chain);
    // From here on a block is started only where a vector's time changes.
    run.b.chain.set_auto_block_start(false);
    run.b.in_block = true;

    let steps: &[Value] = vector["steps"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[]);
    let mut tally = Tally {
        steps: steps.len(),
        ..Default::default()
    };
    // (The chain's block, the vector's): a vector's block advances when its time does, from 1.
    let mut blocks: Vec<(u32, u64)> = Vec::new();
    // The time of the last block started (the chain's own, after setup).
    let mut last_time = run.b.now();
    let mut at = 0;
    while at < steps.len() {
        let time = num(&steps[at]["time"]);
        let group: Vec<usize> = (at..steps.len())
            .take_while(|i| num(&steps[*i]["time"]) == time)
            .collect();
        if steps
            .get(at + group.len())
            .is_some_and(|s| num(&s["time"]) < time)
        {
            return Err(format!(
                "step {}: the vector's time goes back",
                at + group.len()
            ));
        }
        let block_time = SHIFT + time as u32;
        if block_time <= last_time {
            return Err(format!(
                "step {at}: the chain is at {last_time} already, past the vector's time {time}"
            ));
        }
        last_time = block_time;
        run.b
            .chain
            .start_block_at(BlockTime::from_ticks(block_time));
        if run.b.now() != block_time {
            return Err(format!(
                "step {at}: the block is at {}, not at the vector's time {time}",
                run.b.now()
            ));
        }
        let block = run.b.block();
        blocks.push((block, blocks.len() as u64 + 1));
        tally.blocks += 1;
        // What each step of the block expects of the events: its own, in order.
        let mut accepted: Vec<bool> = Vec::new();
        for (k, i) in group.iter().enumerate() {
            let step = &steps[*i];
            let action = step["action"].as_str().unwrap();
            let sender = acct(step["sender"].as_str().unwrap());
            let words = |what: &str| format!("step {i} ({action} by {sender} at {time}): {what}");
            let (expect, args) = (&step["expect"], &step["args"]);
            if k > 0 {
                // THE MARKER between two steps of one block.
                let trace = push(&run.b.chain, crate::Wrapper::pack_from(EX).setOpen(open));
                if let Some(e) = refusal(&trace) {
                    return Err(words(&format!("the marker before it was refused: {e}")));
                }
            }
            let was = before(&run.b);
            let (mut actions, out) = actions_of(&run, sender, action, args);
            let last = actions.pop().unwrap();
            for prepare in actions {
                push(&run.b.chain, prepare);
            }
            let trace = push(&run.b.chain, last);
            let refused = refusal(&trace);
            match (expect.get("refused").and_then(|r| r.as_str()), &refused) {
                (Some(want), Some(got)) => {
                    // A refusal of the token service has its own text: only "refused" is compared.
                    if want != got
                        && (TEXTS.contains(&want) || TEXTS2.contains(&want))
                        && !action.starts_with("tokens.")
                    {
                        return Err(words(&format!("refused `{got}`, expected `{want}`")));
                    }
                    accepted.push(false);
                    continue;
                }
                (Some(want), None) => {
                    return Err(words(&format!("succeeded, expected the refusal `{want}`")))
                }
                (None, Some(got)) => {
                    return Err(words(&format!("refused `{got}`, expected to succeed")))
                }
                (None, None) => {}
            }
            accepted.push(true);
            let mut sent = Vec::new();
            collect(&trace.action_traces, &mut sent);
            let result = match out {
                Out::Nothing => Value::Null,
                Out::Number => returned::<u32>(&trace).map_or(Value::Null, |n| json!(n)),
                Out::Amount => returned::<u64>(&trace).map_or(Value::Null, |n| json!(n)),
                Out::Take => returned::<TakeResult>(&trace).map_or(Value::Null, |t| take_json(&t)),
                Out::Place => returned::<PlaceResult>(&trace).map_or(Value::Null, |p| json!({ "order": p.order, "base": p.base, "quote": p.quote, "fee": p.fee, "restsAt": p.restsAt.map(|g| json!({ "m": g.m, "x": g.x })), "rested": p.rested, "returned": p.returned })),
                Out::Enter => returned::<EnterResult>(&trace)
                    .map_or(Value::Null, |e| json!({ "shares": e.shares, "sold": pair_json(&e.sold), "bought": pair_json(&e.bought), "fee": e.fee, "paidIn": pair_json(&e.paidIn), "returned": pair_json(&e.returned), "levels": e.levels })),
            };
            if action == "setOpen" {
                open = arg(args, "bits") as u32;
            }
            if action == "createMarket" {
                // The market's share token: the vector's number of it is in its `marketCreated`.
                let made = run.b.market(num(&result) as u32).share_token;
                run.b.tokens.push(made);
                let named = expect["events"]
                    .as_array()
                    .and_then(|e| e.iter().find(|e| e["name"] == "marketCreated"))
                    .map(|e| num(&e["fields"][4]));
                let named =
                    named.unwrap_or_else(|| run.names.iter().map(|n| n.0).max().unwrap_or(0) + 1);
                run.names.push((named, made));
            }
            // THE AUDITS, before the outcome is compared: what must hold whatever the vector says.
            let faults = audit_step(
                &run.b, &was, sender, action, args, &result, &sent, block_time,
            );
            if !faults.is_empty() {
                return Err(words(&format!("the audit: {faults:#?}")));
            }
            if let Some(want) = expect.get("result") {
                if !same(want, &result) {
                    return Err(words(&format!("result {result}, expected {want}")));
                }
            }
            if let Some(want) = expect.get("transfers").and_then(|t| t.as_array()) {
                let got: Vec<Value> = sent
                    .iter()
                    .map(|s| json!({ "token": run.named(s.token), "from": address_text(&s.from), "to": address_text(&s.to), "amount": s.amount, "data": s.data, "memo": s.memo }))
                    .collect();
                if want.len() != got.len() {
                    return Err(words(&format!(
                        "{} transfers, expected {}: {}",
                        got.len(),
                        want.len(),
                        Value::Array(got)
                    )));
                }
                for (n, (w, g)) in want.iter().zip(&got).enumerate() {
                    let mut g = g.clone();
                    // The memo is compared where the vector states one.
                    if w.get("memo").is_none() {
                        g.as_object_mut().unwrap().remove("memo");
                    }
                    // `data.t`, the trade's seq: the vector's block in place of the chain's.
                    if let Some(t) = g["data"].get("t").map(num) {
                        g["data"]["t"] = json!(seq_of(t, &blocks).to_string());
                    }
                    if !same(w, &g) {
                        return Err(words(&format!("transfer {n} is {g}, expected {w}")));
                    }
                }
            }
        }
        // The block is finished: its events, cut at the markers, each step's IN ORDER.
        run.b.chain.finish_block();
        let events: Vec<Value> = super::events::taken2(&run.b.chain)
            .into_iter()
            .filter(|(b, _, _)| *b == block)
            .map(|(_, _, e)| e)
            .collect();
        let mut rest = &events[..];
        for (k, i) in group.iter().enumerate() {
            let step = &steps[*i];
            let action = step["action"].as_str().unwrap();
            let words = |what: &str| {
                format!(
                    "step {i} ({action} by {} at {time}): {what}",
                    step["sender"].as_str().unwrap()
                )
            };
            let marker = |e: &Value| e["name"] == "openChanged";
            if k > 0 {
                if !rest.first().is_some_and(marker) {
                    return Err(words(
                        "the marker before it is not where the block's events say",
                    ));
                }
                rest = &rest[1..];
            }
            // An accepted `setOpen` says one `openChanged` of its own; no other action says one.
            let n = if accepted[k] && action == "setOpen" {
                rest.len().min(1)
            } else {
                rest.iter().position(marker).unwrap_or(rest.len())
            };
            let (mine, after) = rest.split_at(n);
            rest = after;
            let none = Vec::new();
            let want = step["expect"]
                .get("events")
                .and_then(|e| e.as_array())
                .unwrap_or(&none);
            let mut got: Vec<Value> = mine.iter().map(|e| unshifted(&run, e, &blocks)).collect();
            let mut want: Vec<Value> = want.clone();
            for (w, g) in want.iter_mut().zip(got.iter_mut()) {
                if w["name"] == "openChanged" && g["name"] == "openChanged" {
                    // `built` is each build's own: this build's must be what it has, and is not compared with the model's.
                    if num(&g["fields"][1]) != part::BUILT as u64 {
                        return Err(words(&format!(
                            "openChanged says built {}, this build has {}",
                            g["fields"][1],
                            part::BUILT
                        )));
                    }
                    w["fields"][1] = g["fields"][1].clone();
                }
            }
            if want.len() != got.len() || want.iter().zip(&got).any(|(w, g)| !same(w, g)) {
                let show = |list: &[Value]| {
                    list.iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("\n    ")
                };
                return Err(words(&format!(
                    "events, in order:\n    {}\n  expected:\n    {}",
                    show(&got),
                    show(&want)
                )));
            }
        }
        if !rest.is_empty() {
            return Err(format!(
                "the block of time {time}: events of no step: {rest:?}"
            ));
        }
        at += group.len();
    }

    // THE END: the rows and the answers. Blocks start by themselves again.
    run.b.in_block = false;
    run.b.chain.set_auto_block_start(true);
    run.b.chain.start_block();
    let mut listed = Vec::new();
    for row in vector["final"]["rows"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let address = address_of(row["address"].as_str().unwrap());
        let token = run.token(arg(row, "token"));
        let has = run.row(&address, token);
        if has != arg(row, "amount") {
            return Err(format!(
                "final: {} holds {has} of token {}, expected {}",
                row["address"], row["token"], row["amount"]
            ));
        }
        if let Some(terms) = row.get("terms").filter(|_| address.kind.0 != 0) {
            let has = run.b.terms(token, address);
            if has as u64 != num(terms) {
                return Err(format!(
                    "final: {} is on terms {has}, expected {terms}",
                    row["address"]
                ));
            }
        }
        listed.push((address, token));
    }
    // A margin row the vector does not list was never opened.
    for m in run.b.markets() {
        for a in run.b.accounts.clone() {
            let at = crate::rules::margin_row(EX, a, m.id);
            for token in [m.base, m.quote] {
                if !listed.contains(&(at, token)) && run.b.escrow(token, at).exists {
                    return Err(format!(
                        "final: the margin row {} of token {} exists and the vector has none",
                        address_text(&at),
                        run.named(token)
                    ));
                }
            }
        }
    }
    run.b.chain.start_block();
    for q in vector["final"]["queries"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let query = q["query"].as_str().unwrap();
        let got = match stored(&run, query) {
            Some(Ok(got)) => got,
            Some(Err(why)) => return Err(format!("final: the query {query}: {why}")),
            None if stage2(query) => {
                tally.not_asked.push(query.to_string());
                continue;
            }
            None => super::queries::ask(
                &run.b.chain,
                super::queries::user_of(query),
                &format!("{{ {query} }}"),
            )
            .map_err(|e| format!("final: the query {query}: {e}"))?,
        };
        let mut want = q["answer"].clone();
        if query == "public { config { open built } }" {
            // `built` is each build's own.
            want["public"]["config"]["built"] = json!(part::BUILT);
        }
        if !same(&want, &got) {
            return Err(format!(
                "final: the query {query} answers {got}, expected {want}"
            ));
        }
    }
    Ok(tally)
}

/// Whether a final query is one only stage 2's query service answers.
fn stage2(query: &str) -> bool {
    [
        "config {",
        "clock {",
        "queue {",
        "debt {",
        "params {",
        "position(",
        "margin(",
        "exit(",
        "lendBook(",
        "lendShares",
    ]
    .iter()
    .any(|w| query.contains(w))
}

/// The number after `word` in a query: `market(id: 3)`.
fn number_after(query: &str, word: &str) -> Option<u32> {
    let rest = query.split_once(word)?.1;
    rest.chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

/// A final query of stage 2 whose answer is a STORED figure, answered
/// from the service's own rows in the shape the query service will give
/// it. None: not one of those.
fn stored(run: &Run, query: &str) -> Option<Result<Value, String>> {
    let b = &run.b;
    let config = b.config2();
    if query == "public { config { open built } }" {
        return Some(Ok(
            json!({ "public": { "config": { "open": config.open, "built": part::BUILT } } }),
        ));
    }
    if query == "public { config { borrowSince } }" {
        let since = if config.borrow_since == 0 {
            0
        } else {
            config.borrow_since - SHIFT
        };
        return Some(Ok(
            json!({ "public": { "config": { "borrowSince": since } } }),
        ));
    }
    if query.starts_with("public { config { defaults {") {
        return Some(Ok(
            json!({ "public": { "config": { "defaults": serde_json::to_value(config.defaults).unwrap() } } }),
        ));
    }
    if let Some(id) = number_after(query, "market(id: ") {
        if query.contains("clock { time slow referenceReserves { base quote } }") {
            let (Some(c), p) = (b.clock(id), b.pool(id)) else {
                return Some(Err("the market has no clock".into()));
            };
            // C2: the pool's own reserves while the part BAND is closed.
            let rr = if config.open & part::BAND != 0 {
                crate::math::ref_reserves(p.x, p.y, c.slow)
            } else {
                (p.x, p.y)
            };
            return Some(Ok(
                json!({ "public": { "market": { "clock": { "time": c.time - SHIFT, "slow": c.slow.to_string(), "referenceReserves": { "base": rr.0, "quote": rr.1 } } } } }),
            ));
        }
        if query.contains("{ params {") {
            let Some(p) = b.params(id) else {
                return Some(Err("the market has no parameters".into()));
            };
            return Some(Ok(
                json!({ "public": { "market": { "params": serde_json::to_value(p).unwrap() } } }),
            ));
        }
        if query.contains("queue { generation waiting retired paidAt live { generation waiting units accBase accQuote } }") {
            // The market's row, and the generations its own list of the live ones names, each by its key.
            let q = b.queue(id);
            let mut live = Vec::new();
            let mut waiting = 0u64;
            for g in q.as_ref().map_or(&[][..], |q| &q.live[..]) {
                let Some(gen) = b.qgen(id, *g) else { return Some(Err(format!("the queue lists the generation {g}, which has no row"))) };
                waiting += gen.qr;
                live.push(json!({ "generation": gen.g, "waiting": gen.qr.to_string(), "units": gen.qs.to_string(), "accBase": u256(&gen.acc_base), "accQuote": u256(&gen.acc_quote) }));
            }
            let (generation, retired, paid_at) = q.map_or((0, 0, 0), |q| (q.qg, q.retired, q.paid_at));
            let paid_at = if paid_at >= SHIFT { paid_at - SHIFT } else { paid_at };
            return Some(Ok(json!({ "public": { "market": { "queue": { "generation": generation, "waiting": waiting.to_string(), "retired": retired.to_string(), "paidAt": paid_at, "live": live } } } })));
        }
    }
    if let (Some(user), Some(id)) = (
        super::queries::user_of(query),
        number_after(query, "(market: "),
    ) {
        if query.contains("position(market:")
            && query.contains("{ held { base quote } debtShares lendOrders }")
        {
            let position = b.position(user, id).map(|p| json!({ "held": { "base": p.held_base, "quote": p.held_quote }, "debtShares": [p.ds_base.to_string(), p.ds_quote.to_string()], "lendOrders": p.lend_orders }));
            return Some(Ok(json!({ "me": { "position": position } })));
        }
        if query.contains("{ margin(market:") {
            let has = b.margin(user, &b.market(id));
            return Some(Ok(json!({ "me": { "margin": [has[0], has[1]] } })));
        }
        if query.contains("{ exit(market:") && query.contains("{ generation stake acc0Base acc0Quote taken { base quote } owed { base quote } sharesIn burnt waiting claimable { base quote } }") {
            let exit = match b.exit(user, id) {
                None => Value::Null,
                Some(e) => {
                    let Some(gen) = b.qgen(id, e.g) else { return Some(Err(format!("the exit is of generation {}, which has no row", e.g))) };
                    let Some((waiting, claimable)) = crate::rules::queue::exit_figures(&e, &gen) else { return Some(Err("the exit's figures do not fit".into())) };
                    json!({
                        "generation": e.g, "stake": e.stake.to_string(), "acc0Base": u256(&e.acc0_base), "acc0Quote": u256(&e.acc0_quote),
                        "taken": { "base": e.taken_base, "quote": e.taken_quote }, "owed": { "base": e.owed_base, "quote": e.owed_quote },
                        "sharesIn": e.shares_in, "burnt": e.burnt, "waiting": waiting, "claimable": { "base": claimable[0], "quote": claimable[1] }
                    })
                }
            };
            return Some(Ok(json!({ "me": { "exit": exit } })));
        }
    }
    None
}

/// A 256-bit figure as the vectors write it: its decimal digits.
fn u256(v: &psio::pssz::Uint256) -> String {
    crate::rules::queue::wide(v).to_string()
}

/// Plays one stage 2 vector file, or says why it is not played.
pub fn play(name: &str, vector: &Value) {
    if let Some(why) = vector.get("modelOnly").and_then(|w| w.as_str()) {
        println!("vector {name}: NOT PLAYED, model only: {why}");
        return;
    }
    let lacks = needs(vector, part::BUILT);
    if lacks != 0 {
        println!(
            "vector {name}: NOT PLAYED, needs parts {lacks} this build ({}) does not have",
            part::BUILT
        );
        return;
    }
    match run(fresh_chain(), vector) {
        Ok(tally) => println!("vector {name}: played, {} steps in {} blocks; {} final queries not asked (stage 2's query service)", tally.steps, tally.blocks, tally.not_asked.len()),
        Err(why) => panic!("vector {name}: {why}"),
    }
}
