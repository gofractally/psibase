//! THE CHECKER A KEY'S CLAIM NAMES (gofractally/psibase#3275).
//!
//! A claim is a key and the hash of the CODE that checks a signature made
//! with it: 32 bytes, all of them. Which hash is not this terminal's to
//! choose:
//!
//! - A KEY AN AUTH SERVICE STORED is claimed with the checker the account's
//!   record holds BESIDE THAT KEY. An account may store its key with another
//!   checker than the default one of the key's type, and its auth service
//!   counts a claim only where it names the stored one. The record is read
//!   from the node just before every signing
//!   ([`crate::node::Node::stored_keys`]) and never kept, and the pair is
//!   taken by the key the vault holds ([`ForClaim::claim_checker`]):
//!   nobody hands a checker in.
//! - A KEY NO RECORD HOLDS, where the node SAID so (the account has no
//!   record, or its record has not this key), is claimed with the hash of
//!   the CODE that the default checker ACCOUNT of the key's type holds NOW,
//!   as the node's `GET /common/checkers` gives it
//!   ([`crate::checkers::Checkers`]), and the node decides
//!   ([`of_a_key_no_record_holds`], the one place). That hash is read from
//!   nowhere else, and no account's name or number ever stands in for it.
//! - A PIECE OF EVIDENCE (an app's own proof, attached by its plugin) is no
//!   key's claim, and its checker is no key checker. The plugin names an
//!   ACCOUNT, and the claim names the CODE that account holds NOW, by its
//!   hash, as `setcode` says it just before the signing ([`EvidenceCode`],
//!   [`code_hash`]: the row is there, it holds code, the chain runs it; NO
//!   FLAG is asked). The hash is written by the host alone
//!   ([`ForClaim::evidence_checker`]), which refuses there every hash that
//!   a KEY's claim could carry, whatever account holds the code.
//!
//! NO PART OF A HASH IS READ BY ITSELF. Two hashes are the same code only
//! where all 32 bytes are the same, and the one hash that names no code is
//! 32 zero bytes: a hash that begins with zero bytes names code as any
//! other does.
//!
//! A record that could not be read, a key with nothing beside it, a checker
//! that is not understood, a network whose checkers have none for the key's
//! type: no claim is made, and so nothing is signed.
//!
//! BOTH ARE READ FROM THE NODE JUST BEFORE EVERY SIGNING, with the head
//! ([`crate::node::Node::for_claim`]), handed to that one signing as a
//! [`ForClaim`], and kept for nothing: the next signing reads both again.
//!
//! THE FORM in which a record says the checker beside a key is known to ONE
//! function, [`ClaimChecker::of_record`].
//!
//! THE RECORD IS ASKED FOR BY A QUESTION PREPARED WHEN CLPSI IS BUILT (the
//! module `question`, made by `pql_query!` from auth-sig's schema file): the
//! bytes of the question and the types of its answer are constants of this
//! program, so a signing asks nobody how the service takes a question, and
//! no type here mirrors the record by hand. It selects the keys and what
//! stands beside each, AND NOTHING ELSE of the record: a service whose
//! record changes in a member this terminal does not read answers it as
//! before, and one that changes a member it does read says so
//! ([`StoredKeys::read`]), and nothing is signed with a stored key until
//! clpsi is built against its schema. What stands beside a key comes in
//! the width that schema file gives it and is taken only as a hash's 32
//! bytes (`whole_hash`): a clpsi built against a schema file of another
//! width reads no record that holds a key.
//!
//! WHERE a claim's checker was taken from is said in clpsi's own log, a line
//! for each claim ([`TakenFrom`]): whose claim, and the place of the record
//! or that no record holds the key. Never the key, never the checker.
//!
//! The hash in a claim is not the label a key is DERIVED under
//! (`psibase_vault::derivation`): that one is a constant of the vault, the
//! checker account's NUMBER, and never moves, whatever code the account
//! holds. [`ClaimChecker`] is a type of its own so that neither can be
//! handed where the other is wanted, and nothing of this module reaches the
//! vault's derivation.

use crate::checkers::Checkers;
use anyhow::{anyhow, bail, Result};
use psibase::{AccountNumber, Checksum256};

// THE QUESTION FOR AN ACCOUNT'S RECORD, prepared against the schema auth-sig's
// query service publishes (`GET /pql-schema`), as its own build wrote it to
// the file named here. The text is, character for character, the one the
// library asks at run time (`QUERY` in rust/psibase/src/checkers.rs): the
// two stand or fall together. The account is a parameter, given as its
// number; `checker` is the hash stored with a key, in the width the schema
// file gives it, and taken only where that is 32 bytes (`whole_hash`).
psio_pql_macros::pql_query! {
    mod question,
    schema = "../../packages/system/AuthSig/schema.bin",
    scalars(
        AccountNumber = ::psibase::AccountNumber,
        SubjectPublicKeyInfo = ::psibase::services::auth_sig::SubjectPublicKeyInfo,
    ),
    query = "query($name: AccountNumber!) { account(name: $name) { owner { key checker } active { key checker } priorOwners { key checker } } }",
}

/// The hash a claim names its checker by: the 32 bytes of the hash of the
/// code that checks, as they stand in the packed transaction. Compared
/// whole, and never a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimChecker(Checksum256);

impl ClaimChecker {
    /// WHAT AN ACCOUNT'S RECORD SAYS BESIDE A KEY, as the hash of that
    /// key's claim: THE ONE PLACE that knows the form the record says it in.
    ///
    /// The record says THE 32 BYTES THEMSELVES: the hash of the code that
    /// checks the key's signatures, in the order a claim carries them. They
    /// are taken as they stand, never as text, a number or an account.
    /// THIRTY-TWO ZERO BYTES, AND NOTHING ELSE, name no code: that is
    /// nothing beside the key (none). A hash that only begins with zero
    /// bytes names code as any other does. Whatever the record says later,
    /// only this function moves; nothing here reads any other form.
    pub fn of_record(said: Checksum256) -> Option<ClaimChecker> {
        (said != [0; 32]).then_some(ClaimChecker(said))
    }

    /// The claim that names this checker, of `key`: a key's DER, or, of a
    /// piece of evidence, the bytes its plugin handed. THE ONE PLACE where
    /// the hash is put where the library's claim has it: its member
    /// `verifier`, which a transaction packs as those 32 bytes in their
    /// order.
    pub fn claim(self, key: Vec<u8>) -> psibase::Claim {
        psibase::Claim {
            verifier: self.0,
            rawData: key.into(),
        }
    }
}

/// How it is said that the network's checkers have none for a key's type.
fn cannot_check(account: AccountNumber) -> anyhow::Error {
    anyhow!("this network cannot check a key of this type ({account} holds no code it runs): nothing was signed")
}

/// A KEY NO RECORD HOLDS: its claim names the CODE that the default checker
/// account of the key's type holds NOW, by the hash the node's checkers give
/// for that account. THE ONLY PLACE in this terminal where a checker is
/// taken from anything but an account's record, reached only where the node
/// SAID that no record holds the key ([`ForClaim::claim_checker`]): an
/// account of an auth service that stores no key, or a key that is not the
/// account's, which the node then refuses as it always did.
///
/// `checkers`: what the node answered just now, or why it gave none. Where
/// it gave none, or lists no entry for the account, this network cannot be
/// signed for with a key of this type: that is said, and nothing is
/// claimed. No other hash stands in, and no account's number.
fn of_a_key_no_record_holds(
    key: &[u8],
    checkers: &Result<Checkers, String>,
) -> Result<ClaimChecker> {
    let account =
        psibase::verifier_for(key).ok_or_else(|| anyhow!("no verifier accepts this key"))?;
    let checkers = checkers
        .as_ref()
        .map_err(|why| anyhow!("{why}: nothing was signed"))?;
    match checkers.held_by(account) {
        Some(hash) => Ok(ClaimChecker(hash)),
        None => Err(cannot_check(account)),
    }
}

/// Where the checker of a key's claim was taken from, AS CLPSI'S OWN LOG
/// SAYS IT (its `Display`; `$CLPSI_LOG`, a line for each claim). It holds
/// whose claim it is and the place, and nothing else, so the line cannot
/// say a key, a checker or anything else a record holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakenFrom {
    account: AccountNumber,
    /// The place of the account's record the key stands at; none: the node
    /// said that no record holds the key ([`of_a_key_no_record_holds`]).
    place: Option<Place>,
}

impl std::fmt::Display for TakenFrom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let account = self.account;
        match self.place {
            Some(place) => write!(
                f,
                "the claim's checker for {account}: the one its record holds beside the {place} key"
            ),
            None => write!(
                f,
                "the claim's checker for {account}: no record holds this key"
            ),
        }
    }
}

/// Where in an account's record a key stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Owner,
    Active,
    PriorOwner,
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Place::Owner => "owner",
            Place::Active => "active",
            Place::PriorOwner => "prior owner",
        })
    }
}

/// A key of a record (its DER) and what the record says beside it, as the
/// record says it: 32 bytes, read by [`ClaimChecker::of_record`] alone.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair {
    place: Place,
    key: Vec<u8>,
    beside: Checksum256,
}

/// Why a record is not read whose checker beside a key is not 32 bytes
/// ([`whole_hash`]).
const NOT_A_HASH: &str = "a key's checker is not the 32 bytes of a hash";

/// WHAT THE PREPARED QUESTION'S READER GAVE BESIDE A KEY, AS A HASH: its 32
/// bytes as they stand, and NO OTHER FORM IS EVER TAKEN. Bytes of another
/// width are no hash: none is given, and nothing is filled up or cut.
///
/// The width is a parameter because the type the reader gives `checker` is
/// not written in this program: `pql_query!` takes it from auth-sig's
/// schema file when clpsi is built. Under a schema file whose `checker` is
/// not 32 bytes clpsi still builds, and reads no record that holds a key
/// ([`StoredKeys::read`]).
fn whole_hash<const WIDTH: usize>(said: [u8; WIDTH]) -> Option<Checksum256> {
    said.as_slice().try_into().ok()
}

