//! auth-sig's client plugin: the reads of the account page, for a terminal
//! and (next) for the web page. See the interface crate for what it is.
//!
//! THREE PARTS, AND ONLY THE FIRST ASKS THE KEY SERVICE:
//!
//! - THE ONE READ ([`read_records`]): the records the key service answers,
//!   each as plain members ([`Record`]). A key's checker is there as its 32
//!   bytes. What is asked and how the answer's bytes are read is not this
//!   crate's: the request is made and the answer read by the crate
//!   `auth-sig-record` (`../record`), which the older plugin links too.
//! - THE ONE READ OF THE NODE'S LIST OF CHECKERS ([`current_checkers`]):
//!   which account holds which checker's code now.
//! - EVERYTHING ELSE works on those two answers and asks nothing: what a
//!   screen is told of a record ([`status_about`], [`status_of`]), and the
//!   name a key's checker is shown under ([`checker_account`]).
//!
//! A KEY'S CHECKER IS A HASH: the hash of the code that checks the key's
//! signatures, whole (doc/consensus/claims-build.md, H.2). It is read, held
//! and handed on as those 32 bytes. A hash is no account's number and is
//! never written as a name. What a person is SHOWN is the account that
//! holds that code now, where one of the chain's checker accounts does: a
//! name for showing, looked up by the hash.
//!
//! WHO IS ANSWERED: auth-sig's own view, and nobody else ([`own_view_only`],
//! gofractally/psibase#3383). Every read here is made as the signed-in
//! person, signed in to auth-sig; none of it leaves by another app's plugin.
//!
//! WHAT THE PLUGIN HOLDS of the signed-in account, and how the service's
//! one event keeps it as the chain has it, is [`picture`]
//! (gofractally/psibase#2712). THE LIVE QUERY (`live`, the schema of
//! `api::live`, answered by [`query`]) is made of what is held and of
//! nothing else: see [`evaluate`] for what has it read. The three calls
//! `status`, `partner_of` and `waiting` do not answer from it: each of
//! them reads the chain when it is called, and each goes when the terminal
//! view reads the live query.
//!
//! WHAT A RECOVERY PARTNER ANSWERS (`confirm`, `reject`, `end_pause`,
//! `unfreeze`, `reject_recovery`) is sent from here, one action a call
//! ([`partner_action`]). Nothing of it is put into what is held: the
//! parts of the picture the action changed are marked, and are read again
//! as of the action's block.
//!
//! AN ACCOUNT IS MADE FROM HERE (`new_account`): one action of auth-sig on
//! the two public keys a person handed over as text, with the signed-in
//! account as the new account's recovery partner. A key's text is read by
//! [`key`], which is this module's own: nothing it links reads a key.

pub use auth_sig_client_api as api;

pub mod key;
pub mod picture;
pub mod query;

