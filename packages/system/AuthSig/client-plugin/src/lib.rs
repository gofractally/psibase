//! auth-sig's client plugin: the reads of the account page, for a terminal
//! and (next) for the web page. See the interface crate for what it is.
//!
//! THREE PARTS, AND ONLY THE FIRST ASKS THE KEY SERVICE:
//!
//! - THE ONE READ ([`read_records`]): the records the key service answers,
//!   each as plain members ([`Record`]). A key's checker is there as its 8
//!   bytes.
//! - THE ONE READ OF THE NODE'S LIST OF CHECKERS ([`current_checkers`]):
//!   which account holds which checker's code now.
//! - EVERYTHING ELSE works on those two answers and asks nothing: what a
//!   screen is told of a record ([`status_about`], [`status_of`]), and the
//!   name a key's checker is shown under ([`checker_account`]).
//!
//! A KEY'S CHECKER IS AN ID: the first 8 bytes of the hash of the code that
//! checks the key's signatures (doc/consensus/claims-build.md, 3.3 and
//! 3.4). It is read, held and handed on as those 8 bytes. An id is no
//! account's number and is never written as a name. What a person is SHOWN
//! is the account that holds that code now, where one of the chain's
//! checker accounts does: a name for showing, looked up by the id.

pub use auth_sig_client_api as api;

use api::{ApiHandler, KeyInfo, Pending, Status};
use psibase_client_plugin::{host, kind, AccountNumber, Error, Result};

struct AuthSig;

/// What an account name may be: checked before anything is asked about it.
pub fn is_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 24
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn bad(what: &str) -> Error {
    Error::new(format!("the account service's answer: {what}"))
}

// ------------------------------------------------------ the plain record

/// A key as an account's record holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredKey {
    /// The key's text (PEM).
    pub key: String,
    /// The id of the code that checks signatures made with the key: its 8
    /// bytes, as they are stored with the key.
    pub checker: [u8; 8],
    /// The sequence value the key was derived with.
    pub seq: u64,
}

/// A change that waits for the recovery partner, or for the wait to run
/// out, as the record holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingChange {
    /// "ownerKeys", "partner" or "delays".
    pub kind: String,
    /// partner: who is asked for; none: no partner.
    pub partner: Option<String>,
    /// delays: the waits asked for.
    pub pause_seconds: Option<u32>,
    pub freeze_seconds: Option<u32>,
    /// When it was asked: the chain's time, as it writes it.
    pub requested: String,
}

/// An account's record as the key service answers it, as of the current
/// block: plain members, nothing worked out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// The account, as the service says one: the text of its number (for
    /// an account whose name does not fit its number that is `#...`, never
    /// the name).
    pub account: String,
    /// `normal`, `paused` or `frozen`, in the service's own letters.
    pub state: String,
    /// When the pause or the freeze ends by itself; none: no such time.
    pub state_until: Option<String>,
    pub owner: StoredKey,
    /// The key the account signs in with.
    pub active: StoredKey,
    /// The recovery partner; none: none.
    pub partner: Option<String>,
    pub pause_seconds: u32,
    pub freeze_seconds: u32,
    pub pending: Option<PendingChange>,
    /// How many sets of new keys wait for the partner while the account is
    /// frozen.
    pub recovery_requests: u32,
}

