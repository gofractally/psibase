//! THE NETWORK'S KEY CHECKERS AND THE CODE EACH HOLDS NOW
//! (`GET /common/checkers`, gofractally/psibase#3275).
//!
//! A claim names its checker's CODE: 8 bytes, the first 8 of the code's
//! hash. For a key no auth service has stored, that is the id of the code
//! the default checker ACCOUNT of the key's type holds now, and only the
//! chain can say it: the account's code is replaced without a change of
//! consensus, and the id moves with it. A node answers the table to
//! anybody: one entry for each checker account that holds code the chain
//! runs, in the table's order.
//!
//! THE BYTES are pSSZ as the packer writes them: a bare list, 16 bytes for
//! each entry (the account's number, then the id's 8 bytes in order) and no
//! size in front. The empty table is zero bytes: a valid answer, of a
//! chain that has no key checker. The vector both this reader and the
//! pages' reader are held to: `doc/consensus/vectors/checkers.json`.
//!
//! READ WITH ONE REQUEST just before every signing, where the head is asked
//! for and after it ([`crate::node::Node::checkers`]), and kept for nothing:
//! the next signing asks again. An account with no entry means this network
//! cannot check keys of that type: that is said where a claim needs the
//! entry ([`crate::checker`]), and no other id stands in.
//!
//! ONE REQUEST PATH AND ONE TEST OF ITS REPLY
//! ([`crate::node::Node::checkers_asked`], [`list_of_reply`]), for the two
//! that read it: a signing, which unpacks the body ([`Checkers::of_reply`]);
//! and a client plugin that asks the host for the list (the host service
//! `key_checkers`), which is handed the body as the node gave it, unread.
//! Why there is no list ([`NoList`]) is said to each in its own words.

use anyhow::{anyhow, bail, Result};
use psibase::AccountNumber;

/// A checker account and the id of the code it holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
#[allow(non_snake_case)]
pub struct Checker {
    pub account: AccountNumber,
    /// The first 8 bytes of the hash of the code the account holds, in
    /// order.
    pub codeId: [u8; 8],
}

/// The network's key checkers as a node answered them just now. Made only
/// by reading an answer ([`Checkers::of_packed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkers(Vec<Checker>);

/// How it is said that a node gave no table of checkers, before why.
pub const NO_CHECKERS: &str =
    "the node's /common/checkers does not give the network's key checkers";

/// How a client plugin that asked the host for the list (`key_checkers`) is
/// told that there is none, before which of the three ways it is. Every
/// host says these words
/// (`doc/src/specifications/app-architecture/client-plugins/hosts.md`,
/// "Which code checks a key").
pub const NOT_SAID: &str = "the node did not say which code checks a key";

/// WHY A NODE GAVE NO LIST of its key checkers: the three ways there are.
/// Nothing ever stands in for a list that could not be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoList {
    /// Another status than 200, and the node's own plain words: at most
    /// 200 characters of them, as a refused query's are cut
    /// ([`crate::node::query_refused_words`]); none where it gave none.
    Status(u16, String),
    /// Status 200 and a body that is not said to be bytes: the content
    /// type AS IT CAME; none where the node named none, or one that is
    /// empty or only spaces.
    NotBytes(Option<String>),
    /// The node was not reached, and why.
    NotReached(String),
}

impl NoList {
    /// As a signing is told, where a key's claim needs the table.
    pub fn for_a_claim(&self) -> String {
        match self {
            NoList::Status(status, words) => format!("{NO_CHECKERS} (HTTP {status}: {words})"),
            NoList::NotBytes(content_type) => format!(
                "{NO_CHECKERS} (its reply is {}, not application/octet-stream)",
                content_type.as_deref().unwrap_or("of no stated type")
            ),
            NoList::NotReached(why) => format!("{NO_CHECKERS} (it was not reached: {why})"),
        }
    }

    /// As a client plugin is told that asked the host for the list: three
    /// sentences, which the words tell apart. Where the node gave no words
    /// with its status, nothing follows the status.
    pub fn to_a_plugin(&self) -> String {
        match self {
            NoList::Status(status, words) if words.is_empty() => format!("{NOT_SAID} ({status})"),
            NoList::Status(status, words) => format!("{NOT_SAID} ({status}): {words}"),
            NoList::NotBytes(content_type) => format!(
                "{NOT_SAID}: its answer is not bytes ({})",
                content_type.as_deref().unwrap_or("no content type")
            ),
            NoList::NotReached(why) => format!("{NOT_SAID}: it was not reached ({why})"),
        }
    }
}

