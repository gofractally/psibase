//! AN ACCOUNT'S RECORD AT AUTH-SIG, ASKED AND READ IN ONE PLACE
//! (gofractally/psibase#3275).
//!
//! auth-sig's query service (`auth-sig+1`) answers an account's record to a
//! compiled query, `POST /pql`: the two keys, each WITH the hash of the code
//! that checks its signatures (`checker`, 32 bytes), the recovery partner,
//! the two waits, the state, a change that is pending and the owner keys
//! that are still good for a while. This crate is the ONE maker of that
//! request ([`request`]) and the ONE reader of its answer ([`read`]). Both
//! of auth-sig's plugins link it, the older one (`../plugin`) and the
//! client plugin (`../client-plugin`), and neither reads those bytes
//! itself.
//!
//! HELD TO THE SERVICE'S OWN BYTES. The query is prepared when this crate
//! is built, against the schema the service publishes (`../schema.bin`),
//! and both halves are held, byte for byte, to every case of
//! `../test/vectors/record-pql.json`, which the service's own test writes
//! from the running service (`tests/vector.rs`).
//!
//! WHAT THE QUERY SELECTS is what that file's `query` selects, and nothing
//! else: the sets of new keys that wait for the partner while an account is
//! frozen (`recoveryRequests`) are not in it, so a record read here says
//! nothing of them. WHICH SETS WAIT, by their ids and nothing else of them,
//! is a query of its own ([`ids_request`], [`read_ids`]), held to
//! `recovery.requests` of the same file: what is asked by whoever shows how
//! many wait.
//!
//! THE RECORD WITH THE IDS OF THE SETS THAT WAIT, IN ONE REQUEST, is a
//! third ([`with_ids_request`], [`read_with_ids`]), held to
//! `recovery.recordWithRequests` of the same file: what is asked by whoever
//! shows an account's record and how many sets wait. Its record is read by
//! the text that reads every record here (`record_of!`) and its ids by the
//! text that reads them where they are asked alone (`ids_of!`): neither is
//! read a second way.
//!
//! A RECOVERY PARTNER'S TWO LISTS are asked and read here too, page after
//! page ([`first_page`], [`Page`]): every account of a partner, and those
//! of them that wait for it, each with its record and its sets of new keys.
//! That is `lists.rs`; a record in a list is read by the same text that
//! reads one account's record (`record_of!`).
//!
//! THE SERVICE'S EVENT is read here too ([`changed_account`], `event.rs`,
//! gofractally/psibase#2712): it names the account whose record changed
//! and carries nothing of it, so whoever holds the account asks again by
//! the requests above. It is held to `../test/vectors/ui-changed.json`.
//!
//! NO CHAIN CRATE. The client plugin is built for wasm32-unknown-unknown
//! with `psi` its only imports, so this crate depends on psio alone (which
//! that plugin has anyway) and on the macro that prepares the query at
//! build time: no parser and no compiler are in a module. An account is its
//! number (`u64`) here; whoever words a refusal says how a number is
//! written as a name ([`NotRecord::words`]).
//!
//! THE ACCOUNT IS A PARAMETER OF THE QUERY. The query's text names no
//! account: the account is its variable `$name`, a parameter of the
//! compiled query, and its number follows the query in the request. A
//! module cannot compile text, and has no need to: the query is prepared
//! once, when this crate is built, and is the same bytes for every account.
//! The pair of the file this is held to is `prepared` of each case. (The
//! file's first pair, `request` and `answer`, is the same selection asked
//! with the account written in the query's text, as a page that compiles
//! text asks it; the service answers both with the same bytes.)

use core::fmt::Display;

pub use event::changed_account;
pub use lists::{first_page, List, Listed, Listing, Page, RecoveryRequest, PAGE};

psio_pql_macros::pql_query! {
    mod whole,
    schema = "../schema.bin",
    scalars(
        AccountNumber = u64,
        SubjectPublicKeyInfo = Vec<u8>,
        AccountState = u8,
        ChangeKind = u8,
        DateTimeSeconds = i64,
    ),
    query = "query ($name: AccountNumber!) { account(name: $name) { account \
             owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds state stateSince stateUntil \
             pending { kind owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds requested } \
             priorOwners { checker key seq expires paused } nextRequestId } }",
}

