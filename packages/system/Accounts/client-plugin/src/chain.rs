//! What the plugin reads of the chain, in one place: the accounts service's
//! answer about the accounts a live query names. Nothing else in the
//! plugin, and nothing in a view, depends on what that answer looks like.
//!
//! THE QUESTION IS A PREPARED QUERY: compiled when this crate is built
//! (`pql_query!`), against the schema file the accounts service publishes
//! (`../schema.bin`). A query that no longer fits that schema does not
//! build. The names are the query's one parameter: the query is the same
//! bytes whichever accounts are asked about, and the names follow it in the
//! request. No text is sent and no text is read.

use psibase_client_plugin::{host, Error, Result};
use psio::graphql::prepared::Answer;

psio_pql_macros::pql_query! {
    mod named,
    schema = "../schema.bin",
    query = "query ($accountNames: [String!]!) { \
             getAccounts(accountNames: $accountNames) { authService } }",
}

/// What the accounts service said of the accounts it was asked about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// One entry for each name asked, in the order asked: the auth
    /// service's name as it is registered; none: no account has the name.
    pub auth_services: Vec<Option<String>>,
    /// The block the answer is as of (0: the node did not say).
    pub block: u32,
}

/// THE ONE MAKER OF THE REQUEST: the body of the `POST /pql` that asks the
/// accounts service about `accounts`, all of them in one request and in the
/// order given. It fails where the names do not fit one request.
pub fn request(accounts: &[String]) -> std::result::Result<Vec<u8>, String> {
    named::Variables {
        account_names: accounts.iter().map(|name| name.as_str().into()).collect(),
    }
    .request()
    .map_err(|why| format!("the accounts named do not fit one request: {why}"))
}

/// THE ONE READER OF THE ANSWER to [`request`]: one entry for each account
/// the service answered about, in its order: the auth service's name as it
/// is registered; none: no account has the name. A request the service
/// refused, a field it could not answer, other definitions than this plugin
/// is built for and bytes that are no answer each fail, in words: none of
/// them is ever read as "no account has the name".
pub fn read(answer: &[u8]) -> std::result::Result<Vec<Option<String>>, String> {
    let data = match named::read(answer)
        .map_err(|why| format!("the accounts service's answer is no answer: {why}"))?
    {
        Answer::Data { errors, .. } if !errors.is_empty() => {
            return Err(format!(
                "the accounts service could not answer {}: {}",
                named::path(&errors[0]),
                errors[0].message
            ))
        }
        Answer::Data { data, .. } => data.ok_or("the accounts service's answer has no data")?,
        Answer::Refused(why) => {
            return Err(format!("the accounts service refused the request: {why}"))
        }
        Answer::OtherDefinitions => {
            return Err(
                "the accounts service's schema is not the one this plugin was built for"
                    .to_string(),
            )
        }
    };
    data.get_accounts
        .into_iter()
        .map(|account| match account {
            None => Ok(None),
            Some(account) => String::try_from(account.auth_service)
                .map(Some)
                .map_err(|_| {
                    "the accounts service named an auth service in bytes that are no text"
                        .to_string()
                }),
        })
        .collect()
}

/// WHOM EACH ACCOUNT NAMED HAS ITS SIGNING DONE BY, read from the accounts
/// service in ONE request for all the names. It fails where the node could
/// not be read, or answered what is no answer to this: a failure is never
/// an entry that says "no account has the name".
pub async fn auth_services(accounts: &[String]) -> Result<Said> {
    let body = request(accounts).map_err(Error::new)?;
    let got = host::proxy().read(host::Query::pql(body)).await?;
    Ok(Said {
        auth_services: read(&got.body).map_err(Error::new)?,
        block: got.block.map_or(0, |block| block.number),
    })
}
