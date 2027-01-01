//! The owning app shows a stored action: the asking plugin's `show`, the
//! owning plugin's `shown`, the bounds of a show, and the view contract's
//! `Show`.
//!
//! The packed forms are held to ONE FILE that every side reads
//! (`tests/data/packed-show.json`): the broker's tests and the hosts' read
//! the same bytes, the same bounds and the same words of refusal. In the
//! file every number is decimal digits in a string, every byte string is
//! lower-case hex, and the `...Text` members are for a person reading it:
//! no reader decides anything by them.
//!
//! THE FILE IS COMPARED BEFORE IT IS WRITTEN (`data_file::held_to`): with
//! `UPDATE_VECTORS` set a file that differs is written and the run that
//! wrote it fails all the same; and the tests that read the file run
//! beside it and may read it half written. Run the tests once more without
//! the variable.

use pcp::envelope::{Envelope, ERROR, HOST, OK};
use pcp::host::{
    self as broker, show_too_long, stored_out_of_bounds, Stored, StoredPsszAccessors, MAX_SHOWN,
    MAX_SHOWN_BYTES,
};
use pcp::rt::testing as host;
use pcp::term::view;
use pcp::{account, interface, method, AccountNumber, MethodNumber, Result};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

mod data_file;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "{text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

// ---------------------------------------------------------------------
// The cases the file holds

/// A method whose name is too long to be coded exactly: its number is a
/// hash, with the high bit set (above what a JavaScript number holds).
const HASHED_METHOD: MethodNumber = method!("someVeryLongMethodNameThatHashes");
/// An account whose name is too long to be coded exactly.
const HASHED_ACCOUNT: AccountNumber = account!("abcdefghijklmnopqrstuvwx");

fn stored_of(
    service: AccountNumber,
    method: MethodNumber,
    data: &[u8],
    sender: AccountNumber,
) -> Stored {
    Stored {
        service,
        method,
        data: data.to_vec(),
        sender,
    }
}

fn stored() -> Vec<(&'static str, Stored)> {
    let tokens = account!("tokens");
    let alice = account!("alice");
    vec![
        (
            "transfer",
            stored_of(tokens, method!("transfer"), &[0, 7, 0], alice),
        ),
        (
            "set-code",
            stored_of(
                account!("setcode"),
                method!("setCode"),
                &[0, 0, 0, 0, 255, 0, 0, 0, 0, 1, 0],
                tokens,
            ),
        ),
        (
            "no-arguments",
            stored_of(account!("accounts"), method!("init"), &[], account!("bob")),
        ),
        (
            "numbered-service-hashed-method-hashed-sender",
            stored_of(account!("relay+255"), HASHED_METHOD, &[9], HASHED_ACCOUNT),
        ),
        (
            "service-zero",
            stored_of(AccountNumber::new(0), method!("transfer"), &[1], alice),
        ),
        (
            "method-zero",
            stored_of(tokens, MethodNumber::new(0), &[1], alice),
        ),
        (
            "sender-zero",
            stored_of(tokens, method!("transfer"), &[1], AccountNumber::new(0)),
        ),
    ]
}

/// The lists a show is made with, by the names above, and what
/// `stored_out_of_bounds` says of each (`None`: within the bounds).
fn shows() -> Vec<(&'static str, Vec<&'static str>, Option<&'static str>)> {
    let many = |count: usize| -> Vec<&'static str> {
        ["transfer", "set-code", "no-arguments"]
            .into_iter()
            .cycle()
            .take(count)
            .collect()
    };
    vec![
        ("none", vec![], None),
        ("one", vec!["transfer"], None),
        (
            "three",
            vec![
                "transfer",
                "set-code",
                "numbered-service-hashed-method-hashed-sender",
            ],
            None,
        ),
        ("sixteen", many(16), None),
        (
            "seventeen",
            many(17),
            Some("a show holds at most 16 stored actions"),
        ),
        (
            "service-zero-last",
            vec!["transfer", "service-zero"],
            Some("a stored action's service is an account's number: 0 is no account's"),
        ),
        (
            "method-zero",
            vec!["method-zero"],
            Some("a stored action's method is a method's number: 0 is no method's"),
        ),
        (
            "sender-zero-first",
            vec!["sender-zero", "transfer"],
            Some("a stored action's sender is an account's number: 0 is no account's"),
        ),
    ]
}

const TOO_LONG: &str = "the stored actions of one show are at most 8 MiB packed";