/// Which records a read asks the key service for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked<'a> {
    /// The record of one account, by its name. No record: nothing.
    Account(&'a str),
    /// The records of the accounts this account is the recovery partner
    /// of. The service answers it to that account alone.
    PartnerOf(&'a str),
    /// Those of them that wait on it: paused, or frozen.
    WaitingOn(&'a str),
}

/// THE ONE READ OF THE KEY SERVICE: the records `asked` names.
///
/// NOT BUILT. It waits for packages/system/AuthSig/schema.bin and for the
/// request and answer bytes of
/// packages/system/AuthSig/test/vectors/record-pql.json: the key service
/// answers a key's `checker` (its 8 bytes) to a compiled query, which is
/// prepared against the first file and held to the second, and neither is
/// written yet. Until then nothing is read: no query is made up here, the
/// text door is not asked in its place, and the member the service no
/// longer answers (`verifier`) is not asked. What the read that was here
/// did, and the one that comes must do: a refusal that begins `permission
/// denied` is the failure [`kind::NOT_SIGNED_IN`]; a partner's lists are
/// read whole (they are short: at most 20 pages of 100).
async fn read_records(asked: Asked<'_>) -> Result<Vec<Record>> {
    let _ = asked;
    Err(Error::new(
        "the account service's records cannot be read by this build yet",
    ))
}

// ------------------------------------------------ a key's checker, by name

/// One entry of the node's list of checkers (`GET /common/checkers`): an
/// account's number, and the id of the code that account holds now.
pub type Checker = (u64, [u8; 8]);

/// The account of `checkers` that holds the code of the id `checker` now:
/// the first entry with that id, in the list's order (two accounts may
/// hold the same code). None: no entry has it (the key is checked by code
/// that no checker account holds any more).
pub fn checker_account(checkers: &[Checker], checker: &[u8; 8]) -> Option<u64> {
    checkers
        .iter()
        .find(|(_, id)| id == checker)
        .map(|(account, _)| *account)
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`).
///
/// NOT BUILT, and what stops it is the way to the bytes, not their
/// reader. A client plugin is handed its own service's query doors and
/// nothing else (`psibase_client_plugin::host`): no call of the runtime
/// gets `/common/checkers` from the node, so the bytes never arrive
/// here. That answer has ONE reader, the library's
/// (`psibase::Checkers::of_bytes`, rust/psibase/src/checkers.rs), and a
/// second one is not written here: when the runtime has a call that hands
/// those bytes over, this function gives them to that reader and returns
/// its entries. Until then the list cannot be read and this says so: a
/// record with a key is not answered, and no key's checker is shown under
/// a guessed name.
///
/// HOW THE READER IS REACHED THEN. This module is built for
/// wasm32-unknown-unknown with no chain crate in it, and imports `psi`
/// alone. With the library linked in for that target it builds, but
/// imports four functions of the JavaScript binding layer as well
/// (`__wbindgen_placeholder__`, `__wbindgen_externref_xform__`: the
/// library's random numbers and clock on that target), which no host of
/// a client plugin supplies. So either this plugin is built for
/// wasm32-wasip1 with the library in it, as the client plugins that pack
/// actions are, or the reader moves into a crate with no dependencies
/// that the library and this plugin both use. It is not copied here.
async fn current_checkers() -> Result<Vec<Checker>> {
    Err(Error::new(
        "the list of this chain's checkers could not be read",
    ))
}

// --------------------------------------------- what a screen is told of it

/// The last characters of a key's text, without its frame and padding.
pub fn ending(pem: &str) -> String {
    let body: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .flat_map(|line| line.chars())
        .filter(|c| !c.is_whitespace() && *c != '=')
        .collect();
    let from = body.len().saturating_sub(8);
    body.get(from..).unwrap_or("").to_string()
}

/// A key as a screen says it: its checker as the 8 bytes of the record,
/// and, for showing only, the account of `checkers` that holds that code
/// now (empty: none does).
pub fn key_info(key: &StoredKey, checkers: &[Checker]) -> KeyInfo {
    KeyInfo {
        checker: key.checker.to_vec(),
        checker_account: checker_account(checkers, &key.checker)
            .map_or_else(String::new, |account| AccountNumber::new(account).text()),
        sequence: key.seq,
        ending: ending(&key.key),
    }
}

/// What a screen is told of a record, under the account as the service
/// says it. `checkers`: the node's list, for the names the keys' checkers
/// are shown under.
pub fn status_of(record: &Record, checkers: &[Checker]) -> Result<Status> {
    let state = record.state.to_lowercase();
    if !matches!(state.as_str(), "normal" | "paused" | "frozen") {
        return Err(bad("a state that is none of normal, paused, frozen"));
    }
    Ok(Status {
        account: record.account.clone(),
        found: true,
        state,
        until: record.state_until.clone().unwrap_or_default(),
        sign_in: key_info(&record.active, checkers),
        owner: key_info(&record.owner, checkers),
        partner: record.partner.clone().unwrap_or_default(),
        pause_seconds: record.pause_seconds,
        freeze_seconds: record.freeze_seconds,
        pending: record.pending.as_ref().map(|pending| Pending {
            kind: pending.kind.clone(),
            partner: pending.partner.clone().unwrap_or_default(),
            pause_seconds: pending.pause_seconds.unwrap_or(0),
            freeze_seconds: pending.freeze_seconds.unwrap_or(0),
            requested: pending.requested.clone(),
        }),
        recovery_requests: record.recovery_requests,
    })
}

/// What a screen is told about the account that was asked by the name
/// `account`: `record` is what the key service answered for it (none: it
/// has no record, and nothing else is said).
pub fn status_about(
    account: &str,
    record: Option<&Record>,
    checkers: &[Checker],
) -> Result<Status> {
    let Some(record) = record else {
        return Ok(Status {
            account: account.to_string(),
            ..Status::default()
        });
    };
    let mut status = status_of(record, checkers)?;
    // WHOSE THE ANSWER IS, IS SAID BY NUMBER. `account` is the NAME that
    // was asked (who is signed in, or what a person typed); the record's
    // account is the text of the record's NUMBER, which for an account
    // whose name does not fit the number (a hashed one) is `#...` and
    // never that name: the two texts are not compared
    // (`psibase_client_plugin::names`, gofractally/psibase#2718).
    let number = AccountNumber::from_text;
    if number(account).is_none() || number(&status.account) != number(account) {
        return Err(bad("not the account that was asked about"));
    }
    // Said under the name it was asked by, as "no record" is above.
    status.account = account.to_string();
    Ok(status)
}

// ----------------------------------------------------------------- the API

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

impl ApiHandler for AuthSig {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn status(&self, account: String) -> Result<Status> {
        let account = if account.is_empty() {
            signed_in()?
        } else {
            account
        };
        if !is_account(&account) {
            return Err(Error::new(format!("{account:?} is not an account name")));
        }
        let records = read_records(Asked::Account(&account)).await?;
        // The names of the keys' checkers: asked only where there is a
        // record to show. Where the list cannot be read, the record is not
        // shown with a name missing as if no account held the code.
        let checkers = match records.first() {
            Some(_) => current_checkers().await?,
            None => Vec::new(),
        };
        status_about(&account, records.first(), &checkers)
    }

    async fn partner_of(&self) -> Result<Vec<String>> {
        let user = signed_in()?;
        Ok(read_records(Asked::PartnerOf(&user))
            .await?
            .into_iter()
            .map(|record| record.account)
            .collect())
    }

    async fn waiting(&self) -> Result<Vec<Status>> {
        let user = signed_in()?;
        let records = read_records(Asked::WaitingOn(&user)).await?;
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let checkers = current_checkers().await?;
        records
            .iter()
            .map(|record| status_of(record, &checkers))
            .collect()
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&AuthSig, &m.method, &m.body).await
    },
}
