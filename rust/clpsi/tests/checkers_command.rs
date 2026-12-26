//! `clpsi checkers`, shown on the real program: what it prints, what it
//! says where it prints nothing, and how it ends (gofractally/psibase#3275).
//!
//! The command reads the node's list of key checkers (`GET
//! /common/checkers`) and shows it to a person, or gives a script the id
//! one checker account holds now. Each run here is the program itself,
//! started with a home that does not exist, against a node of this test's
//! that answers every request with the same bytes.
//!
//! What it does NOT show: the request itself (its path, its host, that no
//! token goes with it). The command asks with the one request a signing
//! asks with, and that is held where the request is made
//! (`node::tests`).
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use psibase::{AccountNumber, VERIFY_384, VERIFY_K1, VERIFY_R1};

const CLPSI: &str = env!("CARGO_BIN_EXE_clpsi");

/// An entry of the node's list as the packer writes it: the checker
/// account's number, then the 8 bytes of the id of the code it holds.
#[derive(Debug, Clone, Copy, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
#[allow(non_snake_case)]
struct Entry {
    account: AccountNumber,
    codeId: [u8; 8],
}

fn holds(account: AccountNumber, id: [u8; 8]) -> Entry {
    Entry {
        account,
        codeId: id,
    }
}

/// A whole reply of a node: its status, what it says its body is, the body.
fn reply(status: &str, content_type: Option<&str>, body: &[u8]) -> Vec<u8> {
    let content_type = content_type
        .map(|ty| format!("Content-Type: {ty}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status}\r\n{content_type}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// The reply of a node that gives the list `entries`.
fn the_list(entries: &[Entry]) -> Vec<u8> {
    reply(
        "200 OK",
        Some("application/octet-stream"),
        &psio::to_pssz(&entries.to_vec()),
    )
}

/// A node of this test's: where it is, and the first line of each request
/// it was sent.
struct Node {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
}

/// A node that answers every request with `reply`, byte for byte.
fn node_answering(reply: Vec<u8>) -> Node {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let lines = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            // (A GET: its head is the whole of it.)
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let text = String::from_utf8_lossy(&request).into_owned();
            lines
                .lock()
                .unwrap()
                .push(text.lines().next().unwrap_or_default().to_string());
            let _ = stream.write_all(&reply);
        }
    });
    Node {
        address: format!("http://psibase.localhost:{port}"),
        asked,
    }
}

/// A home that does not exist, for one test (by its name). Whatever a
/// faulty program made of it is taken away file by file when the test
/// ends, however it ends; nothing is removed by a tree.
struct NoHome(PathBuf);

impl NoHome {
    fn of(test: &str) -> NoHome {
        NoHome(PathBuf::from(format!(
            "/tmp/clpsi-ck-{}-{test}",
            std::process::id()
        )))
    }
}

