//! Asking the query service `ex+1`, as a page does: GraphQL text POSTed
//! to `ex`'s host, with the session of `user` or with none.

use super::bench::EX;
use psibase::*;
use serde_json::Value;

/// A query as `user` (nobody, for `None`): the answer's `data`, or the
/// first error's text.
pub fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> Result<Value, String> {
    let answer: Value = match user {
        Some(user) => {
            let token = chain
                .login(user, EX)
                .map_err(|e| format!("login of {user}: {e}"))?;
            chain.graphql_auth(EX, query, &token)
        }
        None => chain.graphql(EX, query),
    }
    .map_err(|e| e.to_string())?;
    if let Some(errors) = answer
        .get("errors")
        .and_then(|e| e.as_array())
        .filter(|e| !e.is_empty())
    {
        return Err(errors[0]["message"]
            .as_str()
            .unwrap_or("an error without a message")
            .to_string());
    }
    Ok(answer["data"].clone())
}

/// The account a query's personal root names: `me(user: "bob")`.
pub fn user_of(query: &str) -> Option<AccountNumber> {
    let rest = query.split_once("me(user:")?.1;
    let name = rest.split('"').nth(1)?;
    name.parse().ok()
}