/// What a show's body is longer than the arguments in it: the 8 bytes of
/// the call's own record and, for each action, its 4-byte place in the
/// list and the 32 bytes it packs to without its arguments.
fn around(count: usize) -> usize {
    8 + count * (4 + 32)
}

/// SHOWS TOO LONG TO WRITE OUT, given by lengths: each action is the
/// stored action `set-code` with arguments of that many bytes, every one
/// of them 0. With each, how long the call's body is and what
/// `stored_out_of_bounds` says of the list.
fn by_length() -> Vec<(&'static str, Vec<usize>, Option<&'static str>)> {
    let one = MAX_SHOWN_BYTES - around(1);
    let each = (MAX_SHOWN_BYTES - around(MAX_SHOWN)) / MAX_SHOWN;
    let mut sixteen = vec![each; MAX_SHOWN];
    sixteen[0] += MAX_SHOWN_BYTES - around(MAX_SHOWN) - each * MAX_SHOWN;
    let mut sixteen_over = sixteen.clone();
    sixteen_over[MAX_SHOWN - 1] += 1;
    vec![
        ("one-at-the-most", vec![one], None),
        ("one-a-byte-over", vec![one + 1], Some(TOO_LONG)),
        ("sixteen-at-the-most", sixteen, None),
        ("sixteen-a-byte-over", sixteen_over, Some(TOO_LONG)),
    ]
}

/// The list a case of `by_length` stands for.
fn of_lengths(lengths: &[usize]) -> Vec<Stored> {
    lengths
        .iter()
        .map(|length| Stored {
            data: vec![0; *length],
            ..named("set-code")
        })
        .collect()
}

/// The sizes the view contract's `show` is told, as (name, cols, rows).
fn regions() -> Vec<(&'static str, u16, u16)> {
    vec![("eighty-by-twenty-four", 80, 24), ("one-by-one", 1, 1)]
}

fn named(name: &str) -> Stored {
    stored()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("a named stored action")
        .1
}

fn list(names: &[&str]) -> Vec<Stored> {
    names.iter().map(|name| named(name)).collect()
}