impl Drop for NoHome {
    fn drop(&mut self) {
        for name in ["session.json", "session.tmp"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// How a run of clpsi ended: its exit code, what it printed, what it said
/// on its error stream.
type Ran = (Option<i32>, String, String);

fn ran(code: i32, printed: &str, said: &str) -> Ran {
    (Some(code), printed.to_string(), said.to_string())
}

/// clpsi itself, run with `args`, its home being `home`.
fn clpsi(home: &Path, args: &[&str]) -> Ran {
    let run = Command::new(CLPSI)
        .args(args)
        .env("CLPSI_HOME", home)
        .env_remove("PSIBASE_CA")
        .env_remove("CLPSI_LOG")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

const R1_HOLDS: [u8; 8] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
const K1_HOLDS: [u8; 8] = [0x5a, 0x0f, 0x3c, 0x2b, 0x9e, 0x7d, 0x18, 0x46];
const ANOTHER_HOLDS: [u8; 8] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0xff];

/// A number that is no name's code: its text is `#kbcdefghijkia` (the top
/// four bits, then twelve times five, in base32). As an account: one this
/// terminal has no name for. As an id: these 8 bytes, the low one first.
const NO_NAMES_NUMBER: u64 = 0xA088_6429_8E84_A900;

fn three_checkers() -> Vec<u8> {
    the_list(&[
        holds(VERIFY_R1, R1_HOLDS),
        holds(VERIFY_K1, K1_HOLDS),
        holds(AccountNumber::new(NO_NAMES_NUMBER), ANOTHER_HOLDS),
    ])
}

/// THE LIST IS PRINTED AS THE NODE GAVE IT: one line for each entry, in the
/// list's order: the account's text (a name, or the text of the number of
/// an account that has none here), a space, and the id as 16 lowercase hex
/// digits, ITS 8 BYTES IN THEIR ORDER. THE FAULT: the id printed as the
/// number its bytes make (the digits of the bytes in reverse).
#[test]
fn the_list_is_printed_a_line_for_each_entry_with_the_ids_bytes_in_their_order() {
    let home = NoHome::of("list");
    let node = node_answering(three_checkers());
    assert_eq!(
        clpsi(&home.0, &["-a", &node.address, "checkers"]),
        ran(
            0,
            "verify-r1 0123456789abcdef\nverify-k1 5a0f3c2b9e7d1846\n#kbcdefghijkia 00112233445566ff\n",
            ""
        )
    );
}

/// ONE ACCOUNT'S ID, ALONE ON ITS LINE: the 16 hex digits of the entry of
/// the account that was typed, by its name or by the text of its number.
/// THE FAULT: the id's bytes in reverse; a text that is no NAME taken for
/// no account at all.
#[test]
fn one_accounts_id_is_printed_alone_whether_the_account_is_typed_as_a_name_or_as_its_numbers_text()
{
    let home = NoHome::of("one");
    let node = node_answering(three_checkers());
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &node.address, "checkers", "verify-k1"]),
            clpsi(
                &home.0,
                &["checkers", "#kbcdefghijkia", "-a", &node.address]
            ),
        ],
        [
            ran(0, "5a0f3c2b9e7d1846\n", ""),
            ran(0, "00112233445566ff\n", ""),
        ]
    );
}

/// AN ID AS THE TEXT OF AN ACCOUNT (`--as-account-text`): the id's 8 bytes
/// read as a LITTLE-ENDIAN number and written as the names library writes
/// an account's number: a name where the number is a name's code; `#` and
/// 13 characters where it is none; `+n` after it where the id's first byte
/// is not zero. And each text READS BACK, through the names library, to
/// the same 8 bytes. THE FAULT: the bytes read as a big-endian number.
#[test]
fn an_id_as_an_accounts_text_is_its_bytes_as_a_little_endian_number_and_reads_back() {
    let home = NoHome::of("text");
    let a_names = AccountNumber::from_exact("alice")
        .unwrap()
        .value
        .to_le_bytes();
    let no_names = NO_NAMES_NUMBER.to_le_bytes();
    let with_a_first_byte = (NO_NAMES_NUMBER + 70).to_le_bytes();
    let node = node_answering(the_list(&[
        holds(VERIFY_K1, a_names),
        holds(VERIFY_R1, no_names),
        holds(VERIFY_384, with_a_first_byte),
    ]));
    let text_of = |account: &str| {
        let (code, printed, said) = clpsi(
            &home.0,
            &[
                "-a",
                &node.address,
                "checkers",
                account,
                "--as-account-text",
            ],
        );
        let back = AccountNumber::from_exact(printed.trim_end_matches('\n'))
            .ok()
            .map(|number| number.value.to_le_bytes());
        (code, printed, said, back)
    };
    assert_eq!(
        [
            text_of("verify-k1"),
            text_of("verify-r1"),
            text_of("verify-384")
        ],
        [
            (Some(0), "alice\n".to_string(), String::new(), Some(a_names)),
            (
                Some(0),
                "#kbcdefghijkia\n".to_string(),
                String::new(),
                Some(no_names)
            ),
            (
                Some(0),
                "#kbcdefghijkia+70\n".to_string(),
                String::new(),
                Some(with_a_first_byte)
            ),
        ]
    );
}

/// AN ACCOUNT THE LIST HAS NO ENTRY FOR: nothing is printed, the run fails
/// and says so. THE FAULT: nothing printed and the run a success (a script
/// would take the empty text for an id).
#[test]
fn an_account_with_no_entry_is_refused_in_words_and_the_run_fails() {
    let home = NoHome::of("none");
    let node = node_answering(the_list(&[holds(VERIFY_K1, K1_HOLDS)]));
    assert_eq!(
        clpsi(&home.0, &["-a", &node.address, "checkers", "verify-384"]),
        ran(
            1,
            "",
            "clpsi: the node's list of key checkers holds no entry for verify-384\n"
        )
    );
}