/// THE ONE MAKER OF THE REQUEST: the body of the `POST /pql` that asks
/// auth-sig's query service for the record of `account` (its number). The
/// account is the query's one parameter: its number follows the query.
pub fn request(account: u64) -> Vec<u8> {
    whole::Variables { name: account }
        .request()
        .expect("an account's number fits a request")
}

// ------------------------------------------------------------ the record

/// A time of the chain: whole seconds of the Unix epoch, within the years
/// that have a text (0000 to 9999).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    seconds: i64,
}

impl Time {
    /// None: outside the years 0000 to 9999, which have no text.
    pub fn of_seconds(seconds: i64) -> Option<Time> {
        psio::time::time_text_of_ticks(seconds.into(), 0)
            .is_ok()
            .then_some(Time { seconds })
    }

    pub fn seconds(self) -> i64 {
        self.seconds
    }

    /// The time as the chain writes it: RFC 3339, UTC, whole seconds
    /// (`2100-01-01T00:00:00Z`).
    pub fn text(self) -> String {
        psio::time::time_text_of_ticks(self.seconds.into(), 0)
            .expect("a Time is within the years that have a text")
    }
}

/// The state of an account, as the service numbers and names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Normal,
    Paused,
    Frozen,
}

impl State {
    pub const ALL: [State; 3] = [State::Normal, State::Paused, State::Frozen];

    /// The service's number of it.
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// The service's name of it, in its own letters.
    pub const fn name(self) -> &'static str {
        match self {
            State::Normal => "normal",
            State::Paused => "paused",
            State::Frozen => "frozen",
        }
    }

    pub fn of_number(number: u8) -> Option<State> {
        Self::ALL.into_iter().find(|state| state.number() == number)
    }
}

/// What a pending change changes, as the service numbers and names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    OwnerKeys,
    Partner,
    Delays,
}

impl ChangeKind {
    pub const ALL: [ChangeKind; 3] = [
        ChangeKind::OwnerKeys,
        ChangeKind::Partner,
        ChangeKind::Delays,
    ];

    /// The service's number of it.
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// The service's name of it, in its own letters.
    pub const fn name(self) -> &'static str {
        match self {
            ChangeKind::OwnerKeys => "ownerKeys",
            ChangeKind::Partner => "partner",
            ChangeKind::Delays => "delays",
        }
    }

    pub fn of_number(number: u8) -> Option<ChangeKind> {
        Self::ALL.into_iter().find(|kind| kind.number() == number)
    }
}

/// A key as an account's record holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The hash of the code that checks signatures made with the key: its
    /// 32 bytes, as they are stored with the key. Never 32 zero bytes,
    /// which name no code ([`NotRecord::NoCode`]).
    pub checker: [u8; 32],
    /// The key: the DER bytes of its SubjectPublicKeyInfo.
    pub key: Vec<u8>,
    /// The sequence value the key was derived with.
    pub seq: u64,
}

impl Key {
    /// The key's text: the PEM armor of its bytes, as the chain's
    /// libraries write a public key (`-----BEGIN PUBLIC KEY-----`, base64
    /// in lines of 64 characters, `-----END PUBLIC KEY-----`, each line
    /// ended by a line feed).
    pub fn pem(&self) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut body = Vec::with_capacity(self.key.len().div_ceil(3) * 4);
        for chunk in self.key.chunks(3) {
            let n = u32::from(chunk[0]) << 16
                | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
                | u32::from(*chunk.get(2).unwrap_or(&0));
            for i in 0..4 {
                body.push(match i <= chunk.len() {
                    true => ALPHABET[(n >> (18 - 6 * i) & 0x3f) as usize],
                    false => b'=',
                });
            }
        }
        let mut out = String::from("-----BEGIN PUBLIC KEY-----\n");
        for line in body.chunks(64) {
            out.extend(line.iter().map(|b| char::from(*b)));
            out.push('\n');
        }
        out.push_str("-----END PUBLIC KEY-----\n");
        out
    }
}

/// An owner key that was replaced and is still good until `expires`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorOwner {
    pub key: Key,
    pub expires: Time,
    pub paused: bool,
}

/// A change that waits for the recovery partner, or for the wait to run
/// out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub kind: ChangeKind,
    /// ownerKeys: the keys asked for.
    pub owner: Option<Key>,
    pub active: Option<Key>,
    /// partner: who is asked for; none: no partner.
    pub partner: Option<u64>,
    /// delays: the waits asked for.
    pub pause_seconds: Option<u32>,
    pub freeze_seconds: Option<u32>,
    /// When it was asked.
    pub requested: Time,
}

