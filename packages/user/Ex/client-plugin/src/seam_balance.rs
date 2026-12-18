//! THE STAGE 1 BALANCE SEAM, whole: `ex`'s own `balanceChanged` event
//! (live.md G1) and the `ex.report(token)` the plugin appends to a deposit
//! and a withdrawal so that every device of the person hears the new
//! balance (live.md G2).
//!
//! DELETABLE AS ONE MODULE: when Tokens publishes a live `heldBy` for the
//! calling app, the spot balances come from there; this file goes, with the
//! one line of `wire::event` that calls [`event`] and the two calls of
//! [`report`] in the deposit and the withdrawal.

use crate::picture::Ev;
use crate::wire::BalanceChanged;

/// The service's method the plugin appends.
pub const REPORT: &str = "report";

/// Event 5, decoded.
pub fn event(data: &[u8]) -> Option<Ev> {
    let e = psio::from_pssz::<BalanceChanged>(data).ok()?;
    Some(Ev::BalanceChanged { account: e.account.to_string(), token: e.token, amount: e.amount })
}

/// `ex.report(token)`: its method's name and its packed arguments.
pub fn report(token: u32) -> (&'static str, Vec<u8>) {
    (REPORT, psio::to_pssz(&(token,)))
}
