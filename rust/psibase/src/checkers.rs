//! Which code checks a key's signature on a TRANSACTION, as whoever signs
//! one reads it (doc/consensus/claims-build.md, 3.4).
//!
//! A transaction's claim names its checker by the hash of its code, all 32
//! bytes, never by an account. Whoever forms the transaction reads
//! the hash from the chain and hands it to the signer
//! ([`crate::sign_transaction`] takes each key with its hash):
//!
//! - for a key an auth service stored for an account that signs, the hash
//!   stored WITH the key, from the account's record ([`StoredKeys`]). It
//!   may be the hash of code the checker's account no longer holds;
//! - for any other key, the hash of the code that the default checker
//!   account of the key's type holds now, from the node's
//!   `GET /common/checkers` ([`Checkers`]), read each time a transaction
//!   is formed.
//!
//! [`ClaimHashes`] is the two together. Nothing here turns an account's name
//! or number into a hash: a tool that cannot read the hash does not sign.
//!
//! WHOSE RECORDS ARE READ ([`SignsFor`]): those of the accounts a person
//! named as the holders of the keys (a tool's `--key-of`), and those of
//! the senders of the transaction's actions. For a key that a named
//! account holds, the named account's record decides and the senders'
//! records are not looked at; two accounts of one group that hold one key
//! under different hashes stop the signing.
//!
//! WHAT FOLLOWS FROM "THE NAMED ACCOUNT'S RECORD DECIDES":
//!
//! - where a named account holds a key under one hash and a sender holds it
//!   under another, the claim names the named account's hash and the node
//!   refuses that sender's own actions. One claim names one hash, so no hash
//!   passes both, and nothing here stops that signing;
//! - a tool that signs for two senders with one set of keys meets it as a
//!   half: `burst-transfer` signs `root`'s setup and the funder's
//!   transfers with the same keys, so there the setup is taken and the
//!   transfers are refused;
//! - so an account named without need can fail a transaction that passes
//!   without the option.
//!
//! WHAT IS NOT READ, and what is read though it no longer counts:
//!
//! - only `auth-sig`'s records. The records of `auth-multi` (the member
//!   keys of a shared account) are not read: a member's key takes the hash
//!   of the node's list, and naming an account does not reach them;
//! - a record `auth-sig` still holds for an account that has since chosen
//!   another auth service is read like any other. `auth-sig` removes no
//!   record, and nothing here asks which service an account uses now.
//!
//! AS WHOM THE RECORDS ARE READ: as whoever the tool is to the node, which
//! for a key holder with no sign-in is nobody. A node that makes its
//! visitors sign in answers nobody 401 at `auth-sig`; the reading is then
//! asked once more as a guest (`get_stored_keys` of this library: one
//! guest login for a reading, with a key made for it and dropped). The
//! guest's token goes with the readings of these records and with
//! nothing else, and the process holds it for the readings that begin
//! within a minute of that guest login: in its memory alone, for the
//! node that gave it, and no longer. Such a node answers a guest this
//! reading, so the record decides there as anywhere. A guest that is
//! refused too stops the signing: a key whose record could not be read
//! takes no hash from the node's list.
//!
//! A BLOCK's claim (a producer's key in the consensus record) is not of
//! this file: it names code of the record's own list, by the same 32
//! bytes ([`crate::Consensus::claims_are_listed`]).

use crate::{AccountNumber, Checksum256};

/// One entry of `GET /common/checkers`: a checker account of this chain
/// and the hash of the code it holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checker {
    pub account: AccountNumber,
    pub code_hash: Checksum256,
}

/// Why bytes are not an answer of `GET /common/checkers`
/// ([`Checkers::of_bytes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCheckers {
    /// Their size is no whole number of 40-byte entries.
    Size { bytes: usize },
    /// An entry's hash is 32 zero bytes, which name no code.
    NoCode { account: AccountNumber },
    /// An account is there twice, so which code it holds cannot be said.
    Twice { account: AccountNumber },
}

