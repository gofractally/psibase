//! WHAT THE PERSON HOLDS AT PSI: the wallet plugin's live `heldBy(tokens)`
//! (the rows whose trustee is the app that asks and whose beneficiary is
//! the signed-in person, answered again when a row is opened, changed or
//! removed). Psi says no balance of its own: the token service keeps
//! them, and no event of `psi` carries one.
//!
//! HOW MUCH PSI THERE IS: the wallet plugin's live `tokens(ids)` (a
//! token's public details, of which this reads how much was issued and
//! how much retired; answered again when the wallet hears of a change).
//! The token service keeps those totals too, and tells them to its own
//! plugin: psi follows no events but its own.
//!
//! Each query is prepared when this crate is built, against the schema
//! the wallet's plugin publishes (`tokens-client-api`'s `schema.bin`): a
//! wallet whose field is defined otherwise answers "other definitions",
//! and this plugin then says so, not a wrong figure. (As the exchange's
//! plugin reads its balances.)

use std::collections::BTreeMap;

psio_pql_macros::pql_query! {
    pub mod held_by,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount } more } }",
}

psio_pql_macros::pql_query! {
    pub mod token_totals,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($ids: [Int!]!) { tokens(ids: $ids) { id issued retired } }",
}

/// The most tokens one query names (the wallet's own limit).
pub const MAX_TOKENS: usize = tokens_client_api::live_schema::MAX_TOKENS;

/// The words for a wallet whose `heldBy` is not the one this was built against.
pub const OTHER_WALLET: &str =
    "the wallet's plugin is another version: what you hold at psi cannot be read";

/// The request for what the person holds at psi of `tokens` (at most [`MAX_TOKENS`]).
pub fn request(tokens: &[u32]) -> Result<Vec<u8>, String> {
    held_by::Variables {
        tokens: tokens.to_vec(),
    }
    .request()
    .map_err(str::to_string)
}

/// Decimal text as the token's smallest units: every digit, the point
/// dropped (the wallet writes an amount with all the token's places).
/// None: no amount.
pub fn units(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| *c != '.').collect();
    (!digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && text.matches('.').count() <= 1)
        .then(|| digits.parse().ok())
        .flatten()
}

/// One answer of the query. `Ok(None)`: the wallet has not read the rows
/// yet (it answers again when it has). `Ok(Some(rows))`: per token, what
/// is in the row the person holds at psi (kind [`crate::api::HELD_KIND`],
/// no tag) that EXISTS, one kept at nothing included; a token that is not
/// among them has no such row. `Err`: the field failed, in the wallet's words.
pub fn read(answer: &[u8]) -> Result<Option<BTreeMap<u32, u64>>, String> {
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
    let mut rows = BTreeMap::new();
    for row in held
        .rows
        .iter()
        .filter(|r| r.kind == crate::api::HELD_KIND && r.tag == 0)
    {
        rows.insert(
            row.token_id,
            units(&row.amount)
                .ok_or_else(|| format!("the wallet says no amount: {}", row.amount))?,
        );
    }
    Ok(Some(rows))
}

/// The words for a wallet whose `tokens` is not the one this was built against.
pub const OTHER_WALLET_TOTALS: &str =
    "the wallet's plugin is another version: how much psi there is cannot be read";

/// The request for how much of `token` was issued and retired.
pub fn totals_request(token: u32) -> Result<Vec<u8>, String> {
    token_totals::Variables { ids: vec![token] }
        .request()
        .map_err(str::to_string)
}

/// One answer of that query: how much of `token` was ever issued and how
/// much retired, in its smallest unit. `Err`: the field failed, in the
/// wallet's words (`not-signed-in`: it says a token's details to a
/// signed-in person only), or the wallet knows no such token.
pub fn totals_read(token: u32, answer: &[u8]) -> Result<(u64, u64), String> {
    let data = match token_totals::read(answer)
        .map_err(|_| "the wallet's answer could not be read".to_string())?
    {
        token_totals::Answer::Data { errors, .. } if !errors.is_empty() => {
            return Err(errors[0].message.clone())
        }
        token_totals::Answer::Data { data, .. } => data,
        token_totals::Answer::Refused(why) => return Err(why),
        token_totals::Answer::OtherDefinitions => return Err(OTHER_WALLET_TOTALS.to_string()),
    };
    let said = data
        .and_then(|d| d.tokens)
        .into_iter()
        .flatten()
        .flatten()
        .find(|t| t.id == token)
        .ok_or_else(|| format!("the wallet knows no token {token}"))?;
    let units =
        |text: &str| units(text).ok_or_else(|| format!("the wallet says no amount: {text}"));
    Ok((units(&said.issued)?, units(&said.retired)?))
}