use api::{ApiHandler, Applied, Created, KeyInfo, Pending, Status};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{
    envelope, host, kind, method, AccountNumber, Error, MethodNumber, Result,
};
use std::cell::RefCell;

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
    /// The hash of the code that checks signatures made with the key: its
    /// 32 bytes, as they are stored with the key.
    pub checker: [u8; 32],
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
    /// frozen: READ WITH THE RECORD, by every read there is, so it is a
    /// number and 0 says that none waits. One account's record
    /// ([`Asked::Account`]) is asked with the ids of its sets, in the one
    /// request; an entry of a partner's lists comes with the sets
    /// themselves. This is how many were read.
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
/// Every one of the three is asked of the key service's query side
/// (`auth-sig+1`) as a compiled query, through the host (`host::query_as`,
/// [`host::PQL`]: the host posts the bytes to the service's `/pql` and
/// hands back the bytes of the answer). Each request is made and each
/// answer is read by `auth_sig_record`, the one maker and the one reader
/// of those bytes, held to the service's own vector
/// (packages/system/AuthSig/test/vectors/record-pql.json); this function
/// reads none of them. Nothing is asked by the text door, and `verifier`
/// (a member the service no longer has) is not asked.
///
/// ONE ACCOUNT'S RECORD ([`Asked::Account`]) is ONE request, and the
/// sets of new keys that wait for its partner are in it, by their ids
/// (`auth_sig_record::with_ids_request`): the record is handed on with
/// how many they are, as of the same block. Nothing is asked a second
/// time for them, and the record is not asked without them: an answer
/// that says nothing of the sets is no answer to this, and is never told
/// as a record of which none waits.
///
/// A PARTNER'S TWO LISTS ([`Asked::PartnerOf`], [`Asked::WaitingOn`]) are
/// read WHOLE, page after page, [`auth_sig_record::PAGE`] accounts to a
/// page: the crate says which page to ask next and when the list is whole,
/// and a list is handed on whole or not at all. Each account of a list
/// comes with the sets of new keys that wait for it, as they were read.
///
/// THE SERVICE ANSWERS A LIST TO THE PARTNER'S OWN SESSION ALONE, and it
/// refuses anybody else IN ITS ANSWER: the list's field is null there and
/// is named as the field that failed, in the service's words, which begin
/// `permission denied`. The crate reads that as what it is
/// (`NotRecord::Failed`), and here it is the failure
/// [`kind::NOT_SIGNED_IN`], in words for a person and not the service's
/// ([`not_read`]). The request is not aborted, so no host's sentence
/// about a failed request has to be read for what it means.
///
/// What is no record fails the read, in words ([`not_read`]): a key whose
/// stored hash is 32 zero bytes (they name no code), a request the service
/// refused, a field it could not answer, an answer that is not one, the
/// record of another account, a page a list cannot be read on from. "No
/// record" and "no account" are said only where the service says so. A
/// call the host could not make, or that the node did not answer, fails
/// the read as the host said it, with the host's kind, and nothing here
/// reads those words.
async fn read_records(asked: Asked<'_>) -> Result<Vec<Record>> {
    use auth_sig_record::{List, Listing};
    let (Asked::Account(name) | Asked::PartnerOf(name) | Asked::WaitingOn(name)) = asked;
    let account = AccountNumber::from_text(name)
        .ok_or_else(|| Error::new(format!("{name:?} is not an account name")))?
        .value;
    let list = match asked {
        Asked::Account(_) => {
            let request = auth_sig_record::with_ids_request(account);
            let answer = host::query_as(host::PQL, request).await?;
            let read = auth_sig_record::read_with_ids(account, &answer)
                .map_err(|why| not_read(why, account))?;
            return match read {
                None => Ok(Vec::new()),
                Some(read) => Ok(vec![plain(read.record, counted(read.ids.len())?)]),
            };
        }
        Asked::PartnerOf(_) => List::Accounts,
        Asked::WaitingOn(_) => List::Waiting,
    };
    let mut page = auth_sig_record::first_page(list, account, auth_sig_record::PAGE);
    loop {
        let answer = host::query_as(host::PQL, page.request().to_vec()).await?;
        match page
            .answered(&answer)
            .map_err(|why| not_read(why, account))?
        {
            Listing::More(next) => page = next,
            Listing::Whole(listed) => {
                return listed
                    .into_iter()
                    .map(|entry| Ok(plain(entry.record, counted(entry.recovery_requests.len())?)))
                    .collect()
            }
        }
    }
}

/// How many sets of new keys were read with a record, as a record says
/// it.
fn counted(sets: usize) -> Result<u32> {
    u32::try_from(sets).map_err(|_| bad("more sets of new keys than can be counted"))
}