/// An account's record as the service answers it, as of the block the
/// answer was read at: plain members, nothing worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The account: its number.
    pub account: u64,
    pub owner: Key,
    /// The key the account signs in with.
    pub active: Key,
    /// The recovery partner, by number; none: none.
    pub partner: Option<u64>,
    pub pause_seconds: u32,
    pub freeze_seconds: u32,
    pub state: State,
    pub state_since: Option<Time>,
    /// When the pause or the freeze ends by itself; none: no such time.
    pub state_until: Option<Time>,
    pub pending: Option<Pending>,
    /// In the service's order.
    pub prior_owners: Vec<PriorOwner>,
    pub next_request_id: u32,
}

// ----------------------------------------------------------- the refusals

/// Why an answer gives no record and does not say that there is none
/// ([`read`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRecord {
    /// The bytes are no answer to a compiled query, or to this one: why.
    NotAnAnswer(&'static str),
    /// The service refused the request and nothing ran: its reason.
    Refused(String),
    /// A field failed: where, in the answer's keys, and the service's
    /// reason.
    Failed { at: String, why: String },
    /// The service defines the fields this asks otherwise than the schema
    /// this crate was built against.
    OtherDefinitions,
    /// The record is of another account than the one that was asked.
    AnotherAccount { asked: u64, answered: u64 },
    /// The hash stored with a key is 32 zero bytes, which name no code.
    /// `key`: which key of the record (`owner`, `active`, `pending.owner`,
    /// `pending.active`, `priorOwners`) or of a set of new keys listed
    /// with it (`recoveryRequests.owner`, `recoveryRequests.active`).
    NoCode { key: &'static str },
    /// A state that is none of [`State::ALL`], by its number.
    NoSuchState(u8),
    /// A pending change that is none of [`ChangeKind::ALL`], by its number.
    NoSuchKind(u8),
    /// A time outside the years 0000 to 9999. `member`: which one.
    NoSuchTime { member: &'static str, seconds: i64 },
}

impl NotRecord {
    /// The service's own reason, where it gave one: for a request it
    /// refused, or a field it could not answer.
    pub fn reason(&self) -> Option<&str> {
        match self {
            NotRecord::Refused(why) | NotRecord::Failed { why, .. } => Some(why),
            _ => None,
        }
    }

    /// The service said that whoever asks may not be told: its reason
    /// begins `permission denied` (what it answers a session that is not
    /// the one a field is answered to: a partner's list, asked by anybody
    /// else, is answered with the list's field failed in such words). The
    /// reason is the service's own, read out of its answer; no host's
    /// sentence is looked at here.
    ///
    /// The reason DECIDES and is not shown: what a person is then told is
    /// [`not_signed_in_as`].
    pub fn permission_denied(&self) -> bool {
        self.reason()
            .is_some_and(|why| why.starts_with("permission denied"))
    }

    /// The refusal in words: the one text of each, whoever says it. An
    /// account is written as `name` writes its number (this crate knows no
    /// names).
    pub fn words<N: Display>(&self, name: impl Fn(u64) -> N) -> String {
        match self {
            NotRecord::NotAnAnswer(why) => {
                format!("what the account service answered is no answer to the query ({why})")
            }
            NotRecord::Refused(why) => format!("the account service refused: {why}"),
            NotRecord::Failed { at, why } => {
                format!("the account service could not answer `{at}`: {why}")
            }
            NotRecord::OtherDefinitions => {
                "the account service defines a record otherwise than this was built for".to_string()
            }
            NotRecord::AnotherAccount { asked, answered } => format!(
                "the account service answered the record of `{}`, not of `{}`",
                name(*answered),
                name(*asked)
            ),
            NotRecord::NoCode { key } => {
                format!("the hash stored with the key `{key}` is 32 zero bytes, which name no code")
            }
            NotRecord::NoSuchState(number) => {
                format!("a state numbered {number}, which is none of normal, paused, frozen")
            }
            NotRecord::NoSuchKind(number) => format!(
                "a pending change of the kind numbered {number}, which is none of ownerKeys, \
                 partner, delays"
            ),
            NotRecord::NoSuchTime { member, seconds } => {
                format!("`{member}` is {seconds} seconds, a time outside the years 0000 to 9999")
            }
        }
    }
}

/// WHAT A PERSON IS TOLD where the service said that whoever asks may not
/// be told ([`NotRecord::permission_denied`]): the one sentence, for every
/// reader that shows a person something. `account`: the account that was
/// asked about, written as a person reads it (this crate knows no names).
/// A partner's list is answered to the partner's own session alone, so
/// whoever was refused is not signed in as that account.
///
/// The service's own reason is a sentence for who builds a reader: it
/// names a service and quotes accounts. It decides that this is said, and
/// is itself not shown to a person.
pub fn not_signed_in_as(account: impl Display) -> String {
    format!("You are not signed in as {account}.")
}

// -------------------------------------------------------------- the reader

/// What is said of a key whose checker is not 32 bytes ([`key`]).
const NOT_A_HASH: &str = "a key's checker is not the 32 bytes of a hash";

/// THE ONE MAKER OF A KEY, from what a prepared query's reader gave. A
/// key's checker is the hash of its code, 32 bytes, and NO OTHER FORM OF
/// A CHECKER IS EVER TAKEN: bytes of another width are no answer, and
/// nothing is filled up or cut.
///
/// The width is a parameter because the type the reader gives `checker`
/// is not written in this crate: `pql_query!` takes it from the schema
/// file the service publishes (`../schema.bin`), when this crate is
/// built. Under a schema file whose `checker` is not 32 bytes this crate
/// still builds, and reads no key.
fn key<const WIDTH: usize>(
    place: &'static str,
    checker: [u8; WIDTH],
    key: Vec<u8>,
    seq: u64,
) -> Result<Key, NotRecord> {
    let checker: [u8; 32] = checker
        .as_slice()
        .try_into()
        .map_err(|_| NotRecord::NotAnAnswer(NOT_A_HASH))?;
    if checker == [0; 32] {
        return Err(NotRecord::NoCode { key: place });
    }
    Ok(Key { checker, key, seq })
}

fn time(member: &'static str, seconds: i64) -> Result<Time, NotRecord> {
    Time::of_seconds(seconds).ok_or(NotRecord::NoSuchTime { member, seconds })
}

/// WHAT AN ANSWER'S BYTES GIVE of `T`, the type a prepared query selects
/// (`fields`: that query's own `FIELDS`): the one reading of what is around
/// the data, for every query of this crate. A request the service refused,
/// a field it could not answer, other definitions and bytes that are no
/// answer are each a refusal, and so is an answer with neither data nor a
/// field that failed: none of them is ever read as "nothing there".
fn data_of<T>(answer: &[u8], fields: &[(u32, &str)]) -> Result<T, NotRecord>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    use psio::graphql::prepared::{path, read, Answer};
    match read::<T>(answer).map_err(NotRecord::NotAnAnswer)? {
        Answer::Data { errors, .. } if !errors.is_empty() => Err(NotRecord::Failed {
            at: path(fields, &errors[0]),
            why: errors[0].message.clone(),
        }),
        Answer::Data { data, .. } => data.ok_or(NotRecord::NotAnAnswer(
            "it has no data and names no field that failed",
        )),
        Answer::Refused(why) => Err(NotRecord::Refused(why)),
        Answer::OtherDefinitions => Err(NotRecord::OtherDefinitions),
    }
}

/// THE ONE TEXT THAT READS A RECORD'S MEMBERS, whichever prepared query
/// selected them. Every prepared query has types of its own for what it
/// selects (the same members, under other type names), so no function
/// takes them all: the reading is written once, here, and stands in each
/// place a record is read, for one account ([`read`], [`read_with_ids`])
/// and for the accounts of a partner's lists (`lists.rs`).
///
/// `$record` names the value the query's reader gave. The record is taken
/// whole or refused whole: a refusal leaves the function this stands in.
macro_rules! record_of {
    ($record:ident) => {{
        let pending = match $record.pending {
            None => None,
            Some(pending) => Some($crate::Pending {
                kind: $crate::ChangeKind::of_number(pending.kind)
                    .ok_or($crate::NotRecord::NoSuchKind(pending.kind))?,
                owner: pending
                    .owner
                    .map(|k| $crate::key("pending.owner", k.checker, k.key, k.seq))
                    .transpose()?,
                active: pending
                    .active
                    .map(|k| $crate::key("pending.active", k.checker, k.key, k.seq))
                    .transpose()?,
                partner: pending.partner,
                pause_seconds: pending.pause_seconds,
                freeze_seconds: pending.freeze_seconds,
                requested: $crate::time("pending.requested", pending.requested)?,
            }),
        };
        let mut prior_owners = Vec::with_capacity($record.prior_owners.len());
        for prior in $record.prior_owners {
            prior_owners.push($crate::PriorOwner {
                key: $crate::key("priorOwners", prior.checker, prior.key, prior.seq)?,
                expires: $crate::time("priorOwners.expires", prior.expires)?,
                paused: prior.paused,
            });
        }
        $crate::Record {
            account: $record.account,
            owner: $crate::key(
                "owner",
                $record.owner.checker,
                $record.owner.key,
                $record.owner.seq,
            )?,
            active: $crate::key(
                "active",
                $record.active.checker,
                $record.active.key,
                $record.active.seq,
            )?,
            partner: $record.partner,
            pause_seconds: $record.pause_seconds,
            freeze_seconds: $record.freeze_seconds,
            state: $crate::State::of_number($record.state)
                .ok_or($crate::NotRecord::NoSuchState($record.state))?,
            state_since: $record
                .state_since
                .map(|at| $crate::time("stateSince", at))
                .transpose()?,
            state_until: $record
                .state_until
                .map(|at| $crate::time("stateUntil", at))
                .transpose()?,
            pending,
            prior_owners,
            next_request_id: $record.next_request_id,
        }
    }};
}

mod event;
mod lists;

/// THE ONE READER OF THE ANSWER: the record the service's answer to
/// [`request`]`(account)` gives. `Ok(None)`: the service holds no record
/// of the account (it is not one that signs with a key).
///
/// The answer is taken whole or refused whole: every byte of it is of the
/// type the query selects, the record is of the account that was asked,
/// and every key in it has a hash that names code. A request the service
/// refused, a field it could not answer and other definitions are each a
/// refusal, never "no record".
pub fn read(account: u64, answer: &[u8]) -> Result<Option<Record>, NotRecord> {
    let data: whole::Data = data_of(answer, whole::FIELDS)?;
    let Some(record) = data.account else {
        return Ok(None);
    };
    if record.account != account {
        return Err(NotRecord::AnotherAccount {
            asked: account,
            answered: record.account,
        });
    }
    Ok(Some(record_of!(record)))
}

// ------------------------------------------- which sets of new keys wait

psio_pql_macros::pql_query! {
    mod ids,
    schema = "../schema.bin",
    scalars(AccountNumber = u64),
    query = "query ($name: AccountNumber!) { account(name: $name) { recoveryRequests { id } } }",
}

/// THE ONE TEXT THAT READS THE IDS OF AN ACCOUNT'S SETS OF NEW KEYS,
/// whichever prepared query selected them (`recoveryRequests { id }`, of a
/// type of its own in each): in the service's order, every one of them.
/// It stands where the ids are asked alone ([`read_ids`]) and where they
/// are asked with the record ([`read_with_ids`]).
///
/// `$sets` names the list the query's reader gave.
macro_rules! ids_of {
    ($sets:expr) => {
        $sets.iter().map(|set| set.id).collect::<Vec<u32>>()
    };
}

/// THE ONE MAKER OF THE REQUEST FOR AN ACCOUNT'S SETS OF NEW KEYS BY ID:
/// the body of the `POST /pql` that asks auth-sig's query service which
/// sets of new keys wait for the recovery partner of `account` (its
/// number). The account is the query's one parameter: its number follows
/// the query. The service answers it to anybody.
pub fn ids_request(account: u64) -> Vec<u8> {
    ids::Variables { name: account }
        .request()
        .expect("an account's number fits a request")
}

/// THE ONE READER OF ITS ANSWER: the ids of the sets of new keys that wait,
/// in the service's order; none of them: no set waits (an account that is
/// not frozen has none). `Ok(None)`: the service holds no record of the
/// account. The ids of an account need not be in a row: a set the partner
/// turned down is gone.
///
/// A request the service refused, a field it could not answer and other
/// definitions are each a refusal, never "no set waits".
pub fn read_ids(answer: &[u8]) -> Result<Option<Vec<u32>>, NotRecord> {
    let data: ids::Data = data_of(answer, ids::FIELDS)?;
    Ok(data.account.map(|record| ids_of!(record.recovery_requests)))
}

// ------------------------- the record, with the ids of the sets that wait

psio_pql_macros::pql_query! {
    mod whole_with_ids,
    schema = "../schema.bin",
    scalars(
        AccountNumber = u64,
        SubjectPublicKeyInfo = Vec<u8>,
        AccountState = u8,
        ChangeKind = u8,
        DateTimeSeconds = i64,
    ),
    query = "query ($name: AccountNumber!) { account(name: $name) { account \
             owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds state stateSince stateUntil \
             pending { kind owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds requested } \
             priorOwners { checker key seq expires paused } nextRequestId \
             recoveryRequests { id } } }",
}

/// An account's record, and with it which sets of new keys wait for its
/// recovery partner: both as of one block, read out of one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithIds {
    pub record: Record,
    /// The ids of the sets of new keys that wait, in the service's order;
    /// none of them: no set waits (an account that is not frozen has
    /// none). They need not be in a row: a set the partner turned down is
    /// gone.
    pub ids: Vec<u32>,
}

