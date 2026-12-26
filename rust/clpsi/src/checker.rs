//! THE CHECKER A KEY'S CLAIM NAMES (gofractally/psibase#3275).
//!
//! A claim is a key and 8 bytes that name what checks a signature made with
//! it. Which 8 bytes is not this terminal's to choose:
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
//!   record, or its record has not this key), is claimed with the id of the
//!   CODE that the default checker ACCOUNT of the key's type holds NOW, as
//!   the node's `GET /common/checkers` gives it
//!   ([`crate::checkers::Checkers`]), and the node decides
//!   ([`of_a_key_no_record_holds`], the one place). That id is read from
//!   nowhere else, and no account's name or number ever stands in for it.
//! - A PIECE OF EVIDENCE (an app's own proof, attached by its plugin) is no
//!   key's claim, and its checker is no key checker. The plugin names an
//!   ACCOUNT, and the claim names the CODE that account holds NOW, by its
//!   id: the first 8 bytes of the code's hash, as `setcode` says it just
//!   before the signing ([`EvidenceCode`], [`code_id`]: the row is there,
//!   it holds code, the chain runs it; NO FLAG is asked). The id is written
//!   by the host alone ([`ForClaim::evidence_checker`]), which refuses
//!   there every id that a KEY's claim could carry, whatever account holds
//!   the code.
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
//! WHERE a claim's checker was taken from is said in clpsi's own log, a line
//! for each claim ([`TakenFrom`]): whose claim, and the place of the record
//! or that no record holds the key. Never the key, never the checker.
//!
//! The 8 bytes of a claim are not the label a key is DERIVED under
//! (`psibase_vault::derivation`): that one is a constant of the vault, the
//! checker account's NUMBER, and never moves, whatever code the account
//! holds. [`ClaimChecker`] is a type of its own so that neither can be
//! handed where the other is wanted, and nothing of this module reaches the
//! vault's derivation.

use crate::checkers::Checkers;
use anyhow::{anyhow, bail, Result};
use psibase::AccountNumber;

/// The 8 bytes a claim names its checker by, as they stand in the packed
/// transaction: bytes from where the claim is formed, never a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimChecker([u8; 8]);

impl ClaimChecker {
    /// WHAT AN ACCOUNT'S RECORD SAYS BESIDE A KEY, as the 8 bytes of that
    /// key's claim: THE ONE PLACE that knows the form the record says it in.
    ///
    /// Today the record says the checker ACCOUNT's name, as text, and the 8
    /// bytes are that account's number as a transaction packs it. Whatever
    /// the record says later, only this function moves; nothing here reads
    /// any other form.
    pub fn of_record(said: &serde_json::Value) -> Result<ClaimChecker> {
        match said.as_str().map(AccountNumber::from_exact) {
            Some(Ok(account)) if account.value != 0 => {
                Ok(ClaimChecker(account.value.to_le_bytes()))
            }
            _ => bail!("{said} is not a checker's name"),
        }
    }

    /// The claim that names this checker, of `key`: a key's DER, or, of a
    /// piece of evidence, the bytes its plugin handed. THE ONE PLACE where
    /// the 8 bytes are put where the library's claim has them: its first
    /// member, which a transaction packs as those 8 bytes in their order.
    pub fn claim(self, key: Vec<u8>) -> psibase::Claim {
        psibase::Claim {
            service: AccountNumber::new(u64::from_le_bytes(self.0)),
            rawData: key.into(),
        }
    }
}

/// How it is said that the network's checkers have none for a key's type.
fn cannot_check(account: AccountNumber) -> anyhow::Error {
    anyhow!("this network cannot check a key of this type ({account} holds no code it runs): nothing was signed")
}