impl NotCheckers {
    /// The refusal as the reader gave it: that crate knows accounts by
    /// their numbers.
    fn of_list(refusal: psibase_checker_list::NotCheckers) -> Self {
        use psibase_checker_list::NotCheckers as Refusal;
        match refusal {
            Refusal::Size { bytes } => NotCheckers::Size { bytes },
            Refusal::NoCode { account } => NotCheckers::NoCode {
                account: AccountNumber::new(account),
            },
            Refusal::Twice { account } => NotCheckers::Twice {
                account: AccountNumber::new(account),
            },
        }
    }

    fn as_list(&self) -> psibase_checker_list::NotCheckers {
        use psibase_checker_list::NotCheckers as Refusal;
        match *self {
            NotCheckers::Size { bytes } => Refusal::Size { bytes },
            NotCheckers::NoCode { account } => Refusal::NoCode {
                account: account.value,
            },
            NotCheckers::Twice { account } => Refusal::Twice {
                account: account.value,
            },
        }
    }
}

/// The reader's words (`psibase_checker_list`, the one text of each
/// refusal), with an account written as its name.
impl core::fmt::Display for NotCheckers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.as_list().words(AccountNumber::new))
    }
}

impl std::error::Error for NotCheckers {}

/// Why a claim for a key cannot be formed ([`Checkers::for_key`],
/// [`ClaimHashes::checker_of`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoChecker {
    /// The bytes are not a public key of a type a verify service takes.
    NoKeyType,
    /// The node lists no code for the default checker account of the
    /// key's type.
    NotOnThisChain { checker: AccountNumber },
    /// Two of the accounts that sign hold the key with different hashes: one
    /// claim names one hash.
    StoredWithTwoIds {
        /// The key: the DER bytes of its SubjectPublicKeyInfo.
        key: Vec<u8>,
        first: AccountNumber,
        second: AccountNumber,
        /// Whether the tool has the option `--key-of`
        /// ([`SignsFor::has_key_of`]): the words name it only then.
        has_key_of: bool,
    },
}

