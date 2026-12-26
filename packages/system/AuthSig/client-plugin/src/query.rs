//! The plugin's live schema (`auth_sig_client_api::live`), answered from
//! the plugin's picture and from nothing else (gofractally/psibase#2712).
//!
//! A resolver never waits and asks nobody: what it needs of the picture it
//! NOTES ([`Root::needs`]), and where that is not held yet it fails for the
//! moment. Whoever runs the query then has it read and runs the query once
//! more (`evaluate`, beside the plugin's `live`). Who is asking was decided
//! before the query ran: `live` is for auth-sig's own view.
//!
//! ACCOUNTS ARE NUMBERS HERE, as in the picture: whether the account a
//! query names is the signed-in one is said by the two numbers, never by
//! two texts (an account whose name is hashed has another text for its
//! number).

use crate::api::live::{self, Key, Pending, PriorOwner, RecoveryRequest, Status};
use crate::picture::{self, Held, Part};
use crate::Checker;
use auth_sig_record as record;
use psibase_client_plugin::{self as pcp, AccountNumber, Error};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// What a field says while what it is made of has not been read. No
/// answer that is handed on says it: the query is run again once it was
/// read.
const NOT_READ_YET: &str = "auth-sig has not answered yet";

pub struct Root {
    /// The signed-in account, as the host names it; empty: nobody.
    user: String,
    /// Its number (0: nobody).
    me: u64,
    /// What this run needs of the picture, in the order it is read in.
    pub needs: RefCell<BTreeSet<Part>>,
}

impl Root {
    /// A run of a query for who is signed in now.
    pub fn now() -> Root {
        Root {
            user: pcp::host::user(),
            me: pcp::rt::user_number().value,
            needs: RefCell::default(),
        }
    }