/// A KEY NO RECORD HOLDS: its claim names the CODE that the default checker
/// account of the key's type holds NOW, by the id the node's checkers give
/// for that account. THE ONLY PLACE in this terminal where a checker is
/// taken from anything but an account's record, reached only where the node
/// SAID that no record holds the key ([`ForClaim::claim_checker`]): an
/// account of an auth service that stores no key, or a key that is not the
/// account's, which the node then refuses as it always did.
///
/// `checkers`: what the node answered just now, or why it gave none. Where
/// it gave none, or lists no entry for the account, this network cannot be
/// signed for with a key of this type: that is said, and nothing is
/// claimed. No other id stands in, and no account's number.
fn of_a_key_no_record_holds(
    key: &[u8],
    checkers: &Result<Checkers, String>,
) -> Result<ClaimChecker> {
    let account =
        psibase::verifier_for(key).ok_or_else(|| anyhow!("no verifier accepts this key"))?;
    let checkers = checkers
        .as_ref()
        .map_err(|why| anyhow!("{why}: nothing was signed"))?;
    match checkers.entry(account) {
        Some(entry) => Ok(ClaimChecker(entry.codeId)),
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
/// record says it: nothing, where it says nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair {
    place: Place,
    key: Vec<u8>,
    beside: Option<serde_json::Value>,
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
    /// The query that asks auth-sig for `account`'s record: every key it
    /// holds, with what stands beside each.
    pub fn query(account: AccountNumber) -> String {
        format!(
            r#"{{ account(name: "{account}") {{ owner {{ key verifier }} active {{ key verifier }} priorOwners {{ key verifier }} }} }}"#
        )
    }

    /// How it is said that `account`'s record could not be read, with why.
    pub fn unread(account: AccountNumber, why: impl std::fmt::Display) -> anyhow::Error {
        anyhow!("{account}'s keys could not be read from the network ({why}): nothing was signed")
    }

    /// The answer auth-sig gave to [`StoredKeys::query`]. An account with
    /// no record (`account` is null) holds no key: that is an answer. An
    /// answer that is anything else than a record or none is an error, in
    /// its own words; nothing is guessed from it.
    pub fn read(account: AccountNumber, answer: &[u8]) -> Result<StoredKeys> {
        use serde_json::Value;
        let unread = |why: &str| Self::unread(account, why);
        let answer: Value =
            serde_json::from_slice(answer).map_err(|_| unread("the answer is not JSON"))?;
        if let Some(error) = answer
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|errors| errors.first())
        {
            let said = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("an error with no words");
            return Err(unread(&format!("the network said: {said}")));
        }
        let record = answer
            .get("data")
            .and_then(Value::as_object)
            .and_then(|data| data.get("account"))
            .ok_or_else(|| unread("the answer has no `account`"))?;
        if record.is_null() {
            return Ok(StoredKeys {
                account,
                pairs: Vec::new(),
            });
        }
        let pair = |place: Place, said: &Value| -> Result<Pair> {
            let key = said
                .get("key")
                .and_then(Value::as_str)
                .and_then(|text| {
                    text.parse::<psibase::services::auth_sig::SubjectPublicKeyInfo>()
                        .ok()
                })
                .ok_or_else(|| unread(&format!("its {place} key is not a public key's text")))?;
            // What stands beside the key, as it is said: read by
            // `ClaimChecker::of_record`, and only for the key that signs.
            let beside = said
                .get("verifier")
                .filter(|beside| !beside.is_null() && beside.as_str() != Some(""))
                .cloned();
            Ok(Pair {
                place,
                key: key.0,
                beside,
            })
        };
        let one = |place: Place, field: &str| -> Result<Pair> {
            let said = record
                .get(field)
                .filter(|said| said.is_object())
                .ok_or_else(|| unread(&format!("the record has no {place} key")))?;
            pair(place, said)
        };
        let mut pairs = vec![one(Place::Owner, "owner")?, one(Place::Active, "active")?];
        let priors = record
            .get("priorOwners")
            .and_then(Value::as_array)
            .ok_or_else(|| unread("the record has no list of prior owner keys"))?;
        for said in priors {
            pairs.push(pair(Place::PriorOwner, said)?);
        }
        Ok(StoredKeys { account, pairs })
    }

    /// The checker the record holds beside `key` (its DER, compared byte
    /// for byte as the auth service compares it), and the place it stands
    /// at: of the first pair of that key, in the order of
    /// [`StoredKeys::pairs`]. None: no pair is of that key. A pair of that
    /// key with nothing beside it, or with something that is not a checker,
    /// is an error: no other pair and no other checker stands in for it.
    fn beside(&self, key: &[u8]) -> Result<Option<(ClaimChecker, Place)>> {
        let Some(pair) = self.pairs.iter().find(|pair| pair.key == key) else {
            return Ok(None);
        };
        let (account, place) = (self.account, pair.place);
        let Some(said) = &pair.beside else {
            bail!(
                "the network holds no checker beside {account}'s {place} key: nothing was signed"
            );
        };
        let checker = ClaimChecker::of_record(said).map_err(|why| {
            anyhow!("what the network holds beside {account}'s {place} key cannot be claimed ({why}): nothing was signed")
        })?;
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

    /// THE CHECKER A PIECE OF EVIDENCE NAMES: the id of the code that
    /// `account`, the account the app's plugin named, holds now (`codes`:
    /// [`EvidenceCode`], read for this signing). Where the account holds no
    /// code the chain runs, or what it holds could not be read, that is
    /// said and no claim is made.
    ///
    /// AND EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS ID. This is the one
    /// place that rule is kept: an id that a KEY's claim could carry is
    /// refused, whatever account holds the code. Those are, as this signing
    /// read them: every id the network's key checkers hold now, and every
    /// id the sender's own record holds beside a key (through
    /// [`ClaimChecker::of_record`], so it follows the record's form). An
    /// app that could attach a proof under such an id could have its
    /// "proof" counted as an account's signature.
    ///
    /// Where the node gave no key checkers the first of the two is not
    /// known, and no evidence is signed for: nothing is taken to be no key
    /// checker's on a guess.
    pub fn evidence_checker(
        &self,
        account: AccountNumber,
        codes: &EvidenceCode,
    ) -> Result<ClaimChecker> {
        let id = codes
            .of(account)
            .map_err(|none| anyhow!("{}", none.said(account)))?;
        let checkers = self.checkers.as_ref().map_err(|why| {
            anyhow!("{why}: no evidence is signed for where the network's key checkers are not known: nothing was signed")
        })?;
        if let Some(entry) = checkers.entries().iter().find(|entry| entry.codeId == id) {
            let holder = entry.account;
            if holder == account {
                bail!("{account} checks the signatures of accounts on this network: no evidence names it: nothing was signed");
            }
            bail!("{account} holds the code {holder} checks the signatures of accounts with on this network: no evidence names it: nothing was signed");
        }
        let sender = self.stored.account;
        for pair in &self.stored.pairs {
            let beside = pair
                .beside
                .as_ref()
                .and_then(|said| ClaimChecker::of_record(said).ok());
            if beside == Some(ClaimChecker(id)) {
                let place = pair.place;
                bail!("{account} holds the code that checks {sender}'s {place} key: no evidence names it: nothing was signed");
            }
        }
        Ok(ClaimChecker(id))
    }
}

/// Why an account's code is not named by evidence, as `setcode` answered
/// for the account just now ([`code_id`]).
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

/// THE ID OF THE CODE AN ACCOUNT HOLDS NOW, from what `setcode` answers for
/// the account (`code(account) { codeHash vmType }`: its code row, or null):
/// the first 8 bytes of the code's hash, in their order. THE ONE TEST of
/// "this account holds code the chain runs to check a proof": the row is
/// there, its hash is a hash and not all zeros (`setcode.setFlags` writes a
/// row without code for any number), and its `vmType` is 0. NO FLAG is
/// asked or read: an app's checker is not one of the chain's own verify
/// services, and the node reads no flag for a transaction's claim.
pub fn code_id(row: &serde_json::Value) -> std::result::Result<[u8; 8], NoCode> {
    use serde_json::Value;
    if row.is_null() {
        return Err(NoCode::NoRow);
    }
    let unread = |why: &str| NoCode::Unread(why.to_string());
    let hash = row
        .get("codeHash")
        .and_then(Value::as_str)
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|digit| digit.is_ascii_hexdigit()))
        .ok_or_else(|| unread("its code row gives no hash of 64 hex digits"))?;
    let kind = row
        .get("vmType")
        .and_then(Value::as_u64)
        .ok_or_else(|| unread("its code row gives no vmType"))?;
    if hash.bytes().all(|digit| digit == b'0') {
        return Err(NoCode::Empty);
    }
    if kind != 0 {
        return Err(NoCode::NotRun(kind));
    }
    let mut id = [0u8; 8];
    for (at, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hash[2 * at..2 * at + 2], 16)
            .map_err(|_| unread("its code row gives no hash of 64 hex digits"))?;
    }
    Ok(id)
}

