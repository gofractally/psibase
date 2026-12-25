//! THE PERSON'S EXCHANGE BALANCES: the wallet plugin's live `heldBy(tokens)`
//! (the rows whose trustee is the app that asks and whose beneficiary is
//! the signed-in person, answered again when a row is opened, changed or
//! removed). The exchange says no balance of its own: no action reports
//! one and no event of `ex` is the page's source of one. The person's
//! MARGIN ACCOUNTS are rows of the same custody (kind `MARGIN_KIND`, the
//! tag the market) and come in the same answer: one source for every
//! balance shown.
//!
//! The query is prepared when this crate is built, against the schema the
//! wallet's plugin publishes (`tokens-client-api`'s `schema.bin`): a
//! wallet whose `heldBy` is defined otherwise answers "other definitions",
//! and this plugin then says so, not a wrong figure.

use std::collections::BTreeMap;

psio_pql_macros::pql_query! {
    pub mod held_by,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount } more } }",
}

/// The most tokens one query names (the wallet's own limit).
pub const MAX_TOKENS: usize = tokens_client_api::live_schema::MAX_TOKENS;

/// The words for a wallet whose `heldBy` is not the one this was built against.
pub const OTHER_WALLET: &str =
    "the wallet's plugin is another version: the balances cannot be read";

/// The request for the exchange balances of `tokens` (at most [`MAX_TOKENS`]).
pub fn request(tokens: &[u32]) -> Result<Vec<u8>, String> {
    held_by::Variables {
        tokens: tokens.to_vec(),
    }
    .request()
    .map_err(str::to_string)
}

/// Decimal text as atoms: every digit, the point dropped. None: no amount.
pub fn atoms(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| *c != '.').collect();
    (!digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && text.matches('.').count() <= 1)
        .then(|| digits.parse().ok())
        .flatten()
}

/// The person's rows at the exchange, of the tokens asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    /// By token: the exchange balance.
    pub spot: BTreeMap<u32, u64>,
    /// By (market, token): the margin account of the market.
    pub margin: BTreeMap<(u32, u32), u64>,
}

/// One answer of the query. `Ok(None)`: the wallet has not read the rows
/// yet (it answers again when it has). `Ok(Some(rows))`: per token, the
/// exchange balance row (kind `SPOT_KIND`, tag 0) that EXISTS, one kept at
/// zero included; a token that is not among them has no such row; and per
/// market and token, the margin account's row (kind `MARGIN_KIND`, the tag
/// the market). Rows of another kind are neither. `Err`: the field failed,
/// in the wallet's words.
pub fn read(answer: &[u8]) -> Result<Option<Rows>, String> {
    let data = match held_by::read(answer)
        .map_err(|_| "the wallet's answer could not be read".to_string())?
    {
        held_by::Answer::Data { errors, .. } if !errors.is_empty() => {
            return Err(errors[0].message.clone())
        }
        held_by::Answer::Data { data, .. } => data,
        held_by::Answer::Refused(why) => return Err(why),
        held_by::Answer::OtherDefinitions => return Err(OTHER_WALLET.to_string()),
    };
    // (Null twice over: a field that may fail, of a value that may not be there yet.)
    let Some(held) = data.and_then(|d| d.held_by).flatten() else {
        return Ok(None);
    };
    let mut rows = Rows::default();
    for row in &held.rows {
        let amount = || {
            atoms(&row.amount).ok_or_else(|| format!("the wallet says no amount: {}", row.amount))
        };
        if row.kind == ex_client_api::SPOT_KIND && row.tag == 0 {
            rows.spot.insert(row.token_id, amount()?);
        } else if row.kind == ex_client_api::MARGIN_KIND {
            if let Ok(market) = u32::try_from(row.tag) {
                rows.margin.insert((market, row.token_id), amount()?);
            }
        }
    }
    Ok(Some(rows))
}