/// The keys an account's auth-sig record holds, each with what the record
/// says beside it, AS THE NODE ANSWERED JUST NOW. Made only by reading the
/// node's answer ([`StoredKeys::read`]): there is no other way to one, so
/// "no record holds this key" is always the node's word and never the lack
/// of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKeys {
    account: AccountNumber,
    /// In the order a pair is taken in: the owner key's, the active key's,
    /// then the prior owner keys' in the record's order. (An owner key
    /// authorizes everything; a prior owner key next to nothing.)
    pairs: Vec<Pair>,
}

impl StoredKeys {
    /// The question that asks auth-sig for `account`'s record, as the body
    /// of a `POST /pql`: the prepared question (the module `question`),
    /// then the account, as its number. Every key the record holds, with
    /// what stands beside each.
    pub fn query(account: AccountNumber) -> Result<Vec<u8>> {
        question::Variables { name: account }
            .request()
            .map_err(|why| Self::unread(account, why))
    }

    /// How it is said that `account`'s record could not be read, with why.
    pub fn unread(account: AccountNumber, why: impl std::fmt::Display) -> anyhow::Error {
        anyhow!("{account}'s keys could not be read from the network ({why}): nothing was signed")
    }

    /// The answer auth-sig gave to [`StoredKeys::query`]. An account with
    /// no record (`account` is none) holds no key: that is an answer. An
    /// answer that is anything else than a record or none is an error, in
    /// its own words; nothing is guessed from it: bytes that are no answer
    /// to this question, a member the service could not answer, a question
    /// it refused, or a service whose record is of other definitions than
    /// the question was prepared for. A record that says what stands
    /// beside a key in another width than a hash's 32 bytes is not read
    /// either ([`whole_hash`]).
    pub fn read(account: AccountNumber, answer: &[u8]) -> Result<StoredKeys> {
        use psio::graphql::prepared::Answer;
        let unread = |why: &str| Self::unread(account, why);
        let data = match question::read(answer).map_err(|why| unread(why))? {
            Answer::Data { data, errors } => {
                if let Some(error) = errors.first() {
                    return Err(unread(&format!("the network said: {}", error.message)));
                }
                data.ok_or_else(|| unread("the answer has no `account`"))?
            }
            Answer::Refused(why) => {
                return Err(unread(&format!("the network refused the question: {why}")));
            }
            Answer::OtherDefinitions => {
                return Err(unread(
                    "auth-sig answers an account's keys in another form than this clpsi was built for",
                ));
            }
        };
        let Some(record) = data.account else {
            return Ok(StoredKeys {
                account,
                pairs: Vec::new(),
            });
        };
        // What stands beside each key, as it is said: its 32 bytes
        // ([`whole_hash`]; a record that says it in another width is not
        // read), then read by `ClaimChecker::of_record`, and only for the
        // key that signs.
        let not_a_hash = || unread(NOT_A_HASH);
        let mut pairs = vec![
            Pair {
                place: Place::Owner,
                key: record.owner.key.0,
                beside: whole_hash(record.owner.checker).ok_or_else(not_a_hash)?,
            },
            Pair {
                place: Place::Active,
                key: record.active.key.0,
                beside: whole_hash(record.active.checker).ok_or_else(not_a_hash)?,
            },
        ];
        for prior in record.prior_owners {
            pairs.push(Pair {
                place: Place::PriorOwner,
                key: prior.key.0,
                beside: whole_hash(prior.checker).ok_or_else(not_a_hash)?,
            });
        }
        Ok(StoredKeys { account, pairs })
    }

    /// The checker the record holds beside `key` (its DER, compared byte
    /// for byte as the auth service compares it), and the place it stands
    /// at: of the first pair of that key, in the order of
    /// [`StoredKeys::pairs`]. None: no pair is of that key. A pair of that
    /// key with nothing beside it is an error: no other pair and no other
    /// checker stands in for it.
    fn beside(&self, key: &[u8]) -> Result<Option<(ClaimChecker, Place)>> {
        let Some(pair) = self.pairs.iter().find(|pair| pair.key == key) else {
            return Ok(None);
        };
        let (account, place) = (self.account, pair.place);
        let Some(checker) = ClaimChecker::of_record(pair.beside) else {
            bail!(
                "the network holds no checker beside {account}'s {place} key: nothing was signed"
            );
        };
        Ok(Some((checker, place)))
    }
}

/// WHAT A SIGNER READS FROM THE NODE FOR ITS KEY'S CLAIM, just before it
/// signs and for that one signing: the keys the account's record holds, and
/// the network's checkers with the code each holds now (or why the node
/// gave none). Made by [`crate::node::Node::for_claim`] from the node's two
/// answers, handed to [`crate::vaultd::VaultClient::prepare`], and dropped:
/// the next signing reads both again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForClaim {
    stored: StoredKeys,
    /// Looked at ONLY for a key no record holds
    /// ([`of_a_key_no_record_holds`]). Why the node gave none is kept in
    /// its own words and said there and nowhere else: a key the record
    /// holds is signed for whatever became of this answer.
    checkers: Result<Checkers, String>,
}

impl ForClaim {
    /// Of the node's two answers.
    pub fn new(stored: StoredKeys, checkers: Result<Checkers, String>) -> ForClaim {
        ForClaim { stored, checkers }
    }

    /// The checker the claim of `key` names: the one the record holds
    /// beside that key; for a key the record does not hold (or an account
    /// with no record), the one of a key no record holds, by the checkers
    /// read with the record. With it, where it was taken from: what the log
    /// says of the claim.
    pub fn claim_checker(&self, key: &[u8]) -> Result<(ClaimChecker, TakenFrom)> {
        let account = self.stored.account;
        let (checker, place) = match self.stored.beside(key)? {
            Some((checker, place)) => (checker, Some(place)),
            None => (of_a_key_no_record_holds(key, &self.checkers)?, None),
        };
        Ok((checker, TakenFrom { account, place }))
    }

    /// THE CHECKER A PIECE OF EVIDENCE NAMES: the hash of the code that
    /// `account`, the account the app's plugin named, holds now (`codes`:
    /// [`EvidenceCode`], read for this signing). Where the account holds no
    /// code the chain runs, or what it holds could not be read, that is
    /// said and no claim is made.
    ///
    /// AND EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS CODE. This is the one
    /// place that rule is kept: a hash that a KEY's claim could carry is
    /// refused, whatever account holds the code. Those are, as this signing
    /// read them: every hash the network's key checkers hold now, and every
    /// hash the sender's own record holds beside a key (through
    /// [`ClaimChecker::of_record`], so it follows the record's form). An
    /// app that could attach a proof under such a hash could have its
    /// "proof" counted as an account's signature. THE SAME CODE IS THE SAME
    /// 32 BYTES: code whose hash only begins as a key checker's does is
    /// other code, and evidence may name it.
    ///
    /// Where the node gave no key checkers the first of the two is not
    /// known, and no evidence is signed for: nothing is taken to be no key
    /// checker's on a guess.
    pub fn evidence_checker(
        &self,
        account: AccountNumber,
        codes: &EvidenceCode,
    ) -> Result<ClaimChecker> {
        let hash = codes
            .of(account)
            .map_err(|none| anyhow!("{}", none.said(account)))?;
        let checkers = self.checkers.as_ref().map_err(|why| {
            anyhow!("{why}: no evidence is signed for where the network's key checkers are not known: nothing was signed")
        })?;
        if let Some(entry) = checkers
            .entries()
            .iter()
            .find(|entry| entry.code_hash == hash)
        {
            let holder = entry.account;
            if holder == account {
                bail!("{account} checks the signatures of accounts on this network: no evidence names it: nothing was signed");
            }
            bail!("{account} holds the code {holder} checks the signatures of accounts with on this network: no evidence names it: nothing was signed");
        }
        let sender = self.stored.account;
        for pair in &self.stored.pairs {
            if ClaimChecker::of_record(pair.beside) == Some(ClaimChecker(hash)) {
                let place = pair.place;
                bail!("{account} holds the code that checks {sender}'s {place} key: no evidence names it: nothing was signed");
            }
        }
        Ok(ClaimChecker(hash))
    }
}

/// Why an account's code is not named by evidence, as `setcode` answered
/// for the account just now ([`code_hash`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoCode {
    /// The network has no code row for the account.
    NoRow,
    /// A row without code: its hash is all zeros.
    Empty,
    /// Code of another kind than the chain runs to check a proof: this
    /// `vmType`, not 0.
    NotRun(u64),
    /// The answer could not be read, with why.
    Unread(String),
}

impl NoCode {
    /// How it is said of `account`: four sentences, one for each.
    pub fn said(&self, account: AccountNumber) -> String {
        match self {
            NoCode::NoRow => format!(
                "{account} has no code on this network: no evidence names it: nothing was signed"
            ),
            NoCode::Empty => format!(
                "{account}'s code row holds no code: no evidence names it: nothing was signed"
            ),
            NoCode::NotRun(kind) => format!(
                "{account}'s code is of a kind this network does not run to check a proof (vmType {kind}): no evidence names it: nothing was signed"
            ),
            NoCode::Unread(why) => format!(
                "the code {account} holds could not be read from the network ({why}): nothing was signed"
            ),
        }
    }
}

/// THE HASH OF THE CODE AN ACCOUNT HOLDS NOW, from what `setcode` answers
/// for the account (`code(account) { codeHash vmType }`: its code row, or
/// null): the 32 bytes its 64 hex digits give, in their order. THE ONE TEST
/// of "this account holds code the chain runs to check a proof": the row is
/// there, its hash is a hash and not 32 zero bytes (`setcode.setFlags`
/// writes a row without code for any number), and its `vmType` is 0. A hash
/// that only begins with zero bytes is code. NO FLAG is asked or read: an
/// app's checker is not one of the chain's own verify services, and the
/// node reads no flag for a transaction's claim.
pub fn code_hash(row: &serde_json::Value) -> std::result::Result<Checksum256, NoCode> {
    use serde_json::Value;
    if row.is_null() {
        return Err(NoCode::NoRow);
    }
    let unread = |why: &str| NoCode::Unread(why.to_string());
    let no_hash = || unread("its code row gives no hash of 64 hex digits");
    let text = row
        .get("codeHash")
        .and_then(Value::as_str)
        .filter(|text| text.len() == 64)
        .ok_or_else(no_hash)?;
    // (Digit by digit: a sign is no digit, and no number's reader that
    // takes one is asked.)
    let mut hash: Checksum256 = [0; 32];
    for (byte, pair) in hash.iter_mut().zip(text.as_bytes().chunks(2)) {
        let digit = |at: usize| char::from(pair[at]).to_digit(16).ok_or_else(no_hash);
        *byte = (digit(0)? * 16 + digit(1)?) as u8;
    }
    let kind = row
        .get("vmType")
        .and_then(Value::as_u64)
        .ok_or_else(|| unread("its code row gives no vmType"))?;
    if hash == [0; 32] {
        return Err(NoCode::Empty);
    }
    if kind != 0 {
        return Err(NoCode::NotRun(kind));
    }
    Ok(hash)
}