impl core::fmt::Display for NoChecker {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NoChecker::NoKeyType => f.write_str("no verify service takes this kind of key"),
            NoChecker::NotOnThisChain { checker } => write!(
                f,
                "this chain has no checker for that type of key (its node lists no code for \
                 `{checker}`): no transaction can be signed with such a key here"
            ),
            NoChecker::StoredWithTwoIds {
                key,
                first,
                second,
                has_key_of,
            } => {
                write!(
                    f,
                    "`{first}` and `{second}` hold the key ending in `...{}` with the hashes of \
                     different checkers: one signature cannot count for both. Sign for each in \
                     a transaction of its own",
                    crate::key_ending(key)
                )?;
                if *has_key_of {
                    f.write_str(
                        ", or name the one whose record is to decide, and no other, with \
                         --key-of ACCOUNT",
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for NoChecker {}

/// What a node answers `GET /common/checkers`: the checker accounts of
/// this chain's keys and the code each holds now, in the node's order.
///
/// An account the reader does not know is kept as it is and never looked
/// up. Two accounts may hold the same code. The empty list is a valid
/// answer: the chain has no checker of keys.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checkers(Vec<Checker>);

impl Checkers {
    /// The list the body of a node's answer gives, or why it gives none:
    /// 40 bytes for each entry (the account's number, least significant
    /// byte first, then the hash), nothing before, between or after. The
    /// answer is taken whole or refused whole.
    ///
    /// The one reader of those bytes is `psibase_checker_list::of_bytes`,
    /// a crate with no dependencies that a client plugin links as it is
    /// (it links no chain crate); this gives what it read in the
    /// library's types.
    pub fn of_bytes(bytes: &[u8]) -> Result<Self, NotCheckers> {
        let entries = psibase_checker_list::of_bytes(bytes).map_err(NotCheckers::of_list)?;
        Ok(Self(
            entries
                .into_iter()
                .map(|entry| Checker {
                    account: AccountNumber::new(entry.account),
                    code_hash: entry.code_hash,
                })
                .collect(),
        ))
    }

    pub fn entries(&self) -> &[Checker] {
        &self.0
    }

    /// The hash of the code `account` holds now, if the node lists it.
    pub fn held_by(&self, account: AccountNumber) -> Option<Checksum256> {
        self.0
            .iter()
            .find(|entry| entry.account == account)
            .map(|entry| entry.code_hash)
    }

    /// The hash a claim names for a key that NO auth service stored (a key
    /// proven for the first time; a credential's key issued with that
    /// account): the entry of the default checker account of the key's
    /// type. `key` is a DER SubjectPublicKeyInfo. No entry: this chain has
    /// no checker for that type of key, and nothing can be signed with it.
    pub fn for_key(&self, key: &[u8]) -> Result<Checksum256, NoChecker> {
        let checker = crate::verifier_for(key).ok_or(NoChecker::NoKeyType)?;
        self.held_by(checker)
            .ok_or(NoChecker::NotOnThisChain { checker })
    }
}

/// A key an auth service stored for an account, with the hash of the code
/// that checked its type's signatures when it was stored. A claim counts
/// for the key only if it names this hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKey {
    /// The DER bytes of a SubjectPublicKeyInfo.
    pub key: Vec<u8>,
    pub checker: Checksum256,
}

/// The keys `auth-sig` holds for one account, as of the block its query
/// service answered at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKeys {
    pub account: AccountNumber,
    pub owner: StoredKey,
    pub active: StoredKey,
    /// Replaced owner keys still in their freeze windows.
    pub prior_owners: Vec<StoredKey>,
}

/// Which of its hashes a key takes that ONE record holds twice, in two roles,
/// under two hashes (the key was stored again after its checker's account was
/// given other code).
///
/// It follows what the transaction does, because a claim names one hash and
/// `auth-sig` counts it only for the pairs (hash, key) of the record that
/// carry that hash: under the hash of its role as the active key the claim is
/// the active key's and no more; under the hash of its role as a replaced
/// owner key it is a replaced owner's and no more.
///
/// The order is this library's choice between two hashes, not the service's.
/// `auth-sig` has no order of roles: a claim holds EVERY role the record
/// stores under its hash and key, so a key stored twice under ONE hash needs
/// no choice and never meets this. Only a key under two DIFFERENT hashes
/// does: its one claim holds the roles of the one hash it names.
///
/// What no order can do: a transaction that mixes an action an active key
/// may send with one of `pause`, `freeze` and `proposeRecovery` has, for
/// such a key, no single hash that passes both. It takes [`ActiveFirst`]
/// and the node refuses it; the two go in transactions of their own.
///
/// [`ActiveFirst`]: RoleOrder::ActiveFirst
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RoleOrder {
    /// Owner key, active key, replaced owner keys: for a transaction with
    /// any action an active key may send. A replaced owner key sends none
    /// of those, so the hash of the active role is the one that counts.
    #[default]
    ActiveFirst,
    /// Owner key, replaced owner keys, active key: for a transaction whose
    /// actions are ONLY `auth-sig`'s `pause`, `freeze` and
    /// `proposeRecovery`. An active key may send none of the three and a
    /// replaced owner key may, so the hash of the replaced owner's role is
    /// the one that counts. A key that is in the replaced owner keys twice
    /// under two hashes is taken at its first entry, also where that entry
    /// has used its one `pause` and the second has not.
    ReplacedFirst,
}

impl RoleOrder {
    /// The order for a transaction of `actions`.
    pub fn of_actions(actions: &[crate::Action]) -> Self {
        let owners_only = |action: &crate::Action| {
            action.service == crate::services::auth_sig::SERVICE
                && ["pause", "freeze", "proposeRecovery"]
                    .iter()
                    .any(|name| action.method == crate::MethodNumber::from(*name))
        };
        if !actions.is_empty() && actions.iter().all(owners_only) {
            RoleOrder::ReplacedFirst
        } else {
            RoleOrder::ActiveFirst
        }
    }
}

impl StoredKeys {
    /// The hash stored with `key`, if the account holds the key. Where the
    /// record holds the key once, or twice under one hash, there is one
    /// answer. Where it holds it under two hashes, `order` says which role's
    /// hash is taken ([`RoleOrder`]): the owner key's first in both.
    pub fn checker_of(&self, key: &[u8], order: RoleOrder) -> Option<Checksum256> {
        let (owner, active) = ([&self.owner], [&self.active]);
        let replaced = self.prior_owners.iter();
        let roles: Vec<&StoredKey> = match order {
            RoleOrder::ActiveFirst => owner.into_iter().chain(active).chain(replaced).collect(),
            RoleOrder::ReplacedFirst => owner.into_iter().chain(replaced).chain(active).collect(),
        };
        roles
            .into_iter()
            .find(|stored| stored.key == key)
            .map(|stored| stored.checker)
    }
}

/// The hash stored with `key` in `stored`, the records of ONE group of
/// accounts (the accounts a person named, or the senders): `None` if none
/// of them holds it. Refused where two hold it with different hashes: one
/// claim names one hash, and nothing here says which of the two accounts
/// the signature is meant for.
pub fn stored_checker(
    key: &[u8],
    stored: &[StoredKeys],
    order: RoleOrder,
) -> Result<Option<Checksum256>, NoChecker> {
    let mut held = stored
        .iter()
        .filter_map(|keys| Some((keys.account, keys.checker_of(key, order)?)));
    let Some((first, hash)) = held.next() else {
        return Ok(None);
    };
    match held.find(|(_, other)| *other != hash) {
        Some((second, _)) => Err(NoChecker::StoredWithTwoIds {
            key: key.to_vec(),
            first,
            second,
            has_key_of: false,
        }),
        None => Ok(Some(hash)),
    }
}

/// What a tool says of a transaction it forms, for the hashes its claims
/// name: whose records are read, and which hash a key takes that one record
/// holds under two.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SignsFor {
    /// The accounts a person named as the holders of the signing keys (a
    /// tool's `--key-of`), in the order given, each once. For a key one of
    /// them holds, its record decides: the senders' are not looked at.
    pub named: Vec<AccountNumber>,
    /// The senders of the transaction's actions that are not named, in
    /// their order, each once.
    pub senders: Vec<AccountNumber>,
    pub order: RoleOrder,
    /// Whether the tool has the option `--key-of`, by which a person names
    /// accounts. What the library says to a person speaks of the option
    /// only where this is so ([`SignsFor::with_key_of`]): a tool without
    /// it is told which accounts were asked about, and of no option.
    pub has_key_of: bool,
}

impl SignsFor {
    /// For a transaction of `actions`; `named`: the accounts a person
    /// named as the holders of the keys.
    pub fn of_actions(actions: &[crate::Action], named: &[AccountNumber]) -> Self {
        let senders: Vec<AccountNumber> = actions.iter().map(|action| action.sender).collect();
        Self {
            order: RoleOrder::of_actions(actions),
            ..Self::of_accounts(&senders, named)
        }
    }

