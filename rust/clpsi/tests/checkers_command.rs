//! `clpsi checkers`, shown on the real program: what it prints, what it
//! says where it prints nothing, and how it ends (gofractally/psibase#3275).
//!
//! The command reads the node's list of key checkers (`GET
//! /common/checkers`) and shows it to a person, or gives a script the hash
//! of the code one checker account holds now. Each run here is the program
//! itself, started with a home that does not exist, against a node of this
//! test's that answers every request with the same bytes.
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

use psibase::{AccountNumber, VERIFY_K1, VERIFY_R1};

const CLPSI: &str = env!("CARGO_BIN_EXE_clpsi");

/// An entry of the node's list as the packer writes it: the checker
/// account's number, then the 32 bytes of the hash of the code it holds:
/// 40 bytes, and nothing between two entries.
#[derive(Debug, Clone, Copy, psio::PsszPack)]
#[psio(definition_will_not_change)]
#[allow(non_snake_case)]
struct Entry {
    account: AccountNumber,
    codeHash: [u8; 32],
}

fn holds(account: AccountNumber, hash: [u8; 32]) -> Entry {
    Entry {
        account,
        codeHash: hash,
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

/// Three made-up hashes, each with its 64 hex digits as a person reads
/// them: the 32 bytes in their order.
const R1_HOLDS: [u8; 32] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe,
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
];
const R1_HOLDS_HEX: &str = "0123456789abcdef1032547698badcfe00112233445566778899aabbccddeeff";
const K1_HOLDS: [u8; 32] = [
    0x5a, 0x0f, 0x3c, 0x2b, 0x9e, 0x7d, 0x18, 0x46, 0xa1, 0xb2, 0xc3, 0xd4, 0xe5, 0xf6, 0x07, 0x18,
    0x29, 0x3a, 0x4b, 0x5c, 0x6d, 0x7e, 0x8f, 0x90, 0x0a, 0x1b, 0x2c, 0x3d, 0x4e, 0x5f, 0x60, 0x71,
];
const K1_HOLDS_HEX: &str = "5a0f3c2b9e7d1846a1b2c3d4e5f60718293a4b5c6d7e8f900a1b2c3d4e5f6071";
const ANOTHER_HOLDS: [u8; 32] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0xff, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
    0x0f, 0x1e, 0x2d, 0x3c, 0x4b, 0x5a, 0x69, 0x78, 0x87, 0x96, 0xa5, 0xb4, 0xc3, 0xd2, 0xe1, 0xf0,
];
const ANOTHER_HOLDS_HEX: &str = "00112233445566fffedcba98765432100f1e2d3c4b5a69788796a5b4c3d2e1f0";

/// A hash whose first eight bytes are zero and whose other bytes are not:
/// the made-up one of doc/consensus/vectors/checkers.json's case of that
/// name.
const ZERO_FIRST: [u8; 32] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04, 0x39,
    0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a, 0xc1, 0x72, 0x84, 0x02, 0x18, 0xec, 0x82, 0x11,
];
const ZERO_FIRST_HEX: &str = "00000000000000009d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";

/// A number that is no name's code: its text is `#kbcdefghijkia` (the top
/// four bits, then twelve times five, in base32): an account this terminal
/// has no name for.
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
/// an account that has none here), a space, and the hash as 64 lowercase
/// hex digits, ITS 32 BYTES IN THEIR ORDER. THE FAULT: the hash's bytes
/// printed in reverse.
#[test]
fn the_list_is_printed_a_line_for_each_entry_with_the_hashs_bytes_in_their_order() {
    let home = NoHome::of("list");
    let node = node_answering(three_checkers());
    assert_eq!(
        clpsi(&home.0, &["-a", &node.address, "checkers"]),
        ran(
            0,
            &format!(
                "verify-r1 {R1_HOLDS_HEX}\nverify-k1 {K1_HOLDS_HEX}\n#kbcdefghijkia {ANOTHER_HOLDS_HEX}\n"
            ),
            ""
        )
    );
}

