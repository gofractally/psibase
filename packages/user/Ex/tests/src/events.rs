//! `ex`'s UI events of the block, as the vectors write them: a name and
//! the fields in the order of `actions.md` section 5.

use crate::ui;
use psibase::Chain;
use serde_json::{json, Value};

fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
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
            _ => continue,
        };
        out.push(json!({ "name": name, "fields": fields }));
    }
    out
}
