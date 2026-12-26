//! Which code checks a key's signature on a TRANSACTION, as whoever signs
//! one reads it (doc/consensus/claims-build.md, 3.4).
//!
//! A transaction's claim names its checker by the id of its code, 8 bytes
//! ([`CodeId`]), never by an account. Whoever forms the transaction reads
//! the id from the chain and hands it to the signer
//! ([`crate::sign_transaction`] takes each key with its id):
//!
//! - for a key an auth service stored for an account that signs, the id
//!   stored WITH the key, from the account's record ([`StoredKeys`]). It
//!   may be the id of code the checker's account no longer holds;
//! - for any other key, the id of the code that the default checker
//!   account of the key's type holds now, from the node's
//!   `GET /common/checkers` ([`Checkers`]), read each time a transaction
//!   is formed.
//!
//! [`ClaimIds`] is the two together. Nothing here turns an account's name
//! or number into an id: a tool that cannot read the id does not sign.
//!
//! A BLOCK's claim (a producer's key in the consensus record) is not of
//! this file: it names the account of a verify service.

use crate::{AccountNumber, CodeId};

/// One entry of `GET /common/checkers`: a checker account of this chain
/// and the id of the code it holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checker {
    pub account: AccountNumber,
    pub code_id: CodeId,
}

/// Why bytes are not an answer of `GET /common/checkers`
/// ([`Checkers::of_bytes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCheckers {
    /// Their size is no whole number of 16-byte entries.
    Size { bytes: usize },
    /// An entry's id is 8 zero bytes, which name no code.
    NoCode { account: AccountNumber },
    /// An account is there twice, so which code it holds cannot be said.
    Twice { account: AccountNumber },
}

impl core::fmt::Display for NotCheckers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NotCheckers::Size { bytes } => {
                write!(
                    f,
                    "its {bytes} bytes are no whole number of 16-byte entries"
                )
            }
            NotCheckers::NoCode { account } => {
                write!(
                    f,
                    "the id it gives `{account}` is 8 zero bytes, which name no code"
                )
            }
            NotCheckers::Twice { account } => write!(f, "it lists `{account}` twice"),
        }
    }
}

impl std::error::Error for NotCheckers {}

/// Why a claim for a key cannot be formed ([`Checkers::for_key`],
/// [`ClaimIds::checker_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoChecker {
    /// The bytes are not a public key of a type a verify service takes.
    NoKeyType,
    /// The node lists no code for the default checker account of the
    /// key's type.
    NotOnThisChain { checker: AccountNumber },
    /// Two of the accounts that sign hold the key with different ids: one
    /// claim names one id.
    StoredWithTwoIds {
        first: AccountNumber,
        second: AccountNumber,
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
            NoChecker::StoredWithTwoIds { first, second } => write!(
                f,
                "`{first}` and `{second}` hold this key with the ids of different checkers: \
                 one signature cannot count for both; sign for each in a transaction of its own"
            ),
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
    /// The list the body of a node's answer gives, or why it gives none.
    /// The one reader of those bytes: 16 for each entry (the account's
    /// number, least significant byte first, then the id), nothing before,
    /// between or after. The answer is taken whole or refused whole.
    pub fn of_bytes(bytes: &[u8]) -> Result<Self, NotCheckers> {
        if bytes.len() % 16 != 0 {
            return Err(NotCheckers::Size { bytes: bytes.len() });
        }
        let mut seen = std::collections::HashSet::new();
        let mut entries = Vec::with_capacity(bytes.len() / 16);
        for entry in bytes.chunks_exact(16) {
            let (account, code_id) = entry.split_at(8);
            let account = AccountNumber::new(u64::from_le_bytes(account.try_into().unwrap()));
            let code_id: CodeId = code_id.try_into().unwrap();
            if code_id == [0; 8] {
                return Err(NotCheckers::NoCode { account });
            }
            if !seen.insert(account.value) {
                return Err(NotCheckers::Twice { account });
            }
            entries.push(Checker { account, code_id });
        }
        Ok(Self(entries))
    }

    pub fn entries(&self) -> &[Checker] {
        &self.0
    }

    /// The id of the code `account` holds now, if the node lists it.
    pub fn held_by(&self, account: AccountNumber) -> Option<CodeId> {
        self.0
            .iter()
            .find(|entry| entry.account == account)
            .map(|entry| entry.code_id)
    }

    /// The id a claim names for a key that NO auth service stored (a key
    /// proven for the first time, a credential's key): the entry of the
    /// default checker account of the key's type. `key` is the DER bytes
    /// of a SubjectPublicKeyInfo. No entry: this chain has no checker for
    /// that type of key, and nothing can be signed with it here.
    pub fn for_key(&self, key: &[u8]) -> Result<CodeId, NoChecker> {
        let checker = crate::verifier_for(key).ok_or(NoChecker::NoKeyType)?;
        self.held_by(checker)
            .ok_or(NoChecker::NotOnThisChain { checker })
    }
}