/// WHETHER A CONTENT TYPE, AS IT CAME, SAYS BYTES: its MEDIA TYPE is
/// `application/octet-stream`. The media type is the part before the first
/// `;`, the spaces around it trimmed, and ASCII case does not count: HTTP
/// lets a content type carry parameters and write its letters in either
/// case, and every host reads it so. Nothing else says bytes: not a longer
/// name that begins with it, not a parameter that holds it, not the empty
/// text.
fn says_bytes(content_type: &str) -> bool {
    let media_type = content_type
        .split_once(';')
        .map_or(content_type, |(before, _)| before);
    media_type
        .trim()
        .eq_ignore_ascii_case("application/octet-stream")
}

/// THE ONE TEST OF A NODE'S REPLY to `GET /common/checkers`: its status,
/// what it says its body is, and the body. ONLY THE LIST IS AN ANSWER:
/// status 200 with a content type whose media type is
/// `application/octet-stream` ([`says_bytes`]). The body is then handed on
/// AS IT CAME, unread: whether it is a list is its reader's to say
/// ([`Checkers::of_packed`]; a client plugin reads it itself), and no bytes
/// are an answer, the empty list. Anything else is which way there is none;
/// a content type that does not say bytes is kept as it came, to be quoted,
/// and one that is empty or only spaces counts as none named.
pub fn list_of_reply<'a>(
    status: u16,
    content_type: Option<&str>,
    body: &'a [u8],
) -> Result<&'a [u8], NoList> {
    if status != 200 {
        return Err(NoList::Status(
            status,
            crate::node::query_refused_words(status, body),
        ));
    }
    if !content_type.is_some_and(says_bytes) {
        // (Empty, or only spaces, is none: a host that reads the header
        // through a browser cannot tell that from a missing one, and every
        // host says the same words.)
        let named = content_type.filter(|ty| !ty.trim().is_empty());
        return Err(NoList::NotBytes(named.map(str::to_owned)));
    }
    Ok(body)
}

impl Checkers {
    /// The table the body of a node's answer to `GET /common/checkers`
    /// gives, or why it gives none. The whole body is the list and nothing
    /// else. REFUSED AS A WHOLE, each in its own words: bytes that are not
    /// the list (a length that is no multiple of 16); an id of 8 zero
    /// bytes, which names no code; the same account twice. An account this
    /// terminal does not know is kept as it is and never looked up; two
    /// accounts may hold the same code.
    pub fn of_packed(body: &[u8]) -> Result<Checkers> {
        let entries = psio::from_pssz::<Vec<Checker>>(body).map_err(|_| {
            anyhow!(
                "its {} bytes are not the list: 16 bytes for each checker",
                body.len()
            )
        })?;
        for (at, entry) in entries.iter().enumerate() {
            let account = entry.account;
            if entry.codeId == [0; 8] {
                bail!("{account} is listed with an id of 8 zero bytes, which names no code");
            }
            if entries[..at].iter().any(|before| before.account == account) {
                bail!("{account} is listed twice");
            }
        }
        Ok(Checkers(entries))
    }

    /// The table a node's reply gives, of what the one request path hands
    /// ([`crate::node::Node::checkers_asked`], [`list_of_reply`]): the body
    /// of a reply that is the list, or why there is none. A reply that is
    /// not the packed table is an error in its own words, never a reason
    /// to name a checker on a guess.
    pub fn of_reply(reply: Result<&[u8], &NoList>) -> Result<Checkers> {
        let body = reply.map_err(|none| anyhow!("{}", none.for_a_claim()))?;
        Self::of_packed(body).map_err(|why| anyhow!("{NO_CHECKERS} ({why})"))
    }

    /// The entry of one account: the code it holds now. None: the account
    /// holds no code the chain runs, and the network cannot check a key
    /// whose checker it is.
    pub fn entry(&self, account: AccountNumber) -> Option<Checker> {
        self.0
            .iter()
            .copied()
            .find(|entry| entry.account == account)
    }

    /// Every entry, in the table's order: every id a key's claim could
    /// carry on this network now ([`crate::checker::ForClaim::evidence_checker`]).
    pub fn entries(&self) -> &[Checker] {
        &self.0
    }
}

// ---------------------------------------------------------------------
// The list for a person at a terminal (`clpsi checkers`)