/// ONE ACCOUNT'S HASH, ALONE ON ITS LINE: the 64 hex digits of the entry
/// of the account that was typed, by its name or by the text of its
/// number. THE FAULT: the hash's bytes in reverse; a text that is no NAME
/// taken for no account at all.
#[test]
fn one_accounts_hash_is_printed_alone_whether_the_account_is_typed_as_a_name_or_as_its_numbers_text(
) {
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
            ran(0, &format!("{K1_HOLDS_HEX}\n"), ""),
            ran(0, &format!("{ANOTHER_HOLDS_HEX}\n"), ""),
        ]
    );
}

/// A HASH THAT BEGINS WITH EIGHT ZERO BYTES IS A HASH LIKE ANY OTHER: no
/// part of a hash is read by itself. Its account holds code: the hash is
/// printed whole, in the list and alone. THE FAULT: the first eight bytes
/// looked at by themselves, and such an account said to hold no code.
#[test]
fn a_hash_that_begins_with_eight_zero_bytes_is_printed_whole_as_any_other() {
    let home = NoHome::of("zerofirst");
    let node = node_answering(the_list(&[
        holds(VERIFY_R1, ZERO_FIRST),
        holds(VERIFY_K1, K1_HOLDS),
    ]));
    assert_eq!(
        [
            clpsi(&home.0, &["-a", &node.address, "checkers"]),
            clpsi(&home.0, &["-a", &node.address, "checkers", "verify-r1"]),
        ],
        [
            ran(
                0,
                &format!("verify-r1 {ZERO_FIRST_HEX}\nverify-k1 {K1_HOLDS_HEX}\n"),
                ""
            ),
            ran(0, &format!("{ZERO_FIRST_HEX}\n"), ""),
        ]
    );
}

/// AN ACCOUNT THE LIST HAS NO ENTRY FOR: nothing is printed, the run fails
/// and says so. THE FAULT: nothing printed and the run a success (a script
/// would take the empty text for a hash).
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

/// A LIST A SIGNING WOULD REFUSE IS REFUSED WHOLE, in the words of the one
/// reader of the list, for the list and for one account alike: bytes that
/// are no whole number of entries; an entry whose hash is 32 zero bytes,
/// which name no code; an account listed twice. Nothing of such a list is
/// printed, not the entries before the fault and not the hash of another
/// account, and the run fails. THE FAULT: a list that cannot be gone by
/// taken for the empty one (nothing printed and a success; "no entry" said
/// of an account the node lists).
#[test]
fn a_list_a_signing_would_refuse_is_refused_whole_in_the_readers_words() {
    let home = NoHome::of("refused");
    let bytes = Some("application/octet-stream");
    let short = psio::to_pssz(&vec![holds(VERIFY_K1, K1_HOLDS)])[..39].to_vec();
    let nodes = [
        node_answering(reply("200 OK", bytes, &short)),
        node_answering(the_list(&[
            holds(VERIFY_R1, R1_HOLDS),
            holds(VERIFY_K1, [0; 32]),
        ])),
        node_answering(the_list(&[
            holds(VERIFY_R1, R1_HOLDS),
            holds(VERIFY_R1, K1_HOLDS),
        ])),
    ];
    let runs: Vec<[Ran; 2]> = nodes
        .iter()
        .map(|node| {
            [
                clpsi(&home.0, &["-a", &node.address, "checkers"]),
                clpsi(&home.0, &["-a", &node.address, "checkers", "verify-r1"]),
            ]
        })
        .collect();
    let refused = |why: &str| {
        let said = format!("clpsi: the node's list of key checkers is refused: {why}\n");
        [ran(1, "", &said), ran(1, "", &said)]
    };
    assert_eq!(
        runs,
        vec![
            refused("its 39 bytes are no whole number of 40-byte entries"),
            refused("the hash it gives `verify-k1` is 32 zero bytes, which name no code"),
            refused("it lists `verify-r1` twice"),
        ]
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
        (code, printed, home.0.exists()),
        (Some(0), format!("verify-k1 {K1_HOLDS_HEX}\n"), false)
    );
}
