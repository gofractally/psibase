//! `ex`'s UI events of the block, as the vectors write them: a name and
//! the fields in the order of `actions.md` section 5 (stage 2's: of
//! `actions-2.md` section 5).

use crate::ui;
use psibase::Chain;
use serde_json::{json, Value};

fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

/// Takes the events emitted since the last call and answers `ex`'s of
/// stage 1 (0 to 6). What stage 2 adds is left out: a stage 1 vector is
/// compared without it (`vectors/README.md`).
pub fn taken(chain: &Chain) -> Vec<Value> {
    taken2(chain)
        .into_iter()
        .filter(|(_, index, _)| *index <= ui::CONFIG_CHANGED)
        .map(|(_, _, e)| e)
        .collect()
}

/// Takes the events of the blocks finished since the last call and
/// answers every one of `ex`'s, in the order emitted: (its block, its
/// number, the event as a vector writes it).
pub fn taken2(chain: &Chain) -> Vec<(u32, u8, Value)> {
    let mut out = Vec::new();
    for e in chain.take_events() {
        if e.service != crate::Wrapper::SERVICE || e.kind != 0 {
            continue;
        }
        let Some((audience, body)) = event_wire::unpack(&e.event) else {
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
                        s(e.taken),
                        json!(e.kind),
                        json!(e.open),
                    ],
                )
            }
            ui::CONFIG_CHANGED => {
                let e: ui::ConfigChanged = psio::from_pssz(data).unwrap();
                ("configChanged", vec![json!(e.maxLevels)])
            }
            ui::CLOCK_CHANGED => {
                let e: ui::ClockChanged = psio::from_pssz(data).unwrap();
                (
                    "clockChanged",
                    vec![
                        json!(e.market),
                        s(e.slow),
                        json!(e.time),
                        json!(e.coverTurn),
                    ],
                )
            }
            ui::POSITION_CHANGED => {
                let e: ui::PositionChanged = psio::from_pssz(data).unwrap();
                // A PERSONAL event goes to its account only (list (16) (iv)).
                assert_eq!(
                    audience,
                    event_wire::Audience::of(&[e.account.value]),
                    "positionChanged of {} is sent to {audience:?}",
                    e.account
                );
                (
                    "positionChanged",
                    vec![
                        s(e.account),
                        json!(e.market),
                        s(e.heldBase),
                        s(e.heldQuote),
                        s(e.sharesBase),
                        s(e.sharesQuote),
                        json!(e.lendOrders),
                        s(e.dueBase),
                        s(e.dueQuote),
                    ],
                )
            }
            ui::QUEUE_CHANGED => {
                let e: ui::QueueChanged = psio::from_pssz(data).unwrap();
                let wide = crate::rules::queue::wide;
                (
                    "queueChanged",
                    vec![
                        json!(e.market),
                        json!(e.generation),
                        s(e.QR),
                        s(e.QS),
                        s(wide(&e.accBase)),
                        s(wide(&e.accQuote)),
                        s(e.retired),
                        json!(e.paidAt),
                        json!(e.open),
                    ],
                )
            }
            ui::EXIT_CHANGED => {
                let e: ui::ExitChanged = psio::from_pssz(data).unwrap();
                // A PERSONAL event goes to its account only.
                assert_eq!(
                    audience,
                    event_wire::Audience::of(&[e.account.value]),
                    "exitChanged of {} is sent to {audience:?}",
                    e.account
                );
                let wide = crate::rules::queue::wide;
                (
                    "exitChanged",
                    vec![
                        s(e.account),
                        json!(e.market),
                        json!(e.generation),
                        s(e.stake),
                        s(wide(&e.acc0Base)),
                        s(wide(&e.acc0Quote)),
                        s(e.takenBase),
                        s(e.takenQuote),
                        s(e.owedBase),
                        s(e.owedQuote),
                        s(e.sharesIn),
                        s(e.burnt),
                    ],
                )
            }
            ui::PARAMS_CHANGED => {
                let e: ui::ParamsChanged = psio::from_pssz(data).unwrap();
                (
                    "paramsChanged",
                    vec![json!(e.market), serde_json::to_value(e.params).unwrap()],
                )
            }
            ui::OPEN_CHANGED => {
                let e: ui::OpenChanged = psio::from_pssz(data).unwrap();
                (
                    "openChanged",
                    vec![json!(e.open), json!(e.built), json!(e.borrowSince)],
                )
            }
            ui::DEBT_CHANGED => {
                let e: ui::DebtChanged = psio::from_pssz(data).unwrap();
                assert_eq!(
                    audience,
                    event_wire::Audience::Public,
                    "debtChanged names no account and is public"
                );
                (
                    "debtChanged",
                    vec![
                        json!(e.market),
                        json!(e.token),
                        s(e.debt),
                        s(e.shares),
                        json!(e.ratePpm),
                        json!(e.stepped),
                        json!(e.noticeUntil),
                        s(e.acc),
                        s(e.lendIn),
                        s(e.owed),
                        json!(e.earnM),
                        json!(e.earnX),
                        s(e.weakC),
                        s(e.weakS),
                        json!(e.time),
                        s(e.due),
                    ],
                )
            }
            ui::COVERED => {
                let e: ui::Covered = psio::from_pssz(data).unwrap();
                assert_eq!(
                    audience,
                    event_wire::Audience::Public,
                    "covered names no account and is public"
                );
                (
                    "covered",
                    vec![
                        json!(e.market),
                        json!(e.token),
                        s(e.sold),
                        s(e.raised),
                        s(e.penalty),
                        json!(e.time),
                    ],
                )
            }
            ui::COVERS_FIRST => {
                let e: ui::CoversFirst = psio::from_pssz(data).unwrap();
                // A PERSONAL event goes to its account only.
                assert_eq!(
                    audience,
                    event_wire::Audience::of(&[e.account.value]),
                    "coversFirst of {} is sent to {audience:?}",
                    e.account
                );
                (
                    "coversFirst",
                    vec![
                        s(e.account),
                        json!(e.market),
                        json!(e.action),
                        json!(e.token),
                        s(e.amount),
                        s(e.order),
                    ],
                )
            }
            ui::LEND_CHANGED => {
                let e: ui::LendChanged = psio::from_pssz(data).unwrap();
                assert_eq!(
                    audience,
                    event_wire::Audience::Public,
                    "lendChanged names no account and is public"
                );
                (
                    "lendChanged",
                    vec![
                        json!(e.market),
                        json!(e.side),
                        json!(e.m),
                        json!(e.x),
                        json!(e.generation),
                        s(e.SL),
                        s(e.SN),
                        s(e.gacc),
                        s(e.snapA),
                    ],
                )
            }
            ui::LEND_ORDER_CHANGED => {
                let e: ui::LendOrderChanged = psio::from_pssz(data).unwrap();
                // A PERSONAL event goes to its account only.
                assert_eq!(
                    audience,
                    event_wire::Audience::of(&[e.account.value]),
                    "lendOrderChanged of {} is sent to {audience:?}",
                    e.account
                );
                (
                    "lendOrderChanged",
                    vec![
                        s(e.account),
                        s(e.order),
                        s(e.sl),
                        s(e.gacc0),
                        s(e.ifix),
                        s(e.itaken),
                        json!(e.noticeEnds),
                    ],
                )
            }
            ui::COVER_SHORT => {
                let e: ui::CoverShort = psio::from_pssz(data).unwrap();
                (
                    "coverShort",
                    vec![json!(e.market), json!(e.token), s(e.short), json!(e.time)],
                )
            }
            other => panic!("ex sent an event {other} the tests do not know"),
        };
        out.push((e.blockNum, index, json!({ "name": name, "fields": fields })));
    }
    out
}
