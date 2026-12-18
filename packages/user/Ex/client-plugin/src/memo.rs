//! THE ONE PLACE that reads the memo and the data of a transfer between the
//! person and `ex` (tokens-contract.md M; STAGES.md B27: memo text and data
//! layout are one seam). Today: a constant plain memo and one keyed pjson
//! object, given as text by `ex+1`. If `memo-format.md` (a short template
//! and a positional tuple) is agreed, only this file changes.

use crate::wire::JTransfer;
use ex_client_api::live::{Entry, Price, BUY, SELL};
use ex_client_api::SPOT_KIND;
use serde_json::Value;

pub mod what {
    pub const DEPOSIT: &str = "DEPOSIT";
    pub const WITHDRAW: &str = "WITHDRAW";
    pub const PLACE: &str = "PLACE";
    pub const FILL: &str = "FILL";
    pub const PAY: &str = "PAY";
    pub const FEE: &str = "FEE";
    pub const CLAIM: &str = "CLAIM";
    pub const CANCEL: &str = "CANCEL";
    pub const ENTER: &str = "ENTER";
    pub const EXIT: &str = "EXIT";
    pub const OTHER: &str = "OTHER";
}

/// An integer of the data: a number or its decimal digits.
fn int(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn signed(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// One transfer as the history shows it. `user`: the person; `ex`: the
/// exchange's account. `is_final` is the reader's to say.
pub fn decode(t: &JTransfer, user: &str, ex: &str) -> Entry {
    let incoming = t.to.trustee == ex && t.to.beneficiary == user && t.to.kind == SPOT_KIND && !(t.from.trustee == user && t.from.beneficiary == user);
    let mut entry = Entry { seq: t.seq, time: t.time, token: t.token_id, amount: t.amount, memo: t.memo.clone(), what: what::OTHER.into(), ..Entry::default() };
    entry.incoming = incoming || (t.to.beneficiary == user && t.to.kind == SPOT_KIND);
    let data: Option<Value> = (!t.data.is_empty()).then(|| serde_json::from_str(&t.data).ok()).flatten();
    let Some(data) = data.as_ref().and_then(Value::as_object).filter(|d| int(d.get("v")) == Some(1)) else {
        // A person's own deposit and withdrawal carry no data.
        let own = |a: &crate::wire::JAddress| a.trustee == user && a.beneficiary == user;
        let spot = |a: &crate::wire::JAddress| a.trustee == ex && a.beneficiary == user && a.kind == SPOT_KIND;
        if t.data.is_empty() && spot(&t.to) && !spot(&t.from) {
            entry.what = what::DEPOSIT.into();
        } else if t.data.is_empty() && spot(&t.from) && own(&t.to) {
            entry.what = what::WITHDRAW.into();
        }
        return entry;
    };
    entry.what = match data.get("w").and_then(Value::as_str) {
        Some("place") => what::PLACE,
        Some("fill") => what::FILL,
        Some("pay") => what::PAY,
        Some("claim") => what::CLAIM,
        Some("cancel") => what::CANCEL,
        Some("enter") => what::ENTER,
        Some("exit") => what::EXIT,
        _ => what::OTHER,
    }
    .into();
    entry.market = int(data.get("mk")).map(|m| m as u32);
    entry.side = int(data.get("s")).map(|s| if s == 0 { BUY } else { SELL }.to_string());
    if let (Some(m), Some(x)) = (int(data.get("m")), signed(data.get("x"))) {
        entry.price = Some(Price { m: m as u32, x: x as i32 });
    }
    entry.order = int(data.get("o")).filter(|o| *o != 0);
    entry.base = int(data.get("b"));
    entry.quote = int(data.get("q"));
    entry.fee = int(data.get("f"));
    entry
}