/// Why a record was not read, as this plugin fails. `asked`: the account
/// that was asked about (the account whose record it is, or the partner
/// whose list it is).
///
/// "You may not be told" (the service's reason begins `permission denied`)
/// is the failure [`kind::NOT_SIGNED_IN`], and its words are FOR A PERSON:
/// the crate's one sentence ([`auth_sig_record::not_signed_in_as`]) with
/// `asked`, and nothing else. The service's reason decides this and is
/// not handed on: it is a sentence for who builds a reader, with a
/// service's name in it. Every other refusal is said in the reader's
/// words. An account is written as a person reads one.
///
/// WHAT IS LOOKED AT IS THE SERVICE'S REASON INSIDE ITS ANSWER, as the
/// crate read it: the reason of a request it refused, or of a field that
/// failed (how a list is refused to who is not its partner). This is never
/// handed a host's sentence: a call the host could not make does not come
/// here ([`read_records`] hands its failure on as it is, with its kind).
fn not_read(why: auth_sig_record::NotRecord, asked: u64) -> Error {
    let name = |account| AccountNumber::new(account).text();
    if why.permission_denied() {
        return Error::of(
            kind::NOT_SIGNED_IN,
            auth_sig_record::not_signed_in_as(name(asked)),
        );
    }
    Error::new(format!(
        "the account's record cannot be read: {}",
        why.words(name)
    ))
}

/// A record as its one reader gave it, in this plugin's plain members: an
/// account as the text of its number, a key as its text, a time as the
/// chain writes it, a state and a kind in the service's own letters.
/// `sets`: how many sets of new keys were read with it.
fn plain(record: auth_sig_record::Record, sets: u32) -> Record {
    let name = |account: u64| AccountNumber::new(account).text();
    let key = |key: &auth_sig_record::Key| StoredKey {
        key: key.pem(),
        checker: key.checker,
        seq: key.seq,
    };
    Record {
        account: name(record.account),
        state: record.state.name().to_string(),
        state_until: record.state_until.map(|at| at.text()),
        owner: key(&record.owner),
        active: key(&record.active),
        partner: record.partner.map(name),
        pause_seconds: record.pause_seconds,
        freeze_seconds: record.freeze_seconds,
        pending: record.pending.map(|pending| PendingChange {
            kind: pending.kind.name().to_string(),
            partner: pending.partner.map(name),
            pause_seconds: pending.pause_seconds,
            freeze_seconds: pending.freeze_seconds,
            requested: pending.requested.text(),
        }),
        recovery_requests: sets,
    }
}

// ------------------------------------------------ a key's checker, by name

/// One entry of the node's list of checkers (`GET /common/checkers`), as
/// the list's one reader gives it: an account's number, and the hash of
/// the code that account holds now.
pub use psibase_checker_list::Entry as Checker;

