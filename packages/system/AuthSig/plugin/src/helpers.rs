use crate::bindings::host::client::api as Client;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types as CommonTypes;
use crate::bindings::host::types::types::Pem;
use crate::errors::ErrorType::*;
use crate::types::{AccWithKeyResponse, OptionalResponse, Status, StatusKey};

/// The account's sign-in key as its record holds it: the key and, WITH it,
/// the id of the code that checks its signatures. This is what a claim for
/// the account is made of (doc/consensus/claims-build.md, 3.4, the first
/// row): the id is the record's, read with the key, and is never worked out
/// from the key's type, from a checker account's name or from the code
/// that account holds now.
///
/// It goes through the one read of the record (`read_records`). Until that
/// read is written this answers its plain error, and no claim is made:
/// nothing signs under a guessed id.
pub fn sign_in_key(account_name: &str) -> Result<StatusKey, CommonTypes::Error> {
    read_records(Asked::Account(account_name))?
        .pop()
        .map(|record| record.active)
        .ok_or_else(|| KeyNotFound(account_name).into())
}

/// The account's sign-in key alone, where nothing of its checker is used.
pub fn get_pubkey(account_name: &str) -> Result<Pem, CommonTypes::Error> {
    find_pubkey(account_name)?.ok_or_else(|| KeyNotFound(account_name).into())
}

pub fn find_pubkey(account_name: &str) -> Result<Option<Pem>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    // The key alone: nothing of its checker is read where none is used.
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key }} }} }}",
        name
    ))?;

    let response = serde_json::from_str::<OptionalResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(response.data.account.map(|record| record.active.key))
}

pub fn get_accounts_with_key(public_key: &str) -> Result<Vec<String>, CommonTypes::Error> {
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ accWithKey(pubkeyPem: {}, first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ account }} }} }} }}",
            serde_json::to_string(public_key).unwrap(),
            serde_json::to_string(&after).unwrap(),
        ))?;

        let response = serde_json::from_str::<AccWithKeyResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response.data.accWithKey;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node.account));

        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

/// Which records are asked for: the three questions of auth-sig's own page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked<'a> {
    /// The record of one account (`account`); none: it is not a
    /// key-controlled account.
    Account(&'a str),
    /// Every account whose recovery partner this is (`accountsByPartner`).
    PartnerOf(&'a str),
    /// Those of them that wait for the partner (`requestsForPartner`).
    WaitingOn(&'a str),
}

/// THE ONE READ OF ACCOUNTS' RECORDS, as plain members: each key with its
/// checker as the 8 bytes of its code's id.
///
/// NOT BUILT. What is asked is the key service's query side, `auth-sig+1`.
/// The package (`AuthSigService`, the root CMakeLists.txt) takes the service
/// `auth-sig` from its Rust build (`../../service-rs`) and the query side
/// from the one build there is of it, written in C++ (`../../src/
/// RAuthSig.cpp`). By that file, as it is in this tree (read, not run
/// here): every key is answered with `checker`, the 8 bytes of the id
/// stored with it, at both of its doors (a compiled query, `POST /pql`,
/// answered in bytes; and GraphQL text); and the member `verifier` is gone
/// from the query, so a reader that asks it is refused (no such field).
///
/// The body of this function waits for the two files a compiled query is
/// prepared against and held to: `packages/system/AuthSig/schema.bin`
/// (not in the tree yet) and the request and answer bytes of
/// `packages/system/AuthSig/test/vectors/record-pql.json` (the file is in
/// the tree with its cases; the bytes are written by the query service's
/// own test, which has not run). Until it is written nothing is asked: not
/// `verifier` (a checker is not read as an account's name), and not
/// `checker` by the text door. What the read must keep when it is written:
/// the two lists are answered to the partner's own session alone and are
/// read whole, page after page; and a key whose stored id is 8 zero bytes
/// is refused in words (they name no code), as the reader of the node's
/// list of checkers refuses such an entry.
pub fn read_records(asked: Asked<'_>) -> Result<Vec<Status>, CommonTypes::Error> {
    let (Asked::Account(name) | Asked::PartnerOf(name) | Asked::WaitingOn(name)) = asked;
    psibase::AccountNumber::from_exact(name).map_err(|_| InvalidAccountName(name))?;
    Err(RecordNotRead("this build cannot ask the account service for it yet").into())
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`):
/// which checker account holds which code now. The answer's bytes have one
/// reader, the library's (`psibase::Checkers::of_bytes`): it is called
/// here, and nothing else in this plugin reads them. An answer it refuses
/// is no list: no name is then shown for any key.
pub fn current_checkers() -> Result<psibase::Checkers, CommonTypes::Error> {
    let answer = Server::get_bytes("/common/checkers")?;
    psibase::Checkers::of_bytes(&answer).map_err(|why| CheckersNotRead(why.to_string()).into())
}

pub fn from_transact() -> bool {
    Client::get_sender() == psibase::services::transact::SERVICE.to_string()
}