    fn signed_in(&self) -> Result<(), String> {
        if self.me == 0 {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        Ok(())
    }

    /// What is held of `part`, which this run needs. What is not held yet,
    /// and a read that failed, fail the field.
    fn held<T>(&self, part: Part, held: Held<T>) -> Result<T, String> {
        self.needs.borrow_mut().insert(part);
        match held {
            Held::Read(read) => Ok(read),
            Held::Failed(why) => Err(said(&why)),
            Held::Nothing => Err(NOT_READ_YET.to_string()),
        }
    }

    /// The node's list of checkers: asked for only where there is a key to
    /// show. Where it could not be read the field fails: no key is shown
    /// with its checker's name missing, as if no account held the code.
    fn checkers(&self) -> Result<Vec<Checker>, String> {
        self.held(Part::Checkers, picture::checkers())
    }

    /// One of the signed-in account's two lists, each account as a status.
    fn list(&self, list: record::List) -> Result<Vec<Status>, String> {
        self.signed_in()?;
        let part = match list {
            record::List::Accounts => Part::Accounts,
            record::List::Waiting => Part::Waiting,
        };
        let listed = self.held(part, picture::list(list))?;
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let checkers = self.checkers()?;
        Ok(listed
            .iter()
            .map(|listed| {
                status(
                    name(listed.record.account),
                    &listed.record,
                    listed
                        .recovery_requests
                        .iter()
                        .map(|set| whole_set(set, &checkers))
                        .collect(),
                    &checkers,
                )
            })
            .collect())
    }
}

/// A failure as a field says it: with its kind before the sentence where
/// it has one (`not-signed-in: ...`), as a failure travels everywhere.
fn said(why: &Error) -> String {
    why.message().to_string()
}

/// An account as a person reads one: the text of its number.
fn name(account: u64) -> String {
    AccountNumber::new(account).text()
}

fn key(key: &record::Key, checkers: &[Checker]) -> Key {
    Key {
        checker: key.checker.to_vec(),
        checker_account: crate::checker_account(checkers, &key.checker).map(name),
        sequence: key.seq,
        ending: crate::ending(&key.pem()),
    }
}

/// A set of new keys of which only the id was read.
fn set_by_id(id: u32) -> RecoveryRequest {
    RecoveryRequest {
        id,
        owner: None,
        sign_in: None,
        requested: None,
    }
}

/// A set of new keys as a partner's list has it.
fn whole_set(set: &record::RecoveryRequest, checkers: &[Checker]) -> RecoveryRequest {
    RecoveryRequest {
        id: set.id,
        owner: Some(key(&set.owner, checkers)),
        sign_in: Some(key(&set.active, checkers)),
        requested: Some(set.time.seconds()),
    }
}

/// A record as the live schema says it, under `account`.
fn status(
    account: String,
    stored: &record::Record,
    recovery_requests: Vec<RecoveryRequest>,
    checkers: &[Checker],
) -> Status {
    Status {
        account,
        state: stored.state.name().to_string(),
        since: stored.state_since.map(record::Time::seconds),
        until: stored.state_until.map(record::Time::seconds),
        sign_in: key(&stored.active, checkers),
        owner: key(&stored.owner, checkers),
        partner: stored.partner.map(name),
        pause_seconds: stored.pause_seconds,
        freeze_seconds: stored.freeze_seconds,
        pending: stored.pending.as_ref().map(|pending| Pending {
            kind: pending.kind.name().to_string(),
            owner: pending.owner.as_ref().map(|owner| key(owner, checkers)),
            sign_in: pending.active.as_ref().map(|active| key(active, checkers)),
            partner: pending.partner.map(name),
            pause_seconds: pending.pause_seconds,
            freeze_seconds: pending.freeze_seconds,
            requested: pending.requested.seconds(),
        }),
        prior_owners: stored
            .prior_owners
            .iter()
            .map(|prior| PriorOwner {
                key: key(&prior.key, checkers),
                expires: prior.expires.seconds(),
                paused: prior.paused,
            })
            .collect(),
        recovery_requests,
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema (what it is, who
// may select it, when it fails). Notes on how it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The sign-in and security of `account`, as the key service holds it;
    /// of the signed-in account when `account` is empty. `account` is a
    /// name, or the text of an account's number as a list says it (`#...`
    /// for an account whose name does not fit its number). Null with no
    /// error: the service holds no record of the account (it does not sign
    /// with a key). The sets of new keys that wait are said by their ids
    /// alone. The signed-in account's own, and that of an account whose
    /// recovery partner it is, are answered again whenever the service
    /// says they changed. Of any other account the service tells this
    /// plugin nothing: its status is read when a query on it is opened,
    /// and the answer says that it is not followed. Only auth-sig's own
    /// view may open a query of it. It fails with `not-signed-in` if
    /// nobody is signed in, with the reason if `account` is no account,
    /// and with the reason, in words, if it could not be read.
    fn status(&self, account: String) -> Result<Option<Status>, String> {
        self.signed_in()?;
        // (Under the text it was asked by, as "no record" is. The text of
        // a number is taken as a name is: a list names an account whose
        // name is hashed by it, and a view asks with what a list said.)
        let (asked, number) = if account.is_empty() {
            (self.user.clone(), self.me)
        } else {
            let number = AccountNumber::from_text(&account)
                .ok_or_else(|| format!("{account:?} is not an account"))?
                .value;
            (account, number)
        };
        let read = if number == self.me {
            self.held(Part::Own, picture::own())?
        } else {
            self.held(Part::Other(number), picture::other(number))?
        };
        let Some(read) = read else {
            return Ok(None);
        };
        let checkers = self.checkers()?;
        let sets = read.ids.iter().copied().map(set_by_id).collect();
        Ok(Some(status(asked, &read.record, sets, &checkers)))
    }

    /// Every account whose recovery partner the signed-in account is, in
    /// the order of the accounts' numbers, each with its sign-in and
    /// security and with the sets of new keys that wait, whole. Answered
    /// again whenever the service says that one of them changed, came or
    /// left. Only auth-sig's own view may open a query of it. It fails
    /// with `not-signed-in` if nobody is signed in, or if the chain
    /// refuses the list because this session is not the account's own;
    /// and with the reason, in words, if it could not be read. A failure
    /// is never an empty list.
    fn partner_of(&self) -> Result<Vec<Status>, String> {
        self.list(record::List::Accounts)
    }

    /// Those of the signed-in account's accounts that wait for it: paused
    /// (with the change that is pending) or frozen (with the sets of new
    /// keys that wait, whole). In the order of the accounts' numbers.
    /// Answered again, and fails, as `partnerOf`.
    fn waiting(&self) -> Result<Vec<Status>, String> {
        self.list(record::List::Waiting)
    }
}
