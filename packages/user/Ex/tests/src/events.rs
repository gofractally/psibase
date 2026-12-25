//! `ex`'s UI events of the block, as the vectors write them: a name and
//! the fields in the order of `actions.md` section 5.

use crate::ui;
use psibase::Chain;
use serde_json::{json, Value};

fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

/// The names of the protections' events (8, 9, 16, 17). A stage 1 vector
/// does not state them: its driver leaves them out ([`stage1`]).
pub const MORE: [&str; 4] = [
    "clockChanged",
    "surchargeChanged",
    "paramsChanged",
    "openChanged",
];

/// The events a stage 1 vector states: all but the protections'.
pub fn stage1(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|e| !MORE.iter().any(|name| e["name"] == *name))
        .cloned()
        .collect()
}

/// `MarginParams` as a vector writes it: every field by its name.
pub fn params_json(p: &crate::MarginParams) -> Value {
    json!({
        "speedPpm": p.speedPpm,
        "slowWindow": p.slowWindow,
        "exitRatePpm": p.exitRatePpm,
        "exitDay": p.exitDay,
        "exitGapCap": p.exitGapCap,
        "exitGenerationsMax": p.exitGenerationsMax,
        "surchargeCapPpm": p.surchargeCapPpm,
        "deviationFloorPpm": p.deviationFloorPpm,
        "openMarginPpm": p.openMarginPpm,
        "maintMarginPpm": p.maintMarginPpm,
        "penaltyPpm": p.penaltyPpm,
        "debtLimitPpm": p.debtLimitPpm,
        "stepCapPpm": p.stepCapPpm,
        "stepsMax": p.stepsMax,
        "minBorrow": p.minBorrow,
        "ratePeriod": p.ratePeriod,
        "rateGainPpm": p.rateGainPpm,
        "rateMaxStepPpm": p.rateMaxStepPpm,
        "rateTargetPpm": p.rateTargetPpm,
        "rateFloorPpm": p.rateFloorPpm,
        "rateCeilingPpm": p.rateCeilingPpm,
        "rateInitialPpm": p.rateInitialPpm,
        "rateCatchupMax": p.rateCatchupMax,
        "coverMin": p.coverMin,
        "chaseWindow": p.chaseWindow,
        "sweep": p.sweep,
        "roundingAtoms": p.roundingAtoms,
        "roundingDebt": p.roundingDebt,
        "collectMost": p.collectMost,
    })
}

