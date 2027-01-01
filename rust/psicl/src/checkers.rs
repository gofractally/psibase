//! THE NETWORK'S KEY CHECKERS AND THE CODE EACH HOLDS NOW
//! (`GET /common/checkers`, gofractally/psibase#3275).
//!
//! A claim names its checker's CODE by the hash of that code, all 32
//! bytes. For a key no auth service has stored, that is the hash of the
//! code the default checker ACCOUNT of the key's type holds now, and only
//! the chain can say it: the account's code is replaced without a change
//! of consensus, and the hash moves with it. A node answers the list to
//! anybody: one entry for each checker account that holds code the chain
//! runs, in the list's order.
//!
//! THE BYTES ARE READ BY THE LIBRARY'S ONE READER
//! ([`Checkers::of_bytes`]): 40 bytes for each entry (the account's
//! number, then the hash), nothing before, between or after. The empty
//! list is zero bytes: a valid answer, of a chain that has no key checker.
//! A list is taken whole or refused whole, in that reader's own words; no
//! rule of the list is written in this terminal. The file of cases every
//! reader is held to: `doc/consensus/vectors/checkers.json`.
//!
//! READ WITH ONE REQUEST just before every signing, where the head is asked
//! for and after it ([`crate::node::Node::checkers`]), and kept for nothing:
//! the next signing asks again. An account with no entry means this network
//! cannot check keys of that type: that is said where a claim needs the
//! entry ([`crate::checker`]), and no other hash stands in.
//!
//! ONE REQUEST PATH AND ONE TEST OF ITS REPLY
//! ([`crate::node::Node::checkers_asked`], [`list_of_reply`]), for the two
//! that read it: a signing, which reads the body ([`of_reply`]); and a
//! client plugin that asks the host for the list (the host service
//! `key_checkers`), which is handed the body as the node gave it, unread.
//! Why there is no list ([`NoList`]) is said to each in its own words.

use anyhow::{anyhow, bail, Result};
use psibase::{AccountNumber, Checksum256};

/// The network's key checkers as a node answered them just now: the
/// library's list, made only by reading an answer ([`Checkers::of_bytes`]).
pub use psibase::Checkers;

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
/// ([`Checkers::of_bytes`]; a client plugin reads it itself), and no bytes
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

/// The list a node's reply gives, of what the one request path hands
/// ([`crate::node::Node::checkers_asked`], [`list_of_reply`]): the body of
/// a reply that is the list, read whole by the library's reader
/// ([`Checkers::of_bytes`]), or why there is none. A reply whose body that
/// reader refuses is an error in the reader's own words, never a reason to
/// name a checker on a guess.
pub fn of_reply(reply: Result<&[u8], &NoList>) -> Result<Checkers> {
    let body = reply.map_err(|none| anyhow!("{}", none.for_a_claim()))?;
    Checkers::of_bytes(body).map_err(|why| anyhow!("{NO_CHECKERS} ({why})"))
}

// ---------------------------------------------------------------------
// The list for a person at a terminal (`psicl checkers`)

/// How `psicl checkers` names what it reads, in what it refuses.
pub const THE_LIST: &str = "the node's list of key checkers";

/// A code's hash as a person reads it: 64 lowercase hex digits, its 32
/// bytes in their order (the order they have in a claim).
pub fn hash_hex(hash: &Checksum256) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The account `psicl checkers <account>` is asked for, of what was typed:
/// an account's name, or the text of its number (`#...`). Anything else is
/// refused, before the node is asked.
pub fn account_asked(typed: &str) -> Result<AccountNumber> {
    match AccountNumber::from_exact(typed) {
        Ok(account) if account.value != 0 => Ok(account),
        _ => bail!("not an account: {typed}"),
    }
}

