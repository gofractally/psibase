//! THE BALANCE SEAM AFTER STAGE 1, NOT WIRED YET: the person's exchange
//! balances from the wallet plugin's live `heldBy(tokens)` (Tokens' draft
//! branch claude/tokens-wallet-live: the rows whose trustee is the calling
//! app and whose beneficiary is the signed-in person, answered again when
//! a row is opened, changed or removed).
//!
//! THE SAME INTERNAL INTERFACE as the stage 1 seam (`seam_balance`): what
//! comes out is `Ev::BalanceChanged`, folded by `Mine::apply` exactly as
//! event 5 is. Exactly ONE of the two is wired; today `seam_balance`.
//!
//! AT THE SWITCH (when that branch is merged): `seam_balance.rs` goes, with
//! `ex.report(token)` appended to the deposit and the withdrawal, event 5
//! (`balanceChanged`) in `wire::event`, and `spot { token amount }` in the
//! person's subscription; the plugin opens ONE live query on the wallet's
//! plugin (`live::watch`, `heldBy` of the tokens of the markets held, at
//! most 100) and hands every answer to [`events`]. Nothing else changes:
//! `tests/seam.rs` holds both seams to the same picture.

use crate::picture::Ev;
use serde::Deserialize;

/// The exchange's own number for the exchange balance (the address's kind).
pub const SPOT_KIND: u32 = ex_client_api::SPOT_KIND as u32;

/// One row of `heldBy`, with the schema's names.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldByRow {
    pub token_id: u32,
    pub kind: u32,
    pub tag: u64,
    /// Decimal text with the token's places.
    pub amount: String,
    pub terms: u32,
    pub frozen: bool,
    /// The seq of the last transfer that changed the row, as far as the
    /// wallet's plugin was told since it started; none: not known.
    pub changed: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HeldBy {
    pub rows: Vec<HeldByRow>,
    pub more: bool,
}

/// The answer as JSON (what the mock gives; the wired plugin reads the
/// prepared query's own types into the same rows).
pub fn read(json: &[u8]) -> Result<HeldBy, String> {
    serde_json::from_slice(json).map_err(|e| e.to_string())
}

/// Decimal text as atoms: every digit, the point dropped. None: no amount.
pub fn atoms(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| *c != '.').collect();
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && text.matches('.').count() <= 1).then(|| digits.parse().ok()).flatten()
}

/// One answer of `heldBy(asked)` as the balance changes it stands for: for
/// EACH token asked, the exchange balance row (kind [`SPOT_KIND`], tag 0);
/// a token with no such row holds nothing (the row was removed, or never
/// opened). Rows of another kind or tag are not the exchange balance.
pub fn events(user: &str, asked: &[u32], answer: &HeldBy) -> Vec<Ev> {
    asked
        .iter()
        .map(|token| {
            let row = answer.rows.iter().find(|r| r.token_id == *token && r.kind == SPOT_KIND && r.tag == 0);
            Ev::BalanceChanged { account: user.to_string(), token: *token, amount: row.and_then(|r| atoms(&r.amount)).unwrap_or(0) }
        })
        .collect()
}

/// Where the history walk may start for a row: the seq of the last
/// transfer that changed it, where the wallet's plugin knows one. None:
/// NOT known (no transfer since it started): walk from the pair chain's
/// head, as on a cold cache; never from a guess.
pub fn walk_from(row: &HeldByRow) -> Option<u64> {
    row.changed
}