/// Takes the events emitted since the last call and answers `ex`'s.
pub fn taken(chain: &Chain) -> Vec<Value> {
    let mut out = Vec::new();
    for e in chain.take_events() {
        if e.service != crate::Wrapper::SERVICE || e.kind != 0 {
            continue;
        }
        let Some((_, body)) = event_wire::unpack(&e.event) else {
            continue;
        };
        let Some((_, index, data)) = event_wire::unpack_body(body) else {
            continue;
        };
        let (name, fields) = match index {
            ui::MARKET_CREATED => {
                let e: ui::MarketCreated = psio::from_pssz(data).unwrap();
                (
                    "marketCreated",
                    vec![
                        json!(e.market),
                        json!(e.base),
                        json!(e.quote),
                        json!(e.feePpm),
                        json!(e.shareToken),
                        json!(e.basePrecision),
                        json!(e.sidePoolOf),
                        json!(e.quotePrecision),
                        json!(e.baseName.map_or(String::new(), |n| n.0)),
                        json!(e.quoteName.map_or(String::new(), |n| n.0)),
                    ],
                )
            }
            ui::POOL_CHANGED => {
                let e: ui::PoolChanged = psio::from_pssz(data).unwrap();
                (
                    "poolChanged",
                    vec![
                        json!(e.market),
                        s(e.base),
                        s(e.quote),
                        s(e.shares),
                        s(e.feeBase),
                        s(e.feeQuote),
                        json!(e.time),
                    ],
                )
            }
            ui::LEVEL_CHANGED => {
                let e: ui::LevelChanged = psio::from_pssz(data).unwrap();
                (
                    "levelChanged",
                    vec![
                        json!(e.market),
                        json!(e.side),
                        json!(e.m),
                        json!(e.x),
                        json!(e.generation),
                        s(e.remaining),
                        s(e.shares),
                        s(e.acc),
                        json!(e.open),
                        s(e.due),
                        json!(e.n),
                    ],
                )
            }
            ui::TRADED => {
                let e: ui::Traded = psio::from_pssz(data).unwrap();
                (
                    "traded",
                    vec![
                        json!(e.market),
                        json!(e.side),
                        s(e.base),
                        s(e.quote),
                        s(e.fee),
                        s(e.poolBase),
                        json!(e.levels),
                        json!({ "m": e.px.m, "x": e.px.x }),
                        json!(e.time),
                        s(e.seq),
                    ],
                )
            }
            ui::ORDER_CHANGED => {
                let e: ui::OrderChanged = psio::from_pssz(data).unwrap();
                (
                    "orderChanged",
                    vec![
                        s(e.account),
                        s(e.order),
                        json!(e.market),
                        json!(e.side),
                        json!(e.m),
                        json!(e.x),
                        json!(e.generation),
                        s(e.s),
                        s(e.acc0),
                        json!(e.kind),
                        json!(e.open),
                    ],
                )
            }
            ui::CONFIG_CHANGED => {
                let e: ui::ConfigChanged = psio::from_pssz(data).unwrap();
                (
                    "configChanged",
                    vec![json!(e.maxLevels), json!(e.minTake.to_string())],
                )
            }
            ui::CLOCK_CHANGED => {
                let e: ui::ClockChanged = psio::from_pssz(data).unwrap();
                (
                    "clockChanged",
                    vec![
                        json!(e.market),
                        s(e.slow),
                        json!(e.time),
                        s(e.variance),
                        s(e.sample),
                        s(e.sum),
                    ],
                )
            }
            ui::SURCHARGE_CHANGED => {
                let e: ui::SurchargeChanged = psio::from_pssz(data).unwrap();
                (
                    "surchargeChanged",
                    vec![json!(e.market), s(e.base), s(e.quote)],
                )
            }
            ui::POSITION_CHANGED => {
                let e: ui::PositionChanged = psio::from_pssz(data).unwrap();
                (
                    "positionChanged",
                    vec![
                        json!(e.account.to_string()),
                        json!(e.market),
                        json!([s(e.heldBase), s(e.heldQuote)]),
                        json!(e.token),
                        s(e.units),
                        json!(e.step),
                        s(e.principal),
                        s(e.cost),
                        {
                            // The bytes are psio's `Uint256`; the vector
                            // writes the figure's decimal digits.
                            let wide = psio::pssz::Uint256 { limb: e.ratio };
                            assert_eq!(&data[data.len() - 32..], &psio::to_pssz(&wide)[..]);
                            let mut limbs = [0u64; 8];
                            limbs[..4].copy_from_slice(&e.ratio);
                            s(ex_model::wide::W(limbs))
                        },
                    ],
                )
            }
            ui::DEBT_CHANGED => {
                let e: ui::DebtChanged = psio::from_pssz(data).unwrap();
                (
                    "debtChanged",
                    vec![
                        json!(e.market),
                        json!(e.token),
                        s(e.sd),
                        s(e.shares),
                        s(e.rate),
                        json!(e.rateTime),
                        json!(e.time),
                        s(e.earned),
                        s(e.residual),
                        json!(e.steps),
                    ],
                )
            }
            ui::PARAMS_CHANGED => {
                let e: ui::ParamsChanged = psio::from_pssz(data).unwrap();
                (
                    "paramsChanged",
                    vec![json!(e.market), params_json(&e.params)],
                )
            }
            ui::OPEN_CHANGED => {
                let e: ui::OpenChanged = psio::from_pssz(data).unwrap();
                ("openChanged", vec![json!(e.open), json!(e.built)])
            }
            ui::CHASE_CHANGED => {
                let e: ui::ChaseChanged = psio::from_pssz(data).unwrap();
                (
                    "chaseChanged",
                    vec![
                        json!(e.market),
                        json!(e.token),
                        s(e.top),
                        s(e.low),
                        json!(e.since),
                    ],
                )
            }
            ui::COVER_MADE => {
                let e: ui::CoverMade = psio::from_pssz(data).unwrap();
                (
                    "coverMade",
                    vec![
                        json!(e.market),
                        json!(e.token),
                        json!(e.cause),
                        json!(e.time),
                        s(e.bought),
                        s(e.sold),
                        s(e.fee),
                        s(e.charge),
                        s(e.fromPool),
                        s(e.crossed),
                        json!(e.partPpm),
                        json!(e.accounts),
                        s(e.seq),
                    ],
                )
            }
            ui::COVERED => {
                let e: ui::Covered = psio::from_pssz(data).unwrap();
                (
                    "covered",
                    vec![
                        json!(e.account.to_string()),
                        json!(e.market),
                        json!(e.token),
                        s(e.sold),
                        s(e.repaid),
                        s(e.charge),
                        json!(e.covers),
                        json!(e.time),
                        s(e.seq),
                    ],
                )
            }
            ui::ORDER_UNPAID => {
                let e: ui::OrderUnpaid = psio::from_pssz(data).unwrap();
                (
                    "orderUnpaid",
                    vec![
                        json!(e.account.to_string()),
                        s(e.order),
                        json!(e.market),
                        s(e.unpaid),
                    ],
                )
            }
            _ => continue,
        };
        out.push(json!({ "name": name, "fields": fields }));
    }
    out
}