fn show_body(stored: Vec<Stored>) -> Vec<u8> {
    psio::to_pssz(&broker::api::args::show { stored })
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn or_null(text: Option<&str>) -> String {
    text.map_or("null".to_string(), quoted)
}

const ABOUT: &str = "The packed forms of the owning app showing a stored action (psibase_client_plugin::host::Stored, show, shown; term::view::Show). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person reading this file and decides nothing. bounds: the most stored actions one show holds, and the most bytes the BODY of the call show is, packed (what crosses; not the arguments alone, and no smaller bound on one action). stored: one Stored each, as shown answers it (packed). shows: a list of them, by their names above, as the call show carries it (body: the call's whole body), and refused: null where the list is within a show's bounds, else the fixed words of stored_out_of_bounds, which refuse the whole show. byLength: shows too long to write out. Each of a case's actions is the stored action named by like with arguments of the length given in dataLengths, every byte of them 0; bodyLength is how long the call's body then is, and refused is as in shows. shownBody: the body of the call shown, which takes nothing. view: the body of the view contract's show, which tells the size of the region. WRITTEN BY rust/psibase_client_plugin/tests/show.rs (UPDATE_VECTORS=1), which holds this file to its own cases; for the broker's tests and the hosts' to read.";

/// The whole file, as this crate's cases make it.
fn file() -> String {
    let mut out = String::from("{\n");
    out += &format!(" \"about\": {},\n", quoted(ABOUT));
    out += &format!(
        " \"bounds\": {{\"maxShown\": {}, \"maxShownBytes\": {}}},\n",
        quoted(&MAX_SHOWN.to_string()),
        quoted(&MAX_SHOWN_BYTES.to_string())
    );
    out += " \"stored\": [\n";
    let rows: Vec<String> = stored()
        .iter()
        .map(|(name, stored)| {
            format!(
                "  {{\"name\": {}, \"service\": {}, \"serviceText\": {}, \"method\": {}, \"methodText\": {}, \"data\": {}, \"sender\": {}, \"senderText\": {}, \"packed\": {}}}",
                quoted(name),
                quoted(&stored.service.value.to_string()),
                quoted(&stored.service.text()),
                quoted(&stored.method.value.to_string()),
                quoted(&stored.method.to_string()),
                quoted(&hex(&stored.data)),
                quoted(&stored.sender.value.to_string()),
                quoted(&stored.sender.text()),
                quoted(&hex(&psio::to_pssz(stored)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"shows\": [\n";
    let rows: Vec<String> = shows()
        .iter()
        .map(|(name, names, refused)| {
            let each: Vec<String> = names.iter().map(|n| quoted(n)).collect();
            format!(
                "  {{\"name\": {}, \"stored\": [{}], \"body\": {}, \"refused\": {}}}",
                quoted(name),
                each.join(", "),
                quoted(&hex(&show_body(list(names)))),
                or_null(*refused)
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"byLength\": [\n";
    let rows: Vec<String> = by_length()
        .iter()
        .map(|(name, lengths, refused)| {
            let each: Vec<String> = lengths.iter().map(|n| quoted(&n.to_string())).collect();
            format!(
                "  {{\"name\": {}, \"like\": \"set-code\", \"dataLengths\": [{}], \"bodyLength\": {}, \"refused\": {}}}",
                quoted(name),
                each.join(", "),
                quoted(&show_body(of_lengths(lengths)).len().to_string()),
                or_null(*refused)
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n";
    out += &format!(
        " \"shownBody\": {},\n",
        quoted(&hex(&psio::to_pssz(&broker::api::args::shown {})))
    );
    out += " \"view\": [\n";
    let rows: Vec<String> = regions()
        .iter()
        .map(|(name, cols, rows)| {
            format!(
                "  {{\"name\": {}, \"cols\": {}, \"rows\": {}, \"body\": {}}}",
                quoted(name),
                quoted(&cols.to_string()),
                quoted(&rows.to_string()),
                quoted(&hex(&psio::to_pssz(&view::show::args::show {
                    cols: *cols,
                    rows: *rows
                })))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ]\n}\n";
    out
}

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/packed-show.json");

/// THE FILE IS WHAT THIS CRATE PACKS, AND WHAT IT REFUSES: a change to a
/// member of `Stored`, to the order of the members, to a bound or to a
/// refusal's words changes the file's text and fails here until the file
/// is written again on purpose; every other side's test then reads the
/// new bytes.
#[test]
fn the_vectors_every_side_reads_are_these_bytes() {
    let now = file();
    data_file::held_to(PATH, &now);
}

/// THE FAULT THIS CATCHES: a data file written first and then compared with
/// what was just written, which cannot fail: a run with `UPDATE_VECTORS`
/// set then says "right" of whatever the code makes.
#[test]
fn a_data_file_is_compared_before_it_is_written_and_a_run_that_wrote_does_not_pass() {
    let path = concat!(env!("CARGO_TARGET_TMPDIR"), "/a-data-file-held.txt");
    std::fs::write(path, "as it was\n").unwrap();
    // The same text: it passes, and with leave to write nothing is written.
    assert_eq!(data_file::held(path, "as it was\n", false), Ok(()));
    assert_eq!(data_file::held(path, "as it was\n", true), Ok(()));
    // Another text and no leave: it fails, and the file stays.
    let why = data_file::held(path, "as it is now\n", false).expect_err("it differs");
    assert!(why.contains("UPDATE_VECTORS=1"), "{why}");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "as it was\n");
    // Another text, with leave: the file is written AND the run fails.
    let why = data_file::held(path, "as it is now\n", true).expect_err("it wrote");
    assert!(why.contains("was written again"), "{why}");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "as it is now\n");
    // The next run, which writes nothing, is the one that passes.
    assert_eq!(data_file::held(path, "as it is now\n", true), Ok(()));
    // No file: it fails, and without leave none is made.
    std::fs::remove_file(path).unwrap();
    assert!(data_file::held(path, "as it is now\n", false).is_err());
    assert!(!std::path::Path::new(path).exists());
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct BoundsRow {
    max_shown: String,
    max_shown_bytes: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct StoredRow {
    name: String,
    service: String,
    method: String,
    data: String,
    sender: String,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct ShowRow {
    name: String,
    stored: Vec<String>,
    body: String,
    refused: Option<String>,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct LengthRow {
    name: String,
    like: String,
    data_lengths: Vec<String>,
    body_length: String,
    refused: Option<String>,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct RegionRow {
    name: String,
    cols: String,
    rows: String,
    body: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct Vectors {
    bounds: BoundsRow,
    stored: Vec<StoredRow>,
    shows: Vec<ShowRow>,
    by_length: Vec<LengthRow>,
    shown_body: String,
    view: Vec<RegionRow>,
}

fn vectors() -> Vectors {
    psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap()
}

fn number(digits: &str) -> u64 {
    digits.parse().expect("decimal digits")
}

fn stored_from(row: &StoredRow) -> Stored {
    Stored {
        service: AccountNumber::new(number(&row.service)),
        method: MethodNumber::new(number(&row.method)),
        data: unhex(&row.data),
        sender: AccountNumber::new(number(&row.sender)),
    }
}

/// The body the file gives the show called `name`.
fn file_body(name: &str) -> Vec<u8> {
    let vectors = vectors();
    let row = vectors
        .shows
        .iter()
        .find(|row| row.name == name)
        .expect("a named show");
    unhex(&row.body)
}

/// The bytes the file gives the stored action called `name`.
fn file_packed(name: &str) -> Vec<u8> {
    let vectors = vectors();
    let row = vectors
        .stored
        .iter()
        .find(|row| row.name == name)
        .expect("a named stored action");
    unhex(&row.packed)
}

/// THE OTHER WAY ROUND, as a side that is handed the file does it: each
/// case's bytes unpack to the members the file states, each show's body
/// unpacks to the list it names, and the one function says of each list
/// what the file says. A member written to the file under another's name,
/// or a refusal the function does not make, fails here though the bytes
/// are the crate's own.
#[test]
fn each_cases_bytes_read_as_the_members_and_the_refusal_the_file_states() {
    let vectors = vectors();
    assert_eq!(number(&vectors.bounds.max_shown), MAX_SHOWN as u64);
    assert_eq!(
        number(&vectors.bounds.max_shown_bytes),
        MAX_SHOWN_BYTES as u64
    );
    assert_eq!(vectors.stored.len(), stored().len());
    for row in &vectors.stored {
        let stated = stored_from(row);
        let read: Stored = psio::from_pssz(&unhex(&row.packed)).expect(&row.name);
        assert_eq!(read, stated, "{}", row.name);
        assert_eq!(hex(&psio::to_pssz(&stated)), row.packed, "{}", row.name);
    }
    assert_eq!(vectors.shows.len(), shows().len());
    for row in &vectors.shows {
        let stated: Vec<Stored> = row
            .stored
            .iter()
            .map(|name| {
                stored_from(
                    vectors
                        .stored
                        .iter()
                        .find(|s| &s.name == name)
                        .expect("a named stored action"),
                )
            })
            .collect();
        let read: broker::api::args::show = psio::from_pssz(&unhex(&row.body)).expect(&row.name);
        assert_eq!(read.stored, stated, "{}", row.name);
        assert_eq!(
            stored_out_of_bounds(&stated),
            row.refused.as_deref(),
            "{}",
            row.name
        );
    }
    // The shows given by lengths: made as the file says, each packs to the
    // length the file states and is refused, or not, as it states.
    assert_eq!(vectors.by_length.len(), by_length().len());
    for row in &vectors.by_length {
        let like = stored_from(
            vectors
                .stored
                .iter()
                .find(|s| s.name == row.like)
                .expect("a named stored action"),
        );
        let stated: Vec<Stored> = row
            .data_lengths
            .iter()
            .map(|length| Stored {
                data: vec![0; number(length) as usize],
                ..like.clone()
            })
            .collect();
        assert_eq!(
            stored_out_of_bounds(&stated),
            row.refused.as_deref(),
            "{}",
            row.name
        );
        let packed = show_body(stated).len();
        assert_eq!(packed as u64, number(&row.body_length), "{}", row.name);
        assert_eq!(
            show_too_long(packed),
            row.refused.as_deref(),
            "{}",
            row.name
        );
    }
    // `shown` takes nothing: its body is the record of no members.
    psio::from_pssz::<broker::api::args::shown>(&unhex(&vectors.shown_body)).unwrap();
    for row in &vectors.view {
        let read: view::show::args::show = psio::from_pssz(&unhex(&row.body)).expect(&row.name);
        assert_eq!(
            (read.cols as u64, read.rows as u64),
            (number(&row.cols), number(&row.rows)),
            "{}",
            row.name
        );
    }
}

// ---------------------------------------------------------------------
// The bounds, each at its edge

fn plain(data: Vec<u8>) -> Stored {
    Stored {
        service: account!("setcode"),
        method: method!("setCode"),
        data,
        sender: account!("alice"),
    }
}

/// THE FAULT THIS CATCHES: a seventeenth action taken; and a show that
/// holds only sixteen refused.
#[test]
fn a_show_holds_sixteen_stored_actions_and_not_seventeen() {
    assert_eq!(MAX_SHOWN, 16);
    let mut many = vec![plain(vec![1]); 16];
    assert_eq!(stored_out_of_bounds(&many), None);
    many.push(plain(vec![1]));
    let said = stored_out_of_bounds(&many).expect("one too many");
    assert_eq!(said, "a show holds at most 16 stored actions");
    // The words say the constant's figure.
    assert!(said.contains(&format!("at most {MAX_SHOWN} stored")));
    // A show of nothing is a show (it takes away what was shown).
    assert_eq!(stored_out_of_bounds(&[]), None);
}

/// THE FAULT THIS CATCHES: a cap on one item below the list's own (a
/// stored `setCode` could then not be shown at all: the 64 KiB cap this
/// replaced); a show whose BODY is one byte over the bound taken; and the
/// bound held against the arguments alone, which lets a body of 8 MiB and
/// some hundreds of bytes cross.
#[test]
fn the_body_of_a_show_may_be_eight_mebibytes_packed_and_not_a_byte_more() {
    assert_eq!(MAX_SHOWN_BYTES, 8 * 1024 * 1024);
    // The words say the constant's figure.
    assert!(TOO_LONG.contains(&format!("at most {} MiB packed", MAX_SHOWN_BYTES >> 20)));
    // One byte over the cap that is gone, and far over it: within.
    assert_eq!(
        stored_out_of_bounds(&[plain(vec![0; (64 << 10) + 1])]),
        None
    );

    // ONE ACTION whose body is exactly the most: within. The body is
    // PACKED here, so that the length is psio's and not a sum of this
    // test's.
    let mut alone = vec![plain(vec![0; MAX_SHOWN_BYTES - around(1)])];
    assert_eq!(show_body(alone.clone()).len(), MAX_SHOWN_BYTES);
    assert_eq!(stored_out_of_bounds(&alone), None);
    // One byte more: refused.
    alone[0].data.push(0);
    assert_eq!(show_body(alone.clone()).len(), MAX_SHOWN_BYTES + 1);
    assert_eq!(stored_out_of_bounds(&alone), Some(TOO_LONG));
    // Arguments of exactly 8 MiB are a body over it: the bound is not of
    // the arguments.
    assert_eq!(
        stored_out_of_bounds(&[plain(vec![0; MAX_SHOWN_BYTES])]),
        Some(TOO_LONG)
    );

    // SIXTEEN that fill the body exactly are within, and one byte more in
    // the last of them is refused: each action's place and its three
    // numbers are counted, sixteen times.
    let (_, lengths, _) = &by_length()[2];
    let mut shared = of_lengths(lengths);
    assert_eq!(shared.len(), MAX_SHOWN);
    assert_eq!(show_body(shared.clone()).len(), MAX_SHOWN_BYTES);
    assert_eq!(stored_out_of_bounds(&shared), None);
    shared[MAX_SHOWN - 1].data.push(0);
    assert_eq!(stored_out_of_bounds(&shared), Some(TOO_LONG));

    // The same words for a host that looks at the length of what came.
    assert_eq!(show_too_long(MAX_SHOWN_BYTES), None);
    assert_eq!(show_too_long(MAX_SHOWN_BYTES + 1), Some(TOO_LONG));
    assert_eq!(show_too_long(usize::MAX), Some(TOO_LONG));
}

/// THE FAULT THIS CATCHES: an action of no service, of no method or sent
/// as nobody handed on to an app to show; and the least number there is
/// (1) refused with it.
#[test]
fn a_stored_action_names_a_service_a_method_and_a_sender_that_are_not_zero() {
    let least = Stored {
        service: AccountNumber::new(1),
        method: MethodNumber::new(1),
        data: Vec::new(),
        sender: AccountNumber::new(1),
    };
    assert_eq!(stored_out_of_bounds(&[least.clone()]), None);
    let no_service = Stored {
        service: AccountNumber::new(0),
        ..least.clone()
    };
    let no_method = Stored {
        method: MethodNumber::new(0),
        ..least.clone()
    };
    let no_sender = Stored {
        sender: AccountNumber::new(0),
        ..least.clone()
    };
    for (bad, words) in [
        (
            no_service,
            "a stored action's service is an account's number: 0 is no account's",
        ),
        (
            no_method,
            "a stored action's method is a method's number: 0 is no method's",
        ),
        (
            no_sender,
            "a stored action's sender is an account's number: 0 is no account's",
        ),
    ] {
        assert_eq!(stored_out_of_bounds(&[bad.clone()]), Some(words));
        // Wherever it stands in the list: the last of sixteen is looked at.
        let mut last = vec![least.clone(); 15];
        last.push(bad);
        assert_eq!(stored_out_of_bounds(&last), Some(words));
    }
}

// ---------------------------------------------------------------------
// The two calls, against the played host

/// What the owning app's plugin answers its own page: a record of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Described {
    pub sender: AccountNumber,
    pub method: MethodNumber,
    pub bytes: u32,
}

interface! {
    pub trait Api = "test" {
        /// The asking app's page: show these under me.
        fn list(stored: Vec<Stored>);
        /// The owning app's page: what am I to show?
        fn show_stored() -> Described;
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn list(&self, stored: Vec<Stored>) -> Result<()> {
        broker::show(stored).await
    }
    async fn show_stored(&self) -> Result<Described> {
        let stored = broker::shown().await?;
        Ok(Described {
            sender: stored.sender,
            method: stored.method,
            bytes: stored.data.len() as u32,
        })
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

fn start() {
    host::reset();
    host::login(__dispatcher, "alice", "test", "c0ffee");
    assert!(host::sent().is_empty());
}

fn one(sent: Vec<Envelope>) -> Envelope {
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

/// THE FAULT THIS CATCHES: a show that reaches the host as anything but
/// the list the plugin handed (an app named beside it, an action dropped
/// or reordered), and a host's refusal that the asking plugin never hears.
#[test]
fn a_show_goes_to_the_host_as_the_list_and_nothing_else() {
    start();
    let names = [
        "transfer",
        "set-code",
        "numbered-service-hashed-method-hashed-sender",
    ];
    host::request(
        __dispatcher,
        "test/view",
        1,
        "list",
        psio::to_pssz(&(list(&names),)),
    );
    let asked = one(host::sent());
    assert_eq!((asked.to.as_str(), asked.method.as_str()), (HOST, "show"));
    // The body, whole, is the file's: the list, and no app's name.
    assert_eq!(hex(&asked.body), hex(&file_body("three")));
    assert_eq!(asked.lends, None);

    // Taken: the plugin's own caller is answered, with nothing.
    host::reply(__dispatcher, asked.request, OK, Vec::new());
    let reply = one(host::sent());
    assert_eq!(
        (reply.to.as_str(), reply.method.as_str()),
        ("test/view", OK)
    );

    // Refused by the host in its words: they are the caller's failure.
    host::request(
        __dispatcher,
        "test/view",
        2,
        "list",
        psio::to_pssz(&(list(&["transfer"]),)),
    );
    let asked = one(host::sent());
    assert_eq!(hex(&asked.body), hex(&file_body("one")));
    host::reply(
        __dispatcher,
        asked.request,
        ERROR,
        psio::to_pssz(&"a show holds at most 16 stored actions".to_string()),
    );
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "a show holds at most 16 stored actions"
    );
}

/// THE FAULT THIS CATCHES: a show outside its bounds packed and sent, for
/// the host to refuse or not: seventeen actions, an action that is
/// nobody's, a body a byte too long. The plugin's caller has the rule's
/// words and THE HOST IS ASKED NOTHING.
#[test]
fn a_show_outside_its_bounds_fails_before_anything_is_sent() {
    start();
    let mut request = 0;
    let mut ask = |stored: Vec<Stored>| {
        request += 1;
        host::request(
            __dispatcher,
            "test/view",
            request,
            "list",
            psio::to_pssz(&(stored,)),
        );
        one(host::sent())
    };
    let mut refused = 0;
    for (name, names, words) in shows() {
        let sent = ask(list(&names));
        match words {
            // Within the bounds: the host is asked, with the file's body.
            None => {
                assert_eq!(
                    (sent.to.as_str(), sent.method.as_str()),
                    (HOST, "show"),
                    "{name}"
                );
                assert_eq!(hex(&sent.body), hex(&file_body(name)), "{name}");
            }
            // Outside them: the one message is the refusal to the caller.
            Some(words) => {
                assert_eq!(
                    (sent.to.as_str(), sent.method.as_str()),
                    ("test/view", ERROR),
                    "{name}: nothing goes to the host"
                );
                assert_eq!(psio::from_pssz::<String>(&sent.body).unwrap(), words);
                refused += 1;
            }
        }
    }
    assert_eq!(refused, 4, "seventeen, and a 0 in each of the three places");

    // The body's length, at its edge: exactly the most is sent, whole, and
    // one byte more is not.
    for (name, lengths, words) in by_length() {
        let sent = ask(of_lengths(&lengths));
        match words {
            None => {
                assert_eq!(sent.method, "show", "{name}");
                assert_eq!(sent.body.len(), MAX_SHOWN_BYTES, "{name}");
            }
            Some(words) => {
                assert_eq!(
                    (sent.to.as_str(), sent.method.as_str()),
                    ("test/view", ERROR),
                    "{name}: nothing goes to the host"
                );
                assert_eq!(psio::from_pssz::<String>(&sent.body).unwrap(), words);
            }
        }
    }
}

/// The digits of a line of hex with the spaces that set its parts apart
/// taken out.
fn digits(spaced: &str) -> String {
    spaced.split_whitespace().collect()
}

/// A show of nothing: the call's own record (4 bytes of fixed part, which
/// say where the list is) and a list with nothing in it.
const SHOW_NONE: &str = "04000000 04000000";
/// A show of one: the call's record, the one action's place in the list,
/// and the stored action `transfer` as it packs alone (its 28 bytes of
/// fixed part: the service, the method, where the arguments are, the
/// sender; then the three bytes of arguments).
const SHOW_ONE: &str = "04000000 04000000 04000000 \
     1c000000 00000000f46aa61f 000000000000e077 1c000000 00000000008f1709 000700";
/// `shown` takes nothing: a record of no members is the one byte that
/// says its fixed part is empty.
const SHOWN_BODY: &str = "00";

/// THE FAULT THIS CATCHES: the bodies of the two calls held only to a file
/// this same code wrote. These three are WRITTEN OUT BY HAND from how a
/// record packs (the head of `contract_shapes.rs`), and the code and the
/// file are held to them.
#[test]
fn the_bodies_of_show_and_shown_are_these_bytes() {
    assert_eq!(hex(&show_body(Vec::new())), digits(SHOW_NONE));
    assert_eq!(hex(&file_body("none")), digits(SHOW_NONE));
    assert_eq!(hex(&show_body(list(&["transfer"]))), digits(SHOW_ONE));
    assert_eq!(hex(&file_body("one")), digits(SHOW_ONE));
    assert_eq!(
        hex(&psio::to_pssz(&broker::api::args::shown {})),
        digits(SHOWN_BODY)
    );
    assert_eq!(vectors().shown_body, digits(SHOWN_BODY));
    // And what the bodies say, read back: no action, and the one.
    let none: broker::api::args::show = psio::from_pssz(&unhex(&digits(SHOW_NONE))).unwrap();
    assert!(none.stored.is_empty());
    let one: broker::api::args::show = psio::from_pssz(&unhex(&digits(SHOW_ONE))).unwrap();
    assert_eq!(one.stored, [named("transfer")]);
}

/// THE FAULT THIS CATCHES: a stored action that can no longer be read in
/// place, so that a host has to copy a show's arguments (megabytes of
/// them) before it can count the actions or look at one's numbers.
#[test]
fn a_show_is_counted_and_its_actions_numbers_read_on_the_bytes_that_came() {
    let body = file_body("three");
    let args = psio::PsszView::<(Vec<Stored>,)>::new(&body).unwrap();
    let shown = args.field::<0>();
    assert_eq!(shown.len(), 3);
    let expected = list(&[
        "transfer",
        "set-code",
        "numbered-service-hashed-method-hashed-sender",
    ]);
    let within = body.as_ptr_range();
    for (at, stored) in expected.iter().enumerate() {
        let read = shown.get(at);
        assert_eq!(read.service().bytes(), stored.service.value.to_le_bytes());
        assert_eq!(read.method().bytes(), stored.method.value.to_le_bytes());
        assert_eq!(read.sender().bytes(), stored.sender.value.to_le_bytes());
        // The arguments are the body's own bytes, not a copy of them.
        let data = read.data().bytes();
        assert_eq!(data, stored.data);
        let place = data.as_ptr_range();
        assert!(within.start <= place.start && place.end <= within.end);
    }
    // Bytes that are no show are refused before anything is read: here
    // the last action's sender is cut short. (Cut by one byte less it is
    // a show still: the last action's arguments are then a byte shorter.)
    assert!(psio::PsszView::<(Vec<Stored>,)>::new(&body[..body.len() - 2]).is_err());
    assert!(psio::PsszView::<(Vec<Stored>,)>::new(&body[..body.len() - 1]).is_ok());
}

/// THE FAULT THIS CATCHES: the owning plugin naming what it wants to read
/// (a ticket, a place in a list: something to guess at), or reading the
/// answer as anything but the one stored action.
#[test]
fn the_owning_plugin_asks_for_what_it_is_to_show_by_naming_nothing() {
    start();
    host::request(
        __dispatcher,
        "test/view",
        1,
        pcp::host::SHOW_STORED,
        psio::to_pssz(&api::args::show_stored {}),
    );
    let asked = one(host::sent());
    assert_eq!((asked.to.as_str(), asked.method.as_str()), (HOST, "shown"));
    // Nothing is said: the body is the record of no members.
    assert_eq!(hex(&asked.body), vectors().shown_body);

    // The host answers the one stored action, as the file packs it.
    host::reply(__dispatcher, asked.request, OK, file_packed("set-code"));
    let reply = one(host::sent());
    assert_eq!(reply.method, OK);
    assert_eq!(
        psio::from_pssz::<Described>(&reply.body).unwrap(),
        Described {
            sender: account!("tokens"),
            method: method!("setCode"),
            bytes: 11,
        }
    );

    // Asked where nothing is being shown, the host refuses, and the
    // plugin's page has that as its failure.
    host::request(
        __dispatcher,
        "test/view",
        2,
        pcp::host::SHOW_STORED,
        psio::to_pssz(&api::args::show_stored {}),
    );
    let asked = one(host::sent());
    host::reply(
        __dispatcher,
        asked.request,
        ERROR,
        psio::to_pssz(&"nothing is being shown here".to_string()),
    );
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "nothing is being shown here"
    );
}

// ---------------------------------------------------------------------
// The view contract's `Show`

thread_local! {
    static REGION: RefCell<Vec<(u16, u16)>> = const { RefCell::new(Vec::new()) };
}

/// A view that shows, and one that does not: each is a module's dispatch.
mod views {
    use super::*;

    pub struct Shows;

    impl view::ShowHandler for Shows {
        async fn show(&self, cols: u16, rows: u16) -> Result<()> {
            REGION.with(|r| r.borrow_mut().push((cols, rows)));
            Ok(())
        }
    }

    impl view::ApiHandler for Shows {
        async fn resize(&self, _cols: u16, _rows: u16) -> Result<()> {
            Ok(())
        }
        async fn key(&self, _key: pcp::term::Key) -> Result<()> {
            Ok(())
        }
        async fn mouse(&self, _mouse: pcp::term::Mouse) -> Result<()> {
            Ok(())
        }
        async fn present(&self, _route: String, _request: String) -> Result<()> {
            Ok(())
        }
    }

    /// As the contract says a view that shows dispatches.
    pub fn shows(m: pcp::Incoming) -> pcp::LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move {
            match m.method.as_str() {
                "show" => view::show_dispatch(&Shows, &m.method, &m.body).await,
                _ => view::api_dispatch(&Shows, &m.method, &m.body).await,
            }
        })
    }

    /// A view written before `Show`, unchanged.
    pub fn does_not(m: pcp::Incoming) -> pcp::LocalFuture<Result<Vec<u8>>> {
        Box::pin(async move { view::api_dispatch(&Shows, &m.method, &m.body).await })
    }
}

/// THE FAULT THIS CATCHES: the size a view is told read with its two
/// numbers changed about (a region drawn sideways), and a view that was
/// never changed taken for one that shows (it must answer "no such
/// method", which is how the client knows to say so itself).
#[test]
fn a_view_is_told_the_size_to_show_in_and_one_that_does_not_show_says_so() {
    let vectors = vectors();
    let region = vectors
        .view
        .iter()
        .find(|row| row.name == "eighty-by-twenty-four")
        .unwrap();
    // One byte for how long the two numbers are together, then each
    // with its low byte first: 80 columns, 24 rows.
    assert_eq!(region.body, "0450001800");

    host::reset();
    host::login(views::shows, "alice", "test", "c0ffee");
    REGION.with(|r| r.borrow_mut().clear());
    host::request(views::shows, HOST, 1, "show", unhex(&region.body));
    assert_eq!(REGION.with(|r| r.borrow().clone()), [(80, 24)]);
    let reply = one(host::sent());
    assert_eq!((reply.to.as_str(), reply.method.as_str()), (HOST, OK));
    // The rest of the view contract is answered as before.
    host::request(
        views::shows,
        HOST,
        2,
        "resize",
        psio::to_pssz(&view::api::args::resize { cols: 3, rows: 4 }),
    );
    assert_eq!(one(host::sent()).method, OK);
    assert_eq!(REGION.with(|r| r.borrow().len()), 1);

    host::reset();
    host::login(views::does_not, "alice", "test", "c0ffee");
    host::request(views::does_not, HOST, 1, "show", unhex(&region.body));
    let reply = one(host::sent());
    assert_eq!(reply.method, ERROR);
    let words = psio::from_pssz::<String>(&reply.body).unwrap();
    assert!(
        pcp::Error::new(words.clone()).is_unknown_method(),
        "{words}"
    );
    assert_eq!(REGION.with(|r| r.borrow().len()), 1, "nothing was shown");
}