/// The account of `checkers` that holds the code of the hash `checker`
/// now: the first entry with that hash, in the list's order (two accounts
/// may hold the same code). None: no entry has it (the key is checked by
/// code that no checker account holds any more).
pub fn checker_account(checkers: &[Checker], checker: &[u8; 32]) -> Option<u64> {
    checkers
        .iter()
        .find(|entry| &entry.code_hash == checker)
        .map(|entry| entry.account)
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`).
///
/// The host hands over the bytes of the node's answer and reads nothing
/// of them (`host::key_checkers`: one request a call, as nobody, nothing
/// kept). They have ONE reader, the crate `psibase_checker_list`, which
/// the library wraps for its own types (`psibase::Checkers::of_bytes`)
/// and which this module links as it is: the crate has no dependencies,
/// so the module stays built for wasm32-unknown-unknown with no chain
/// crate in it. The reader is called here, and nothing else in this
/// plugin reads those bytes.
///
/// A call that fails (the node could not be read; a host without the
/// call) fails this in the call's own words, and an answer the reader
/// refuses fails it in the reader's: then a record with a key is not
/// answered, and no key's checker is shown under a guessed name, or as if
/// no account held its code.
pub async fn current_checkers() -> Result<Vec<Checker>> {
    let answer = host::key_checkers().await?;
    psibase_checker_list::of_bytes(&answer).map_err(|why| {
        Error::new(format!(
            "the node's list of this chain's checkers cannot be read: {}",
            why.words(AccountNumber::new)
        ))
    })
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

/// A key as a screen says it: its checker as the 32 bytes of the record,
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
        recovery_requests: Some(record.recovery_requests),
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

/// WHO IS ANSWERED: auth-sig's own view, and nobody else
/// (gofractally/psibase#3383).
///
/// The broker delivers a plugin's request to another app's plugin, so who
/// is answered is this plugin's own rule. The service answers a partner's
/// two lists to the partner alone, signed in to auth-sig, and this plugin
/// reads as exactly that: answered to anybody, it would hand any app the
/// person has open which accounts they are the recovery partner of and
/// which of those wait. An account's record is held the same way, so that
/// nothing read here as the signed-in person leaves by another app.
///
/// The check is the one the plugins of accounts and of auth-multi make: the
/// chain of requests began at a view of this app (`origin`, which the
/// broker writes), and it is that view that asks (`sender`). It comes
/// first in a read: who it is not for is told so, and nothing is asked of
/// the host on their behalf.
fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new(
        "this is for auth-sig's own view: the account's sign-in and security page",
    ))
}

// ------------------------------------------------ what a partner answers

/// A transaction's id as the view reads it: the 32 bytes in hex, and no
/// text where the host was told no id.
fn id_text(id: Option<[u8; 32]>) -> String {
    id.map(|id| id.iter().map(|b| format!("{b:02x}")).collect())
        .unwrap_or_default()
}

/// The packed arguments of one of the five actions of a recovery partner:
/// the account's number, and the id of the set of new keys in the two
/// actions that name one (`unfreeze`, `rejectRecovery`).
///
/// The service's declaration is not linked here (no chain crate is in this
/// module). These bytes are held to the service's own file,
/// packages/system/AuthSig/test/vectors/partner-actions.json, which the
/// service's test writes from actions the running service applied.
pub fn partner_arguments(account: u64, set: Option<u32>) -> Vec<u8> {
    match set {
        None => psio::to_pssz(&(account,)),
        Some(id) => psio::to_pssz(&(account, id)),
    }
}

/// ONE ACTION OF THE RECOVERY PARTNER'S: `action` of auth-sig about
/// `account`, and about the set of new keys `set` where the action names
/// one, in a transaction of its own.
///
/// WHO IS SERVED: auth-sig's own view ([`own_view_only`]), with somebody
/// signed in. The older plugin took these from another app too, under the
/// highest trust a person gives an app. No other app is served here: a
/// host signs an action of an `auth-` service for that service's own page
/// and for no other, so an action handed over on another app's behalf
/// would be refused there, after the person was shown it. The plugin
/// refuses first, in words, and hands nothing over.
///
/// WHO SENDS IT is not this function's to say. The transaction is handed
/// to the host by `submit`, the call for an action of the plugin's own
/// service as the signed-in account: an action as a plugin hands it over
/// has its method's number and arguments, and the host names the sender. The chain
/// refuses a sender that is not the account's recovery partner; no list
/// is read here to guess whether it will (an account cannot be its own
/// recovery partner, so the signed-in account's own is always refused
/// there).
///
/// WHICH ACCOUNT, WHICH SET: those the call names, and nothing else. The
/// page shows the person an account and a set of new keys and asks with
/// them. Nothing is taken from what the plugin holds, and an empty
/// `account` is not the signed-in one: it is refused. `account` is a name,
/// or the text of an account's number as a list says it (`#...` for an
/// account whose name does not fit its number).
///
/// AFTERWARDS. An applied action changed what is stored of the account,
/// and so what both of the partner's lists show of it. The service says so
/// in an event, which arrives when it arrives and, while the events are
/// not followed, never. So those parts are marked here, as of the block
/// the action was applied in: each open query that selects one of them
/// has it read at that block or later and is answered again. The event of
/// that block then finds them read. Nothing is put into what is held (no
/// answer says `pending`), and a failure marks nothing: it is handed on as
/// the host said it, with its kind (`chain`: the service's own sentence).
async fn partner_action(action: MethodNumber, account: &str, set: Option<u32>) -> Result<Applied> {
    own_view_only()?;
    signed_in()?;
    let number = AccountNumber::from_text(account)
        .ok_or_else(|| Error::new(format!("{account:?} is not an account")))?
        .value;
    let mut transaction = host::transaction();
    transaction.add(action, partner_arguments(number, set));
    let applied = transaction.submit().await?;
    // (0: the node did not say which block. What is marked is then read
    // at whatever block the node is at.)
    let block = applied.block.as_ref().map_or(0, |at| at.number);
    picture::stale(
        &[
            picture::Part::Accounts,
            picture::Part::Waiting,
            picture::Part::Other(number),
        ],
        block,
    );
    Ok(Applied {
        transaction: id_text(applied.id),
        block,
    })
}

// ------------------------------------------------------ an account is made

/// A key as `newAccount` takes one: the service's `KeySpec`, member for
/// member (rust/psibase/src/services/auth_sig.rs).
///
/// The service's declaration is not linked here (no chain crate is in this
/// module). What this packs to is held to the one vector the tree has of
/// the action: the call `newAccount` of `auth-sig` in
/// libraries/psibase/common/tests/rust-twins.json, which the chain's two
/// libraries are both held to.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack)]
pub struct KeySpec {
    /// The key: the DER bytes of its SubjectPublicKeyInfo.
    pub key: Vec<u8>,
    /// The sequence value the key was derived with. The chain stores it
    /// and reads nothing from it.
    pub seq: u64,
    /// The account whose code checks the key's signatures, by its number;
    /// none: the default for the key's kind, which the service takes.
    pub verifier: Option<u64>,
}

impl KeySpec {
    /// A key handed over with nothing else known of it: the sequence
    /// value 0, and the default checker of its kind.
    pub fn of(key: Vec<u8>) -> KeySpec {
        KeySpec {
            key,
            seq: 0,
            verifier: None,
        }
    }
}

/// The packed arguments of `auth-sig::newAccount(name, owner, active,
/// partner)`: the new account's number, its two keys, and the number of
/// its recovery partner (none: it has none).
pub fn new_account_arguments(
    name: u64,
    owner: KeySpec,
    active: KeySpec,
    partner: Option<u64>,
) -> Vec<u8> {
    psio::to_pssz(&(name, owner, active, partner))
}

thread_local! {
    /// The accounts that are being made, by number: each from when its
    /// transaction is handed to the host until the host answers it.
    static BEING_MADE: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// An account that is being made: it is among [`BEING_MADE`] for as long
/// as this is held, and no longer. Dropped when the host answered, and
/// also where the call is dropped while it waits (its asker let go of
/// it): the name can then be asked for again.
struct BeingMade(u64);

impl BeingMade {
    /// None: an earlier call for the account has not been answered yet.
    fn begin(account: u64) -> Option<BeingMade> {
        BEING_MADE.with(|made| {
            let mut made = made.borrow_mut();
            if made.contains(&account) {
                return None;
            }
            made.push(account);
            Some(BeingMade(account))
        })
    }
}

impl Drop for BeingMade {
    fn drop(&mut self) {
        // (Not while the list is in use, and not when the thread's own
        // things are gone: a task is dropped by the runtime.)
        let _ = BEING_MADE.try_with(|made| {
            if let Ok(mut made) = made.try_borrow_mut() {
                made.retain(|account| *account != self.0);
            }
        });
    }
}

/// The key a person handed over as `text`, for the key of the new account
/// that `which` names (`owner`, `active`). What is no key is refused in
/// words that say which of the two it is and what is wrong with it.
fn handed_key(which: &str, text: &str) -> Result<key::PublicKey> {
    key::of_pem(text).map_err(|why| {
        Error::new(match why {
            key::NoKey::NoBlock => format!(
                "The {which} key is not a public key as \"psicl key public\" prints one: a block of text from the line -----BEGIN PUBLIC KEY----- to the line -----END PUBLIC KEY-----."
            ),
            key::NoKey::NotBase64 => format!(
                "The {which} key cannot be read: what stands between its first line and its last is not base64. Copy the whole block again."
            ),
            key::NoKey::OtherKind => format!(
                "The {which} key is not a P-256 key and not a secp256k1 key. An account is made on keys of those two kinds only."
            ),
        })
    })
}

/// AN ACCOUNT MADE ON TWO PUBLIC KEYS: one action of auth-sig,
/// `newAccount`, in a transaction of its own.
///
/// WHO IS SERVED: auth-sig's own view ([`own_view_only`]), with somebody
/// signed in, as for what a recovery partner answers ([`partner_action`]):
/// a host signs an action of an `auth-` service for that service's own
/// page and for no other.
///
/// WHO SENDS IT, AND WHO THE RECOVERY PARTNER IS. The transaction is
/// handed to the host by `submit`, so the sender is the signed-in account:
/// the maker. The same account is written into the action as the new
/// account's recovery partner. No argument of the call names a partner
/// and none leaves it out: whoever makes an account from here gets the
/// recovery road into it.
///
/// THE KEYS are sent as the bytes their texts hold ([`key::of_pem`]), each
/// with the sequence value 0 and no checker named (the service takes the
/// default of the key's kind). Text that is no P-256 or secp256k1 key,
/// and one key given twice, are refused before anything is sent.
///
/// THE NAME: what a name may be is the chain's rule and is not written
/// here a second time. Text that is no account's name at all (it has no
/// number) is refused, as `partner_action` refuses it; every other name is
/// sent, and what the chain refuses is handed on as the host said it, with
/// its kind. One refusal is said to a person: the chain's `account already
/// exists` is "The name ... is already taken. Choose another.", with the
/// refusal's kind. A second call for a name whose account is being made
/// is refused while the first has no answer ([`BeingMade`]).
///
/// AFTERWARDS. The maker is the recovery partner of one more account, and
/// no event that says so has come yet (while the events are not followed,
/// none comes). So two parts of what is held are marked as of the block
/// the account was made in, and each open query that selects one of them
/// has it read at that block or later:
/// - [`picture::Part::Accounts`]: the list of the maker's accounts has
///   one more;
/// - [`picture::Part::Other`] of the new account: where an open query
///   selects its record, what is held of it is "no record".
///
/// NOT MARKED: [`picture::Part::Waiting`] (an account that was just made
/// is in the state `normal` with nothing pending: it waits for nothing,
/// so the list of those that wait did not change), and
/// [`picture::Part::Own`] (whose recovery partner an account is, is not
/// in its own record). A failure marks nothing.
async fn new_account(name: String, owner_key: &str, active_key: &str) -> Result<Created> {
    own_view_only()?;
    let maker = signed_in()?;
    // (A sign-in whose name gives no number is nobody's.)
    let partner = AccountNumber::from_text(&maker)
        .ok_or_else(|| Error::of(kind::NOT_SIGNED_IN, "sign in first"))?
        .value;
    let number = AccountNumber::from_text(&name)
        .ok_or_else(|| Error::new(format!("{name:?} is not an account name.")))?
        .value;
    let owner = handed_key("owner", owner_key)?;
    let active = handed_key("active", active_key)?;
    if owner.same_key(&active) {
        return Err(Error::new(
            "The owner key and the active key must be two different keys.",
        ));
    }
    let Some(being_made) = BeingMade::begin(number) else {
        return Err(Error::new(format!(
            "The account {name} is being created. Wait for it to finish."
        )));
    };
    let mut transaction = host::transaction();
    transaction.add(
        method!("newAccount"),
        new_account_arguments(
            number,
            KeySpec::of(owner.into_spki()),
            KeySpec::of(active.into_spki()),
            Some(partner),
        ),
    );
    let sent = transaction.submit().await;
    drop(being_made);
    let applied = match sent {
        Ok(applied) => applied,
        // The chain's own refusal of a name that exists, said to a person.
        Err(refused)
            if refused.kind() == kind::CHAIN
                && refused.text().contains("account already exists") =>
        {
            return Err(Error::of(
                kind::CHAIN,
                format!("The name {name} is already taken. Choose another."),
            ));
        }
        Err(refused) => return Err(refused),
    };
    // (0: the node did not say which block. What is marked is then read
    // at whatever block the node is at.)
    let block = applied.block.as_ref().map_or(0, |at| at.number);
    picture::stale(
        &[picture::Part::Accounts, picture::Part::Other(number)],
        block,
    );
    Ok(Created {
        account: name,
        transaction: id_text(applied.id),
        block,
    })
}

impl ApiHandler for AuthSig {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // The service's events are followed from the sign-in on. Whose
        // they are is the host's word for who is signed in (`host::user`),
        // never what this call says: whoever sends it, nothing is followed
        // as another account, and following that has begun begins once.
        picture::start();
        Ok(())
    }

    async fn status(&self, account: String) -> Result<Status> {
        own_view_only()?;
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
        own_view_only()?;
        let user = signed_in()?;
        Ok(read_records(Asked::PartnerOf(&user))
            .await?
            .into_iter()
            .map(|record| record.account)
            .collect())
    }

    async fn waiting(&self) -> Result<Vec<Status>> {
        own_view_only()?;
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

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Withdrawn: this task is dropped where it waits, and the reader
        // with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn confirm(&self, account: String) -> Result<Applied> {
        partner_action(method!("confirm"), &account, None).await
    }

    async fn reject(&self, account: String) -> Result<Applied> {
        partner_action(method!("reject"), &account, None).await
    }

    async fn end_pause(&self, account: String) -> Result<Applied> {
        partner_action(method!("endPause"), &account, None).await
    }

    async fn unfreeze(&self, account: String, request_id: u32) -> Result<Applied> {
        partner_action(method!("unfreeze"), &account, Some(request_id)).await
    }

    async fn reject_recovery(&self, account: String, request_id: u32) -> Result<Applied> {
        partner_action(method!("rejectRecovery"), &account, Some(request_id)).await
    }

    async fn new_account(
        &self,
        name: String,
        owner_key: String,
        active_key: String,
    ) -> Result<Created> {
        new_account(name, &owner_key, &active_key).await
    }
}

/// ONE ANSWER OF A LIVE QUERY: what `query` selects, made of what the
/// picture holds and of nothing else.
///
/// The query is run; its resolvers note which parts of the picture they
/// need. What of them was never read, or is to be read again (an event of
/// the service named it), is read, and the query is run once more. A query
/// selects a fixed set of parts, so the second run has all of it; the
/// bound is for a part that an event names while another is read.
///
/// A QUERY THAT IS OPENED ("navigation") also has read again what no event
/// keeps of the parts it selects ([`picture::unkept`]): everything while
/// the service's events are not followed; the record of another account
/// whose recovery partner the signed-in account is not; a part whose last
/// read failed. Nothing else has anything read, and nothing is read
/// because time passed.
///
/// The item says the earliest block its parts are as of, and whether
/// changes made elsewhere arrive by themselves ([`picture::kept`]).
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let opened = reader.just_opened();
    for round in 0..4 {
        let root = query::Root::now();
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let needs: Vec<picture::Part> = root.needs.take().into_iter().collect();
        // (Before anything is read: the record of another account is held
        // for the queries that are known to select it.)
        reader.selected(&needs);
        if opened && round == 0 {
            picture::stale(&picture::unkept(&needs), 0);
        }
        if !picture::to_read(&needs).is_empty() {
            // (What was read is also another open query's to say.)
            if picture::ensure(&needs).await {
                picture::announce();
            }
            continue;
        }
        return Ok(Live {
            block: picture::as_of(&needs),
            pending: false,
            followed: picture::kept(&needs),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

psibase_client_plugin::export! {
    contract: 6,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&AuthSig, &m.method, &m.body).await
    },
}