    /// For a transaction that `senders` send, of actions an active key
    /// may send: what a program uses that names its accounts in its code.
    pub fn of_accounts(senders: &[AccountNumber], named: &[AccountNumber]) -> Self {
        let mut signs_for = Self::default();
        for account in named {
            if !signs_for.named.contains(account) {
                signs_for.named.push(*account);
            }
        }
        for account in senders {
            if !signs_for.named.contains(account) && !signs_for.senders.contains(account) {
                signs_for.senders.push(*account);
            }
        }
        signs_for
    }

    /// The same, said by a tool that has the option `--key-of`: `named`
    /// is what a person gave with it, which may be nothing.
    pub fn with_key_of(self) -> Self {
        Self {
            has_key_of: true,
            ..self
        }
    }

    /// The accounts `auth-sig` is asked about: the named ones, then the
    /// senders; each once. It may have a record for one of them and none
    /// for another.
    pub fn accounts(&self) -> Vec<AccountNumber> {
        self.named.iter().chain(&self.senders).copied().collect()
    }

    /// The accounts `auth-sig` was asked about, as a person is told of
    /// them ("the accounts it was asked about (...)"): the named ones,
    /// said to be named where the tool has the option, then the others.
    /// ASKED ABOUT, and not "whose records were read": an account that
    /// `auth-sig` has no record for is one of them. A person is told of
    /// these and of no other: what a tool calls a sender is spoken of
    /// only if `auth-sig` was asked about it.
    ///
    /// Only a tool that signs says this to a person, so it is built where
    /// its users are ([`crate::key_of_hint`], and the reading of the list
    /// of checkers).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn asked_words(&self) -> String {
        let listed = |accounts: &[AccountNumber]| -> String {
            let names: Vec<String> = accounts.iter().map(|a| format!("`{a}`")).collect();
            names.join(", ")
        };
        let mut groups = Vec::new();
        if !self.named.is_empty() && self.has_key_of {
            groups.push(format!("{}, named with --key-of", listed(&self.named)));
        } else if !self.named.is_empty() {
            groups.push(listed(&self.named));
        }
        if !self.senders.is_empty() {
            groups.push(listed(&self.senders));
        }
        let asked = if groups.is_empty() {
            "none".to_string()
        } else {
            groups.join("; ")
        };
        format!("the accounts it was asked about ({asked})")
    }
}