/// THE EMPTY LIST IS AN ANSWER, the node's own: a 200 said to be bytes,
/// with no body, says that the network has no key checker. Nothing is
/// printed and the run is a success; asked for one account, the list holds
/// no entry for it. THE FAULT: no bytes taken for no answer (the run fails
/// as where the node did not say).
#[test]
fn the_empty_list_is_an_answer_nothing_is_printed_and_the_run_succeeds() {
    let home = NoHome::of("empty");
    let node = node_answering(reply("200 OK", Some("application/octet-stream"), b""));
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &node.address, "checkers"]),
            clpsi(&home.0, &["-a", &node.address, "checkers", "verify-k1"]),
        ],
        [
            ran(0, "", ""),
            ran(
                1,
                "",
                "clpsi: the node's list of key checkers holds no entry for verify-k1\n"
            ),
        ]
    );
}

/// AN ID OF 8 ZERO BYTES names no code: the account holds none, and that
/// is said; no id is printed, in either form, and the run fails. THE
/// FAULT: 16 zeros printed (or, as an account's text, an empty line).
#[test]
fn an_account_whose_id_is_8_zero_bytes_holds_no_code_and_the_run_fails() {
    let home = NoHome::of("zero");
    let node = node_answering(the_list(&[
        holds(VERIFY_R1, R1_HOLDS),
        holds(VERIFY_K1, [0; 8]),
    ]));
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &node.address, "checkers", "verify-k1"]),
            clpsi(
                &home.0,
                &[
                    "-a",
                    &node.address,
                    "checkers",
                    "verify-k1",
                    "--as-account-text"
                ]
            ),
        ],
        [
            ran(1, "", "clpsi: verify-k1 holds no code\n"),
            ran(1, "", "clpsi: verify-k1 holds no code\n"),
        ]
    );
}

/// AN ACCOUNT LISTED TWICE has no one id: it is refused, and the first of
/// the two is not taken. THE FAULT: the first entry's id printed.
#[test]
fn an_account_listed_twice_is_refused_and_the_first_is_not_taken() {
    let home = NoHome::of("twice");
    let node = node_answering(the_list(&[
        holds(VERIFY_R1, R1_HOLDS),
        holds(VERIFY_R1, K1_HOLDS),
    ]));
    assert_eq!(
        clpsi(&home.0, &["-a", &node.address, "checkers", "verify-r1"]),
        ran(
            1,
            "",
            "clpsi: the node's list of key checkers holds verify-r1 twice\n"
        )
    );
}

/// BYTES THAT ARE NO LIST (no whole number of entries) are refused, for
/// the list and for one account alike. THE FAULT: bytes that cannot be
/// read taken for the empty list (nothing printed and a success; or "no
/// entry" said of an account the node may well list).
#[test]
fn bytes_that_are_no_list_are_refused_as_that() {
    let home = NoHome::of("nolist");
    let fifteen = psio::to_pssz(&vec![holds(VERIFY_K1, K1_HOLDS)])[..15].to_vec();
    let node = node_answering(reply("200 OK", Some("application/octet-stream"), &fifteen));
    let no_list =
        "clpsi: the node's list of key checkers is not a list: its 15 bytes are not 16 for each checker\n";
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &node.address, "checkers"]),
            clpsi(&home.0, &["-a", &node.address, "checkers", "verify-k1"]),
        ],
        [ran(1, "", no_list), ran(1, "", no_list)]
    );
}

/// A TEXT THAT IS NO ACCOUNT (and the empty text) is refused as typed,
/// BEFORE THE NODE IS ASKED ANYTHING. THE FAULT: such a text read as the
/// account of no name, and the node asked for it ("no entry for ...").
#[test]
fn a_text_that_is_no_account_is_refused_before_the_node_is_asked() {
    let home = NoHome::of("typed");
    let node = node_answering(three_checkers());
    let runs = [
        clpsi(
            &home.0,
            &["-a", &node.address, "checkers", "Not An Account"],
        ),
        clpsi(&home.0, &["-a", &node.address, "checkers", ""]),
    ];
    assert_eq!(
        (runs, node.asked.lock().unwrap().clone()),
        (
            [
                ran(1, "", "clpsi: not an account: Not An Account\n"),
                ran(1, "", "clpsi: not an account: \n"),
            ],
            Vec::<String>::new()
        )
    );
}