/// WHAT `psicl checkers` SAYS OF THE BODY OF A NODE'S LIST, line by line.
///
/// THE LIST IS READ AS A SIGNING READS IT, whole, by the library's reader
/// ([`Checkers::of_bytes`]): bytes that reader refuses (no whole number of
/// entries; a hash of 32 zero bytes, which names no code; an account
/// listed twice) are refused here in its words, with or without an
/// account, and nothing of such a list is shown.
///
/// With no account: one line for each entry in the list's order (the
/// account's text, a space, the hash's hex digits).
///
/// With an account (as it was typed, and its number): the one hash that
/// account is listed with, alone on its line. An account the list has no
/// entry for is refused in words.
pub fn said_of_list(body: &[u8], account: Option<(&str, AccountNumber)>) -> Result<Vec<String>> {
    let list = Checkers::of_bytes(body).map_err(|why| anyhow!("{THE_LIST} is refused: {why}"))?;
    let Some((typed, account)) = account else {
        return Ok(list
            .entries()
            .iter()
            .map(|entry| format!("{} {}", entry.account, hash_hex(&entry.code_hash)))
            .collect());
    };
    match list.held_by(account) {
        Some(hash) => Ok(vec![hash_hex(&hash)]),
        None => bail!("{THE_LIST} holds no entry for {typed}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use psibase::{VERIFY_384, VERIFY_K1, VERIFY_R1};
    use serde::Deserialize;

    /// An entry of a node's list AS A TEST'S NODE PACKS IT: the account's
    /// number, then the 32 bytes of the hash of the code it holds. Only the
    /// tests pack a list (the terminal reads one), and what the packer
    /// writes for these is held to the file of cases
    /// (`what_the_tests_pack_for_a_list_is_what_the_vector_file_has`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack)]
    #[psio(definition_will_not_change)]
    #[allow(non_snake_case)]
    pub(crate) struct Listed {
        pub(crate) account: AccountNumber,
        pub(crate) codeHash: Checksum256,
    }

    /// An entry: `account` holds the code whose hash is `hash` (64 hex
    /// digits).
    pub(crate) fn holds(account: AccountNumber, hash: &str) -> Listed {
        Listed {
            account,
            codeHash: unhex(hash).try_into().unwrap(),
        }
    }

    /// The body of a node's answer that lists these entries.
    pub(crate) fn packed(entries: &[Listed]) -> Vec<u8> {
        psio::to_pssz(&entries.to_vec())
    }

    /// The list a node gave, of these entries.
    pub(crate) fn table(entries: &[Listed]) -> Checkers {
        Checkers::of_bytes(&packed(entries)).unwrap()
    }

    /// The hashes of the code the default checker accounts hold on the
    /// tests' network ([`the_standard_checkers`]): the three the file of
    /// cases lists for them ([`THE_DEFAULT_CHECKERS`]).
    pub(crate) const K1_HOLDS: &str =
        "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476";
    pub(crate) const R1_HOLDS: &str =
        "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";
    pub(crate) const P384_HOLDS: &str =
        "191c49b64864b6bae37c2a7fbb0251431b9f430d6b729697ef690b036898e7ad";

    /// The tests' network: the default checker account of each key type,
    /// each holding code.
    pub(crate) fn the_standard_checkers() -> [Listed; 3] {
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
    pub(crate) fn checkers_answer(entries: &[Listed]) -> (&'static str, String, Vec<u8>) {
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n".to_string(),
            packed(entries),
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

    // The file has ONE maker, which is not this terminal: nothing here
    // writes it. What is read of it: its cases.

    #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
    struct Vector {
        cases: Vec<Case>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
    #[allow(non_snake_case)]
    struct Entry {
        /// The account's number, as a decimal string.
        account: String,
        /// 64 hex digits.
        codeHash: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
    struct Case {
        name: String,
        /// The whole answer, lower-case hex.
        packed: String,
        outcome: String,
        /// Of an accepted case: what the answer says, in its order.
        #[serde(default)]
        entries: Option<Vec<Entry>>,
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

    fn path() -> String {
        format!(
            "{}/../../doc/consensus/vectors/checkers.json",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    /// The vector as the FILE has it.
    fn file() -> Vector {
        let path = path();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// The file's cases, by name, in the file's order.
    const THE_CASES: [&str; 12] = [
        "the empty list",
        "one entry",
        THE_DEFAULT_CHECKERS,
        "an account the reader does not know among them (verify-new)",
        "two accounts holding the same hash (verify-r1 and verify-br1)",
        "a hash whose first eight bytes are zero (made up): it names code as any other does",
        "one byte short",
        "one byte more",
        "8 bytes more (an account and no hash)",
        "a hash of 32 zero bytes",
        "the same account twice",
        "the same account twice, with another hash",
    ];

    /// The case whose list is the tests' network
    /// ([`the_standard_checkers`]).
    const THE_DEFAULT_CHECKERS: &str =
        "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";

    /// An outcome in the vector's terms: `accepted` with the entries, as
    /// the file writes them, or `refused` with none.
    type Outcome = (String, Option<Vec<Entry>>);

    /// EVERY CASE OF THE FILE, BY ITS NAME, IS TO A SIGNING WHAT THE FILE
    /// SAYS IT IS: accepted, with the file's entries in the file's order
    /// and every hash whole (the one whose first eight bytes are zero
    /// among them: it names code as any other does); or refused, and then
    /// there is no list. Each is read as a signing reads a reply's body
    /// ([`of_reply`]). The names are written out, so a case the file gains
    /// is not passed over. THE FAULT: a body the reader refuses taken for
    /// the empty list (a network whose node answered what cannot be read
    /// is then said to have no checker for the key's type).
    #[test]
    fn every_case_of_the_vector_file_is_to_a_signing_what_the_file_says() {
        let cases = file().cases;
        let named: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        let read: Vec<Outcome> = cases
            .iter()
            .map(|case| match of_reply(Ok(&unhex(&case.packed))) {
                Ok(list) => (
                    "accepted".to_string(),
                    Some(
                        list.entries()
                            .iter()
                            .map(|entry| Entry {
                                account: entry.account.value.to_string(),
                                codeHash: hex(&entry.code_hash[..]),
                            })
                            .collect(),
                    ),
                ),
                Err(_) => ("refused".to_string(), None),
            })
            .collect();
        let said: Vec<Outcome> = cases
            .iter()
            .map(|case| (case.outcome.clone(), case.entries.clone()))
            .collect();
        assert_eq!((named, read), (THE_CASES.to_vec(), said));
    }

    /// WHAT THE TESTS PACK FOR A LIST IS WHAT A NODE ANSWERS: for every
    /// accepted case of the file, the entries the file says, packed by the
    /// tests' packer ([`packed`]), are the file's bytes; and the tests'
    /// network is the list of the file's case of that name. So the lists
    /// the tests' nodes play are in a node's form. THE FAULT (of the tests'
    /// own making of a list): the hash packed before the account; a hash
    /// of the tests' network that is not the file's.
    #[test]
    fn what_the_tests_pack_for_a_list_is_what_the_vector_file_has() {
        let accepted: Vec<Case> = file()
            .cases
            .into_iter()
            .filter(|case| case.outcome == "accepted")
            .collect();
        let made: Vec<String> = accepted
            .iter()
            .map(|case| {
                let entries: Vec<Listed> = case
                    .entries
                    .iter()
                    .flatten()
                    .map(|entry| {
                        holds(
                            AccountNumber::new(entry.account.parse().unwrap()),
                            &entry.codeHash,
                        )
                    })
                    .collect();
                hex(&packed(&entries))
            })
            .collect();
        let written: Vec<String> = accepted.iter().map(|case| case.packed.clone()).collect();
        let the_tests_network = accepted
            .iter()
            .find(|case| case.name == THE_DEFAULT_CHECKERS)
            .map(|case| case.packed.clone());
        assert_eq!(
            (made.len(), made, the_tests_network),
            (6, written, Some(hex(&packed(&the_standard_checkers()))))
        );
    }

    /// Each way of getting no table has its own sentence.
    fn said(status: u16, content_type: Option<&str>, body: &[u8]) -> String {
        let reply = list_of_reply(status, content_type, body);
        match of_reply(reply.as_ref().copied()) {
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
        let list = packed(&the_standard_checkers());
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
        let list = packed(&the_standard_checkers());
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
        let list = packed(&the_standard_checkers());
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
        let list = packed(&the_standard_checkers());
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
        let list = packed(&the_standard_checkers());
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

    /// THE FAULT: a body that is not said to be bytes read anyway (a page
    /// of text of 40 characters would be "a list" of one checker).
    #[test]
    fn a_reply_that_is_not_bytes_gives_no_table() {
        assert_eq!(
            [
                said(
                    200,
                    Some("text/html"),
                    b"<html>sign in</html>....................",
                ),
                said(200, None, b""),
            ],
            [
                "the node's /common/checkers does not give the network's key checkers (its reply is text/html, not application/octet-stream)",
                "the node's /common/checkers does not give the network's key checkers (its reply is of no stated type, not application/octet-stream)",
            ]
        );
    }

    /// A LIST THE READER REFUSES IS SAID TO A SIGNING IN THE READER'S OWN
    /// WORDS, after the words that say there is none: bytes that are no
    /// whole number of entries, a hash of 32 zero bytes, an account listed
    /// twice. And the empty list is a list, of no checkers. THE FAULT: why
    /// the list was refused left out (the person is told that the node
    /// gave none, and not what is wrong with what it gave).
    #[test]
    fn a_list_the_reader_refuses_is_said_in_the_readers_words() {
        let r1 = holds(VERIFY_R1, K1_HOLDS);
        let zero = Listed {
            account: VERIFY_K1,
            codeHash: [0; 32].into(),
        };
        assert_eq!(
            [
                said(200, BYTES, &packed(&[r1])[..39]),
                said(200, BYTES, &packed(&[r1, zero])),
                said(200, BYTES, &packed(&[r1, holds(VERIFY_R1, R1_HOLDS)])),
                said(200, BYTES, b""),
            ],
            [
                "the node's /common/checkers does not give the network's key checkers (its 39 bytes are no whole number of 40-byte entries)",
                "the node's /common/checkers does not give the network's key checkers (the hash it gives `verify-k1` is 32 zero bytes, which name no code)",
                "the node's /common/checkers does not give the network's key checkers (it lists `verify-r1` twice)",
                "0 checkers",
            ]
        );
    }
}
