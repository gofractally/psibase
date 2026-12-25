//! THE ONE PLACE that reads the memo and the data of a transfer between the
//! person and `ex` (tokens-contract.md M; STAGES.md B27: memo text and data
//! layout are one seam). Today: a constant plain memo and one keyed pjson
//! object, given as text by `ex+1`. If `memo-format.md` (a short template
//! and a positional tuple) is agreed, only this file changes.

use crate::history::Walked;
use crate::wire::JTransfer;
use ex_client_api::live::Entry;
use ex_client_api::SPOT_KIND;

/// The kinds of line of the history (`Entry.what`). DEPOSIT and WITHDRAW
/// are read here, from the person's transfers; FILL (a trade the person
/// made as the taker), PAYOUT (proceeds of their orders paid to them),
/// ENTER and EXIT (a pool entered and left), BORROW (a margin order that
/// borrowed at its posting and did not trade) and MOVE (funds moved into
/// or out of a margin account) are the exchange's own lines of the person
/// (`history::entry`).
pub mod what {
    pub const DEPOSIT: &str = "DEPOSIT";
    pub const WITHDRAW: &str = "WITHDRAW";
    pub const FILL: &str = "FILL";
    pub const PAYOUT: &str = "PAYOUT";
    pub const ENTER: &str = "ENTER";
    pub const EXIT: &str = "EXIT";
    pub const BORROW: &str = "BORROW";
    pub const MOVE: &str = "MOVE";
    pub const FORCED_COVER: &str = "FORCED_COVER";
}

/// One transfer between the person and `ex`, as the history walks it: its
/// seq and time, and THE LINE IT IS where it is the person's own deposit
/// (into their row at the exchange, from anywhere else) or withdrawal
/// (from that row to their own balance): those carry no data. Every other
/// transfer (a leg of a trade, of a claim, of a cancel, of the pool) is
/// walked past: its line, where it has one, is the exchange's own
/// (`me.history`), and nothing is put together from legs. `user`: the
/// person; `ex`: the exchange's account; both as NUMBERS, as the
/// transfer's addresses hold their accounts. `is_final` is the reader's
/// to say.
pub fn decode(t: &JTransfer, user: u64, ex: u64) -> Walked {
    let own = |a: &crate::wire::JAddress| a.trustee == user && a.beneficiary == user;
    let spot =
        |a: &crate::wire::JAddress| a.trustee == ex && a.beneficiary == user && a.kind == SPOT_KIND;
    let what = if !t.data.is_empty() {
        None
    } else if spot(&t.to) && !spot(&t.from) {
        Some(what::DEPOSIT)
    } else if spot(&t.from) && own(&t.to) {
        Some(what::WITHDRAW)
    } else {
        None
    };
    Walked {
        seq: t.seq,
        time: t.time,
        line: what.map(|what| Entry {
            seq: t.seq,
            time: t.time,
            token: t.token_id,
            amount: t.amount,
            memo: t.memo.clone(),
            what: what.into(),
            incoming: what == what::DEPOSIT,
            ..Entry::default()
        }),
    }
}