/// How `clpsi checkers` names what it reads, in what it refuses.
pub const THE_LIST: &str = "the node's list of key checkers";

/// An id as a person reads it: 16 lowercase hex digits, its 8 bytes in
/// their order (the order they have in the code's hash and in a claim).
pub fn id_hex(id: &[u8; 8]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// AN ID AS THE TEXT OF AN ACCOUNT: its 8 bytes read as a little-endian
/// number and written by the names library's own writer (a name where the
/// number is a name's code, else `#` and 13 base32 characters; `+n` where
/// the id's first byte is not zero). Every id but 8 zero bytes has exactly
/// one such text, and the text reads back to the id. It is what a claim's
/// `service` member takes in JSON while that member is still typed as an
/// account's number; when the member is renamed and takes the id's hex
/// digits, this goes.
pub fn id_as_account_text(id: &[u8; 8]) -> String {
    AccountNumber::new(u64::from_le_bytes(*id)).to_string()
}

/// The account `clpsi checkers <account>` is asked for, of what was typed:
/// an account's name, or the text of its number (`#...`). Anything else is
/// refused, before the node is asked.
pub fn account_asked(typed: &str) -> Result<AccountNumber> {
    match AccountNumber::from_exact(typed) {
        Ok(account) if account.value != 0 => Ok(account),
        _ => bail!("not an account: {typed}"),
    }
}

/// WHAT `clpsi checkers` SAYS OF THE BODY OF A NODE'S LIST, line by line.
///
/// With no account: the list AS THE NODE GAVE IT, one line for each entry
/// in the list's order (the account's text, a space, the id's hex digits).
/// Nothing of it is judged: it is shown, not signed with (a signing reads
/// it with [`Checkers::of_packed`], which refuses as a whole a list it
/// cannot go by).
///
/// With an account (as it was typed, and its number): the one id that
/// account is listed with, in hex digits or as an account's text
/// ([`id_as_account_text`]). ONE ANSWER OR NONE: no entry, an id of 8 zero
/// bytes (the account holds no code) and an account listed twice are each
/// refused in their own words; the first of two is never taken.
///
/// Bytes that are no list are refused either way.
pub fn said_of_list(
    body: &[u8],
    account: Option<(&str, AccountNumber)>,
    as_account_text: bool,
) -> Result<Vec<String>> {
    let entries = psio::from_pssz::<Vec<Checker>>(body).map_err(|_| {
        anyhow!(
            "{THE_LIST} is not a list: its {} bytes are not 16 for each checker",
            body.len()
        )
    })?;
    let Some((typed, account)) = account else {
        return Ok(entries
            .iter()
            .map(|entry| format!("{} {}", entry.account, id_hex(&entry.codeId)))
            .collect());
    };
    let mut listed = entries.iter().filter(|entry| entry.account == account);
    let Some(entry) = listed.next() else {
        bail!("{THE_LIST} holds no entry for {typed}");
    };
    if listed.next().is_some() {
        bail!("{THE_LIST} holds {typed} twice");
    }
    if entry.codeId == [0; 8] {
        bail!("{typed} holds no code");
    }
    Ok(vec![match as_account_text {
        true => id_as_account_text(&entry.codeId),
        false => id_hex(&entry.codeId),
    }])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use psibase::{VERIFY_384, VERIFY_BR1, VERIFY_K1, VERIFY_R1};
    use serde::{Deserialize, Serialize};

    /// An entry: `account` holds the code of the id `id` (16 hex digits).
    pub(crate) fn holds(account: AccountNumber, id: &str) -> Checker {
        Checker {
            account,
            codeId: unhex(id).try_into().unwrap(),
        }
    }

    /// The table a node gave, of these entries.
    pub(crate) fn table(entries: &[Checker]) -> Checkers {
        Checkers::of_packed(&psio::to_pssz(&entries.to_vec())).unwrap()
    }

    /// The ids of the code the default checker accounts hold on the tests'
    /// network ([`the_standard_checkers`]): of `code-id.json`, and none of
    /// them an account's number.
    pub(crate) const K1_HOLDS: &str = IDS[0];
    pub(crate) const R1_HOLDS: &str = IDS[1];
    pub(crate) const P384_HOLDS: &str = IDS[2];

    /// The tests' network: the default checker account of each key type,
    /// each holding code.
    pub(crate) fn the_standard_checkers() -> [Checker; 3] {
        [
            holds(VERIFY_K1, K1_HOLDS),
            holds(VERIFY_R1, R1_HOLDS),
            holds(VERIFY_384, P384_HOLDS),
        ]
    }

    /// How the network's checkers are asked for, as a test's node sees it
    /// (at transact's host, where the head is asked for).
    pub(crate) const CHECKERS_LINE: &str = "GET /common/checkers HTTP/1.1";

    /// What a test's node answers [`CHECKERS_LINE`] with: these entries,
    /// packed, as bytes.
    pub(crate) fn checkers_answer(entries: &[Checker]) -> (&'static str, String, Vec<u8>) {
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n".to_string(),
            psio::to_pssz(&entries.to_vec()),
        )
    }

    /// What a node of before the change answers [`CHECKERS_LINE`] with: it
    /// knows no such path. And how that is said.
    pub(crate) fn no_such_path() -> (&'static str, String, Vec<u8>) {
        (
            "404 Not Found",
            String::new(),
            b"The resource '/common/checkers' was not found".to_vec(),
        )
    }
    pub(crate) const NO_SUCH_PATH: &str = "the node's /common/checkers does not give the network's key checkers (HTTP 404: The resource '/common/checkers' was not found)";

    // -----------------------------------------------------------------
    // The vector (`doc/consensus/vectors/checkers.json`)

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Vector {
        about: String,
        rule: Vec<String>,
        cases: Vec<Case>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[allow(non_snake_case)]
    struct Entry {
        /// The account's number, as a decimal string.
        account: String,
        /// 16 hex digits.
        codeId: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Case {
        name: String,
        /// The whole answer, lower-case hex.
        packed: String,
        outcome: String,
        /// Of an accepted case: what the answer says, in its order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entries: Option<Vec<Entry>>,
        /// Of a refused case: why, for a reader.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0, "not hex: {text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    }

    /// The three ids of `code-id.json`: of the empty module, of a module
    /// with one custom section, and of bytes that are no module.
    const IDS: [&str; 3] = ["93a44bbb96c75121", "98a79e4eef215b72", "191c49b64864b6ba"];

    /// An account no table of this terminal names.
    fn unknown() -> AccountNumber {
        AccountNumber::from_exact("verify-new").unwrap()
    }

    /// THE VECTOR, MADE HERE: every `packed` is what the packer writes for
    /// a list of [`Checker`] (`psio::to_pssz`), or those bytes with some
    /// taken off or put after them. Nothing in it is typed by hand.
    fn made() -> Vector {
        let packed = |entries: &[Checker]| psio::to_pssz(&entries.to_vec());
        let accepted = |name: &str, entries: &[Checker]| Case {
            name: name.to_string(),
            packed: hex(&packed(entries)),
            outcome: "accepted".to_string(),
            entries: Some(
                entries
                    .iter()
                    .map(|entry| Entry {
                        account: entry.account.value.to_string(),
                        codeId: hex(&entry.codeId),
                    })
                    .collect(),
            ),
            why: None,
        };
        let refused = |name: &str, bytes: Vec<u8>, why: &str| Case {
            name: name.to_string(),
            packed: hex(&bytes),
            outcome: "refused".to_string(),
            entries: None,
            why: Some(why.to_string()),
        };
        let standard = [
            holds(VERIFY_K1, IDS[0]),
            holds(VERIFY_R1, IDS[1]),
            holds(VERIFY_384, IDS[2]),
        ];
        let short = {
            let mut bytes = packed(&standard);
            bytes.pop();
            bytes
        };
        let longer = |more: &[u8]| {
            let mut bytes = packed(&standard);
            bytes.extend_from_slice(more);
            bytes
        };
        Vector {
            about: "gofractally/psibase#3275: what a node answers to GET /common/checkers, the network's key checkers and the code each holds now. A reader takes an answer whole or refuses it whole. Bytes are lower-case hex.".to_string(),
            rule: [
                "Checkers = list of Checker; Checker = account (8 bytes: the account's number, little-endian), codeId (8 bytes: the first 8 bytes of the code's hash, in order)",
                "the bytes are pSSZ as the packer writes them: a bare list, 16 bytes for each entry, no size in front; there is no count in them, so none can disagree with them",
                "one entry for each checker account that holds code the chain runs, in the table's order",
                "the empty table is zero bytes: an empty body (status 200, application/octet-stream) is a valid answer and means this chain has no key checker",
                "refused as a whole: a length that is no multiple of 16; an id of 8 zero bytes (it names no code); the same account twice (with the same id or with another)",
                "accepted: two accounts with the same id (two checker accounts may hold one code); an account the reader does not know (kept as it is, never looked up)",
                "`packed` is the whole answer; `entries` (accepted cases) is what it says, in its order: `account` is the account's number as a decimal string, `codeId` 16 hex digits; `why` (refused cases) is for a reader and is not compared",
                "the ids are those of code-id.json",
            ]
            .map(str::to_string)
            .to_vec(),
            cases: vec![
                accepted("the empty list", &[]),
                accepted("one entry", &[holds(VERIFY_R1, IDS[0])]),
                accepted(
                    "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three ids",
                    &standard,
                ),
                accepted(
                    "an account the reader does not know among them (verify-new)",
                    &[standard[0], holds(unknown(), IDS[1]), standard[1], standard[2]],
                ),
                accepted(
                    "two accounts holding the same id (verify-r1 and verify-br1)",
                    &[standard[0], standard[1], holds(VERIFY_BR1, IDS[1]), standard[2]],
                ),
                refused(
                    "one byte short",
                    short,
                    "47 bytes: no multiple of 16",
                ),
                refused(
                    "one byte more",
                    longer(&[0]),
                    "49 bytes: no multiple of 16",
                ),
                refused(
                    "8 bytes more (half an entry)",
                    longer(&VERIFY_BR1.value.to_le_bytes()),
                    "56 bytes: no multiple of 16; the last 8 are an account with no id",
                ),
                refused(
                    "an id of 8 zero bytes",
                    packed(&[
                        standard[0],
                        Checker {
                            account: VERIFY_R1,
                            codeId: [0; 8],
                        },
                        standard[2],
                    ]),
                    "verify-r1's id is 8 zero bytes, which names no code",
                ),
                refused(
                    "the same account twice",
                    packed(&[standard[0], standard[1], standard[1], standard[2]]),
                    "verify-r1 is listed twice (with one id: an account is listed once, whatever the ids)",
                ),
                refused(
                    "the same account twice, with another id",
                    packed(&[standard[0], standard[1], holds(VERIFY_R1, IDS[2]), standard[2]]),
                    "verify-r1 is listed twice (with two ids: which code it holds now cannot be said)",
                ),
            ],
        }
    }

    fn path() -> String {
        format!(
            "{}/../../doc/consensus/vectors/checkers.json",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    /// The vector's text: one space for each level, as the other vector
    /// files are written.
    fn text(vector: &Vector) -> String {
        let mut out = Vec::new();
        let mut writer = serde_json::Serializer::with_formatter(
            &mut out,
            serde_json::ser::PrettyFormatter::with_indent(b" "),
        );
        vector.serialize(&mut writer).unwrap();
        String::from_utf8(out).unwrap() + "\n"
    }

    /// The vector as the FILE has it.
    fn file() -> Vector {
        let path = path();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// THE FILE IS WHAT THE PACKER WRITES NOW. Written by this test where
    /// `CLPSI_WRITE_CHECKERS_VECTOR` is set
    /// (`CLPSI_WRITE_CHECKERS_VECTOR=1 cargo test -p clpsi --bin clpsi the_vector_file`),
    /// and held to it everywhere else. THE FAULT: [`Checker`] declared as a
    /// record that may grow (the packer then writes a heading before each
    /// entry), or its members in the other order.
    #[test]
    fn the_vector_file_is_what_the_packer_writes() {
        let made = text(&made());
        if std::env::var_os("CLPSI_WRITE_CHECKERS_VECTOR").is_some() {
            std::fs::write(path(), &made).unwrap();
        }
        let path = path();
        let file = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(file, made);
    }

    /// An outcome in the vector's terms: `accepted` with the entries, as
    /// the file writes them, or `refused` with none.
    type Outcome = (String, Option<Vec<Entry>>);

    /// What this terminal's reader makes of the case `name` of the FILE,
    /// and what the file says of it.
    fn read_and_said(name: &str) -> (Outcome, Outcome) {
        let vector = file();
        let case = vector
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("the vector has no case `{name}`"));
        let read = match Checkers::of_packed(&unhex(&case.packed)) {
            Ok(read) => (
                "accepted".to_string(),
                Some(
                    read.entries()
                        .iter()
                        .map(|entry| Entry {
                            account: entry.account.value.to_string(),
                            codeId: hex(&entry.codeId),
                        })
                        .collect(),
                ),
            ),
            Err(_) => ("refused".to_string(), None),
        };
        (read, (case.outcome.clone(), case.entries.clone()))
    }

    /// THE FAULT: an empty body refused (a chain with no key checker has
    /// an answer: this one).
    #[test]
    fn the_vector_the_empty_list_is_an_answer() {
        let (read, said) = read_and_said("the empty list");
        assert_eq!(read, said);
    }

    /// THE FAULT: an entry's two halves read the other way round, or the
    /// account's number read from its bytes in the other order.
    #[test]
    fn the_vector_one_entry() {
        let (read, said) = read_and_said("one entry");
        assert_eq!(read, said);
    }

    /// THE FAULT: the entries put in another order than the answer's.
    #[test]
    fn the_vector_the_default_checkers_in_the_answers_order() {
        let (read, said) = read_and_said(
            "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three ids",
        );
        assert_eq!(read, said);
    }

    /// THE FAULT: an account this terminal does not know dropped, or the
    /// answer refused for it.
    #[test]
    fn the_vector_an_unknown_account_is_kept() {
        let (read, said) =
            read_and_said("an account the reader does not know among them (verify-new)");
        assert_eq!(read, said);
    }

    /// THE FAULT: two accounts with one id refused (as the same ACCOUNT
    /// twice is).
    #[test]
    fn the_vector_two_accounts_may_hold_the_same_id() {
        let (read, said) =
            read_and_said("two accounts holding the same id (verify-r1 and verify-br1)");
        assert_eq!(read, said);
    }

    /// THE FAULT: bytes that are no whole number of entries read as far as
    /// they go (the entries before the odd bytes taken).
    #[test]
    fn the_vector_one_byte_short_is_refused() {
        let (read, said) = read_and_said("one byte short");
        assert_eq!(read, said);
    }
    #[test]
    fn the_vector_one_byte_more_is_refused() {
        let (read, said) = read_and_said("one byte more");
        assert_eq!(read, said);
    }
    #[test]
    fn the_vector_half_an_entry_more_is_refused() {
        let (read, said) = read_and_said("8 bytes more (half an entry)");
        assert_eq!(read, said);
    }

    /// THE FAULT: an id of 8 zero bytes taken as an id.
    #[test]
    fn the_vector_a_zero_id_is_refused() {
        let (read, said) = read_and_said("an id of 8 zero bytes");
        assert_eq!(read, said);
    }

    /// THE FAULT: an account listed twice taken (the first entry, the
    /// last, or both).
    #[test]
    fn the_vector_the_same_account_twice_is_refused() {
        let (read, said) = read_and_said("the same account twice");
        assert_eq!(read, said);
    }

    /// THE FAULT: "twice" taken to mean the same ENTRY twice: an account
    /// listed again with another id taken (with the first id, or the last).
    #[test]
    fn the_vector_the_same_account_twice_with_another_id_is_refused() {
        let (read, said) = read_and_said("the same account twice, with another id");
        assert_eq!(read, said);
    }

    /// Each way of getting no table has its own sentence.
    fn said(status: u16, content_type: Option<&str>, body: &[u8]) -> String {
        let reply = list_of_reply(status, content_type, body);
        match Checkers::of_reply(reply.as_ref().copied()) {
            Ok(checkers) => format!("{} checkers", checkers.entries().len()),
            Err(error) => format!("{error:#}"),
        }
    }
    const BYTES: Option<&str> = Some("application/octet-stream");

    // -----------------------------------------------------------------
    // The list for a client plugin (the host service `key_checkers`)

    /// What a client plugin is handed of a node's reply: the body as it
    /// came, or the sentence that says why there is none.
    fn handed(status: u16, content_type: Option<&str>, body: &[u8]) -> Result<Vec<u8>, String> {
        list_of_reply(status, content_type, body)
            .map(<[u8]>::to_vec)
            .map_err(|none| none.to_a_plugin())
    }

    /// The sentence with which a plugin is told `why` there is no list.
    fn not_said(why: &str) -> Result<Vec<u8>, String> {
        Err(format!("the node did not say which code checks a key{why}"))
    }

    /// ONLY THE LIST IS AN ANSWER, AND IT IS HANDED ON AS IT CAME: for
    /// status 200 said to be bytes, the body, whatever it is: a list, bytes
    /// that are no list, and no bytes at all (the empty list is the node's
    /// to say). THE FAULT: the body unpacked before it is handed on (bytes
    /// that are no list would then be nobody's to read), or no bytes taken
    /// for no answer.
    #[test]
    fn a_reply_that_is_the_list_hands_its_body_on_unread() {
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        assert_eq!(
            [
                handed(200, BYTES, &list),
                handed(200, BYTES, &list[..15]),
                handed(200, BYTES, b"<html>sign in</html>"),
                handed(200, BYTES, b""),
            ],
            [
                Ok(list.clone()),
                Ok(list[..15].to_vec()),
                Ok(b"<html>sign in</html>".to_vec()),
                Ok(Vec::new()),
            ]
        );
    }

    /// ANOTHER STATUS THAN 200 IS NO LIST, though its body is said to be
    /// bytes, and the plugin is told the status and the node's own words.
    /// THE FAULT: every status of success taken (a 204 "is" the empty
    /// list); the status left out.
    #[test]
    fn a_plugin_is_told_the_status_and_the_nodes_words_where_it_is_not_200() {
        assert_eq!(
            [
                handed(
                    404,
                    Some("text/plain"),
                    b"The resource '/common/checkers' was not found"
                ),
                handed(204, BYTES, b""),
                handed(201, BYTES, b"made"),
                handed(503, Some("text/html"), b" try later \n"),
            ],
            [
                not_said(" (404): The resource '/common/checkers' was not found"),
                not_said(" (204)"),
                not_said(" (201): made"),
                not_said(" (503): try later"),
            ]
        );
    }

    /// WHERE THE NODE GAVE NO WORDS with its status, nothing follows the
    /// status: no colon with nothing after it. THE FAULT: the colon written
    /// all the same.
    #[test]
    fn where_the_node_gave_no_words_nothing_follows_the_status() {
        assert_eq!(
            [
                handed(404, None, b""),
                handed(500, Some("text/plain"), b" \r\n ")
            ],
            [not_said(" (404)"), not_said(" (500)")]
        );
    }

    /// THE NODE'S WORDS ARE CUT as a refused query's are: at most 200
    /// characters. THE FAULT: a page of any length passed on to the plugin.
    #[test]
    fn the_nodes_words_are_at_most_200_characters() {
        let long = "x".repeat(300);
        assert_eq!(
            handed(502, Some("text/html"), long.as_bytes()),
            not_said(&format!(" (502): {}", "x".repeat(200)))
        );
    }

    /// A 200 THAT IS NOT SAID TO BE BYTES is no list, and the plugin is
    /// told the content type as it came; `no content type` where the node
    /// named none. THE FAULT: a body taken for the list whatever it is said
    /// to be; the words of a signing said to a plugin ("of no stated type").
    #[test]
    fn a_plugin_is_told_the_content_type_of_a_200_that_is_not_bytes() {
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        assert_eq!(
            [
                handed(200, Some("text/html"), b"<html>sign in</html>"),
                handed(200, Some("application/json"), &list),
                handed(200, None, &list),
            ],
            [
                not_said(": its answer is not bytes (text/html)"),
                not_said(": its answer is not bytes (application/json)"),
                not_said(": its answer is not bytes (no content type)"),
            ]
        );
    }

    /// WHAT SAYS BYTES IS THE MEDIA TYPE of the content type: the part
    /// before the first `;`, the spaces around it trimmed, ASCII case not
    /// counted. A 200 that names a parameter, writes capitals or has spaces
    /// around the name is the list all the same. THE FAULT: the content
    /// type compared letter for letter as it came (a node that names a
    /// charset "gave no list").
    #[test]
    fn a_200_whose_media_type_is_bytes_is_the_list_whatever_else_its_content_type_says() {
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        assert_eq!(
            [
                handed(200, Some("application/octet-stream; charset=binary"), &list),
                handed(200, Some("Application/Octet-Stream"), &list),
                handed(200, Some(" application/octet-stream "), &list),
            ],
            [Ok(list.clone()), Ok(list.clone()), Ok(list.clone())]
        );
    }

    /// NOTHING ELSE SAYS BYTES, and the plugin is told the content type AS
    /// IT CAME: a longer name that begins with the media type, with and
    /// without a parameter; another type with a parameter that holds it.
    /// THE FAULT: the media type looked for in the content type
    /// (`starts_with`, `contains`) in place of compared with its media
    /// type.
    #[test]
    fn a_content_type_that_begins_with_or_holds_the_media_type_is_not_bytes_and_is_quoted_as_it_came(
    ) {
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        assert_eq!(
            [
                handed(200, Some("application/octet-streamx"), &list),
                handed(200, Some("application/octet-stream-x; q=1"), &list),
                handed(200, Some("text/plain; a=application/octet-stream"), &list),
            ],
            [
                not_said(": its answer is not bytes (application/octet-streamx)"),
                not_said(": its answer is not bytes (application/octet-stream-x; q=1)"),
                not_said(": its answer is not bytes (text/plain; a=application/octet-stream)"),
            ]
        );
    }

    /// A CONTENT TYPE THAT IS EMPTY, OR ONLY SPACES, IS NONE: the plugin is
    /// told `no content type`, as where the node named none. (A host that
    /// reads the header through a browser cannot tell an empty one from a
    /// missing one, and every host says the same words.) THE FAULT: the
    /// empty text quoted as it came, `()`.
    #[test]
    fn a_content_type_that_is_empty_or_only_spaces_is_said_as_no_content_type() {
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        assert_eq!(
            [handed(200, Some(""), &list), handed(200, Some("  "), &list)],
            [
                not_said(": its answer is not bytes (no content type)"),
                not_said(": its answer is not bytes (no content type)"),
            ]
        );
    }

    /// A NODE THAT WAS NOT REACHED: the plugin is told why. THE FAULT: said
    /// in a signing's words.
    #[test]
    fn a_plugin_is_told_why_the_node_was_not_reached() {
        assert_eq!(
            Err::<Vec<u8>, String>(
                NoList::NotReached("connection refused".to_string()).to_a_plugin()
            ),
            not_said(": it was not reached (connection refused)")
        );
    }

    /// THE FAULT: a node that does not know the path (a node of before the
    /// change answers 404 there) read as a chain with no key checker.
    #[test]
    fn a_reply_that_is_no_200_gives_no_table() {
        assert_eq!(
            said(404, Some("text/plain"), b"The resource '/common/checkers' was not found"),
            "the node's /common/checkers does not give the network's key checkers (HTTP 404: The resource '/common/checkers' was not found)"
        );
    }

    /// THE FAULT: a body that is not said to be bytes unpacked anyway (a
    /// page of text of 16 or 32 characters would be "a table").
    #[test]
    fn a_reply_that_is_not_bytes_gives_no_table() {
        assert_eq!(
            [
                said(200, Some("text/html"), b"<html>sign in</html>............"),
                said(200, None, b""),
            ],
            [
                "the node's /common/checkers does not give the network's key checkers (its reply is text/html, not application/octet-stream)",
                "the node's /common/checkers does not give the network's key checkers (its reply is of no stated type, not application/octet-stream)",
            ]
        );
    }

    /// The three refusals of the bytes, in their words; and the empty
    /// table, which is none.
    #[test]
    fn each_refusal_of_the_bytes_says_which_it_is() {
        let packed = |entries: &[Checker]| psio::to_pssz(&entries.to_vec());
        let r1 = holds(VERIFY_R1, IDS[0]);
        let zero = Checker {
            account: VERIFY_K1,
            codeId: [0; 8],
        };
        assert_eq!(
            [
                said(200, BYTES, &packed(&[r1])[..15]),
                said(200, BYTES, &packed(&[r1, zero])),
                said(200, BYTES, &packed(&[r1, holds(VERIFY_R1, IDS[1])])),
                said(200, BYTES, b""),
            ],
            [
                "the node's /common/checkers does not give the network's key checkers (its 15 bytes are not the list: 16 bytes for each checker)",
                "the node's /common/checkers does not give the network's key checkers (verify-k1 is listed with an id of 8 zero bytes, which names no code)",
                "the node's /common/checkers does not give the network's key checkers (verify-r1 is listed twice)",
                "0 checkers",
            ]
        );
    }

    /// The entry of one account, and none for an account that is not there.
    #[test]
    fn the_entry_of_an_account_is_its_own_and_an_account_not_listed_has_none() {
        let table = [holds(VERIFY_K1, IDS[0]), holds(VERIFY_R1, IDS[1])];
        let checkers = Checkers::of_packed(&psio::to_pssz(&table.to_vec())).unwrap();
        assert_eq!(
            [
                checkers.entry(VERIFY_R1),
                checkers.entry(VERIFY_K1),
                checkers.entry(VERIFY_384)
            ],
            [Some(table[1]), Some(table[0]), None]
        );
    }
}