/// A key an auth service stored for an account, with the id of the code
/// that checked its type's signatures when it was stored. A claim counts
/// for the key only if it names this id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKey {
    /// The DER bytes of a SubjectPublicKeyInfo.
    pub key: Vec<u8>,
    pub checker: CodeId,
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

impl StoredKeys {
    /// The id stored with `key`, if the account holds the key: as its
    /// owner key, else as its active key, else as a replaced owner key.
    /// Where one key is stored twice with two ids, this is the id under
    /// which a claim does the most (`auth-sig` takes a claim for the first
    /// stored pair it equals, owner first; a replaced owner key may only
    /// pause and freeze).
    pub fn checker_of(&self, key: &[u8]) -> Option<CodeId> {
        [&self.owner, &self.active]
            .into_iter()
            .chain(&self.prior_owners)
            .find(|stored| stored.key == key)
            .map(|stored| stored.checker)
    }
}

/// The id stored with `key` in the records of the accounts that sign:
/// `None` if none of them holds it. Refused where two hold it with
/// different ids.
pub fn stored_checker(key: &[u8], stored: &[StoredKeys]) -> Result<Option<CodeId>, NoChecker> {
    let mut held = stored
        .iter()
        .filter_map(|keys| Some((keys.account, keys.checker_of(key)?)));
    let Some((first, id)) = held.next() else {
        return Ok(None);
    };
    match held.find(|(_, other)| *other != id) {
        Some((second, _)) => Err(NoChecker::StoredWithTwoIds { first, second }),
        None => Ok(Some(id)),
    }
}

/// What a tool read from a node to name the checkers of the keys it signs
/// one transaction with: the records of the accounts that sign, and the
/// node's list of checkers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClaimIds {
    checkers: Checkers,
    stored: Vec<StoredKeys>,
}

impl ClaimIds {
    pub fn new(checkers: Checkers, stored: Vec<StoredKeys>) -> Self {
        Self { checkers, stored }
    }

    /// The id a claim for `key` names: the one stored with the key for an
    /// account that signs ([`stored_checker`]); for a key none of them
    /// holds, the one its type's default checker account holds now
    /// ([`Checkers::for_key`]). Never an account's number.
    pub fn checker_of(&self, key: &[u8]) -> Result<CodeId, NoChecker> {
        match stored_checker(key, &self.stored)? {
            Some(id) => Ok(id),
            None => self.checkers.for_key(key),
        }
    }

    /// Each of `keys` as it signs a transaction: with the id its claim
    /// names.
    #[cfg(not(target_family = "wasm"))]
    pub fn keys(&self, keys: &[crate::AnyPrivateKey]) -> Result<Vec<crate::CheckedKey>, NoChecker> {
        keys.iter()
            .map(|key| Ok(key.checked_by(self.checker_of(&key.public_key())?)))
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
    use crate::{AccountNumber, CodeId};
    use anyhow::{anyhow, bail};
    use psio::graphql::{prepared, FieldError, GqlSchema, Query, Variables};
    use psio::pssz::dynamic::{decode_exact, layout, Value};
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema};
    use psio::pssz::Pssz;

    /// What is asked. `checker` is the id stored with a key, 8 bytes; the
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
        /// does not answer every stored key with its checker's id as
        /// bytes: an id is never read from text.
        pub fn of_schema(published: &[u8]) -> Result<Self, anyhow::Error> {
            let schema = GqlSchema::from_bytes(published)
                .map_err(|e| anyhow!("{SERVICE} publishes no pql schema this tool reads ({e})"))?;
            let query =
                Query::prepare(&schema, QUERY, None, &Variables::new(), None).map_err(|e| {
                    anyhow!(
                        "{SERVICE} does not answer an account's keys each with the id of its \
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
                             key's checker is read as the 8 bytes of its id, never from text"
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
        let checker: CodeId = checker.try_into().map_err(|_| {
            anyhow!(
                "{SERVICE} answered a key's checker in {} bytes: an id is 8 bytes",
                checker.len()
            )
        })?;
        if checker == [0; 8] {
            bail!("{SERVICE} answered a key's checker as 8 zero bytes, which name no code");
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