/// WHERE THE NODE GIVES NO LIST, the run fails and says which of the three
/// ways it is, in the words a client plugin is told by the host: another
/// status than 200, with the node's own words; a 200 that is not said to
/// be bytes; a node that was not reached. THE FAULT: a failure swallowed
/// (taken for a list of no entries: nothing printed, and a success).
#[test]
fn where_the_node_gives_no_list_the_run_fails_in_the_three_sentences_a_plugin_is_told() {
    let home = NoHome::of("failed");
    let no_such_path = node_answering(reply(
        "404 Not Found",
        Some("text/plain"),
        b"The resource '/common/checkers' was not found",
    ));
    let a_page = node_answering(reply("200 OK", Some("text/html"), b"<html>sign in</html>"));
    const NOT_REACHED: &str =
        "clpsi: the node did not say which code checks a key: it was not reached (";
    // (Why it was not reached is the http client's own text: the sentence
    // up to it is what is held.)
    let (code, printed, said) = clpsi(
        &home.0,
        // (Nothing listens at that port.)
        &["-a", "http://psibase.localhost:1", "checkers"],
    );
    let not_reached = match said.starts_with(NOT_REACHED) && said.ends_with(")\n") {
        true => (code, printed, NOT_REACHED.to_string()),
        false => (code, printed, said),
    };
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &no_such_path.address, "checkers"]),
            clpsi(&home.0, &["-a", &a_page.address, "checkers", "verify-k1"]),
            not_reached,
        ],
        [
            ran(
                1,
                "",
                "clpsi: the node did not say which code checks a key (404): The resource '/common/checkers' was not found\n"
            ),
            ran(
                1,
                "",
                "clpsi: the node did not say which code checks a key: its answer is not bytes (text/html)\n"
            ),
            ran(1, "", NOT_REACHED),
        ]
    );
}

/// THE NODE IS NAMED EVERY TIME: with no `-a` the run fails and says how
/// the node is named. The network this terminal remembers is not looked
/// for (it is kept in the home, and this command reads nothing there).
/// THE FAULT: the node looked for the way the other commands find it, in
/// the home.
#[test]
fn with_no_node_named_the_run_fails_and_says_how_one_is_named() {
    let home = NoHome::of("unnamed");
    assert_eq!(
        clpsi(&home.0, &["checkers"]),
        ran(
            1,
            "",
            "clpsi: which node? `clpsi checkers -a https://<node>`: this command reads nothing this terminal remembers, so the node is named every time\n"
        )
    );
}

/// THE OPTION FOR AN ACCOUNT'S TEXT IS FOR ONE ACCOUNT'S ID: without an
/// account the run is refused as a command that cannot be run (the
/// arguments' own refusal, exit 2), and no list is printed with it. THE
/// FAULT: the option taken with no account, and the list printed as if it
/// had not been given.
#[test]
fn the_option_for_an_accounts_text_is_refused_where_no_account_is_typed() {
    let home = NoHome::of("option");
    let node = node_answering(three_checkers());
    let (code, printed, _) = clpsi(
        &home.0,
        &["-a", &node.address, "checkers", "--as-account-text"],
    );
    assert_eq!((code, printed), (Some(2), String::new()));
}

/// THE COMMAND NEEDS NO HOME AND MAKES NONE: run with a home that does not
/// exist, it prints the list, and the home does not exist afterwards (no
/// session written down, no vault, no broker, nothing kept). THE FAULT:
/// the command started the way the others are, which remembers the first
/// node a home is used with.
#[test]
fn the_command_runs_with_no_home_and_leaves_none() {
    let home = NoHome::of("home");
    let node = node_answering(the_list(&[holds(VERIFY_K1, K1_HOLDS)]));
    let (code, printed, _) = clpsi(&home.0, &["-a", &node.address, "checkers"]);
    assert_eq!(
        (code, printed.as_str(), home.0.exists()),
        (Some(0), "verify-k1 5a0f3c2b9e7d1846\n", false)
    );
}