/// THE ONE MAKER OF THE REQUEST FOR AN ACCOUNT'S RECORD WITH THE IDS OF
/// ITS SETS OF NEW KEYS: the body of the one `POST /pql` that asks
/// auth-sig's query service for both. What it selects of the record is
/// what [`request`] selects, member for member and in its order, and after
/// it the ids ([`ids_request`]'s selection). The account is the query's one
/// parameter: its number follows the query. The service answers it to
/// anybody.
pub fn with_ids_request(account: u64) -> Vec<u8> {
    whole_with_ids::Variables { name: account }
        .request()
        .expect("an account's number fits a request")
}

/// THE ONE READER OF ITS ANSWER. `Ok(None)`: the service holds no record
/// of the account. The record is read as [`read`] reads one and the ids as
/// [`read_ids`] reads them, by the same two texts.
///
/// The answer is taken whole or refused whole, as [`read`] takes one: the
/// record is of the account that was asked and every key in it has a hash
/// that names code. A request the service refused, a field it could not
/// answer and other definitions are each a refusal, never "no record" and
/// never a record of which no set waits; and so is the answer to
/// [`request`], which says nothing of the sets.
pub fn read_with_ids(account: u64, answer: &[u8]) -> Result<Option<WithIds>, NotRecord> {
    let data: whole_with_ids::Data = data_of(answer, whole_with_ids::FIELDS)?;
    let Some(record) = data.account else {
        return Ok(None);
    };
    if record.account != account {
        return Err(NotRecord::AnotherAccount {
            asked: account,
            answered: record.account,
        });
    }
    let ids = ids_of!(record.recovery_requests);
    Ok(Some(WithIds {
        record: record_of!(record),
        ids,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE FAULT THIS CATCHES: a key made from a checker that is not the 32
    /// bytes of a hash: one of 8 bytes (taken as they are, or filled up
    /// with zeros), of 31, of 33. Each is refused in the same words, and
    /// 32 bytes are taken unchanged.
    #[test]
    fn a_key_is_made_only_from_a_checker_of_32_bytes() {
        let not_a_hash = Err(NotRecord::NotAnAnswer(
            "a key's checker is not the 32 bytes of a hash",
        ));
        assert_eq!(key("owner", [7u8; 8], vec![1, 2], 3), not_a_hash);
        assert_eq!(key("owner", [7u8; 31], vec![1, 2], 3), not_a_hash);
        assert_eq!(key("owner", [7u8; 33], vec![1, 2], 3), not_a_hash);
        // (Where every byte handed in is zero as well: the width is said, not "no code".)
        assert_eq!(key("owner", [0u8; 8], vec![1, 2], 3), not_a_hash);

        let hash: [u8; 32] = core::array::from_fn(|at| 0x40 + at as u8);
        assert_eq!(
            key("owner", hash, vec![1, 2], 3),
            Ok(Key {
                checker: hash,
                key: vec![1, 2],
                seq: 3
            })
        );
        // 32 zero bytes name no code: refused, and the refusal says which key.
        assert_eq!(
            key("active", [0u8; 32], vec![1, 2], 3),
            Err(NotRecord::NoCode { key: "active" })
        );
        // What a person reads of the width.
        assert_eq!(
            NotRecord::NotAnAnswer("a key's checker is not the 32 bytes of a hash").words(|n| n),
            "what the account service answered is no answer to the query \
             (a key's checker is not the 32 bytes of a hash)"
        );
    }
}
