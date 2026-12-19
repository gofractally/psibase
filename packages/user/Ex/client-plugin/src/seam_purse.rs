//! WHAT IS IN THE PERSON'S WALLET ("In wallet"): the wallet plugin's live
//! `userBalances(tokens)` (the person's own balance of each token, for
//! another app's plugin under the read grant the person gave that app;
//! answered again by the wallet whenever its own tables say another
//! figure, and by itself when the grant is given). The ONE source of the
//! figure: no call reads it, at no moment of this plugin's choosing. A
//! figure read by a call is as of whenever the call happened to arrive,
//! which may be before the wallet heard the block that moved it; and
//! nothing then says it again.
//!
//! The query is prepared when this crate is built, against the schema the
//! wallet's plugin publishes (`tokens-client-api`'s `schema.bin`): a
//! wallet whose `userBalances` is defined otherwise answers "other
//! definitions", and this plugin then says so, not a wrong figure.

use std::collections::BTreeMap;

psio_pql_macros::pql_query! {
    pub mod user_balances,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($tokens: [Int!]!) { userBalances(tokens: $tokens) { units } }",
}

/// The most tokens one query names (the wallet's own limit).
pub const MAX_TOKENS: usize = tokens_client_api::live_schema::MAX_TOKENS;

/// The request for the person's own balances of `tokens` (at most [`MAX_TOKENS`]).
pub fn request(tokens: &[u32]) -> Result<Vec<u8>, String> {
    user_balances::Variables {
        tokens: tokens.to_vec(),
    }
    .request()
    .map_err(str::to_string)
}

/// One answer of the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// The wallet has not read them yet: it answers again when it has.
    NotYet,
    /// The person has not let this app read their balances (the wallet's
    /// `not-granted`). A query asks the person nothing; the wallet answers
    /// this one again, by itself, when they let it.
    NotGranted,
    /// By token asked: what the person's own balance holds, in atoms (0
    /// where they have no record of it). A number that is no token's is
    /// not among them.
    Figures(BTreeMap<u32, u64>),
}

/// One answer of the query that asked about `asked`, in that order. `Err`:
/// the field failed otherwise, in the wallet's words; or the answer is not
/// one of the tokens asked.
pub fn read(asked: &[u32], answer: &[u8]) -> Result<Said, String> {
    let data = match user_balances::read(answer)
        .map_err(|_| "the wallet's answer could not be read".to_string())?
    {
        user_balances::Answer::Data { errors, .. } if !errors.is_empty() => {
            let why = &errors[0].message;
            return if why.starts_with(tokens_client_api::read::NOT_GRANTED) {
                Ok(Said::NotGranted)
            } else {
                Err(why.clone())
            };
        }
        user_balances::Answer::Data { data, .. } => data,
        user_balances::Answer::Refused(why) => return Err(why),
        user_balances::Answer::OtherDefinitions => {
            return Err(crate::seam_held::OTHER_WALLET.to_string())
        }
    };
    // (Null twice over: a field that may fail, of a value that may not be there yet.)
    let Some(said) = data.and_then(|d| d.user_balances).flatten() else {
        return Ok(Said::NotYet);
    };
    if said.len() != asked.len() {
        return Err("the wallet said the balances of other tokens than were asked".to_string());
    }
    Ok(Said::Figures(
        asked
            .iter()
            .zip(said)
            .filter_map(|(token, one)| one.map(|one| (*token, one.units)))
            .collect(),
    ))
}
