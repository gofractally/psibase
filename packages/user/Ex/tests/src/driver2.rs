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
//!   the build goes: I7 (the debt shares and what `SD` may move by), I8
//!   (the reserve against what is lent), I9, I10 with S2 (the wall, a
//!   look's repayment, a cover's transfers), I12 and I5' (the exit
//!   queue), I13 (the transfers of section 6, a cover step's apart), I14
//!   (the band), I16 (no default: at the average and at the pool as it
//!   stands), I17 with rule 15 (no sender weaker by its own action
//!   untested), I18 (a lend order's leaving leaves nobody outside), C1
//!   and C3 (the clock of the market named, and of no other); I11 and
//!   I15 are in the bench's audit of the rows. I7, I8, I16, I17 and I18
//!   are worked from the rows and the transfers with the model's pure
//!   figures (`ex_model::debt`), the walk W and the depth `B` with them
//!   ([`walk_of`]), apart from the service's own.
//! - Before step 0: `setParams(0, config.params over the defaults)`, then
//!   `setOpen(config.open)`.
//!
//! A vector that needs a part this build does not have is NOT PLAYED, and
//! says so ([`needs`]). A `modelOnly` vector is not played either, but
//! one kind: `config.byHand` with `config.noBooking`, whose defaults the
//! tester writes by hand ([`defaults_by_hand`]); the model runs the
//! service's own rule there (a position K1 cannot cover in full is left
//! outside). Every other vector is played AS IT IS WRITTEN: no step is
//! passed over and no expectation is read as another. `built` too (in
//! event 17 and in the final `config { open built }`) is the vector's: a
//! build that falls behind the model's figure is red there.
//!
//! NOT COMPARED, said once per vector: the final queries only the query
//! service of stage 2 answers. Those that are a stored figure (`config {
//! open }`, a market's `clock`, `params`, `queue` and `debt`, the defaults,
//! `me.position`, `me.margin`, `me.exit`, the `lendBook` of a side and the
//! lend figures of a person's orders) are compared with the service's
//! own rows instead; what `me.exit` computes (`waiting`, `claimable`) is
//! the service's own `rules::queue::exit_figures`; what the lend queries
//! compute (`lendable`, `earning`, `interest`, `free`) is worked here from
//! the rows with the model's pure figures.

use super::bench::*;
use super::driver::{arg, fresh_chain, num, ratio_of, same, setup, Run, SHIFT, TEXTS};
use crate::params::part;
use crate::rules::{margin_row, spot, KIND_LEVEL, KIND_POOL};
use crate::rules::{KIND_MARGIN, KIND_SPOT, TERMS_MARGIN};
use crate::tables::{ClockRow, ConfigTable, DebtRow, MarketRow, PoolRow, PositionRow};
use crate::tables::{GenRow, LendOrderRow, OrderRow};
use crate::TakeResult;
use crate::{CancelAllResult, EnterResult, MarginParams, OrderInput, Pair, PlaceResult};
use ex_model::debt::{debt_of, Line};
use ex_model::wide::w;
use psibase::services::tokens::{self, Terms, TransferFlags};
use psibase::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const PPM: u64 = 1_000_000;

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
    "position too small",
];

/// How a step's result is read from its trace.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Out {
    Nothing,
    Number,
    /// A u64: the read's answer (rule 4b).
    Amount,
    Take,
    Place,
    Enter,
    /// Rule 7b's answer: how many it cancelled, and `more`.
    CancelAll,
}

/// One transaction of one action, numbered for its sender so that the
/// same action can be sent again in the same block.
pub(super) fn push(chain: &Chain, action: Action) -> TransactionTrace {
    push_all(chain, vec![action])
}

