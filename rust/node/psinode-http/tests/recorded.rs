//! Recorded exchanges (plan T19): requests a C++ `psinode` 0.29.0 answered,
//! sent again to the Rust node, and the answers compared: status, header
//! fields and body bytes.
//!
//! `tests/data/recorded-unbooted.json` holds the answers of a C++ node on
//! a new database, before any chain is booted: the native endpoints, the
//! administrator's pages, routing by host, methods, CORS, and requests at
//! the edges of what the parser takes (which the C++ answers, or closes
//! the connection on). `live/http_diff.py --record-unbooted` remakes it.
//! The same comparison on a chain with services is the live script
//! (`live/http_diff.py`), which needs a capture.
//!
//! Not compared, as in the live script: `Server`, `Date`, the order and
//! case of header names.

mod support;
use sha2::{Digest, Sha256};
use std::io::Write;
use support::{read_reply, Setup, TestNode};

const RECORDED: &str = include_str!("data/recorded-unbooted.json");

/// Exchanges that are known to differ, each with its cause. The test fails
/// if any other differs, and also if one of these no longer does.
const KNOWN: &[(&str, &str)] = &[
    (
        "native push_boot, same origin",
        "the text of a PSSZ decoding failure: C++ psio says \"invalid first list offset\", \
         the Rust psio \"invalid sequence offset table\" for the same bytes",
    ),
    ("native push_boot, garbage", "as above"),
    ("native push_boot, no Content-Type", "as above"),
    (
        "x-admin /common/tapos/head",
        "a run of serve that failed is answered with the refusal as JSON \
         (doc/consensus/host-api.md, section 16); the recording has the words as text",
    ),
    ("x-admin /common/chainid", "as above"),
    (
        "x-packages graphql 1 (json)",
        "the recording's node had the package XBasic installed, which is no longer a package",
    ),
    ("x-packages graphql 1 (graphql)", "as above"),
    (
        "x-packages GET /graphql",
        "the schema: a node-local package is named by the IPFS handle of its file \
         (`handle`); the recording's node named it by the file's `sha256`",
    ), // The long names coding: `auth-delegate` and `virtual-server` are
    // account names now (13 and 14 characters), so a request at their host
    // is answered as for any service of a node without a chain. The
    // recording is of a C++ node from before, for which they were no
    // account's host. They go when the file is recorded again
    // (`live/http_diff.py --record-unbooted`, which needs a C++ node).
    (
        "auth-delegate /",
        "auth-delegate is an account name under the long names coding; \
         the recording's node took it for no account's host",
    ),
    ("auth-delegate /nosuchfile.txt", "as above"),
    ("auth-delegate GET /graphql", "as above"),
    ("auth-delegate POST /graphql __typename", "as above"),
    ("auth-delegate /action_templates", "as above"),
    ("virtual-server /", "as above"),
    ("virtual-server /nosuchfile.txt", "as above"),
    ("virtual-server GET /graphql", "as above"),
    ("virtual-server POST /graphql __typename", "as above"),
    ("virtual-server /action_templates", "as above"),
];

/// Whether a recorded exchange is a file of the build's own x-admin package:
/// the page names its script and style by a hash of their content, and
/// `common-lib.js` is built from the source, so each is another file in
/// every build, and the recording is of one build.
///
/// Decided from the recording, not from a list of names: a GET at the
/// x-admin host, outside `/native/`, that the C++ node answered 200 with
/// the content type of a page, a script, a style or an image. On a node
/// without a chain everything else the x-admin host answers 200 with is
/// JSON the node computes (`/native/...`, `/common/rootdomain`,
/// `/common/thisservice`), and those are compared whole.
///
/// For a file of the build the status and the header fields are still
/// compared, except `Content-Length`, which is the file's (the reply must
/// have a body). The bodies of both nodes are compared where both serve
/// the same build: `live/http_diff.py`.
fn is_file_of_the_build(request: &[u8], status: u64, headers: &[(String, String)]) -> bool {
    const STATIC_TYPES: &[&str] = &[
        "text/html",
        "text/javascript",
        "text/css",
        "image/svg+xml",
        "image/png",
        "image/x-icon",
        "font/woff2",
    ];
    let head = String::from_utf8_lossy(request);
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split(' ');
    let (method, target) = (request_line.next(), request_line.next().unwrap_or(""));
    let host = lines
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("host")
                .then(|| value.trim().to_string())
        })
        .unwrap_or_default();
    let content_type = headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.split(';').next().unwrap_or("").trim());
    method == Some("GET")
        && status == 200
        && host.starts_with("x-admin.")
        && !target.starts_with("/native/")
        && content_type.is_some_and(|t| STATIC_TYPES.contains(&t))
}