/// THE CODE THE ACCOUNTS A TRANSACTION'S EVIDENCE NAMES HOLD NOW, as
/// `setcode` answered just now: for each account asked about, the hash of
/// its code ([`code_hash`]) or why it has none to name. Read from the node
/// with the head for ONE signing ([`crate::node::Node::evidence_code`]),
/// handed to that signing, and dropped: the next reads again, because an
/// account's code may be replaced between two transactions.
///
/// A plugin names an ACCOUNT, and the broker and the host decide by that
/// account. Only here does a hash come of it, and only the host writes it
/// into a claim ([`ForClaim::evidence_checker`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceCode(Vec<(AccountNumber, std::result::Result<Checksum256, NoCode>)>);

impl EvidenceCode {
    /// The accounts to ask about: those the pieces of evidence name
    /// (`named`: their verify services, as the plugin wrote them), each
    /// once, in the order they are first named. None for a transaction
    /// with no evidence: nothing is asked then.
    pub fn accounts<'a>(named: impl Iterator<Item = &'a str>) -> Result<Vec<AccountNumber>> {
        let mut accounts = Vec::new();
        for name in named {
            // (The empty text is the null account's: no service either.)
            let account = AccountNumber::from_exact(name)
                .ok()
                .filter(|account| account.value != 0)
                .ok_or_else(|| anyhow!("not a service: {name:?}"))?;
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
        Ok(accounts)
    }

    /// The query that asks `setcode` for the code row of each of
    /// `accounts`: one request, a field for each (`a0`, `a1`, ...), its
    /// code's hash and kind. No flag.
    pub fn query(accounts: &[AccountNumber]) -> String {
        let fields: Vec<String> = accounts
            .iter()
            .enumerate()
            .map(|(n, account)| {
                format!(r#"a{n}: code(account: "{account}") {{ codeHash vmType }}"#)
            })
            .collect();
        format!("query {{ {} }}", fields.join(" "))
    }

    /// What `setcode` answered to [`EvidenceCode::query`] for `accounts`.
    /// An answer that cannot be read is why for every account of it; an
    /// answer that says nothing of an account is why for that one.
    pub fn read(accounts: &[AccountNumber], answer: &[u8]) -> EvidenceCode {
        use serde_json::Value;
        let answer: Value = match serde_json::from_slice(answer) {
            Ok(answer) => answer,
            Err(_) => return Self::unread(accounts, "the answer is not JSON"),
        };
        if let Some(error) = answer
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|errors| errors.first())
        {
            let said = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("an error with no words");
            return Self::unread(accounts, &format!("the network said: {said}"));
        }
        let Some(data) = answer.get("data").and_then(Value::as_object) else {
            return Self::unread(accounts, "the answer has no data");
        };
        EvidenceCode(
            accounts
                .iter()
                .enumerate()
                .map(|(n, account)| {
                    let hash = match data.get(&format!("a{n}")) {
                        Some(row) => code_hash(row),
                        None => Err(NoCode::Unread("the answer says nothing of it".to_string())),
                    };
                    (*account, hash)
                })
                .collect(),
        )
    }

    /// No answer was had for `accounts`, and why.
    pub fn unread(accounts: &[AccountNumber], why: &str) -> EvidenceCode {
        EvidenceCode(
            accounts
                .iter()
                .map(|account| (*account, Err(NoCode::Unread(why.to_string()))))
                .collect(),
        )
    }

    /// The hash of the code `account` holds, or why it has none to name.
    /// An account that was not asked about has none.
    fn of(&self, account: AccountNumber) -> std::result::Result<Checksum256, NoCode> {
        self.0
            .iter()
            .find(|(asked, _)| *asked == account)
            .map(|(_, hash)| hash.clone())
            .unwrap_or_else(|| Err(NoCode::Unread("it was not asked about".to_string())))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::checkers::tests::{
        holds, table, the_standard_checkers, K1_HOLDS, NO_SUCH_PATH, R1_HOLDS,
    };
    use psibase::services::auth_sig::SubjectPublicKeyInfo;
    use psibase::VERIFY_K1;
    use serde_json::{json, Value};

    /// How the record is asked for, as a test's node sees it (at auth-sig's
    /// host).
    pub(crate) const RECORD_LINE: &str = "POST /pql HTTP/1.1";

    /// How the code that accounts hold is asked for, as a test's node sees
    /// it (at setcode's host).
    pub(crate) const CODE_LINE: &str = "POST /graphql HTTP/1.1";

    /// A public key's text.
    pub(crate) fn pem(der: &[u8]) -> String {
        SubjectPublicKeyInfo(der.to_vec()).to_string()
    }

    /// A pair of a record: a key, and the hash the record holds beside it.
    #[derive(Debug, Clone)]
    pub(crate) struct Held {
        key: SubjectPublicKeyInfo,
        checker: Checksum256,
    }

    /// A pair of a record: a key (its text) and the hash beside it.
    pub(crate) fn pair_hash(key: &str, checker: Checksum256) -> Held {
        let key = key
            .parse::<SubjectPublicKeyInfo>()
            .ok()
            .expect("a public key's text");
        Held { key, checker }
    }

    /// A pair of a record: a key (its text) and, beside it, the hash of
    /// some code that none of the tests' checkers holds: the made-up hash
    /// of the words `beside` ([`made_up`]). To a record any 32 bytes but
    /// 32 zeros are a hash.
    pub(crate) fn pair(key: &str, beside: &str) -> Held {
        pair_hash(key, made_up(beside))
    }

    /// A MADE-UP HASH of some code, of the words a test calls that code
    /// by: the SHA-256 of the words. It is made of no account's number and
    /// of no part of one, and none of the tests' checkers holds code of it
    /// ([`the_standard_checkers`]). A claim carries it as the record gave
    /// it.
    pub(crate) fn made_up(words: &str) -> Checksum256 {
        use sha2::Digest;
        sha2::Sha256::digest(words.as_bytes()).into()
    }

    /// The body of auth-sig's answer where the question ran and no member
    /// failed: the mark for it, the length of the data, the data. The data
    /// is packed by the types the prepared question gives; this frame is
    /// the one thing written here (psio writes one only inside a running
    /// service), and the reader under test refuses any other.
    fn answered(data: &[u8], failed: &[u8]) -> Vec<u8> {
        let mut answer = vec![0u8];
        answer.extend_from_slice(&(data.len() as u32).to_le_bytes());
        answer.extend_from_slice(data);
        answer.extend_from_slice(failed);
        answer
    }

    /// auth-sig's answer for an account with this record.
    pub(crate) fn record(owner: Held, active: Held, priors: Vec<Held>) -> Vec<u8> {
        answered(&packed(owner, active, priors), &[])
    }

    /// A hash as the member a record's `checker` is written into takes it.
    /// The member has the type the schema file gives it, so the width is
    /// taken from the member: in 32 bytes it is the hash itself. Under a
    /// schema file of another width it is as much of the hash as the
    /// member takes, and the reader under test refuses such a record
    /// ([`whole_hash`]): a build against such a file reads no stored key,
    /// and its tests of one are red.
    fn as_its_member_takes_it<const WIDTH: usize>(hash: Checksum256) -> [u8; WIDTH] {
        std::array::from_fn(|at| hash.get(at).copied().unwrap_or(0))
    }

    /// What the question selects of an account with this record, in the
    /// types the prepared question gives.
    fn selected(owner: Held, active: Held, priors: Vec<Held>) -> question::DataAccount {
        question::DataAccount {
            owner: question::DataAccountOwner {
                key: owner.key,
                checker: as_its_member_takes_it(owner.checker),
            },
            active: question::DataAccountActive {
                key: active.key,
                checker: as_its_member_takes_it(active.checker),
            },
            prior_owners: priors
                .into_iter()
                .map(|prior| question::DataAccountPriorOwners {
                    key: prior.key,
                    checker: as_its_member_takes_it(prior.checker),
                })
                .collect(),
        }
    }

    /// The data of that answer: the packed value of what the question
    /// selects, for an account with this record.
    fn packed(owner: Held, active: Held, priors: Vec<Held>) -> Vec<u8> {
        psio::to_pssz(&question::Data {
            account: Some(selected(owner, active, priors)),
        })
    }

    /// auth-sig's answer for an account whose owner and active key are both
    /// `key` (its text), stored with `beside`.
    pub(crate) fn record_holding(key: &str, beside: &str) -> Vec<u8> {
        record(pair(key, beside), pair(key, beside), Vec::new())
    }

    /// auth-sig's answer for an account that has no record: the bytes the
    /// service's own test wrote for one (the first case of
    /// packages/system/AuthSig/test/vectors/record-pql.json; an answer with
    /// no record is the same bytes whatever the question selects).
    pub(crate) const NO_RECORD: &[u8] = &[0, 4, 0, 0, 0, 0, 0, 0, 0];

    /// Whether a request a test's node got (its first line, and the whole
    /// of it) asks auth-sig for a record.
    pub(crate) fn is_record_asked(line: &str, request: &[u8]) -> bool {
        line == RECORD_LINE
            && String::from_utf8_lossy(request)
                .to_ascii_lowercase()
                .contains("\r\nhost: auth-sig.")
    }

    /// What a test's node answers [`RECORD_LINE`] with.
    pub(crate) fn record_answer(answer: Vec<u8>) -> (&'static str, String, Vec<u8>) {
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n".to_string(),
            answer,
        )
    }

    /// The body of the request that asks for `account`'s record, made as
    /// the library makes its own (rust/psibase/src/checkers.rs): the
    /// prepared question, then the account's number as 8 bytes.
    pub(crate) fn the_question_for(account: &str) -> Vec<u8> {
        use psio::graphql::prepared;
        let account = AccountNumber::from_exact(account).unwrap();
        let mut values = prepared::Values::new(1);
        values.fixed(&account.value.to_le_bytes());
        prepared::request(
            question::SIGNATURE,
            question::PQL,
            &values.finish().unwrap(),
        )
    }

    /// `account`'s record as read from the answer `answer`.
    pub(crate) fn stored(account: &str, answer: &[u8]) -> StoredKeys {
        StoredKeys::read(AccountNumber::from_exact(account).unwrap(), answer).unwrap()
    }

    /// What a signer for `account` read: the record of the answer `answer`,
    /// on the tests' network ([`the_standard_checkers`]).
    pub(crate) fn for_claim(account: &str, answer: &[u8]) -> ForClaim {
        ForClaim::new(stored(account, answer), Ok(table(&the_standard_checkers())))
    }

    /// The 32 bytes a transaction's claim names its checker by, as the
    /// transaction packs them.
    pub(crate) fn bytes_of(claim: &psibase::Claim) -> Checksum256 {
        psio::to_pssz(&claim.verifier).try_into().unwrap()
    }

    /// The 32 bytes of a code's hash (64 hex digits, of either case).
    pub(crate) fn hash(hex: &str) -> Checksum256 {
        unhex(hex).try_into().unwrap()
    }

    /// The shape of a P-256 key's DER around a point filled with `fill`.
    pub(crate) fn r1(fill: u8) -> Vec<u8> {
        let mut key = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04,
        ];
        key.extend_from_slice(&[fill; 64]);
        key
    }

    /// The same for a secp256k1 key.
    fn k1(fill: u8) -> Vec<u8> {
        let mut key = vec![
            0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00, 0x04,
        ];
        key.extend_from_slice(&[fill; 64]);
        key
    }

    fn alice() -> AccountNumber {
        AccountNumber::from_exact("alice").unwrap()
    }

    /// What the claim of `key` names, for the record `answer` of alice and
    /// what the node gave for the checkers: the claim's 32 bytes, or the
    /// refusal's words.
    fn names_on(
        answer: &[u8],
        checkers: Result<Checkers, String>,
        key: &[u8],
    ) -> Result<Checksum256, String> {
        StoredKeys::read(alice(), answer)
            .and_then(|stored| ForClaim::new(stored, checkers).claim_checker(key))
            .map(|(checker, _)| bytes_of(&checker.claim(key.to_vec())))
            .map_err(|error| format!("{error:#}"))
    }

    /// The same on the tests' network ([`the_standard_checkers`]): the
    /// default checker account of each key type holds code.
    fn names(answer: &[u8], key: &[u8]) -> Result<Checksum256, String> {
        names_on(answer, Ok(table(&the_standard_checkers())), key)
    }

    /// What clpsi's log says of the claim of `key`, for the record `answer`
    /// of alice.
    fn logged(answer: &[u8], key: &[u8]) -> String {
        let (_, from) = for_claim("alice", answer).claim_checker(key).unwrap();
        from.to_string()
    }

    /// THE FAULT: the default checker of the key's type named for a key the
    /// account stored with another one (as `prepare` did for every key).
    #[test]
    fn the_claim_names_the_checker_the_record_holds_beside_the_key_not_the_default_one() {
        let key = r1(0x11);
        let claim = for_claim("alice", &record_holding(&pem(&key), "code B"))
            .claim_checker(&key)
            .unwrap()
            .0
            .claim(key.clone());
        assert_eq!(
            (bytes_of(&claim), claim.rawData[..].to_vec()),
            (made_up("code B"), key.clone())
        );
    }

    /// NOTHING BESIDE A KEY is, in the answer's form, 32 zero bytes: the
    /// one hash that names no code, and the one thing a record can say
    /// that is no checker. It is refused at the place the key stands at,
    /// and no other pair of the key stands in. THE FAULT: the 32 zero
    /// bytes claimed (the chain runs no code under them), or the key
    /// claimed with the default checker of its type.
    #[test]
    fn a_key_the_record_holds_with_nothing_beside_it_is_refused() {
        let (key, other) = (r1(0x11), r1(0x22));
        let nothing = pair_hash(&pem(&key), [0; 32]);
        let good = |key: &[u8]| pair(&pem(key), "code B");
        assert_eq!(
            [
                names(&record(nothing.clone(), nothing.clone(), Vec::new()), &key),
                names(&record(good(&other), nothing.clone(), vec![good(&key)]), &key),
                names(&record(good(&other), good(&other), vec![nothing]), &key),
            ],
            [
                Err("the network holds no checker beside alice's owner key: nothing was signed".to_string()),
                Err("the network holds no checker beside alice's active key: nothing was signed".to_string()),
                Err("the network holds no checker beside alice's prior owner key: nothing was signed".to_string()),
            ]
        );
    }

    /// A HASH THAT BEGINS WITH EIGHT ZERO BYTES IS A HASH LIKE ANY OTHER:
    /// only 32 zero bytes name no code. A key stored with such a hash is
    /// claimed with it, whole. THE FAULT: the first eight bytes of what
    /// stands beside a key looked at by themselves (the key is then said
    /// to have nothing beside it, and its account cannot sign).
    #[test]
    fn a_key_stored_with_a_hash_that_begins_with_eight_zero_bytes_is_claimed_with_it() {
        let key = r1(0x11);
        let held = pair_hash(&pem(&key), hash(ZERO_FIRST));
        assert_eq!(
            names(&record(held.clone(), held, Vec::new()), &key),
            Ok(hash(ZERO_FIRST))
        );
    }

    /// WHAT STANDS BESIDE A KEY IS A HASH ONLY IN ITS 32 BYTES. The reader
    /// the prepared question gives says it in the width the schema file
    /// has; taken from it are 32 bytes as they stand, and bytes of any
    /// other width give no hash. THE FAULT: a shorter one filled up with
    /// zeros, or a longer one cut to its first 32 bytes (a claim would
    /// then name code that nobody stored beside the key).
    #[test]
    fn what_stands_beside_a_key_is_a_hash_only_in_its_32_bytes() {
        let whole = made_up("code B");
        let (mut short, mut long) = ([0; 31], [0xff; 33]);
        short.copy_from_slice(&whole[..31]);
        long[..32].copy_from_slice(&whole);
        assert_eq!(
            [
                whole_hash(whole),
                whole_hash(short),
                whole_hash(long),
                whole_hash([0x5a; 8]),
                whole_hash([0u8; 0]),
            ],
            [Some(whole), None, None, None, None]
        );
    }

    /// A RECORD THAT HOLDS A KEY IS READ ONLY BY A clpsi BUILT AGAINST A
    /// SCHEMA FILE THAT GIVES WHAT STANDS BESIDE A KEY 32 BYTES: the claim
    /// then names the record's hash, whole. Built against a file of another
    /// width, the record is refused in the words below and nothing is
    /// signed. THE FAULT, under such a file: what the file gives taken for
    /// a hash (filled up with zeros), or the key taken for one no record
    /// holds and claimed with the default checker of its type.
    #[test]
    fn a_record_that_holds_a_key_is_read_only_where_the_schema_file_gives_32_bytes() {
        let key = r1(0x11);
        let held = || pair(&pem(&key), "code B");
        let width = std::mem::size_of_val(&selected(held(), held(), Vec::new()).owner.checker);
        let read = match width {
            32 => Ok(made_up("code B")),
            _ => Err("alice's keys could not be read from the network \
                      (a key's checker is not the 32 bytes of a hash): nothing was signed"
                .to_string()),
        };
        assert_eq!(names(&record(held(), held(), Vec::new()), &key), read);
    }

    /// THE FAULT: the checker of the ACTIVE pair taken whatever key signs
    /// (the read `active { key checker }` alone), for a key that is the
    /// account's owner key.
    #[test]
    fn the_checker_is_the_one_beside_the_key_that_signs_not_the_active_keys() {
        let (owner, active) = (r1(0x11), r1(0x22));
        let answer = record(
            pair(&pem(&owner), "code B"),
            pair(&pem(&active), "code A"),
            Vec::new(),
        );
        assert_eq!(names(&answer, &owner), Ok(made_up("code B")));
    }

    /// THE FAULT: for a key that is the owner key AND the active key, with
    /// different checkers, the active pair taken: the claim then counts for
    /// the active key only, though the owner key signed.
    #[test]
    fn a_key_that_is_owner_and_active_is_claimed_as_the_owner_key() {
        let key = r1(0x11);
        let answer = record(
            pair(&pem(&key), "code B"),
            pair(&pem(&key), "code A"),
            Vec::new(),
        );
        assert_eq!(names(&answer, &key), Ok(made_up("code B")));
    }

    /// THE FAULT: the prior owner keys of a record not read: a key that is
    /// only a prior owner key claimed as a key no record holds.
    #[test]
    fn a_prior_owner_key_is_claimed_with_the_checker_beside_it() {
        let (now, prior) = (r1(0x11), r1(0x33));
        let answer = record(
            pair(&pem(&now), "code A"),
            pair(&pem(&now), "code A"),
            vec![
                pair(&pem(&r1(0x44)), "code A"),
                pair(&pem(&prior), "code B"),
            ],
        );
        assert_eq!(names(&answer, &prior), Ok(made_up("code B")));
    }

    /// THE FAULT: for a key that is the active key and a prior owner key,
    /// the prior pair taken: a prior owner key authorizes next to nothing.
    #[test]
    fn a_key_that_is_active_and_a_prior_owner_key_is_claimed_as_the_active_key() {
        let (owner, key) = (r1(0x11), r1(0x22));
        let answer = record(
            pair(&pem(&owner), "code A"),
            pair(&pem(&key), "code A"),
            vec![pair(&pem(&key), "code B")],
        );
        assert_eq!(names(&answer, &key), Ok(made_up("code A")));
    }

    /// A KEY NO RECORD HOLDS, where the node said so, is claimed by THE
    /// HASH OF THE CODE that the default checker account of its type holds
    /// now, all 32 bytes as the node's checkers give them, and the node
    /// decides. THE FAULT: the hash of another type's checker claimed;
    /// such a key refused here (an account of an auth service that stores
    /// no key could no longer sign in); or a checker of the record claimed
    /// that stands beside another key.
    #[test]
    fn a_key_no_record_holds_is_claimed_by_the_hash_of_the_code_its_types_checker_holds_now() {
        let other = record_holding(&pem(&r1(0x55)), "code B");
        // (The last: the answer the running service gave for an account
        // with no record, as its own vector has it.)
        let nobody = unhex(the_vectors_cases()[0]["answer"].as_str().unwrap());
        assert_eq!(
            [
                names(NO_RECORD, &r1(0x11)),
                names(NO_RECORD, &k1(0x11)),
                names(&other, &r1(0x11)),
                names(&other, &k1(0x11)),
                names(&nobody, &r1(0x11)),
            ],
            [
                Ok(hash(R1_HOLDS)),
                Ok(hash(K1_HOLDS)),
                Ok(hash(R1_HOLDS)),
                Ok(hash(K1_HOLDS)),
                Ok(hash(R1_HOLDS))
            ]
        );
    }

    /// A NETWORK WHOSE CHECKERS HAVE NONE FOR THE KEY'S TYPE cannot check a
    /// key of that type: that is said, and nothing is claimed, so nothing
    /// is signed. The same for the empty list, which is an answer. THE
    /// FAULT: something claimed there all the same (the hash of another
    /// account's entry).
    #[test]
    fn a_network_with_no_checker_for_the_keys_type_is_said_to_have_none_and_nothing_is_claimed() {
        let k1_alone = table(&[holds(VERIFY_K1, K1_HOLDS)]);
        let refused = Err("this network cannot check a key of this type (verify-r1 holds no code it runs): nothing was signed".to_string());
        assert_eq!(
            [
                names_on(NO_RECORD, Ok(k1_alone), &r1(0x11)),
                names_on(NO_RECORD, Ok(table(&[])), &r1(0x11)),
            ],
            [refused.clone(), refused]
        );
    }

    /// WHERE THE NODE GAVE NO CHECKERS (a node of before the change knows
    /// no such path), that is said, in the node's own words, for a key no
    /// record holds, and nothing is claimed. THE FAULT: something claimed
    /// where the list could not be read.
    #[test]
    fn where_the_node_gave_no_checkers_a_key_no_record_holds_is_refused_in_the_nodes_words() {
        assert_eq!(
            names_on(NO_RECORD, Err(NO_SUCH_PATH.to_string()), &r1(0x11)),
            Err(format!("{NO_SUCH_PATH}: nothing was signed"))
        );
    }

    /// ... and a key the record HOLDS is claimed as the record says:
    /// nothing is said of checkers nobody needed. THE FAULT: every signing
    /// refused where the table could not be read (nobody could then sign
    /// in to a node that does not answer the path).
    #[test]
    fn where_the_node_gave_no_checkers_a_key_the_record_holds_is_claimed_all_the_same() {
        let key = r1(0x11);
        let held = record_holding(&pem(&key), "code B");
        assert_eq!(
            names_on(&held, Err(NO_SUCH_PATH.to_string()), &key),
            Ok(made_up("code B"))
        );
    }

    /// CLPSI'S OWN LOG says of every claim where its checker was taken
    /// from: whose claim, and the place of the record the key stands at.
    /// (The line is made of an account and a place and of nothing else:
    /// [`TakenFrom`] holds no key and no checker.) THE FAULT: the place of
    /// another pair said (the owner's, whatever key signs), so that the log
    /// does not tell which pair a claim followed.
    #[test]
    fn the_log_says_at_which_place_of_the_record_the_checker_stood() {
        let (owner, active, prior) = (r1(0x11), r1(0x22), r1(0x33));
        let answer = record(
            pair(&pem(&owner), "code B"),
            pair(&pem(&active), "code A"),
            vec![pair(&pem(&prior), "code B")],
        );
        assert_eq!(
            [logged(&answer, &owner), logged(&answer, &active), logged(&answer, &prior)],
            [
                "the claim's checker for alice: the one its record holds beside the owner key",
                "the claim's checker for alice: the one its record holds beside the active key",
                "the claim's checker for alice: the one its record holds beside the prior owner key",
            ]
        );
    }

    /// THE FAULT: a key no record holds said to stand in the record: the
    /// log then says a pair was followed where the default checker of the
    /// key's type was claimed, which is the one thing it is read for.
    #[test]
    fn the_log_says_that_no_record_holds_the_key_where_none_does() {
        let other = record_holding(&pem(&r1(0x55)), "code B");
        assert_eq!(
            [logged(NO_RECORD, &r1(0x11)), logged(&other, &r1(0x11))],
            ["the claim's checker for alice: no record holds this key"; 2]
        );
    }

    /// What the reading of an answer says, for alice.
    fn read(answer: &[u8]) -> Result<StoredKeys, String> {
        StoredKeys::read(alice(), answer).map_err(|error| format!("{error:#}"))
    }
    fn unread(why: &str) -> Result<StoredKeys, String> {
        Err(format!(
            "alice's keys could not be read from the network ({why}): nothing was signed"
        ))
    }

    /// THE FAULT: bytes that are no answer to the question read as "no
    /// record": a page, the answer's JSON of before for no record, nothing.
    #[test]
    fn an_answer_that_is_no_pql_answer_is_no_record_and_no_absence_of_one() {
        let no_answer = || unread("the answer is not a pql response");
        assert_eq!(
            [
                read(b"<html>sign in</html>"),
                read(br#"{"data":{"account":null}}"#),
                read(b""),
            ],
            [no_answer(), no_answer(), no_answer()]
        );
    }

    /// THE FAULT: a member the service could not answer read as "no record"
    /// (the member is none in the data then, as it is where there is no
    /// record).
    #[test]
    fn the_nodes_error_is_no_record_and_no_absence_of_one() {
        let none = psio::to_pssz(&question::Data { account: None });
        let failed = vec![psio::graphql::FieldError {
            message: "service did not respond".to_string(),
            path: vec![0],
        }];
        assert_eq!(
            read(&answered(&none, &psio::to_pssz(&failed))),
            unread("the network said: service did not respond")
        );
    }

    /// THE FAULT: a question the service refused to run read as "no
    /// record" (its answer is the refusal's words, and nothing of the
    /// account).
    #[test]
    fn a_question_the_service_refused_is_no_record_and_no_absence_of_one() {
        assert_eq!(
            read(&[&[1u8][..], b"the query is too large"].concat()),
            unread("the network refused the question: the query is too large")
        );
    }

    /// A SERVICE WHOSE RECORD IS OF OTHER DEFINITIONS than the question was
    /// prepared for (a member this terminal reads has changed) says so and
    /// runs nothing: that is said, and nothing is signed with a stored key
    /// until clpsi is built against its schema. THE FAULT: its word read as
    /// "no record" (the key would be claimed as one no record holds).
    #[test]
    fn a_service_of_other_definitions_is_no_record_and_no_absence_of_one() {
        assert_eq!(
            read(&[psio::graphql::service::OTHER_SCHEMA]),
            unread(
                "auth-sig answers an account's keys in another form than this clpsi was built for"
            )
        );
    }

    /// THE FAULT: an answer that says nothing of the account (no data, and
    /// no member said to have failed) read as "no record".
    #[test]
    fn an_answer_that_says_nothing_of_the_account_is_no_absence_of_a_record() {
        assert_eq!(
            read(&answered(&[], &[])),
            unread("the answer has no `account`")
        );
    }

    /// A RECORD OF ANOTHER SHAPE IS NOT READ AS FAR AS IT GOES: the key
    /// that signs would then be "not held" by a record that may hold it.
    /// (Before, an answer was read from JSON member by member, and a record
    /// could lack its owner key, its active key or its list of prior owner
    /// keys, or give a key as something that was no key's text: a test for
    /// each. An answer is now ONE packed value of the type the question
    /// selects: it is that, whole, or it is not read.) THE FAULT: data that
    /// is no such value read as "no record", or as the keys it could be
    /// read up to.
    #[test]
    fn a_record_of_another_shape_is_not_read_as_far_as_it_goes() {
        let good = || pair(&pem(&r1(0x11)), "code A");
        let whole = packed(good(), good(), Vec::new());
        let not_the_record = || unread("the answer is not a value of the type the query selects");
        assert_eq!(
            [
                read(&answered(&whole[..whole.len() / 2], &[])),
                read(&answered(&[1, 2, 3], &[])),
            ],
            [not_the_record(), not_the_record()]
        );
    }

    /// THE QUESTION ASKS ABOUT THE ACCOUNT THAT SIGNS, BY ITS NUMBER: it is
    /// the bytes the library's own way of asking gives for that account
    /// (what a test's node is held to: [`the_question_for`]). That the
    /// bytes which leave this client are the request a running service was
    /// asked is held where they leave it, against the service's own vector
    /// (node.rs, `the_record_is_asked_and_read_as_the_running_service_was_
    /// asked_and_answered`). THE FAULT: another account asked about (what
    /// its record holds would be claimed for this one's key).
    #[test]
    fn the_question_is_the_bytes_the_librarys_way_of_asking_gives() {
        assert_eq!(
            [
                StoredKeys::query(alice()).unwrap(),
                StoredKeys::query(shop()).unwrap(),
            ],
            [the_question_for("alice"), the_question_for("shop")]
        );
    }

    // -----------------------------------------------------------------
    // The question and auth-sig's schema file

    /// The schema file the question is prepared against.
    const SCHEMA: &[u8] = include_bytes!("../../../packages/system/AuthSig/schema.bin");

    /// The signature of the question `text`, prepared now against the
    /// schema file after `alter` changed it.
    fn signature_after(text: &str, alter: impl Fn(&mut psio::graphql::GqlSchema)) -> u64 {
        let mut schema = psio::graphql::GqlSchema::from_bytes(SCHEMA).unwrap();
        alter(&mut schema);
        psio::graphql::Query::prepare(&schema, text, None, &Default::default(), None)
            .unwrap()
            .signature
    }

    /// The member `member` of the schema's type `of` given another
    /// definition, as a client sees one: another signature.
    fn another(of: &'static str, member: &'static str) -> impl Fn(&mut psio::graphql::GqlSchema) {
        move |schema: &mut psio::graphql::GqlSchema| {
            let field = schema
                .objects
                .iter_mut()
                .find(|object| object.name == of)
                .and_then(|object| {
                    object
                        .slots
                        .iter_mut()
                        .flatten()
                        .find(|field| field.name == member)
                })
                .unwrap();
            field.signature ^= 1;
        }
    }

    /// One more member on the record (`AccountStatus`).
    fn one_more_member(schema: &mut psio::graphql::GqlSchema) {
        let note = psio::graphql::Field {
            name: "note".to_string(),
            ty: psio::graphql::FieldType::Leaf {
                name: "String".to_string(),
                wire: schema.string.clone(),
            },
            args: Vec::new(),
            signature: 0x6e6f_7465,
            description: None,
            deprecation: None,
        };
        let record = schema
            .objects
            .iter_mut()
            .find(|object| object.name == "AccountStatus")
            .unwrap();
        record.slots.push(Some(note));
    }

    /// THE QUESTION IS THE SAME QUESTION WHATEVER BECOMES OF A MEMBER IT
    /// DOES NOT READ: prepared against a schema whose record has one more
    /// member, or another definition of a member the question does not
    /// name, its signature is the one this clpsi was built with, so such a
    /// service answers it as before. (The first: the schema file as it is,
    /// prepared here as the build prepared it.) THE FAULT: a question that
    /// names a member the terminal does not read: a change of that member
    /// alone would leave this terminal unable to sign with a stored key.
    #[test]
    fn the_question_is_not_another_one_when_a_member_it_does_not_read_changes() {
        let asked =
            |alter: &dyn Fn(&mut psio::graphql::GqlSchema)| signature_after(question::TEXT, alter);
        assert_eq!(
            [
                asked(&|_| ()),
                asked(&one_more_member),
                asked(&another("AccountStatus", "freezeSeconds")),
                asked(&another("PriorOwnerKey", "expires")),
            ],
            [question::SIGNATURE; 4]
        );
    }

    /// ... AND IT IS ANOTHER QUESTION WHEN A MEMBER IT READS CHANGES: the
    /// service then says so ([`question::Answer`]'s other definitions), and
    /// nothing is read by the old types. THE FAULT: a change of what
    /// stands beside a key not seen by the question (the answer would be
    /// read as bytes of the old form).
    #[test]
    fn the_question_is_another_one_when_a_member_it_reads_changes() {
        assert_ne!(
            signature_after(question::TEXT, another("AuthKey", "checker")),
            question::SIGNATURE
        );
    }

    // THE VECTOR'S OWN QUESTION, for the tests alone: every member of the
    // record, as packages/system/AuthSig/test/vectors/record-pql.json asks
    // it, with the account as a parameter. The terminal does not ask it
    // (see the test after it for why); it is prepared here so that the
    // macro, the schema file and the types the macro gives are held to
    // bytes that the running service wrote and nobody here. (The two
    // enums of the record are named as the integer each is in an answer:
    // the macro does not know an enum as this service's schema gives it.)
    psio_pql_macros::pql_query! {
        mod whole_record,
        schema = "../../packages/system/AuthSig/schema.bin",
        scalars(
            AccountNumber = ::psibase::AccountNumber,
            SubjectPublicKeyInfo = ::psibase::services::auth_sig::SubjectPublicKeyInfo,
            DateTimeSeconds = ::psibase::TimePointSec,
            AccountState = u8,
            ChangeKind = u8,
        ),
        query = "query($name: AccountNumber!) { account(name: $name) { account owner { checker key seq } active { checker key seq } partner pauseSeconds freezeSeconds state stateSince stateUntil pending { kind owner { checker key seq } active { checker key seq } partner pauseSeconds freezeSeconds requested } priorOwners { checker key seq expires paused } nextRequestId } }",
    }

    /// WHY THE TERMINAL DOES NOT ASK THE WHOLE RECORD: the vector's
    /// question, which names every member, is another question as soon as
    /// one member changes that the terminal never reads. THE FAULT (of
    /// this test's own change): one the question does not see.
    #[test]
    fn the_whole_records_question_is_another_one_when_any_member_it_names_changes() {
        assert_ne!(
            signature_after(
                whole_record::TEXT,
                another("AccountStatus", "freezeSeconds")
            ),
            whole_record::SIGNATURE
        );
    }

    /// The cases of the service's own vector: written by the running
    /// service's test (its `request` and `answer`), and by nothing else.
    pub(crate) fn the_vectors_cases() -> Vec<Value> {
        let vector: Value = serde_json::from_str(include_str!(
            "../../../packages/system/AuthSig/test/vectors/record-pql.json"
        ))
        .unwrap();
        vector["cases"].as_array().unwrap().clone()
    }

    /// The account a case of the vector is about.
    pub(crate) fn the_account_of(case: &Value) -> AccountNumber {
        AccountNumber::from_exact(case["account"].as_str().unwrap()).unwrap()
    }

    pub(crate) fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).unwrap())
            .collect()
    }

    pub(crate) fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// THE QUESTION PREPARED HERE FROM THE VECTOR'S TEXT IS THE ONE THE
    /// SERVICE WAS ASKED: every `request` of the vector begins with its
    /// signature. THE FAULT: another selection prepared (a member left
    /// out), or the schema file of another service.
    #[test]
    fn the_vectors_question_is_the_one_prepared_here() {
        let asked: Vec<String> = the_vectors_cases()
            .iter()
            .map(|case| case["request"].as_str().unwrap()[..16].to_string())
            .collect();
        assert_eq!(asked, vec![hex(&whole_record::SIGNATURE.to_le_bytes()); 5]);
    }

    /// The keys of an account as a test compares them: its name, then the
    /// checker and the key (hex) of its owner key, its active key and each
    /// prior owner key. None: no record.
    type Keys = Option<(
        String,
        (String, String),
        (String, String),
        Vec<(String, String)>,
    )>;

    /// THE ANSWERS THE RUNNING SERVICE GAVE ARE READ, BY THE TYPES THE
    /// MACRO GIVES, AS THE RECORDS THEY WERE WRITTEN FROM: all five of the
    /// vector, each key with the hash beside it, its 32 bytes in their
    /// order, the account with no record as none. THE FAULT: the same as
    /// above (an answer is then no value of the type prepared here).
    #[test]
    fn the_vectors_answers_are_read_as_the_records_they_were_written_from() {
        use psio::graphql::prepared::Answer;
        let cases = the_vectors_cases();
        let read: Vec<Result<Keys, String>> = cases
            .iter()
            .map(|case| {
                let answer = unhex(case["answer"].as_str().unwrap());
                match whole_record::read(&answer) {
                    Ok(Answer::Data {
                        data: Some(data),
                        errors,
                    }) if errors.is_empty() => Ok(data.account.map(|record| {
                        (
                            record.account.to_string(),
                            (hex(&record.owner.checker), hex(&record.owner.key.0)),
                            (hex(&record.active.checker), hex(&record.active.key.0)),
                            record
                                .prior_owners
                                .iter()
                                .map(|prior| (hex(&prior.checker), hex(&prior.key.0)))
                                .collect(),
                        )
                    })),
                    other => Err(format!("{other:?}")),
                }
            })
            .collect();
        let said = |pair: &Value| {
            (
                pair["checker"].as_str().unwrap().to_string(),
                pair["key"].as_str().unwrap().to_string(),
            )
        };
        let written: Vec<Result<Keys, String>> = cases
            .iter()
            .map(|case| {
                let record = &case["record"];
                Ok((!record.is_null()).then(|| {
                    (
                        record["account"].as_str().unwrap().to_string(),
                        said(&record["owner"]),
                        said(&record["active"]),
                        record["priorOwners"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(said)
                            .collect(),
                    )
                }))
            })
            .collect();
        assert_eq!((read.len(), read), (5, written));
    }

    // THE TERMINAL'S OWN QUESTION AND THE RUNNING SERVICE: each case of the
    // vector has a second pair, `narrow`, the request and the answer of the
    // question this terminal asks (the library's `QUERY`), written by the
    // service's own test like the first. The terminal's asking and reading
    // are held to it where the bytes leave and come back (node.rs,
    // `the_record_is_asked_and_read_as_the_running_service_was_asked_and_
    // answered`). Here: the records the tests play.

    /// WHAT THE QUESTION'S TYPES PACK FOR A RECORD IS THE ANSWER THE RUNNING
    /// SERVICE GAVE FOR IT, BYTE FOR BYTE, the frame around it included:
    /// the records the tests here play ([`record`], [`NO_RECORD`]) are in
    /// the form a service writes, for all five of the vector. THE FAULT (of
    /// the tests' own making of a record): what stands beside one key
    /// written beside another; another frame.
    #[test]
    fn a_tests_record_is_the_answer_the_running_service_gives_for_it() {
        let held = |pair: &Value| Held {
            key: SubjectPublicKeyInfo(unhex(pair["key"].as_str().unwrap())),
            checker: unhex(pair["checker"].as_str().unwrap()).try_into().unwrap(),
        };
        let cases = the_vectors_cases();
        let made: Vec<String> = cases
            .iter()
            .map(|case| {
                let stored = &case["record"];
                if stored.is_null() {
                    return hex(NO_RECORD);
                }
                let priors = stored["priorOwners"].as_array().unwrap();
                hex(&record(
                    held(&stored["owner"]),
                    held(&stored["active"]),
                    priors.iter().map(held).collect(),
                ))
            })
            .collect();
        let answered: Vec<String> = cases
            .iter()
            .map(|case| case["narrow"]["answer"].as_str().unwrap().to_string())
            .collect();
        assert_eq!((made.len(), made), (5, answered));
    }

    // -----------------------------------------------------------------
    // Evidence: the code its account holds (gofractally/psibase#3275)

    /// Whether a request a test's node got (its first line, and the whole
    /// of it) asks `setcode` for the code accounts hold.
    pub(crate) fn is_code_asked(line: &str, request: &[u8]) -> bool {
        line == CODE_LINE
            && String::from_utf8_lossy(request)
                .to_ascii_lowercase()
                .contains("\r\nhost: setcode.")
    }

    /// A code row as `setcode` gives one where it is asked for the hash and
    /// the kind of an account's code. (No flag: none is asked for.)
    pub(crate) fn code_row(hash: &str, kind: u64) -> Value {
        json!({ "codeHash": hash, "vmType": kind })
    }

    /// `setcode`'s answer to [`EvidenceCode::query`]: a row for each account
    /// asked about, in the order asked (null: the account has none).
    pub(crate) fn code_answer(rows: &[Value]) -> Vec<u8> {
        let data: serde_json::Map<String, Value> = rows
            .iter()
            .enumerate()
            .map(|(n, row)| (format!("a{n}"), row.clone()))
            .collect();
        json!({ "data": data }).to_string().into_bytes()
    }

    /// The hash, as `setcode` says one, of OTHER code that begins as the
    /// code of `hash` does: that hash's first eight bytes, then `fill`.
    /// (Two hashes are the same code only where all 32 bytes are the same.)
    pub(crate) fn begins_as(hash: Checksum256, fill: u8) -> String {
        let mut bytes = hash[..8].to_vec();
        bytes.resize(32, fill);
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// A code's hash as `setcode` says one ([`hash`] gives its 32 bytes).
    pub(crate) const A_HASH: &str =
        "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AA4";
    /// The hash of a code row that holds no code.
    const NO_CODE: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    /// A hash whose first eight bytes are zero and whose other bytes are
    /// not (the made-up one of doc/consensus/vectors/checkers.json's case
    /// of that name): it names code as any other does.
    pub(crate) const ZERO_FIRST: &str =
        "00000000000000009d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";

    fn shop() -> AccountNumber {
        AccountNumber::from_exact("shop").unwrap()
    }

    /// What the claim of a piece of evidence names that names `account`,
    /// where alice signs: for her record `answer`, what the node gave for
    /// the checkers, and the row `setcode` gave for the account. The
    /// claim's 32 bytes, or the refusal's words.
    fn evidence_names_on(
        answer: &[u8],
        checkers: Result<Checkers, String>,
        account: AccountNumber,
        row: Value,
    ) -> Result<Checksum256, String> {
        let codes = EvidenceCode::read(&[account], &code_answer(&[row]));
        StoredKeys::read(alice(), answer)
            .and_then(|stored| ForClaim::new(stored, checkers).evidence_checker(account, &codes))
            .map(|checker| bytes_of(&checker.claim(vec![7; 32])))
            .map_err(|error| format!("{error:#}"))
    }

    /// The same for `shop`, where alice has no record, on the tests'
    /// network ([`the_standard_checkers`]).
    fn evidence_names(row: Value) -> Result<Checksum256, String> {
        evidence_names_on(NO_RECORD, Ok(table(&the_standard_checkers())), shop(), row)
    }

    /// How each refusal of an account's code is said, of `shop`.
    fn not_named(why: &str) -> Result<Checksum256, String> {
        Err(format!("{why}: nothing was signed"))
    }

    /// A PIECE OF EVIDENCE IS CLAIMED BY THE HASH OF THE CODE ITS ACCOUNT
    /// HOLDS: all 32 bytes, in the order the row's 64 digits give them,
    /// whichever case the digits are written in. The expected bytes are
    /// written out here, so that the test's own reading of digits is not
    /// what it is held to. THE FAULT: the hash cut short (its first eight
    /// bytes and zeros after them), or its bytes in another order.
    #[test]
    fn a_piece_of_evidence_is_claimed_by_the_whole_hash_of_its_accounts_code() {
        let whole: Checksum256 = [
            0x8f, 0x43, 0x43, 0x46, 0x64, 0x8f, 0x6b, 0x96, 0xdf, 0x89, 0xdd, 0xa9, 0x01, 0xc5,
            0x17, 0x6b, 0x10, 0xa6, 0xd8, 0x39, 0x61, 0xdd, 0x3c, 0x1a, 0xc8, 0x8b, 0x59, 0xb2,
            0xdc, 0x32, 0x7a, 0xa4,
        ];
        assert_eq!(
            [
                evidence_names(code_row(A_HASH, 0)),
                evidence_names(code_row(&A_HASH.to_lowercase(), 0)),
            ],
            [Ok(whole), Ok(whole)]
        );
    }

    /// A ROW WHOSE HASH BEGINS WITH EIGHT ZERO BYTES HOLDS CODE: only 32
    /// zero bytes are a row without code. Evidence names it, whole. THE
    /// FAULT: the first eight bytes of a row's hash looked at by themselves
    /// (the account is then said to hold no code).
    #[test]
    fn a_code_row_whose_hash_begins_with_eight_zero_bytes_holds_code_and_is_named() {
        assert_eq!(
            evidence_names(code_row(ZERO_FIRST, 0)),
            Ok(hash(ZERO_FIRST))
        );
    }

    /// NO FLAG IS READ: a row that says its flags, none or the one of the
    /// chain's own verify services, is the same row. THE FAULT: a code row
    /// taken only where it is flagged `isVerify` (as a host asked before
    /// the change: an app's own checker carries no flag).
    #[test]
    fn an_accounts_code_is_named_whatever_flags_its_row_says() {
        let with = |flags: Value| json!({ "codeHash": A_HASH, "vmType": 0, "flags": flags });
        assert_eq!(
            [
                evidence_names(with(json!([]))),
                evidence_names(with(json!(["isVerify"]))),
                evidence_names(with(json!(["allowSubjectiveMode"]))),
            ],
            [Ok(hash(A_HASH)), Ok(hash(A_HASH)), Ok(hash(A_HASH))]
        );
    }

    /// AN ACCOUNT WITH NO CODE ROW is not named, and that is said. THE
    /// FAULT: a missing row read as an answer that could not be read (the
    /// person is then told to look at the network, not at the account).
    #[test]
    fn an_account_with_no_code_row_is_not_named() {
        assert_eq!(
            evidence_names(Value::Null),
            not_named("shop has no code on this network: no evidence names it")
        );
    }

    /// A ROW WITHOUT CODE (`setcode.setFlags` writes one for any number: its
    /// hash is 32 zero bytes) is not named. THE FAULT: the zero bytes of
    /// that hash claimed.
    #[test]
    fn a_code_row_that_holds_no_code_is_not_named() {
        assert_eq!(
            evidence_names(code_row(NO_CODE, 0)),
            not_named("shop's code row holds no code: no evidence names it")
        );
    }

    /// CODE OF ANOTHER KIND THAN THE CHAIN RUNS TO CHECK A PROOF (its
    /// `vmType` is not 0) is not named. THE FAULT: the kind not looked at.
    #[test]
    fn code_of_a_kind_the_chain_does_not_run_is_not_named() {
        assert_eq!(
            [
                evidence_names(code_row(A_HASH, 1)),
                evidence_names(code_row(A_HASH, 255)),
            ],
            [
                not_named("shop's code is of a kind this network does not run to check a proof (vmType 1): no evidence names it"),
                not_named("shop's code is of a kind this network does not run to check a proof (vmType 255): no evidence names it"),
            ]
        );
    }

    /// A ROW THAT DOES NOT SAY ITS KIND could not be read: nothing is taken
    /// for granted of it. THE FAULT: a row with no `vmType` taken as one of
    /// kind 0.
    #[test]
    fn a_code_row_that_does_not_say_its_kind_is_not_read() {
        let unread = not_named(
            "the code shop holds could not be read from the network (its code row gives no vmType)",
        );
        assert_eq!(
            [
                evidence_names(json!({ "codeHash": A_HASH })),
                evidence_names(json!({ "codeHash": A_HASH, "vmType": "0" })),
                evidence_names(json!({ "codeHash": A_HASH, "vmType": null })),
            ],
            [unread.clone(), unread.clone(), unread]
        );
    }

    /// A ROW WHOSE HASH IS NO HASH could not be read: a text that is
    /// shorter or longer than 64 characters, one with a character that is
    /// no hex digit (in the first or in the second place of a byte), one
    /// with a sign where a digit belongs, a row with no hash. THE FAULT: a
    /// hash made of whatever the row gives as far as it goes; a sign taken
    /// for a digit (a number's reader takes `+F` for 15).
    #[test]
    fn a_code_row_whose_hash_is_no_hash_is_not_read() {
        let unread = not_named(
            "the code shop holds could not be read from the network (its code row gives no hash of 64 hex digits)",
        );
        let longer = format!("{A_HASH}00");
        let no_digit_last = format!("{}G", &A_HASH[..63]);
        let no_digit_first = format!("G{}", &A_HASH[1..]);
        let signed = format!("+{}", &A_HASH[1..]);
        assert_eq!(
            [
                evidence_names(code_row(&A_HASH[..16], 0)),
                evidence_names(code_row(&longer, 0)),
                evidence_names(code_row(&no_digit_last, 0)),
                evidence_names(code_row(&no_digit_first, 0)),
                evidence_names(code_row(&signed, 0)),
                evidence_names(json!({ "vmType": 0 })),
            ],
            [
                unread.clone(),
                unread.clone(),
                unread.clone(),
                unread.clone(),
                unread.clone(),
                unread
            ]
        );
    }

    fn accounts(named: &[&str]) -> Result<Vec<String>, String> {
        EvidenceCode::accounts(named.iter().copied())
            .map(|accounts| accounts.iter().map(|account| account.to_string()).collect())
            .map_err(|error| format!("{error:#}"))
    }

    /// THE ACCOUNTS ASKED ABOUT are those the pieces name, each once, in
    /// the order they are first named. THE FAULT: an account asked about
    /// once for each piece that names it.
    #[test]
    fn each_account_evidence_names_is_asked_about_once() {
        assert_eq!(
            accounts(&["shop", "shop+255", "shop", "verify-shp", "shop+255"]),
            Ok(vec![
                "shop".to_string(),
                "shop+255".to_string(),
                "verify-shp".to_string()
            ])
        );
    }

    /// THE FAULT: a text that names no account left out of the asking (its
    /// piece would then be claimed with whatever the lookup makes of it);
    /// the empty text taken as an account (it is the null account's).
    #[test]
    fn a_text_that_names_no_account_is_refused_before_anything_is_asked() {
        assert_eq!(
            [
                accounts(&["shop", "Not An Account"]),
                accounts(&["shop", ""])
            ],
            [
                Err(r#"not a service: "Not An Account""#.to_string()),
                Err(r#"not a service: """#.to_string()),
            ]
        );
    }

    /// THE QUERY asks `setcode` for the hash and the kind of each account's
    /// code, in one request, and for NO FLAG. THE FAULT: `flags` asked for
    /// (and so a row's flag there to be decided by).
    #[test]
    fn the_query_asks_for_the_hash_and_the_kind_of_each_accounts_code_and_for_no_flag() {
        let asked = EvidenceCode::accounts(["shop", "shop+255"].into_iter()).unwrap();
        assert_eq!(
            EvidenceCode::query(&asked),
            r#"query { a0: code(account: "shop") { codeHash vmType } a1: code(account: "shop+255") { codeHash vmType } }"#
        );
    }

    fn mall() -> AccountNumber {
        AccountNumber::from_exact("mall").unwrap()
    }

    /// What is claimed for evidence that names `account`, of what `setcode`
    /// answered (`answer`) when it was asked about `asked`: on the tests'
    /// network, where alice has no record.
    fn read_names(
        asked: &[AccountNumber],
        answer: &[u8],
        account: AccountNumber,
    ) -> Result<Checksum256, String> {
        for_claim("alice", NO_RECORD)
            .evidence_checker(account, &EvidenceCode::read(asked, answer))
            .map(|checker| bytes_of(&checker.claim(vec![7; 32])))
            .map_err(|error| format!("{error:#}"))
    }

    /// EACH ACCOUNT'S ROW IS ITS OWN: the n-th account asked about is
    /// answered in the n-th field. THE FAULT: every account read from one
    /// row (an account with no code would be claimed with another's).
    #[test]
    fn each_account_is_read_from_its_own_row_of_the_answer() {
        let other = made_up("other code");
        let answer = code_answer(&[code_row(A_HASH, 0), Value::Null, code_row(&hex(&other), 0)]);
        let asked = [
            shop(),
            mall(),
            AccountNumber::from_exact("shop+255").unwrap(),
        ];
        assert_eq!(
            [
                read_names(&asked, &answer, asked[0]),
                read_names(&asked, &answer, asked[1]),
                read_names(&asked, &answer, asked[2]),
            ],
            [
                Ok(hash(A_HASH)),
                Err(
                    "mall has no code on this network: no evidence names it: nothing was signed"
                        .to_string()
                ),
                Ok(other),
            ]
        );
    }

    /// AN ACCOUNT THAT WAS NOT ASKED ABOUT has no hash: none of another
    /// account stands in. THE FAULT: the first row's hash taken for
    /// whatever account is looked up.
    #[test]
    fn an_account_that_was_not_asked_about_is_not_named() {
        let answer = code_answer(&[code_row(A_HASH, 0)]);
        assert_eq!(
            read_names(&[shop()], &answer, mall()),
            Err("the code mall holds could not be read from the network (it was not asked about): nothing was signed".to_string())
        );
    }

    /// AN ANSWER THAT SAYS NOTHING OF AN ACCOUNT could not be read for it:
    /// that is not "the account has no code". THE FAULT: a field that is
    /// not in the answer read as a null row.
    #[test]
    fn an_answer_that_says_nothing_of_an_account_is_not_read_as_no_code() {
        let answer = code_answer(&[code_row(A_HASH, 0)]);
        assert_eq!(
            read_names(&[shop(), mall()], &answer, mall()),
            Err("the code mall holds could not be read from the network (the answer says nothing of it): nothing was signed".to_string())
        );
    }

    /// AN ANSWER THAT IS NO ANSWER (not JSON, the node's error, no data) is
    /// why for every account, in its own words. THE FAULT: the node's own
    /// words dropped (its `data` is null then: the person is told that the
    /// answer has no data, and not what the network said).
    #[test]
    fn an_answer_that_cannot_be_read_is_said_of_every_account_in_its_own_words() {
        let unread = |why: &str| {
            Err(format!(
                "the code shop holds could not be read from the network ({why}): nothing was signed"
            ))
        };
        assert_eq!(
            [
                read_names(&[shop()], b"<html>sign in</html>", shop()),
                read_names(
                    &[shop()],
                    br#"{"errors":[{"message":"service did not respond"}],"data":null}"#,
                    shop()
                ),
                read_names(&[shop()], br#"{"a0":null}"#, shop()),
            ],
            [
                unread("the answer is not JSON"),
                unread("the network said: service did not respond"),
                unread("the answer has no data"),
            ]
        );
    }

    /// EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS CODE: an account that
    /// holds THE CODE A KEY CHECKER ACCOUNT OF THIS NETWORK HOLDS NOW (the
    /// same hash, in whichever case its row writes the digits) is refused,
    /// though it is another account, and the refusal names both accounts
    /// and no hash. THE FAULT: evidence decided by the account's name alone
    /// (an app deploys a copy of a key checker's code under its own account,
    /// and its "proof" is then counted as an account's signature).
    #[test]
    fn evidence_whose_account_holds_the_code_of_a_key_checker_is_refused() {
        assert_eq!(
            [
                evidence_names(code_row(R1_HOLDS, 0)),
                evidence_names(code_row(&K1_HOLDS.to_uppercase(), 0)),
            ],
            [
                not_named("shop holds the code verify-r1 checks the signatures of accounts with on this network: no evidence names it"),
                not_named("shop holds the code verify-k1 checks the signatures of accounts with on this network: no evidence names it"),
            ]
        );
    }

    /// THE SAME CODE IS THE SAME 32 BYTES. Code whose hash only BEGINS as
    /// a key checker's does (the same first eight bytes, others after
    /// them) is other code: no key's claim carries its hash, and evidence
    /// names it, whole. So for the code a key checker of the network
    /// holds, and for the code the sender's record holds beside a key. THE
    /// FAULT, one for each: the network's hashes compared by their first
    /// eight bytes; what stands beside a key compared so (an app's own
    /// checker is refused as a copy of a key checker it is none of).
    #[test]
    fn code_whose_hash_only_begins_as_a_key_checkers_does_is_other_code_and_is_named() {
        let near_the_networks = begins_as(hash(R1_HOLDS), 0x11);
        let near_the_records = begins_as(made_up("code B"), 0x33);
        assert_eq!(
            [
                evidence_names(code_row(&near_the_networks, 0)),
                evidence_names_on(
                    &record_holding(&pem(&r1(0x11)), "code B"),
                    Ok(table(&the_standard_checkers())),
                    shop(),
                    code_row(&near_the_records, 0),
                ),
            ],
            [Ok(hash(&near_the_networks)), Ok(hash(&near_the_records))]
        );
    }

    /// ... AND A KEY CHECKER ACCOUNT ITSELF, by what the network lists now:
    /// an account this terminal has in no list of its own. THE FAULT: the
    /// network's key checkers known only by the names this program was
    /// built with.
    #[test]
    fn evidence_that_names_an_account_the_network_lists_as_a_key_checker_is_refused() {
        let newer = AccountNumber::from_exact("verify-new").unwrap();
        let mut listed = the_standard_checkers().to_vec();
        listed.push(holds(newer, A_HASH));
        assert_eq!(
            evidence_names_on(NO_RECORD, Ok(table(&listed)), newer, code_row(A_HASH, 0)),
            Err("verify-new checks the signatures of accounts on this network: no evidence names it: nothing was signed".to_string())
        );
    }

    /// ... AND THE CODE THE SENDER'S OWN RECORD HOLDS BESIDE A KEY, at
    /// whichever place of the record: a key's claim of that account could
    /// carry that hash, though no key checker of the network holds the
    /// code now. (What a record says beside a key is read by
    /// [`ClaimChecker::of_record`], the one place that knows its form.)
    /// THE FAULT: only the network's list looked at; or only the record's
    /// owner and active keys (a prior owner key still signs for something).
    #[test]
    fn evidence_whose_accounts_code_the_senders_record_holds_beside_a_key_is_refused() {
        // (The code alice's record holds beside a key as "code B": no
        // checker of the tests' network holds it.)
        let stored_with = code_row(&hex(&made_up("code B")), 0);
        let (one, other) = (pem(&r1(0x11)), pem(&r1(0x22)));
        let at = |owner: &str, active: &str, priors: &[&str]| {
            let answer = record(
                pair(&one, owner),
                pair(&other, active),
                priors
                    .iter()
                    .map(|beside| pair(&pem(&r1(0x33)), beside))
                    .collect(),
            );
            evidence_names_on(
                &answer,
                Ok(table(&the_standard_checkers())),
                shop(),
                stored_with.clone(),
            )
        };
        let checks = |place: &str| {
            not_named(&format!(
                "shop holds the code that checks alice's {place} key: no evidence names it"
            ))
        };
        assert_eq!(
            [
                at("code B", "code A", &[]),
                at("code A", "code B", &[]),
                at("code A", "code A", &["code C", "code B"]),
                at("code A", "code A", &["code C"]),
            ],
            [
                checks("owner"),
                checks("active"),
                checks("prior owner"),
                Ok(made_up("code B")),
            ]
        );
    }

    /// WHERE THE NODE GAVE NO KEY CHECKERS, which hashes a key's claim could
    /// carry is not known, and no evidence is signed for: that is said, in
    /// the node's words. THE FAULT: evidence taken there as if the network
    /// had no key checker (a copy of a key checker's code would pass on a
    /// node that does not answer the path).
    #[test]
    fn where_the_node_gave_no_checkers_no_evidence_is_signed_for() {
        assert_eq!(
            evidence_names_on(
                NO_RECORD,
                Err(NO_SUCH_PATH.to_string()),
                shop(),
                code_row(A_HASH, 0)
            ),
            Err(format!("{NO_SUCH_PATH}: no evidence is signed for where the network's key checkers are not known: nothing was signed"))
        );
    }
}
