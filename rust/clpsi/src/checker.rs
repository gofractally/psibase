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

    /// The claim of `key` (its DER) that names this checker. THE ONE PLACE
    /// where the 8 bytes are put where the library's claim has them: its
    /// first member, which a transaction packs as those 8 bytes in their
    /// order.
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
            bail!("the network holds no checker beside {account}'s {place} key: nothing was signed");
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
        ForClaim::new(
            stored(account, answer),
            Ok(table(&the_standard_checkers())),
        )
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
        read(json!({ "data": { "account": account } }).to_string().as_bytes())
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
            [beside(json!("Verify R1!")), beside(json!(7)), beside(json!({ "id": "00" }))],
            [refused(r#""Verify R1!""#), refused("7"), refused(r#"{"id":"00"}"#)]
        );
    }
}