/// One transaction of several actions, numbered for the sender of its first.
pub(super) fn push_all(chain: &Chain, actions: Vec<Action>) -> TransactionTrace {
    let sender = actions[0].sender;
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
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
pub(super) fn actions_of(
    run: &Run,
    sender: AccountNumber,
    action: &str,
    args: &Value,
) -> (Vec<Action>, Out) {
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
        "cancelAll" => one(ex.cancelAll(market()), Out::CancelAll),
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
        // Rule 4b, the read. (It is not among STEPS_CLOCK, so the audit holds it to moving no clock.)
        "inProportion" => one(
            ex.inProportion(market(), tk("token"), arg(args, "amount")),
            Out::Amount,
        ),
        // Rule 4c, the entry: its clock step and its covers first (it IS among STEPS_CLOCK).
        "enterInProportion" => one(
            ex.enterInProportion(
                market(),
                tk("token"),
                arg(args, "amount"),
                arg(args, "atMost"),
            ),
            Out::Enter,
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
        "claimDue" => one(ex.claimDue(market()), Out::Nothing),
        "giveNotice" => one(ex.giveNotice(arg(args, "order")), Out::Nothing),
        "endNotice" => one(ex.endNotice(arg(args, "order")), Out::Nothing),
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
/// and its list of those that do not). Beside them, by what they name
/// ([`audit_step`]): `giveNotice`, `endNotice`, a `cancel` or `claim` of
/// an order of kind LEND, and a `cancelAll` of a sender who has one
/// among the first 64 of his orders of the market (those it examines).
const STEPS_CLOCK: &[&str] = &[
    "enterPool",
    "enterInProportion",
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
    "claimDue",
];
/// The actions that run M1 for their sender (I9: equality after them).
const COUNTS: &[&str] = &["toMargin", "toSpot", "withdrawMargin", "credit", "payBack"];
/// The actions of their sender's own margin account: only they, and a take
/// in margin mode, name the sender's margin rows (I10).
const OWN_MARGIN: &[&str] = &["toMargin", "toSpot", "withdrawMargin", "credit", "payBack"];

/// What a step may leave different, read before it.
struct Before {
    pools: Vec<(MarketRow, PoolRow)>,
    clocks: Vec<Option<ClockRow>>,
    max_levels: u32,
    /// What is owed of each market's two tokens, and its parameters.
    debts: Vec<[DebtRow; 2]>,
    params: Vec<Option<MarginParams>>,
    positions: Vec<PositionRow>,
    /// What the two margin rows of every account held in every market.
    margins: BTreeMap<(AccountNumber, u32), [u64; 2]>,
    /// The orders, their generations, and the lend figures of those of kind LEND.
    orders: Vec<OrderRow>,
    gens: Vec<GenRow>,
    lend_orders: Vec<LendOrderRow>,
}

/// What the margin rows of every account hold in every market.
fn margins(b: &Bench, markets: &[MarketRow]) -> BTreeMap<(AccountNumber, u32), [u64; 2]> {
    let mut all = BTreeMap::new();
    for m in markets {
        for a in &b.accounts {
            all.insert((*a, m.id), b.margin(*a, m));
        }
    }
    all
}

fn before(b: &Bench) -> Before {
    let markets = b.markets();
    let pools: Vec<(MarketRow, PoolRow)> =
        markets.iter().map(|m| (m.clone(), b.pool(m.id))).collect();
    let clocks = pools.iter().map(|(m, _)| b.clock(m.id)).collect();
    let max_levels = b
        .chain
        .open::<crate::tables::ConfigRow, ConfigTable>()
        .get_index_pk()
        .get(&())
        .map_or(crate::math::DEFAULT_MAX_LEVELS, |c| c.max_levels);
    Before {
        clocks,
        max_levels,
        debts: markets.iter().map(|m| b.debts(m.id)).collect(),
        params: markets.iter().map(|m| b.params(m.id)).collect(),
        positions: b.positions(),
        margins: margins(b, &markets),
        orders: b.orders(),
        gens: b.gens(),
        lend_orders: b.lend_orders(),
        pools,
    }
}

/// The debt shares (base, quote) of an account in a market among rows read at one time.
fn shares_of(rows: &[PositionRow], account: AccountNumber, market: u32) -> [u128; 2] {
    rows.iter()
        .find(|p| p.account == account && p.market == market)
        .map_or([0, 0], |p| [p.ds_base, p.ds_quote])
}

/// M3's and I16's reading of a market for the token at place `t`, from
/// the rows as they stand: the reserves at the average (`stands`: the
/// pool's own, as they are while the part BAND is closed too), what is
/// lent, `ff` (the maintenance margin with the fee and the penalty
/// for M3; `PPM` with them for I16), and the floor of the pool's reserve
/// of the token (19 Dec, ruling C, reading (alpha): `z >= floor[t]`).
/// The lenders' levels: [`depth_of`].
fn line_of(b: &Bench, m: &MarketRow, t: usize, ff: u64, stands: bool) -> Line {
    let (pool, sd) = (b.pool(m.id), b.debts(m.id)[t].sd);
    let band = b.config2().open & part::BAND != 0;
    let rr = match b.clock(m.id) {
        Some(c) if band && !stands => ex_model::clock::ref_reserves(pool.x, pool.y, c.slow),
        _ => [pool.x, pool.y],
    };
    Line {
        t,
        rr: rr[t],
        kr: w(rr[0]).mul(w(rr[1])),
        sd,
        ff,
        floor: ex_model::debt::floor_of(m.bp, t),
        narrow: false,
    }
}

/// W(t) FROM THE ROWS AS THEY STAND, apart from the service's own walk:
/// the lend rows of the lender side of `t` (bids for quote, asks for
/// base) with `SL > 0`, best price first, the first `edge_walk_max` of
/// them, each OPEN generation at its counted size `floor(SL * R / S)`:
/// (rank, generation, size).
fn walk_of(b: &Bench, m: &MarketRow, t: usize) -> Vec<(u32, u32, u64)> {
    let side = if t == 1 {
        crate::math::BID
    } else {
        crate::math::ASK
    };
    let most = b.params(m.id).map_or(0, |p| p.edgeWalkMax) as usize;
    let gens = b.gens();
    let mut rows: Vec<_> = b
        .lend_gens()
        .into_iter()
        .filter(|l| l.market == m.id && l.side == side && l.sl > 0)
        .collect();
    if side == crate::math::BID {
        rows.reverse();
    }
    rows.into_iter()
        .take(most)
        .filter_map(|l| {
            let g = gens
                .iter()
                .find(|g| (g.market, g.side, g.rank, g.g) == (l.market, l.side, l.rank, l.g))
                .filter(|g| g.open && g.s > 0)?;
            Some((l.rank, l.g, w(l.sl).mul(w(g.r)).div_floor(w(g.s)).to_u64()?))
        })
        .collect()
}

/// The levels of W a position `(c, d)` reaches by `line`: (rank,
/// generation, counted size). M3's `B` is their sizes together.
fn reached_of(b: &Bench, m: &MarketRow, line: &Line, c: u64, d: u64) -> Vec<(u32, u32, u64)> {
    walk_of(b, m, line.t)
        .into_iter()
        .filter(|(rank, _, _)| line.reaches(c, d, ex_model::Price::from_rank(*rank)))
        .collect()
}

/// M3 (and I16's test, by `ff`) of a position `(c, d)` owing the token
/// at `t`, with the depth `B` of the levels it reaches.
fn inside_of(b: &Bench, m: &MarketRow, t: usize, ff: u64, stands: bool, c: u64, d: u64) -> bool {
    let line = line_of(b, m, t, ff, stands);
    let depth: u128 = reached_of(b, m, &line, c, d)
        .iter()
        .map(|x| x.2 as u128)
        .sum();
    line.inside(c, d, depth)
}

/// `FF` of M3: the maintenance margin with the fee and the penalty.
fn ff_of(b: &Bench, m: &MarketRow) -> u64 {
    b.params(m.id).map_or(0, |p| {
        p.maintenanceMarginPpm as u64 + m.fee_ppm as u64 + p.penaltyPpm as u64
    })
}

/// The weakest position owing the token at `t` of a market, as the index
/// has it: (its collateral, what it owes).
fn weakest_of(b: &Bench, m: &MarketRow, t: usize) -> Option<(AccountNumber, u64, u64)> {
    let p = b.weakest(m.id, t as u8)?;
    let (c, ds) = if t == 0 {
        (p.held_quote, p.ds_base)
    } else {
        (p.held_base, p.ds_quote)
    };
    let debts = b.debts(m.id);
    Some((p.account, c, debt_of(ds, debts[t].sd, debts[t].ds)))
}

/// L2 FROM THE ROWS, apart from the service's own: whether an order of
/// kind LEND may leave now. Free: not lendable; nothing owed of the token
/// it offers, or its generation closed; its notice ended by the market's
/// clock; and one without whose whole counted size, `ceil(sl * R / S)`,
/// the weakest position owing that token is still inside its line.
fn free_of(b: &Bench, o: &OrderRow, lo: &LendOrderRow) -> bool {
    if lo.sl == 0 {
        return true;
    }
    let m = b.market(o.market);
    let t = if o.side == crate::math::BID { 1 } else { 0 };
    let gen = b
        .gens()
        .into_iter()
        .find(|g| (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g))
        .filter(|g| g.open);
    let Some(gen) = gen.filter(|_| b.debts(m.id)[t].sd > 0) else {
        return true;
    };
    if lo.notice_ends != 0 && b.clock(m.id).is_some_and(|c| c.time >= lo.notice_ends) {
        return true;
    }
    let Some((_, c, d)) = weakest_of(b, &m, t) else {
        return true;
    };
    let line = line_of(b, &m, t, ff_of(b, &m), false);
    let reached = reached_of(b, &m, &line, c, d);
    let depth: u128 = reached.iter().map(|x| x.2 as u128).sum();
    let mine = if reached.iter().any(|x| (x.0, x.1) == (o.rank, o.g)) {
        w(lo.sl)
            .mul(w(gen.r))
            .div_ceil(w(gen.s.max(1)))
            .to_u128()
            .unwrap_or(u128::MAX)
    } else {
        0
    };
    line.inside(c, d, depth.saturating_sub(mine))
}

/// I16, NO DEFAULT (`actions-2.md` I16), for one market: every position
/// that owes `D > 0` of a token (after M1: by its margin rows as they
/// stand) with collateral `C` can be covered in full: with
/// `FF0 = PPM + fee_ppm + penalty_ppm` and `z = RR[t] - SD[t]`, `z >=
/// floor[t]` and `C * z^2 * PPM >= D * KR * FF0`; `z` with the lenders'
/// levels the position reaches at that `FF0`. Twice: with the reserves at
/// the average, and with the pool as it stands. AT THE POOL AS IT STANDS
/// IT READS THE PRICE ALONE (`z > 0`), as the model's checker does since
/// 19 Dec: whether the tokens are there above the floor is the checker's
/// own line "the pool can sell what is lent" (with its allowance for a
/// cover step's rounding), which this driver does not ask a second time:
/// every step it plays is compared with the model's checked answer.
fn no_default(
    b: &Bench,
    m: &MarketRow,
    rows: &BTreeMap<(AccountNumber, u32), [u64; 2]>,
) -> Vec<String> {
    let mut faults = Vec::new();
    let Some(params) = b.params(m.id) else {
        return faults;
    };
    let ff0 = PPM + m.fee_ppm as u64 + params.penaltyPpm as u64;
    let debts = b.debts(m.id);
    for p in b.positions().iter().filter(|p| p.market == m.id) {
        let has = rows.get(&(p.account, m.id)).copied().unwrap_or([0, 0]);
        for (t, ds) in [p.ds_base, p.ds_quote].into_iter().enumerate() {
            let d = debt_of(ds, debts[t].sd, debts[t].ds).saturating_sub(has[t]);
            if ds == 0 || d == 0 {
                continue;
            }
            for stands in [false, true] {
                let mut line = line_of(b, m, t, ff0, stands);
                if stands {
                    line.floor = 0;
                }
                let depth: u128 = reached_of(b, m, &line, has[1 - t], d)
                    .iter()
                    .map(|x| x.2 as u128)
                    .sum();
                if !line.inside(has[1 - t], d, depth) {
                    faults.push(format!(
                        "I16, no default: {} owes {d} of token {t} of market {} with collateral {}; covered at {} that does not repay it",
                        p.account,
                        m.id,
                        has[1 - t],
                        if stands { "the pool as it stands" } else { "the average" }
                    ));
                }
            }
        }
    }
    faults
}

/// M4 (a) to (f) of a position that owes `d` of the token at place `t`
/// with collateral `c`, with the pool as it stands (`actions-2.md` M4;
/// (g) is of another account's position).
fn creation(b: &Bench, m: &MarketRow, t: usize, c: u64, d: u64) -> bool {
    let Some(par) = b.params(m.id) else {
        return false;
    };
    let pool = b.pool(m.id);
    let (r, sd) = ([pool.x, pool.y], b.debts(m.id)[t].sd);
    let ff = par.maintenanceMarginPpm as u64 + m.fee_ppm as u64 + par.penaltyPpm as u64;
    // (a) collateral worth the creation margin at the pool's price; (b) the pool alone, as it stands; (c) M3.
    w(c).mul(w(r[t])).mul(w(PPM)) >= w(d).mul(w(r[1 - t])).mul(w(par.creationMarginPpm))
        && line_of(b, m, t, ff, true).inside(c, d, 0)
        && inside_of(b, m, t, ff, false, c, d)
        // (d) the debt limit, of the reserve above its floor; (e) the least debt; (f) the cap on one position, when set.
        && sd as u128 * PPM as u128
            <= par.debtLimitPpm as u128
                * ex_model::debt::sellable(r[t], ex_model::debt::floor_of(m.bp, t)) as u128
        && d as u128 * PPM as u128 >= r[t] as u128 * par.minDebtPpm as u128
        && (par.positionCapPpm == 0
            || d as u128 * PPM as u128 <= par.positionCapPpm as u128 * r[t] as u128)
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
    tied: bool,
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
    // The token service's own actions (a person's deposit): `ex` did nothing.
    let own = action.starts_with("tokens.");
    let is = |a: &tokens::Address, kind: u8| a.trustee == EX && a.kind.0 == kind;
    fn word(s: &Sent) -> &str {
        s.data.get("w").and_then(|w| w.as_str()).unwrap_or("")
    }
    // The order the step named, as it was before the step.
    let order = match action {
        "cancel" | "claim" | "giveNotice" | "endNotice" => {
            let id = arg(args, "order");
            was.orders.iter().find(|o| o.id == id)
        }
        _ => None,
    };
    let lend_order = order.filter(|o| o.kind == 2);
    // The market the step named: an argument, that of the order it named, or `createMarket`'s result.
    let named = match action {
        "createMarket" => result.as_u64().map(|id| id as u32),
        "cancel" | "claim" | "giveNotice" | "endNotice" => order.map(|o| o.market),
        "placeLimit" => args
            .get("order")
            .unwrap_or(args)
            .get("market")
            .map(|m| num(m) as u32),
        _ => args.get("market").map(|m| num(m) as u32),
    }
    .filter(|id| *id != 0);
    // K1, K1b and rule 14 look only at positions that owe, of the market the action names. COVERED: such a
    // position's margin row that a transfer of a cover step left. LOOKED AT: one that a cover step or a look's
    // repayment (M2: MARGIN -> POOL, `repay`) left.
    let owed = |a: &tokens::Address| {
        is(a, KIND_MARGIN)
            && Some(a.tag.0 as u32) == named
            && shares_of(&was.positions, a.beneficiary, a.tag.0 as u32) != [0, 0]
    };
    // C1 is run by the actions of the list, and for an order of kind LEND (7L, rules 16 and 16b).
    let clocked = STEPS_CLOCK.contains(&action)
        || lend_order.is_some()
        || (action == "cancelAll" && {
            // Rule 7b examines the first 64 of the sender's orders of the market, by id (the order table's
            // own order), and a lend order past them makes no clock step.
            was.orders
                .iter()
                .filter(|o| o.owner == sender && Some(o.market) == named)
                .take(64)
                .any(|o| o.kind == 2)
        });
    let covered =
        |a: &tokens::Address| owed(a) && sent.iter().any(|s| s.from == *a && word(s) == "cover");
    let looked = |a: &tokens::Address| {
        owed(a)
            && sent.iter().any(|s| {
                s.from == *a && (word(s) == "cover" || (word(s) == "repay" && is(&s.to, KIND_POOL)))
            })
    };
    for s in sent {
        let text = format!(
            "{} -> {} ({})",
            address_text(&s.from),
            address_text(&s.to),
            word(s)
        );
        let (spot_row, margin) = (
            is(&s.from, KIND_SPOT) || is(&s.to, KIND_SPOT),
            is(&s.from, KIND_MARGIN) || is(&s.to, KIND_MARGIN),
        );
        // I10 (K5): a reward is a covered position's, to its sender's spot row.
        let reward = word(s) == "reward" && covered(&s.from) && s.to == spot(EX, sender);
        if word(s) == "reward" && !reward {
            faults.push(format!(
                "I10: a reward that is not a covered position's to the sender: {text}"
            ));
        }
        // S2: a margin row is debited in its owner's own action; another's only by a look's repayment or by
        // its own cover. I10: and paid only what its cover raised over its debt.
        if is(&s.from, KIND_MARGIN) && s.from.beneficiary != sender {
            let repays = word(s) == "repay" && looked(&s.from) && is(&s.to, KIND_POOL);
            let covers = ["cover", "reward"].contains(&word(s)) && covered(&s.from);
            if !repays && !covers {
                faults.push(format!("S2: debited in an action of {sender}: {text}"));
            }
        } else if is(&s.to, KIND_MARGIN)
            && s.to.beneficiary != sender
            && !(word(s) == "cover" && covered(&s.to) && is(&s.from, KIND_POOL))
        {
            faults.push(format!("I10: paid in an action of {sender}: {text}"));
        }
        if !(reward || looked(&s.from) || looked(&s.to)) {
            // I10: an action in margin mode names no spot row.
            if margin_mode && spot_row {
                faults.push(format!(
                    "I10: a take in margin mode names a spot row: {text}"
                ));
            }
            // I10: a margin row is named only by an action of its owner's margin account and by a take in margin mode.
            if margin && !margin_mode && !OWN_MARGIN.contains(&action) {
                faults.push(format!("I10: {action} names a margin row: {text}"));
            }
            // I10: nothing moves between a person's spot row and margin account but by rule 12.
            if spot_row && margin && !["toMargin", "toSpot"].contains(&action) {
                faults.push(format!(
                    "I10: {action} moves between a spot row and a margin row: {text}"
                ));
            }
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
    // S2 and I10 by the rows: a margin row falls only in an action of `ex` its owner sent, and changes only in
    // one that names its market; but a position looked at.
    let markets: Vec<MarketRow> = was.pools.iter().map(|(m, _)| m.clone()).collect();
    let rows = margins(b, &markets);
    for ((a, id), had) in &was.margins {
        let has = rows[&(*a, *id)];
        let at = margin_row(EX, *a, *id);
        if *had == has || looked(&at) {
            continue;
        }
        if (has[0] < had[0] || has[1] < had[1]) && (own || *a != sender) {
            faults.push(format!(
                "S2: the margin row {} fell from {had:?} to {has:?} in {action} of {sender}",
                address_text(&at)
            ));
        } else if !own && (*a != sender || Some(*id) != named) {
            faults.push(format!(
                "I10: the margin row {} went from {had:?} to {has:?} in {action} of {sender}",
                address_text(&at)
            ));
        }
    }
    // I13: nothing is done for another's position, nor for a market the action does not name; but a position
    // that owed in the market named may be looked at: then its debt shares do not rise, and its margin rows
    // hold exactly what is counted (I9).
    let positions = b.positions();
    let mut keys: Vec<(AccountNumber, u32)> = was
        .positions
        .iter()
        .chain(&positions)
        .map(|p| (p.account, p.market))
        .collect();
    keys.sort_by_key(|k| (k.0.value, k.1));
    keys.dedup();
    for (a, id) in keys {
        let row = |rows: &[PositionRow]| {
            rows.iter()
                .find(|p| p.account == a && p.market == id)
                .cloned()
        };
        let (had, has) = (row(&was.positions), row(&positions));
        if had == has || (a == sender && Some(id) == named) {
            continue;
        }
        // 16b: anybody ends a notice that has ended: its owner's count of lendable orders falls by one, and
        // nothing else of the position moves (a row that counted nothing else goes).
        if action == "endNotice" && lend_order.is_some_and(|o| o.owner == a && o.market == id) {
            let fell = had.as_ref().is_some_and(|h| {
                let left = PositionRow {
                    lend_orders: h.lend_orders.saturating_sub(1),
                    ..h.clone()
                };
                h.lend_orders > 0
                    && match &has {
                        Some(n) => *n == left,
                        None => {
                            (
                                left.held_base,
                                left.held_quote,
                                left.ds_base,
                                left.ds_quote,
                                left.lend_orders,
                                left.due_base,
                                left.due_quote,
                            ) == (0, 0, 0, 0, 0, 0, 0)
                        }
                    }
            });
            if fell {
                continue;
            }
        }
        let (ds0, ds1) = (
            shares_of(&was.positions, a, id),
            shares_of(&positions, a, id),
        );
        if Some(id) != named || ds0 == [0, 0] {
            faults.push(format!(
                "I13: the position of {a} in market {id} changed in {action} of {sender}: {had:?} to {has:?}"
            ));
            continue;
        }
        if ds1[0] > ds0[0] || ds1[1] > ds0[1] {
            faults.push(format!(
                "I13: the debt shares of {a} in market {id} rose in {action} of {sender}: {ds0:?} to {ds1:?}"
            ));
        }
        let held = has.map_or([0, 0], |p| [p.held_base, p.held_quote]);
        if rows.get(&(a, id)) != Some(&held) {
            faults.push(format!(
                "I9: after a look at {a} in market {id} its margin rows hold {:?}, counted {held:?}",
                rows.get(&(a, id))
            ));
        }
    }
    let config = b.config2();
    // I13: the transfers of section 6. A cover step's are counted apart (a level's `repay` that names no order,
    // `cover`, `reward`), and so are the repayments of the positions looked at; the rest is the action's own.
    let of_cover = |s: &Sent| {
        ["cover", "reward"].contains(&word(s))
            || (word(s) == "repay" && is(&s.from, KIND_LEVEL) && s.data.get("o").is_none())
    };
    let of_look =
        |s: &Sent| word(s) == "repay" && is(&s.from, KIND_MARGIN) && s.from.beneficiary != sender;
    let covers = sent.iter().filter(|s| of_cover(s)).count();
    let its_own = sent.iter().filter(|s| !of_cover(s) && !of_look(s)).count();
    let most = match action {
        "take" if margin_mode => Some(was.max_levels as usize + 5),
        "take" => Some(was.max_levels as usize + 3),
        "payBack" => Some(was.max_levels as usize + 4),
        "toMargin" | "toSpot" | "withdrawMargin" | "credit" => Some(2),
        "poke" | "openMargin" | "setOpen" | "setParams" | "inProportion" | "cover" => Some(0),
        // 7L: what remains, the proceeds, the dust of the proceeds, the interest; and stage 1's sweep sends
        // two for the LAST order of a CLOSED generation that kept something of what it offered.
        "cancel" | "claim" => lend_order.map(|o| {
            let last_of_closed = was.gens.iter().any(|g| {
                (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g)
                    && !g.open
                    && g.n == 1
            });
            if last_of_closed {
                5
            } else {
                4
            }
        }),
        // Rule 18: the shares; 18b: the two payments and the burn; 18c: and the shares that return.
        "exitPool" if config.open & part::QUEUE != 0 => Some(1),
        "claimExit" => Some(3),
        "cancelExit" => Some(4),
        // Rule 24: one payment a token.
        "claimDue" => Some(2),
        _ => None,
    };
    if let Some(most) = most.filter(|most| its_own > *most) {
        faults.push(format!(
            "I13: {action} sent {its_own} transfers of its own, at most {most}"
        ));
    }
    // K1 makes at most `covers_per_action` steps in an action (the clock's and the action's share the count),
    // rule 14 as many as it was asked for where that is more; a step sends at most `Lc` out of levels, one
    // to PAID, one to the pool's row, what it raised over the debt, and its reward.
    let steps = named
        .and_then(|id| was.pools.iter().position(|(m, _)| m.id == id))
        .and_then(|i| was.params[i])
        .filter(|_| config.open & part::COVER != 0 && clocked)
        .map_or((0, 0), |p| {
            let asked = if action == "cover" {
                arg(args, "max") as usize
            } else {
                0
            };
            (
                asked.max(p.coversPerAction as usize),
                p.coverLevelsMax as usize + 4,
            )
        });
    if covers > steps.0 * steps.1 {
        faults.push(format!(
            "I13: {action} sent {covers} transfers of cover steps; at most {} steps of {} each",
            steps.0, steps.1
        ));
    }
    for (i, (m, pool)) in was.pools.iter().enumerate() {
        let (clock, now) = (b.clock(m.id), b.pool(m.id));
        // C1: once per market and block time, by an action that names the market, and by no other.
        if named == Some(m.id) && clocked {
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
        // K1's TURN, apart from the service's own figure: after an action the turn is the token its last
        // cover step did NOT cover (the collateral that step sold), and where it made none the turn is as
        // it was.
        if let (Some(c0), Some(c1)) = (&was.clocks[i], &clock) {
            let last = sent.iter().rev().find(|s| {
                word(s) == "cover" && is(&s.from, KIND_MARGIN) && s.from.tag.0 as u32 == m.id
            });
            let want = match last {
                Some(s) if s.token == m.base => 0,
                Some(_) => 1,
                None => c0.cover_turn,
            };
            if c1.cover_turn != want {
                faults.push(format!(
                    "K1's turn, market {}: it was {} and is {}; by the action's cover steps it is {want}",
                    m.id, c0.cover_turn, c1.cover_turn
                ));
            }
        }
        // The seconds the market's clock advanced by.
        let dt = match (&was.clocks[i], &clock) {
            (Some(c0), Some(c1)) if c1.time > c0.time => c1.time - c0.time,
            _ => 0,
        };
        let debts = b.debts(m.id);
        let tokens = [m.base, m.quote];
        for t in 0..2 {
            let (d0, d1) = (&was.debts[i][t], &debts[t]);
            if named != Some(m.id) {
                if d0 != d1 {
                    faults.push(format!(
                        "I13: what is owed of token {t} of market {} changed in an action that named {named:?}: {d0:?} to {d1:?}",
                        m.id
                    ));
                }
                continue;
            }
            // C3 and its gate: the rate and `stepped` move only in a clock step that advanced, only while
            // BORROW is open; `stepped` never goes back, passes the clock, nor starts before BORROW opened.
            let borrow = config.open & part::BORROW != 0;
            if (d0.rate, d0.stepped) != (d1.rate, d1.stepped) && !(dt > 0 && borrow) {
                faults.push(format!(
                    "C3 market {} token {t}: the rate went from {} (stepped {}) to {} (stepped {}) with BORROW closed, or without a clock step",
                    m.id, d0.rate, d0.stepped, d1.rate, d1.stepped
                ));
            }
            if d1.stepped < d0.stepped
                || clock.as_ref().is_some_and(|c| d1.stepped > c.time)
                || (d1.stepped != d0.stepped && d1.stepped < config.borrow_since)
            {
                faults.push(format!(
                    "C3 market {} token {t}: `stepped` went from {} to {} (BORROW open since {})",
                    m.id, d0.stepped, d1.stepped, config.borrow_since
                ));
            }
            // I7: `SD` changes only by C4 (up, by no more than the rate gives), a borrow (up) and a
            // repayment (down, by no more than was repaid: a look's and the sender's own M2, what a
            // `payBack` says it repaid, and for a covered position no more than it owed).
            let rate = if borrow && d0.stepped < config.borrow_since {
                was.params[i].map_or(0, |p| p.rateInitialPpm)
            } else {
                d0.rate
            };
            let interest = match was.params[i] {
                Some(p) if dt > 0 => {
                    ex_model::debt::interest(d0.sd, rate, dt, p.accrueMax, d0.icarry).0
                }
                _ => 0,
            };
            let sum = |what: &str, from_pool: bool| {
                sent.iter()
                    .filter(|s| {
                        s.token == tokens[t]
                            && word(s) == what
                            && is(&s.from, KIND_POOL) == from_pool
                            && (is(&s.from, KIND_MARGIN) || is(&s.to, KIND_MARGIN))
                    })
                    .map(|s| s.amount as u128)
                    .sum::<u128>()
            };
            let borrowed = sum("borrow", true);
            let covered_owed: u128 = was
                .positions
                .iter()
                .filter(|p| p.market == m.id && covered(&margin_row(EX, p.account, m.id)))
                .map(|p| {
                    debt_of(
                        [p.ds_base, p.ds_quote][t],
                        d0.sd.saturating_add(interest),
                        d0.ds,
                    ) as u128
                })
                .sum();
            let paid_back = if action == "payBack" && shares_of(&was.positions, sender, m.id)[t] > 0
            {
                result.get("repaid").map_or(0, num) as u128
            } else {
                0
            };
            let most = d0.sd as u128 + interest as u128 + borrowed;
            let least = (d0.sd as u128 + borrowed)
                .saturating_sub(sum("repay", false) + covered_owed + paid_back);
            if (d1.sd as u128) > most || (d1.sd as u128) < least {
                faults.push(format!(
                    "I7 market {} token {t}: SD went from {} to {}; interest at most {interest}, borrowed {borrowed}, repaid at most {}",
                    m.id,
                    d0.sd,
                    d1.sd,
                    d0.sd as u128 + borrowed - least
                ));
            }
            // I8's first sentence as it holds: no action leaves the reserve further under what is lent
            // than it was, but by its clock step's interest and, for each cover step, what the step raised
            // over the debt and the rounding of its repayment (two atoms).
            let (r0, r1) = ([pool.x, pool.y][t], [now.x, now.y][t]);
            if r1 < d1.sd {
                let over: u64 = sent
                    .iter()
                    .filter(|s| {
                        word(s) == "cover" && s.token == tokens[t] && is(&s.from, KIND_POOL)
                    })
                    .map(|s| s.amount)
                    .sum();
                let made = sent
                    .iter()
                    .filter(|s| {
                        word(s) == "cover" && s.token == tokens[1 - t] && is(&s.to, KIND_POOL)
                    })
                    .count() as u64;
                // (An excess the row could not pay is owed, not sent: K4, the due figure.)
                let over = over
                    + positions
                        .iter()
                        .filter(|p| p.market == m.id && covered(&margin_row(EX, p.account, m.id)))
                        .map(|p| {
                            let had = was
                                .positions
                                .iter()
                                .find(|h| h.account == p.account && h.market == p.market)
                                .map_or(0, |h| [h.due_base, h.due_quote][t]);
                            [p.due_base, p.due_quote][t].saturating_sub(had)
                        })
                        .sum::<u64>();
                let most = d0.sd.saturating_sub(r0) + interest + over + 2 * made;
                if d1.sd - r1 > most {
                    faults.push(format!(
                        "I8 market {} token {t}: the reserve {r1} is under what is lent, {}, by more than it was with the clock step's interest and the covers' rounding ({most})",
                        m.id, d1.sd
                    ));
                }
            }
        }
        if ["take", "placeLimit", "enterPool"].contains(&action) {
            // I6: X * Y never falls in a take. Where the take's clock step paid an exit slice (C5: shares
            // retired, `t` fell) the product falls by what the slice paid out, and what never falls is the
            // pool's size a share: the model's checker asks the same two lines (`check.rs`, "share value").
            if action == "take" {
                let (t0, t1) = (w(pool.t), w(now.t));
                if now.t == pool.t {
                    if (now.x as u128 * now.y as u128) < pool.x as u128 * pool.y as u128 {
                        faults.push(format!("I6 market {}: X * Y fell in a take", m.id));
                    }
                } else if w(now.x).mul(w(now.y)).mul(t0).mul(t0)
                    < w(pool.x).mul(w(pool.y)).mul(t1).mul(t1)
                {
                    faults.push(format!(
                        "I6 market {}: sqrt(X * Y) a share fell in a take whose clock step paid a slice",
                        m.id
                    ));
                }
            }
            // I14: but a cover's legs are not bounded by the band (K4), and the action's own legs
            // begin where the covers left the pool.
            let speed = b.params(m.id).map_or(0, |p| p.speedPpm);
            if let Some(c) =
                clock.filter(|_| config.open & part::BAND != 0 && speed != 0 && covers == 0)
            {
                faults.extend(band_fault(m, pool, &now, c.slow, speed));
            }
        }
        // I16: no default, after every step of a run whose parameters keep rule 21's tie (a state made
        // by hand is promised it by nobody).
        if tied {
            faults.extend(no_default(b, m, &rows));
        }
        // RULE 15 AND I17: no action leaves its sender's position weaker untested. With `C`, `C'` the margin
        // row's balance of the collateral before and after, `D'` what the position owes after, and `D` what
        // the shares it had before are worth at the share price after, it is WEAKER when `C' * D < C * D'`:
        // never after a `payBack`; after another action only if it took more debt and meets the creation
        // test, or is inside its line. (A position a cover step of this action covered is left out.)
        let (ds0, ds1) = (
            shares_of(&was.positions, sender, m.id),
            shares_of(&positions, sender, m.id),
        );
        let (c0, c1) = (
            was.margins.get(&(sender, m.id)).copied().unwrap_or([0, 0]),
            rows.get(&(sender, m.id)).copied().unwrap_or([0, 0]),
        );
        let held = positions
            .iter()
            .find(|p| p.account == sender && p.market == m.id)
            .map_or([0, 0], |p| [p.held_base, p.held_quote]);
        for t in 0..2 {
            if ds1[t] == 0 || covered(&margin_row(EX, sender, m.id)) {
                continue;
            }
            let (d, d1) = (
                debt_of(ds0[t], debts[t].sd, debts[t].ds),
                debt_of(ds1[t], debts[t].sd, debts[t].ds),
            );
            if w(c1[1 - t]).mul(w(d)) >= w(c0[1 - t]).mul(w(d1)) {
                continue;
            }
            let figures = format!(
                "{sender} in market {}, token {t}: collateral {} -> {}, debt {d} -> {d1} (at the share price after)",
                m.id,
                c0[1 - t],
                c1[1 - t]
            );
            if action == "payBack" {
                faults.push(format!(
                    "rule 15: a repayment left its sender weaker: {figures}"
                ));
                continue;
            }
            let borrowed = ds1[t] > ds0[t] && creation(b, m, t, held[1 - t], d1);
            if !borrowed && !inside_of(b, m, t, ff_of(b, m), false, held[1 - t], d1) {
                faults.push(format!(
                    "I17: {action} left its sender weaker with no margin test passed after it: {figures}"
                ));
            }
        }
    }
    // I18: A LEND ORDER'S LEAVING LEAVES NOBODY OUTSIDE. Where the action took a lendable order of an OPEN
    // generation out of the count (it is gone, or its `sl` is 0) while COVER is open, the weakest position
    // owing the token the order offered is inside its line when the action ends. (An order whose generation
    // closed was bought whole and keeps its `sl` until it is claimed: no leaving.)
    if config.open & part::COVER != 0 {
        let lend_now = b.lend_orders();
        for lo in was.lend_orders.iter().filter(|lo| lo.sl > 0) {
            if lend_now.iter().any(|n| n.id == lo.id && n.sl > 0) {
                continue;
            }
            let Some(o) = was.orders.iter().find(|o| o.id == lo.id) else {
                continue;
            };
            let open = was.gens.iter().any(|g| {
                (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g) && g.open
            });
            let Some((m, _)) = was.pools.iter().find(|(m, _)| m.id == o.market && open) else {
                continue;
            };
            let t = if o.side == crate::math::BID { 1 } else { 0 };
            if let Some((who, c, d)) = weakest_of(b, m, t) {
                if !inside_of(b, m, t, ff_of(b, m), false, c, d) {
                    faults.push(format!(
                        "I18: lend order {} left the count of market {} and {who}, owing token {t}, is outside its line",
                        lo.id, m.id
                    ));
                }
            }
        }
    }
    // I19's STEP (rule 24), by the rows and the transfers: what an account is due from the pool moves only by
    // its rules. A payment `due` is made by `claimDue` alone, POOL(the market named) -> SPOT(sender). A figure
    // FALLS only in its owner's `claimDue`, to nothing, by a payment of exactly what it was. A figure RISES
    // only for an account a cover step of this action covered, in the token it owed; or for the sender of a
    // `cancel`, `cancelAll` or `claim` that took a lend order of its own off the book, in the token that
    // order offered. (The amounts are the vector's: events 7 and 10 say them.)
    for s in sent.iter().filter(|s| word(s) == "due") {
        if !(action == "claimDue"
            && is(&s.from, KIND_POOL)
            && Some(s.from.tag.0 as u32) == named
            && s.to == spot(EX, sender))
        {
            faults.push(format!(
                "I19: a payment `due` in {action} of {sender}: {} -> {}",
                address_text(&s.from),
                address_text(&s.to)
            ));
        }
    }
    let orders_now = b.orders();
    let mut due_keys: Vec<(AccountNumber, u32)> = was
        .positions
        .iter()
        .chain(&positions)
        .filter(|p| (p.due_base, p.due_quote) != (0, 0))
        .map(|p| (p.account, p.market))
        .collect();
    if action == "claimDue" {
        due_keys.extend(named.map(|id| (sender, id)));
    }
    due_keys.sort_by_key(|k| (k.0.value, k.1));
    due_keys.dedup();
    for (a, id) in due_keys {
        let Some((m, _)) = was.pools.iter().find(|(m, _)| m.id == id) else {
            continue;
        };
        let figure = |rows: &[PositionRow]| {
            rows.iter()
                .find(|p| p.account == a && p.market == id)
                .map_or([0, 0], |p| [p.due_base, p.due_quote])
        };
        let (had, has) = (figure(&was.positions), figure(&positions));
        let owed_shares = shares_of(&was.positions, a, id);
        for (t, token) in [m.base, m.quote].into_iter().enumerate() {
            let paid: u64 = sent
                .iter()
                .filter(|s| word(s) == "due" && s.token == token && s.to == spot(EX, a))
                .map(|s| s.amount)
                .sum();
            if has[t] < had[t] {
                let own = action == "claimDue" && a == sender && named == Some(id);
                if !own || has[t] != 0 || paid != had[t] {
                    faults.push(format!(
                        "I19: {a} market {id} token {t}: due from the pool fell {} -> {} (paid {paid}) in {action} of {sender}: it falls only in its owner's `claimDue`, whole",
                        had[t], has[t]
                    ));
                }
                continue;
            }
            if paid != 0 {
                faults.push(format!(
                    "I19: {a} was paid {paid} of token {t} of market {id} as due and its figure did not fall"
                ));
            }
            if has[t] == had[t] {
                continue;
            }
            let by_cover = covered(&margin_row(EX, a, id)) && owed_shares[t] > 0;
            let side = if t == 1 {
                crate::math::BID
            } else {
                crate::math::ASK
            };
            let by_leaving = ["cancel", "cancelAll", "claim"].contains(&action)
                && a == sender
                && named == Some(id)
                && was.orders.iter().any(|o| {
                    o.owner == a
                        && o.market == id
                        && o.kind == 2
                        && o.side == side
                        && !orders_now.iter().any(|n| n.id == o.id)
                });
            if !by_cover && !by_leaving {
                faults.push(format!(
                    "I19: {a} market {id} token {t}: due from the pool rose {} -> {} in {action} of {sender}, who was neither covered owing it nor left with a lend order offering it",
                    had[t], has[t]
                ));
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
        // 7, 13, 18, 19: the token is the vector's number of it.
        "debtChanged" => {
            for i in [5, 6, 14] {
                time(&mut e["fields"][i]);
            }
            let t = &mut e["fields"][1];
            *t = json!(run.named(num(t) as u32));
        }
        "covered" => {
            time(&mut e["fields"][5]);
            let t = &mut e["fields"][1];
            *t = json!(run.named(num(t) as u32));
        }
        "coverShort" => {
            time(&mut e["fields"][3]);
            let t = &mut e["fields"][1];
            *t = json!(run.named(num(t) as u32));
        }
        "coversFirst" => {
            let t = &mut e["fields"][3];
            *t = json!(run.named(num(t) as u32));
        }
        // 11: the end of the order's notice.
        "lendOrderChanged" => time(&mut e["fields"][6]),
        "clockChanged" => time(&mut e["fields"][2]),
        "queueChanged" => time(&mut e["fields"][7]),
        // `borrowSince`: BORROW opened by the setup (`config.open`, before the vector's first block) is
        // open since the vector's time 0.
        "openChanged" => {
            let t = &mut e["fields"][2];
            *t = json!(num(t).saturating_sub(SHIFT as u64));
        }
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

/// Whether a vector's `config` says `name: true`.
fn flag(config: &Value, name: &str) -> bool {
    config.get(name).and_then(|v| v.as_bool()) == Some(true)
}

/// A vector's `config.byHand`: its parameters are past rule 21's tie, so
/// no action can make them the defaults. THE TESTER WRITES THE ROW,
/// between blocks, with the tree's coders (as `measure2` writes the exit
/// queue's rows): the service's own row of the parts and the defaults
/// with the defaults replaced.
fn defaults_by_hand(b: &mut Bench, params: MarginParams) {
    b.chain.finish_block();
    let status: StatusRow = b
        .chain
        .kv_get(StatusRow::DB, &status_key())
        .unwrap()
        .expect("the status row");
    let head = status.head.expect("a head block").blockId;
    let reference = b
        .chain
        .delta_ref(&head)
        .expect("the head's entry names its state delta");
    let row = crate::tables::Config2Row {
        defaults: params,
        ..b.config2()
    };
    let mut key = psio::to_key(&(EX, crate::tables::Config2Table::TABLE_INDEX));
    key.extend_from_slice(&psio::to_key(&0u8));
    key.extend_from_slice(&psio::to_key(&()));
    b.chain
        .kv_put_bytes(DbId::Service, &key, &psio::to_pssz(&row));
    b.chain.commit_state_with_delta(&reference);
    assert_eq!(
        b.config2().defaults,
        params,
        "the defaults set by hand are not what the chain reads"
    );
}

fn played(chain: Chain, vector: &Value) -> Result<Tally, String> {
    let (mut run, mut tally) = stepped(chain, vector)?;
    ended(&mut run, &mut tally, vector)?;
    Ok(tally)
}

/// A vector's setup and its STEPS, each compared and audited; not its
/// end. It leaves the chain as the last step's block left it, finished,
/// with blocks started by hand only (`in_block`): a test that goes on
/// from a vector's state starts its own block ([`super::emptied`]).
pub(super) fn stepped(chain: Chain, vector: &Value) -> Result<(Run, Tally), String> {
    let mut run = setup(chain, vector)?;
    let config = &vector["config"];
    // Before step 0: the defaults new markets start with, then the parts.
    let tied = !flag(config, "byHand");
    if let Some(p) = config.get("params") {
        let params = params_over(p, MarginParams::DEFAULTS)?;
        if !tied {
            defaults_by_hand(&mut run.b, params);
        } else if let Some(e) = crate::Wrapper::push_from(&run.b.chain, EX)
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
                Out::CancelAll => returned::<CancelAllResult>(&trace).map_or(
                    Value::Null,
                    |c| json!({ "cancelled": c.cancelled, "more": c.more }),
                ),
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
                &run.b, &was, sender, action, args, &result, &sent, block_time, tied,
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
            let got: Vec<Value> = mine.iter().map(|e| unshifted(&run, e, &blocks)).collect();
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
    Ok((run, tally))
}

/// A vector's END: the rows and the answers. Blocks start by themselves again.
fn ended(run: &mut Run, tally: &mut Tally, vector: &Value) -> Result<(), String> {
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
        let got = match stored(run, query) {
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
        let want = q["answer"].clone();
        if !same(&want, &got) {
            return Err(format!(
                "final: the query {query} answers {got}, expected {want}"
            ));
        }
    }
    Ok(())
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
        // (Opened by the setup, before the vector's first block: the vector's time 0.)
        let since = config.borrow_since.saturating_sub(SHIFT);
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
        if query.contains("clock { time slow coverTurn referenceReserves { base quote } }") {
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
                json!({ "public": { "market": { "clock": { "time": c.time - SHIFT, "slow": c.slow.to_string(), "coverTurn": c.cover_turn, "referenceReserves": { "base": rr.0, "quote": rr.1 } } } } }),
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
        if query.contains("debt { token debt shares ratePpm stepped noticeUntil acc lendIn owed lost earning { m x } weakest { collateral shares } }") {
            // The two rows, base then quote, and the first entry of the weakest index of each. (`lost`: the
            // service books no loss; `earning`: the price of `earn_edge`, the last lend level that earns.)
            let m = b.market(id);
            let unshift = |t: u32| if t >= SHIFT { t - SHIFT } else { t };
            let rows: Vec<Value> = b.debts(id).iter().enumerate().map(|(t, d)| {
                let weakest = b.weakest(id, t as u8).map(|p| {
                    let (c, ds) = if t == 0 { (p.held_quote, p.ds_base) } else { (p.held_base, p.ds_quote) };
                    json!({ "collateral": c.to_string(), "shares": ds.to_string() })
                });
                let earning = if d.earn_edge == 0 {
                    Value::Null
                } else {
                    let p = crate::math::Price::from_rank(d.earn_edge);
                    json!({ "m": p.m, "x": p.x })
                };
                json!({
                    "token": run.named([m.base, m.quote][t]), "debt": d.sd.to_string(), "shares": d.ds.to_string(), "ratePpm": d.rate,
                    "stepped": unshift(d.stepped), "noticeUntil": unshift(d.notice_until), "acc": d.a.to_string(), "lendIn": d.lin.to_string(),
                    "owed": d.owed.to_string(), "lost": "0", "earning": earning, "weakest": weakest, "due": d.due.to_string()
                })
            }).collect();
            return Some(Ok(json!({ "public": { "market": { "debt": rows } } })));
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
    // THE LEND INDEX of a side, best first: the service's own index is read; `lendable` is the level's
    // counted size in W (0: beyond `edge_walk_max`), `earning` whether it is not beyond the token's edge.
    if let (Some(id), true) = (
        number_after(query, "lendBook(market: "),
        query.contains("{ edges { node { price { m x } generation lendShares noticedShares interestAcc snap lendable earning } } }"),
    ) {
        let bid = query.contains("side: BID");
        let (side, t) = if bid { (crate::math::BID, 1) } else { (crate::math::ASK, 0) };
        let m = b.market(id);
        let (walked, edge) = (walk_of(b, &m, t), b.debts(id)[t].earn_edge);
        let mut index = b.lend_index(id, side);
        if bid {
            index.reverse();
        }
        let edges: Vec<Value> = index.iter().map(|l| {
            let p = crate::math::Price::from_rank(l.rank);
            let lendable = walked.iter().find(|x| (x.0, x.1) == (l.rank, l.g)).map_or(0, |x| x.2);
            json!({ "node": {
                "price": { "m": p.m, "x": p.x }, "generation": l.g, "lendShares": l.sl.to_string(), "noticedShares": l.sn.to_string(),
                "interestAcc": l.gacc.to_string(), "snap": l.snap_a.to_string(), "lendable": lendable.to_string(),
                "earning": ex_model::lend::not_beyond(side, l.rank, edge)
            } })
        }).collect();
        return Some(Ok(json!({ "public": { "lendBook": { "edges": edges } } })));
    }
    // EVERY ORDER OF A PERSON, by id, with its lend figures (one that is not of kind LEND: zeros).
    // `interest`: `ifix + floor(sl * (gacc - gacc0) / 2^64) - itaken` with its generation as it was last
    // settled (under a notice: `ifix - itaken`); `earning`: lendable, in a generation of the lend index
    // whose earning size is over 0 and that is not beyond the edge; `free`: L2 ([`free_of`]).
    if let (Some(user), true) = (
        super::queries::user_of(query),
        query.contains("{ orders { edges { node { id lendShares interestAcc0 interestFixed interestTaken noticeEnds interest earning free } } } }"),
    ) {
        let (gens, rows) = (b.gens(), b.lend_gens());
        let edges: Vec<Value> = b.orders().iter().filter(|o| o.owner == user).map(|o| {
            let Some(lo) = b.lend_order(o.id) else {
                return json!({ "node": { "id": o.id.to_string(), "lendShares": "0", "interestAcc0": "0", "interestFixed": "0", "interestTaken": "0", "noticeEnds": Value::Null, "interest": "0", "earning": false, "free": true } });
            };
            let key = (o.market, o.side, o.rank, o.g);
            let row = rows.iter().find(|l| (l.market, l.side, l.rank, l.g) == key);
            let gen = gens.iter().find(|g| (g.market, g.side, g.rank, g.g) == key).filter(|g| g.open && g.s > 0);
            let accrued = if lo.notice_ends == 0 {
                ex_model::lend::earned_q64(lo.sl, row.map_or(lo.gacc0, |l| l.gacc), lo.gacc0)
            } else {
                0
            };
            let interest = (lo.ifix as u128 + accrued).saturating_sub(lo.itaken as u128);
            let t = ex_model::lend::lent_token(o.side);
            let size = match (row, gen) {
                (Some(l), Some(g)) if l.sl > 0 => w(l.sl - l.sn).mul(w(g.r)).div_floor(w(g.s)).to_u64().unwrap_or(u64::MAX),
                _ => 0,
            };
            let earning = lo.sl > 0 && size > 0 && ex_model::lend::not_beyond(o.side, o.rank, b.debts(o.market)[t].earn_edge);
            let ends = if lo.notice_ends == 0 { Value::Null } else { json!(lo.notice_ends.saturating_sub(SHIFT)) };
            json!({ "node": {
                "id": o.id.to_string(), "lendShares": lo.sl.to_string(), "interestAcc0": lo.gacc0.to_string(), "interestFixed": lo.ifix.to_string(),
                "interestTaken": lo.itaken.to_string(), "noticeEnds": ends, "interest": interest.to_string(), "earning": earning, "free": free_of(b, o, &lo)
            } })
        }).collect();
        return Some(Ok(json!({ "me": { "orders": { "edges": edges } } })));
    }
    if let (Some(user), Some(id)) = (
        super::queries::user_of(query),
        number_after(query, "(market: "),
    ) {
        if query.contains("position(market:")
            && query.contains("{ held { base quote } debtShares lendOrders due { base quote } }")
        {
            let position = b.position(user, id).map(|p| json!({ "held": { "base": p.held_base, "quote": p.held_quote }, "debtShares": [p.ds_base.to_string(), p.ds_quote.to_string()], "lendOrders": p.lend_orders, "due": { "base": p.due_base.to_string(), "quote": p.due_quote.to_string() } }));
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
    // A vector whose parameters were put into the state BY HAND is the model's alone (K6 and K5's cap are
    // not the service's), but where it says `noBooking`: there the model runs THE SERVICE'S RULE (K1 leaves
    // outside what it cannot cover in full, event 19), and the tester writes the defaults as the model's
    // script did.
    let by_hand = flag(&vector["config"], "byHand") && flag(&vector["config"], "noBooking");
    if let Some(why) = vector
        .get("modelOnly")
        .and_then(|w| w.as_str())
        .filter(|_| !by_hand)
    {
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
        Ok(tally) => println!(
            "vector {name}: played, {} steps in {} blocks; {} final queries not asked (stage 2's query service)",
            tally.steps,
            tally.blocks,
            tally.not_asked.len()
        ),
        Err(why) => panic!("vector {name}: {why}"),
    }
}
