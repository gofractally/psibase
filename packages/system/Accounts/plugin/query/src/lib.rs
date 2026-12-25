use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;

use bindings::exports::accounts::query::api::{Account, Guest as API};
use bindings::host::http::api as Server;
use bindings::host::types::types::Error;
use psibase::plugin_error;
use psibase::AccountNumber;
use rand::prelude::*;
use serde::Deserialize;

plugin_error! {
    pub ErrorType
    InvalidAccountName(msg: String) => "Invalid account name: {msg}",
    QueryError(msg: String) => "Graphql query error: {msg}",
    MaxGenerationAttemptsExceeded() => "Max generation attempts exceeded",
    InvalidPrefix() => "Prefix must be a-z, 1 - 9 chars in length",
}

struct AccountsQuery;

#[derive(Deserialize, Debug)]
struct ResponseRoot {
    data: Data,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
struct Data {
    getAccount: Option<QueryAccount>,
}

// Query fields carry the registered names. Converting these to numeric
// IDs and formatting them again would discard hash-backed spellings.
#[derive(Deserialize, Debug)]
#[allow(non_snake_case)]
struct QueryAccount {
    accountNum: String,
    authService: String,
    #[serde(deserialize_with = "read_sequence")]
    authSequence: u64,
    txSequence: u32,
}

fn read_sequence<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Sequence {
        Text(String),
        Number(u64),
    }
    match Sequence::deserialize(d)? {
        Sequence::Text(text) => text.parse().map_err(serde::de::Error::custom),
        Sequence::Number(n) => Ok(n),
    }
}

fn lookup_account(name: String) -> Result<Option<Account>, Error> {
    Ok(lookup_row(name)?.map(|acct_val| Account {
        account_num: acct_val.accountNum,
        auth_service: acct_val.authService,
        auth_sequence: acct_val.authSequence,
    }))
}

fn lookup_row(name: String) -> Result<Option<QueryAccount>, Error> {
    AccountNumber::from_exact(&name)
        .map_err(|err| ErrorType::InvalidAccountName(err.to_string()))?;

    let query = format!(
        "query {{ getAccount(accountName: \"{}\") {{ accountNum, authService, authSequence, txSequence }} }}",
        name
    );

    let response_str =
        Server::post_graphql_get_json(&query).map_err(|e| ErrorType::QueryError(e.message))?;
    let response_root = serde_json::from_str::<ResponseRoot>(&response_str)
        .map_err(|e| ErrorType::QueryError(e.to_string()))?;

    Ok(response_root.data.getAccount)
}

fn generate_account(prefix: Option<String>) -> Result<String, Error> {
    let mut rng = rand::rng();

    const MAX_TRIES: u16 = 1000;
    const LENGTH: u8 = 10;

    let first_chars: &[char] = &(b'a'..=b'z').map(|b| b as char).collect::<Vec<_>>();
    let allowed_chars: &[char] = &(b'a'..=b'z')
        .chain(b'0'..=b'9')
        .map(|b| b as char)
        .collect::<Vec<_>>();

    let starting_string = prefix.unwrap_or_default();

    let starts_with_x = starting_string.starts_with("x-");
    let is_invalid_length = starting_string.len() > 9;
    let is_valid_chars = starting_string.chars().enumerate().all(|(index, char)| {
        if index == 0 {
            first_chars.contains(&char)
        } else {
            allowed_chars.contains(&char) || char == '-'
        }
    });
    if is_invalid_length || !is_valid_chars || starts_with_x {
        return Err(ErrorType::InvalidPrefix().into());
    }

    for _ in 0..MAX_TRIES {
        let mut account = starting_string.clone();
        if account.is_empty() {
            account.push(*first_chars.choose(&mut rng).unwrap());
        }
        let remaining_chars = LENGTH - account.len() as u8;

        for _ in 0..remaining_chars {
            account.push(*allowed_chars.choose(&mut rng).unwrap());
        }

        if let Ok(None) = lookup_account(account.clone()) {
            return Ok(account);
        }
    }
    Err(ErrorType::MaxGenerationAttemptsExceeded().into())
}

impl API for AccountsQuery {
    fn get_account(name: String) -> Result<Option<Account>, Error> {
        lookup_account(name)
    }

    fn get_tx_sequence(name: String) -> Result<Option<u32>, Error> {
        Ok(lookup_row(name)?.map(|row| row.txSequence))
    }

    fn gen_rand_account(prefix: Option<String>) -> Result<String, Error> {
        generate_account(prefix)
    }
}

bindings::export!(AccountsQuery with_types_in bindings);