/// What a tool read from a node to name the checkers of the keys it signs
/// one transaction with: the records of the accounts named and of the
/// senders, and the node's list of checkers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClaimHashes {
    checkers: Checkers,
    /// Whose records were asked for, with a record or without one.
    signs_for: SignsFor,
    named: Vec<StoredKeys>,
    senders: Vec<StoredKeys>,
}

impl ClaimHashes {
    /// For a transaction of actions an active key may send, `stored`
    /// being the records of its senders, and no account named.
    pub fn new(checkers: Checkers, stored: Vec<StoredKeys>) -> Self {
        let senders: Vec<AccountNumber> = stored.iter().map(|record| record.account).collect();
        Self::of(&SignsFor::of_accounts(&senders, &[]), stored, checkers)
    }

    /// For the transaction `signs_for` speaks of. `stored`: the records
    /// read, each of one of `signs_for.accounts()`; a record of any other
    /// account is not looked at. The records stand in the order of the
    /// accounts in `signs_for`, whatever order they were read in.
    pub fn of(signs_for: &SignsFor, stored: Vec<StoredKeys>, checkers: Checkers) -> Self {
        let records_of = |accounts: &[AccountNumber]| -> Vec<StoredKeys> {
            accounts
                .iter()
                .filter_map(|account| stored.iter().find(|record| record.account == *account))
                .cloned()
                .collect()
        };
        Self {
            checkers,
            signs_for: signs_for.clone(),
            named: records_of(&signs_for.named),
            senders: records_of(&signs_for.senders),
        }
    }

    /// The hash stored with `key` in the records read: the one a named
    /// account holds it with; where no named account holds the key, the
    /// one a sender holds it with; `None` where no record holds it.
    /// Refused where two accounts of the group that decides hold it with
    /// different hashes ([`stored_checker`]).
    pub fn stored_checker(&self, key: &[u8]) -> Result<Option<Checksum256>, NoChecker> {
        let order = self.signs_for.order;
        let stored = match stored_checker(key, &self.named, order) {
            Ok(None) => stored_checker(key, &self.senders, order),
            decided => decided,
        };
        // The stop names the option only to a person whose tool has it
        stored.map_err(|stop| match stop {
            NoChecker::StoredWithTwoIds {
                key, first, second, ..
            } => NoChecker::StoredWithTwoIds {
                key,
                first,
                second,
                has_key_of: self.signs_for.has_key_of,
            },
            other => other,
        })
    }

    /// The hash a claim for `key` names: the one stored with the key
    /// ([`ClaimHashes::stored_checker`]); for a key no record holds, the one
    /// its type's default checker account holds now
    /// ([`Checkers::for_key`]). Never an account's number.
    pub fn checker_of(&self, key: &[u8]) -> Result<Checksum256, NoChecker> {
        match self.stored_checker(key)? {
            Some(hash) => Ok(hash),
            None => self.checkers.for_key(key),
        }
    }

    /// Each of `keys` as it signs a transaction: with the hash its claim
    /// names, and whether that hash is the list's (no record holds the key;
    /// such a key knows which accounts `auth-sig` was asked about).
    #[cfg(not(target_family = "wasm"))]
    pub fn keys(&self, keys: &[crate::AnyPrivateKey]) -> Result<Vec<crate::CheckedKey>, NoChecker> {
        keys.iter()
            .map(|key| {
                let public = key.public_key();
                Ok(match self.stored_checker(&public)? {
                    Some(hash) => key.checked_by(hash),
                    None => {
                        key.checked_by_the_list(self.checkers.for_key(&public)?, &self.signs_for)
                    }
                })
            })
            .collect()
    }
}