/// THE CODE THE ACCOUNTS A TRANSACTION'S EVIDENCE NAMES HOLD NOW, as
/// `setcode` answered just now: for each account asked about, the id of its
/// code ([`code_id`]) or why it has none to name. Read from the node with
/// the head for ONE signing ([`crate::node::Node::evidence_code`]), handed
/// to that signing, and dropped: the next reads again, because an account's
/// code may be replaced between two transactions.
///
/// A plugin names an ACCOUNT, and the broker and the host decide by that
/// account. Only here does an id come of it, and only the host writes it
/// into a claim ([`ForClaim::evidence_checker`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceCode(Vec<(AccountNumber, std::result::Result<[u8; 8], NoCode>)>);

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
                    let id = match data.get(&format!("a{n}")) {
                        Some(row) => code_id(row),
                        None => Err(NoCode::Unread("the answer says nothing of it".to_string())),
                    };
                    (*account, id)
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

    /// The id of the code `account` holds, or why it has none to name. An
    /// account that was not asked about has none.
    fn of(&self, account: AccountNumber) -> std::result::Result<[u8; 8], NoCode> {
        self.0
            .iter()
            .find(|(asked, _)| *asked == account)
            .map(|(_, id)| id.clone())
            .unwrap_or_else(|| Err(NoCode::Unread("it was not asked about".to_string())))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::checkers::tests::{
        holds, table, the_standard_checkers, K1_HOLDS, NO_SUCH_PATH, R1_HOLDS,
    };
    use psibase::{VERIFY_BR1, VERIFY_K1, VERIFY_R1};
    use serde_json::{json, Value};

    /// How the record is asked for, as a test's node sees it (at auth-sig's
    /// host).
    pub(crate) const RECORD_LINE: &str = "POST /graphql HTTP/1.1";

    /// A public key's text, as a record gives it.
    pub(crate) fn pem(der: &[u8]) -> String {
        psibase::services::auth_sig::SubjectPublicKeyInfo(der.to_vec()).to_string()
    }

    /// A pair of a record: a key (its text) and what stands beside it.
    pub(crate) fn pair(key: &str, beside: &str) -> Value {
        json!({ "key": key, "verifier": beside })
    }

    /// auth-sig's answer for an account with this record.
    pub(crate) fn record(owner: Value, active: Value, priors: Vec<Value>) -> Vec<u8> {
        json!({ "data": { "account": { "owner": owner, "active": active, "priorOwners": priors } } })
            .to_string()
            .into_bytes()
    }

    /// auth-sig's answer for an account whose owner and active key are both
    /// `key` (its text), stored with `beside`.
    pub(crate) fn record_holding(key: &str, beside: &str) -> Vec<u8> {
        record(pair(key, beside), pair(key, beside), Vec::new())
    }

    /// auth-sig's answer for an account that has no record.
    pub(crate) const NO_RECORD: &[u8] = br#"{"data":{"account":null}}"#;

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
            "Content-Type: application/json\r\n".to_string(),
            answer,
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

    /// The 8 bytes a transaction's claim names its checker by, as the
    /// transaction packs them.
    pub(crate) fn bytes_of(claim: &psibase::Claim) -> [u8; 8] {
        psio::to_pssz(&claim.service).try_into().unwrap()
    }

    /// The 8 bytes a checker a RECORD names is claimed by, in the record's
    /// form of today: the account's number as a transaction packs it.
    pub(crate) fn number(account: AccountNumber) -> [u8; 8] {
        account.value.to_le_bytes()
    }

    /// The 8 bytes of a code's id (16 hex digits).
    pub(crate) fn id(hex: &str) -> [u8; 8] {
        holds(VERIFY_R1, hex).codeId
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
    /// what the node gave for the checkers: the claim's 8 bytes, or the
    /// refusal's words.
    fn names_on(
        answer: &[u8],
        checkers: Result<Checkers, String>,
        key: &[u8],
    ) -> Result<[u8; 8], String> {
        StoredKeys::read(alice(), answer)
            .and_then(|stored| ForClaim::new(stored, checkers).claim_checker(key))
            .map(|(checker, _)| bytes_of(&checker.claim(key.to_vec())))
            .map_err(|error| format!("{error:#}"))
    }

    /// The same on the tests' network ([`the_standard_checkers`]): the
    /// default checker account of each key type holds code, and its id is
    /// NOT the account's number.
    fn names(answer: &[u8], key: &[u8]) -> Result<[u8; 8], String> {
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
        let claim = for_claim("alice", &record_holding(&pem(&key), "verify-br1"))
            .claim_checker(&key)
            .unwrap()
            .0
            .claim(key.clone());
        assert_eq!(
            (bytes_of(&claim), claim.rawData[..].to_vec()),
            (number(VERIFY_BR1), key.clone())
        );
    }

    /// THE FAULT: a key the record holds with nothing beside it claimed
    /// with the default checker of its type.
    #[test]
    fn a_key_the_record_holds_with_nothing_beside_it_is_refused() {
        let key = pem(&r1(0x11));
        let nothing = [
            json!({ "key": key, "verifier": null }),
            json!({ "key": key, "verifier": "" }),
            json!({ "key": key }),
        ];
        let said: Vec<_> = nothing
            .into_iter()
            .map(|pair| names(&record(pair.clone(), pair, Vec::new()), &r1(0x11)))
            .collect();
        let refusal = Err(
            "the network holds no checker beside alice's owner key: nothing was signed".to_string(),
        );
        assert_eq!(said, [refusal.clone(), refusal.clone(), refusal]);
    }

    /// THE FAULT: the checker of the ACTIVE pair taken whatever key signs
    /// (the read `active { key verifier }` alone), for a key that is the
    /// account's owner key.
    #[test]
    fn the_checker_is_the_one_beside_the_key_that_signs_not_the_active_keys() {
        let (owner, active) = (r1(0x11), r1(0x22));
        let answer = record(
            pair(&pem(&owner), "verify-br1"),
            pair(&pem(&active), "verify-r1"),
            Vec::new(),
        );
        assert_eq!(names(&answer, &owner), Ok(number(VERIFY_BR1)));
    }

    /// THE FAULT: for a key that is the owner key AND the active key, with
    /// different checkers, the active pair taken: the claim then counts for
    /// the active key only, though the owner key signed.
    #[test]
    fn a_key_that_is_owner_and_active_is_claimed_as_the_owner_key() {
        let key = r1(0x11);
        let answer = record(
            pair(&pem(&key), "verify-br1"),
            pair(&pem(&key), "verify-r1"),
            Vec::new(),
        );
        assert_eq!(names(&answer, &key), Ok(number(VERIFY_BR1)));
    }

    /// THE FAULT: the prior owner keys of a record not read: a key that is
    /// only a prior owner key claimed as a key no record holds.
    #[test]
    fn a_prior_owner_key_is_claimed_with_the_checker_beside_it() {
        let (now, prior) = (r1(0x11), r1(0x33));
        let answer = record(
            pair(&pem(&now), "verify-r1"),
            pair(&pem(&now), "verify-r1"),
            vec![
                pair(&pem(&r1(0x44)), "verify-r1"),
                pair(&pem(&prior), "verify-br1"),
            ],
        );
        assert_eq!(names(&answer, &prior), Ok(number(VERIFY_BR1)));
    }

    /// THE FAULT: for a key that is the active key and a prior owner key,
    /// the prior pair taken: a prior owner key authorizes next to nothing.
    #[test]
    fn a_key_that_is_active_and_a_prior_owner_key_is_claimed_as_the_active_key() {
        let (owner, key) = (r1(0x11), r1(0x22));
        let answer = record(
            pair(&pem(&owner), "verify-r1"),
            pair(&pem(&key), "verify-r1"),
            vec![pair(&pem(&key), "verify-br1")],
        );
        assert_eq!(names(&answer, &key), Ok(number(VERIFY_R1)));
    }

    /// A KEY NO RECORD HOLDS, where the node said so, is claimed by THE ID
    /// OF THE CODE that the default checker account of its type holds now,
    /// as the node's checkers give it, and the node decides. The ids here
    /// are not the accounts' numbers. THE FAULT: the account's number
    /// claimed (as before the change: a chain that takes a key's claim by
    /// its code's id then refuses every such key); such a key refused here
    /// (an account of an auth service that stores no key could no longer
    /// sign in); or a checker of the record claimed that stands beside
    /// another key.
    #[test]
    fn a_key_no_record_holds_is_claimed_by_the_id_of_the_code_its_types_checker_holds_now() {
        let other = record_holding(&pem(&r1(0x55)), "verify-br1");
        assert_eq!(
            [
                names(NO_RECORD, &r1(0x11)),
                names(NO_RECORD, &k1(0x11)),
                names(&other, &r1(0x11)),
                names(&other, &k1(0x11)),
            ],
            [
                Ok(id(R1_HOLDS)),
                Ok(id(K1_HOLDS)),
                Ok(id(R1_HOLDS)),
                Ok(id(K1_HOLDS))
            ]
        );
    }

    /// A NETWORK WHOSE CHECKERS HAVE NONE FOR THE KEY'S TYPE cannot check a
    /// key of that type: that is said, and nothing is claimed, so nothing
    /// is signed. The same for the empty table, which is an answer. THE
    /// FAULT: something claimed there all the same (the account's number,
    /// as before the change, or the id of another account's entry).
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
    /// where the table could not be read (the account's number, as before
    /// the change).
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
        let held = record_holding(&pem(&key), "verify-br1");
        assert_eq!(
            names_on(&held, Err(NO_SUCH_PATH.to_string()), &key),
            Ok(number(VERIFY_BR1))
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
            pair(&pem(&owner), "verify-br1"),
            pair(&pem(&active), "verify-r1"),
            vec![pair(&pem(&prior), "verify-br1")],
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
        let other = record_holding(&pem(&r1(0x55)), "verify-br1");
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

    /// THE FAULT: an answer that is no JSON read as "no record".
    #[test]
    fn an_answer_that_is_not_json_is_no_record_and_no_absence_of_one() {
        assert_eq!(
            read(b"<html>sign in</html>"),
            unread("the answer is not JSON")
        );
    }

    /// THE FAULT: the node's error read as "no record" (its `data` is null
    /// or absent then).
    #[test]
    fn the_nodes_error_is_no_record_and_no_absence_of_one() {
        assert_eq!(
            read(br#"{"errors":[{"message":"service did not respond"}],"data":null}"#),
            unread("the network said: service did not respond")
        );
    }

    /// THE FAULT: an answer that says nothing of the account (no `data`, no
    /// `account` in it) read as "no record".
    #[test]
    fn an_answer_that_says_nothing_of_the_account_is_no_absence_of_a_record() {
        assert_eq!(
            [read(br#"{"data":{}}"#), read(br#"{"account":null}"#)],
            [
                unread("the answer has no `account`"),
                unread("the answer has no `account`")
            ]
        );
    }

    /// A RECORD OF ANOTHER SHAPE IS NOT READ AS FAR AS IT GOES: the key
    /// that signs would then be "not held" by a record that may hold it.
    fn read_record(account: Value) -> Result<StoredKeys, String> {
        read(
            json!({ "data": { "account": account } })
                .to_string()
                .as_bytes(),
        )
    }
    fn good() -> Value {
        pair(&pem(&r1(0x11)), "verify-r1")
    }

    /// THE FAULT: a key whose text cannot be read skipped.
    #[test]
    fn a_record_with_a_key_that_is_not_a_public_keys_text_is_not_read() {
        let hex = pair("3059301306072a8648ce3d0201", "verify-r1");
        assert_eq!(
            [
                read_record(json!({ "owner": hex, "active": good(), "priorOwners": [] })),
                read_record(json!({ "owner": good(), "active": good(), "priorOwners": [hex] })),
            ],
            [
                unread("its owner key is not a public key's text"),
                unread("its prior owner key is not a public key's text"),
            ]
        );
    }

    /// THE FAULT: a record with no owner key, or no active key, read as
    /// one that holds the other alone.
    #[test]
    fn a_record_without_its_owner_or_its_active_key_is_not_read() {
        assert_eq!(
            [
                read_record(json!({ "active": good(), "priorOwners": [] })),
                read_record(json!({ "owner": good(), "priorOwners": [] })),
            ],
            [
                unread("the record has no owner key"),
                unread("the record has no active key"),
            ]
        );
    }

    /// THE FAULT: an answer without the list of prior owner keys read as a
    /// record that has none.
    #[test]
    fn a_record_without_the_list_of_prior_owner_keys_is_not_read() {
        assert_eq!(
            read_record(json!({ "owner": good(), "active": good() })),
            unread("the record has no list of prior owner keys")
        );
    }

    /// THE FAULT: something beside the key that is not a checker's name
    /// claimed anyway (as the default checker, or as whatever account its
    /// text can be read as).
    #[test]
    fn what_stands_beside_the_key_and_is_no_checkers_name_is_refused() {
        let key = r1(0x11);
        let beside = |beside: Value| {
            let pair = json!({ "key": pem(&key), "verifier": beside });
            names(&record(pair.clone(), pair, Vec::new()), &key)
        };
        let refused = |said: &str| {
            Err(format!("what the network holds beside alice's owner key cannot be claimed ({said} is not a checker's name): nothing was signed"))
        };
        assert_eq!(
            [
                beside(json!("Verify R1!")),
                beside(json!(7)),
                beside(json!({ "id": "00" }))
            ],
            [
                refused(r#""Verify R1!""#),
                refused("7"),
                refused(r#"{"id":"00"}"#)
            ]
        );
    }

    // -----------------------------------------------------------------
    // Evidence: the code its account holds (gofractally/psibase#3275)

    /// Whether a request a test's node got (its first line, and the whole
    /// of it) asks `setcode` for the code accounts hold.
    pub(crate) fn is_code_asked(line: &str, request: &[u8]) -> bool {
        line == RECORD_LINE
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

    /// The hash of some code whose id is `id`: those 8 bytes, then `fill`.
    pub(crate) fn hash_of(id: [u8; 8], fill: u8) -> String {
        let mut bytes = id.to_vec();
        bytes.resize(32, fill);
        bytes.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// A code's hash as `setcode` says one, and the id of that code: the
    /// hash's first 8 bytes. (Its last 8: dc327aa4... are not.)
    pub(crate) const A_HASH: &str =
        "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AA4";
    pub(crate) const ITS_ID: &str = "8f434346648f6b96";
    /// The hash of a code row that holds no code.
    const NO_CODE: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    fn shop() -> AccountNumber {
        AccountNumber::from_exact("shop").unwrap()
    }

    /// What the claim of a piece of evidence names that names `account`,
    /// where alice signs: for her record `answer`, what the node gave for
    /// the checkers, and the row `setcode` gave for the account. The
    /// claim's 8 bytes, or the refusal's words.
    fn evidence_names_on(
        answer: &[u8],
        checkers: Result<Checkers, String>,
        account: AccountNumber,
        row: Value,
    ) -> Result<[u8; 8], String> {
        let codes = EvidenceCode::read(&[account], &code_answer(&[row]));
        StoredKeys::read(alice(), answer)
            .and_then(|stored| ForClaim::new(stored, checkers).evidence_checker(account, &codes))
            .map(|checker| bytes_of(&checker.claim(vec![7; 32])))
            .map_err(|error| format!("{error:#}"))
    }

    /// The same for `shop`, where alice has no record, on the tests'
    /// network ([`the_standard_checkers`]).
    fn evidence_names(row: Value) -> Result<[u8; 8], String> {
        evidence_names_on(NO_RECORD, Ok(table(&the_standard_checkers())), shop(), row)
    }

    /// How each refusal of an account's code is said, of `shop`.
    fn not_named(why: &str) -> Result<[u8; 8], String> {
        Err(format!("{why}: nothing was signed"))
    }

    /// A PIECE OF EVIDENCE IS CLAIMED BY THE ID OF THE CODE ITS ACCOUNT
    /// HOLDS: the first 8 bytes of the code's hash, in their order,
    /// whichever case the hash's digits are written in. THE FAULT: the
    /// account's number claimed (as before the change: a chain that takes a
    /// claim by its code's id runs nothing for it), or other bytes of the
    /// hash than its first 8.
    #[test]
    fn a_piece_of_evidence_is_claimed_by_the_first_8_bytes_of_the_hash_of_its_accounts_code() {
        assert_eq!(
            [
                evidence_names(code_row(A_HASH, 0)),
                evidence_names(code_row(&A_HASH.to_lowercase(), 0)),
            ],
            [Ok(id(ITS_ID)), Ok(id(ITS_ID))]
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
            [Ok(id(ITS_ID)), Ok(id(ITS_ID)), Ok(id(ITS_ID))]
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
    /// hash is all zeros) is not named. THE FAULT: the 8 zero bytes of that
    /// hash claimed as an id.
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

    /// A ROW WHOSE HASH IS NO HASH could not be read. THE FAULT: an id made
    /// of whatever the row gives as far as it goes (the first 16 characters
    /// of a text that is no hash of 64 hex digits).
    #[test]
    fn a_code_row_whose_hash_is_no_hash_is_not_read() {
        let unread = not_named(
            "the code shop holds could not be read from the network (its code row gives no hash of 64 hex digits)",
        );
        let longer = format!("{A_HASH}00");
        let no_digit = format!("{}G", &A_HASH[..63]);
        assert_eq!(
            [
                evidence_names(code_row(&A_HASH[..16], 0)),
                evidence_names(code_row(&longer, 0)),
                evidence_names(code_row(&no_digit, 0)),
                evidence_names(json!({ "vmType": 0 })),
            ],
            [unread.clone(), unread.clone(), unread.clone(), unread]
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
    ) -> Result<[u8; 8], String> {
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
        let other = hash_of(id("77a79e4eef215b72"), 0x11);
        let answer = code_answer(&[code_row(A_HASH, 0), Value::Null, code_row(&other, 0)]);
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
                Ok(id(ITS_ID)),
                Err(
                    "mall has no code on this network: no evidence names it: nothing was signed"
                        .to_string()
                ),
                Ok(id("77a79e4eef215b72")),
            ]
        );
    }

    /// AN ACCOUNT THAT WAS NOT ASKED ABOUT has no id: none of another
    /// account stands in. THE FAULT: the first row's id taken for whatever
    /// account is looked up.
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

    /// EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS ID: an account that holds
    /// THE CODE A KEY CHECKER ACCOUNT OF THIS NETWORK HOLDS NOW is refused,
    /// though it is another account, and the refusal names both accounts
    /// and no id. THE FAULT: evidence decided by the account's name alone
    /// (an app deploys a copy of a key checker's code under its own account,
    /// and its "proof" is then counted as an account's signature).
    #[test]
    fn evidence_whose_account_holds_the_code_of_a_key_checker_is_refused() {
        assert_eq!(
            [
                evidence_names(code_row(&hash_of(id(R1_HOLDS), 0x11), 0)),
                evidence_names(code_row(&hash_of(id(K1_HOLDS), 0x22), 0)),
            ],
            [
                not_named("shop holds the code verify-r1 checks the signatures of accounts with on this network: no evidence names it"),
                not_named("shop holds the code verify-k1 checks the signatures of accounts with on this network: no evidence names it"),
            ]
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
        listed.push(holds(newer, ITS_ID));
        assert_eq!(
            evidence_names_on(NO_RECORD, Ok(table(&listed)), newer, code_row(A_HASH, 0)),
            Err("verify-new checks the signatures of accounts on this network: no evidence names it: nothing was signed".to_string())
        );
    }

    /// ... AND THE CODE THE SENDER'S OWN RECORD HOLDS BESIDE A KEY, at
    /// whichever place of the record: a key's claim of that account could
    /// carry that id, though no key checker of the network holds the code
    /// now. (What a record says beside a key is read by
    /// [`ClaimChecker::of_record`], the one place that knows its form.)
    /// THE FAULT: only the network's list looked at; or only the record's
    /// owner and active keys (a prior owner key still signs for something).
    #[test]
    fn evidence_whose_accounts_code_the_senders_record_holds_beside_a_key_is_refused() {
        // (The code of the id that alice's record names by "verify-br1":
        // no checker of the tests' network holds it.)
        let stored_with = code_row(&hash_of(number(VERIFY_BR1), 0x33), 0);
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
                at("verify-br1", "verify-r1", &[]),
                at("verify-r1", "verify-br1", &[]),
                at("verify-r1", "verify-r1", &["verify-k1", "verify-br1"]),
                at("verify-r1", "verify-r1", &["verify-k1"]),
            ],
            [
                checks("owner"),
                checks("active"),
                checks("prior owner"),
                Ok(number(VERIFY_BR1)),
            ]
        );
    }

    /// WHERE THE NODE GAVE NO KEY CHECKERS, which ids a key's claim could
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