/// Exchanges that must be among the files of the build, so that a change
/// to the recording or to the rule above cannot quietly empty the set.
const FILES_OF_THE_BUILD_AT_LEAST: &[&str] = &[
    "x-admin /",
    "x-admin / as a browser",
    "x-admin /index.html",
    "x-admin /common/common-lib.js",
];

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn a_node_without_a_chain_answers_as_the_cpp_node_did() {
    let recorded: serde_json::Value = serde_json::from_str(RECORDED).unwrap();
    assert_eq!(recorded["http_timeout"], "4");
    // The C++ node was started by the test harness as node "n":
    // `--host n --host psibase.localhost`.
    let Some(node) = TestNode::start(
        "recorded",
        Setup {
            hosts: &["n", support::ROOT],
            ..Setup::default()
        },
    ) else {
        return;
    };
    let exchanges = recorded["exchanges"].as_array().unwrap();
    let mut different = Vec::new();
    let mut known_seen = Vec::new();
    let mut files_of_the_build = Vec::new();
    for exchange in exchanges {
        let before = different.len();
        let name = exchange["name"].as_str().unwrap();
        let raw = unhex(exchange["request"].as_str().unwrap());
        let mut stream = node.connect();
        let _ = stream.write_all(&raw);
        let reply = read_reply(&mut stream);
        let expected_closed = exchange["closed"].as_bool().unwrap_or(false);
        let Some(reply) = reply else {
            if !expected_closed {
                different.push(format!(
                    "{name}: closed without a reply; C++ answered {}",
                    exchange["status"]
                ));
            }
            continue;
        };
        // HERE the node says why it closes where the C++ closes without a
        // word: a request that is over the body limit (413) or that is not
        // whole within http-timeout (408). The connection ends the same.
        if expected_closed && (reply.status == 408 || reply.status == 413) {
            continue;
        }
        if expected_closed {
            different.push(format!(
                "{name}: answered {} {:?}; C++ closed the connection",
                reply.status,
                reply.text().chars().take(120).collect::<String>()
            ));
            continue;
        }
        let mut headers: Vec<(String, String)> = reply
            .headers
            .iter()
            .map(|(n, v)| (n.to_ascii_lowercase(), v.clone()))
            .filter(|(n, _)| n != "server" && n != "date")
            .collect();
        headers.sort();
        let mut expected_headers: Vec<(String, String)> = exchange["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                (
                    h[0].as_str().unwrap().to_string(),
                    h[1].as_str().unwrap().to_string(),
                )
            })
            .collect();
        let file_of_the_build = is_file_of_the_build(
            &raw,
            exchange["status"].as_u64().unwrap_or(0),
            &expected_headers,
        );
        if file_of_the_build {
            files_of_the_build.push(name);
            // The length is the file's; the reply's own must be its body's
            let own_length = headers
                .iter()
                .find(|(n, _)| n == "content-length")
                .map(|(_, v)| v.clone());
            if own_length != Some(reply.body.len().to_string()) {
                different.push(format!(
                    "{name}: Content-Length {own_length:?} with a body of {} bytes",
                    reply.body.len()
                ));
            }
            headers.retain(|(n, _)| n != "content-length");
            expected_headers.retain(|(n, _)| n != "content-length");
        }
        let body_equal = match exchange["body"].as_str() {
            _ if file_of_the_build => !reply.body.is_empty(),
            Some(body) => unhex(body) == reply.body,
            None => {
                exchange["body_len"].as_u64() == Some(reply.body.len() as u64)
                    && exchange["body_sha256"].as_str().map(unhex)
                        == Some(Sha256::digest(&reply.body).to_vec())
            }
        };
        if exchange["status"].as_u64() != Some(u64::from(reply.status))
            || headers != expected_headers
            || !body_equal
        {
            different.push(format!(
                "{name}:\n    C++:  {} {:?} {}\n    Rust: {} {:?} {:?}",
                exchange["status"],
                expected_headers,
                exchange["body"]
                    .as_str()
                    .map(|b| format!(
                        "{:?}",
                        String::from_utf8_lossy(&unhex(b))
                            .chars()
                            .take(160)
                            .collect::<String>()
                    ))
                    .unwrap_or_else(|| format!("{} bytes", exchange["body_len"])),
                reply.status,
                headers,
                reply.text().chars().take(160).collect::<String>()
            ));
        }
        if different.len() > before && KNOWN.iter().any(|(known, _)| *known == name) {
            different.pop();
            known_seen.push(name);
        }
    }
    for name in FILES_OF_THE_BUILD_AT_LEAST {
        assert!(
            files_of_the_build.contains(name),
            "{name} is a file of the build and the rule did not find it (found: {files_of_the_build:?})"
        );
    }
    eprintln!("files of the build, body not compared: {files_of_the_build:?}");
    for (known, cause) in KNOWN {
        assert!(
            known_seen.contains(known),
            "{known} is listed as a known difference ({cause}) and no longer differs"
        );
    }
    eprintln!(
        "{} recorded exchanges, {} equal, {} known to differ",
        exchanges.len(),
        exchanges.len() - different.len() - known_seen.len(),
        known_seen.len()
    );
    assert!(
        different.is_empty(),
        "{} of {} differ:\n{}",
        different.len(),
        exchanges.len(),
        different.join("\n")
    );
    node.eventually("no socket is left", || node.sockets() == (1, 1));
}