#[cfg(not(target_family = "wasm"))]
pub use record::StoredKeysQuery;

/// The reading of an account's record from `auth-sig`'s query service, by
/// pql (a compiled query, answered in PSSZ).
#[cfg(not(target_family = "wasm"))]
mod record {
    use super::{StoredKey, StoredKeys};
    use crate::{AccountNumber, Checksum256};
    use anyhow::{anyhow, bail};
    use psio::graphql::{prepared, FieldError, GqlSchema, Query, Variables};
    use psio::pssz::dynamic::{decode_exact, layout, Value};
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema};
    use psio::pssz::Pssz;

    /// What is asked. `checker` is the hash stored with a key, 32 bytes; the
    /// account is a parameter, given as its number.
    const QUERY: &str = "query($name: AccountNumber!) { account(name: $name) { \
                         owner { key checker } active { key checker } \
                         priorOwners { key checker } } }";

    const SERVICE: &str = "the `auth-sig` query service";

    /// The question for an account's stored keys, compiled against the
    /// schema `auth-sig`'s query service publishes (`GET /pql-schema`), and
    /// the reader of its answers. Bytes in, bytes out: nothing is sent
    /// here.
    pub struct StoredKeysQuery {
        schema: GqlSchema,
        query: Query,
    }

    impl StoredKeysQuery {
        /// From the bytes the service publishes. Refused where the service
        /// does not answer every stored key with its checker's hash as
        /// bytes: a hash is never read from text.
        pub fn of_schema(published: &[u8]) -> Result<Self, anyhow::Error> {
            let schema = GqlSchema::from_bytes(published)
                .map_err(|e| anyhow!("{SERVICE} publishes no pql schema this tool reads ({e})"))?;
            let query =
                Query::prepare(&schema, QUERY, None, &Variables::new(), None).map_err(|e| {
                    anyhow!(
                        "{SERVICE} does not answer an account's keys each with the hash of its \
                         checker (`key`, `checker`): {e}"
                    )
                })?;
            // The account is given as the 8 bytes of its number
            let by_number = match &query.parameters[..] {
                [name] => layout::<Pssz>(&schema.ir, &name.ty)
                    .is_ok_and(|account| account.fixed && account.size == 8),
                _ => false,
            };
            if !by_number {
                bail!("{SERVICE} does not take the account it is asked about as its number");
            }
            for held in ["owner", "active", "priorOwners"] {
                for member in ["key", "checker"] {
                    if !bytes_at(&schema.ir, &query.response, &["account", held, member]) {
                        bail!(
                            "{SERVICE} does not answer `{held} {{ {member} }}` as bytes: a \
                             key's checker is read as the 32 bytes of its hash, never from text, a \
                             number or an account"
                        );
                    }
                }
            }
            Ok(Self { schema, query })
        }

        /// The body of the `POST /pql` that asks for `account`'s keys.
        pub fn request(&self, account: AccountNumber) -> Result<Vec<u8>, anyhow::Error> {
            let mut values = prepared::Values::new(1);
            values.fixed(&account.value.to_le_bytes());
            let values = values.finish().map_err(|e| anyhow!("{e}"))?;
            Ok(prepared::request(
                self.query.signature,
                &self.query.pql,
                &values,
            ))
        }

        /// The keys the service's answer gives for `account`; `None`: it
        /// holds no record of the account (the account is not one of
        /// `auth-sig`'s).
        pub fn read(
            &self,
            account: AccountNumber,
            answer: &[u8],
        ) -> Result<Option<StoredKeys>, anyhow::Error> {
            let not_an_answer = || anyhow!("what {SERVICE} answered is not a pql answer");
            let data = match answer.split_first() {
                Some((0, rest)) => {
                    let (length, rest) = rest.split_first_chunk::<4>().ok_or_else(not_an_answer)?;
                    let length = u32::from_le_bytes(*length) as usize;
                    if length > rest.len() {
                        return Err(not_an_answer());
                    }
                    let (data, errors) = rest.split_at(length);
                    let errors = psio::pssz::decode_strict::<Pssz, Vec<FieldError>>(errors)
                        .map_err(|_| not_an_answer())?;
                    if let Some(error) = errors.first() {
                        bail!(
                            "{SERVICE} could not answer the keys of `{account}`: {}",
                            error.message
                        );
                    }
                    data
                }
                Some((1, why)) => bail!(
                    "{SERVICE} refused to answer the keys of `{account}`: {}",
                    String::from_utf8_lossy(why)
                ),
                Some((2, [])) => bail!(
                    "{SERVICE} was given other code while it was asked for the keys of \
                     `{account}`"
                ),
                _ => return Err(not_an_answer()),
            };
            let value = decode_exact::<Pssz>(&self.schema.ir, &self.query.response, data)
                .map_err(|_| not_an_answer())?;
            let Some(record) = present(member(&value, "account")?) else {
                return Ok(None);
            };
            let mut prior_owners = Vec::new();
            match present(member(record, "priorOwners")?) {
                Some(Value::Sequence(keys)) => {
                    for key in keys {
                        prior_owners.push(stored_key(key)?);
                    }
                }
                _ => return Err(not_the_record()),
            }
            Ok(Some(StoredKeys {
                account,
                owner: stored_key(member(record, "owner")?)?,
                active: stored_key(member(record, "active")?)?,
                prior_owners,
            }))
        }
    }

    fn not_the_record() -> anyhow::Error {
        anyhow!("what {SERVICE} answered is not an account's keys")
    }

    fn member<'a>(record: &'a Value, name: &str) -> Result<&'a Value, anyhow::Error> {
        match record {
            Value::Record(members) => members
                .iter()
                .find(|(member, _)| member == name)
                .map(|(_, value)| value)
                .ok_or_else(not_the_record),
            _ => Err(not_the_record()),
        }
    }

    /// The value under the options a service answers a member in; `None`
    /// where it is absent.
    fn present(mut value: &Value) -> Option<&Value> {
        while let Value::Optional(inner) = value {
            value = inner.as_deref()?;
        }
        Some(value)
    }

    fn bytes<'a>(record: &'a Value, name: &str) -> Result<&'a [u8], anyhow::Error> {
        match present(member(record, name)?) {
            Some(Value::Bytes(bytes)) => Ok(bytes),
            _ => Err(not_the_record()),
        }
    }

    fn stored_key(value: &Value) -> Result<StoredKey, anyhow::Error> {
        let record = present(value).ok_or_else(not_the_record)?;
        let key = bytes(record, "key")?.to_vec();
        let checker = bytes(record, "checker")?;
        let checker: Checksum256 = checker.try_into().map_err(|_| {
            anyhow!(
                "{SERVICE} answered a key's checker in {} bytes: a code's hash is 32 bytes",
                checker.len()
            )
        })?;
        if checker == [0; 32] {
            bail!("{SERVICE} answered a key's checker as 32 zero bytes, which name no code");
        }
        Ok(StoredKey { key, checker })
    }

    /// Whether what is answered at `path` below `ty` is bytes (psio's
    /// `hex`, over a list or an array of bytes), looking through options
    /// and lists on the way.
    fn bytes_at(schema: &Schema, ty: &AnyType, path: &[&str]) -> bool {
        let mut ty = ty;
        let mut path = path.iter();
        let mut next = path.next();
        // No valid type nests deeper; the limit stops a malformed schema.
        for _ in 0..64 {
            let Ok(wire) = schema.wire(ty) else {
                return false;
            };
            match (&wire.value, next) {
                (AnyValue::Option(option), _) => ty = &option.r#type,
                (AnyValue::List(list), Some(_)) => ty = &list.r#type,
                (AnyValue::Object(object), Some(name)) => {
                    let Some(member) = object.members.iter().find(|m| m.name == **name) else {
                        return false;
                    };
                    ty = &member.r#type;
                    next = path.next();
                }
                (AnyValue::Custom(custom), None) => return custom.id == "hex",
                _ => return false,
            }
        }
        false
    }
}
