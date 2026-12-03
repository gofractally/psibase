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
];

/// Exchanges whose body is a file of the build's own x-admin package: the
/// page names its script and style by a hash of their content, so it is
/// another file in every build, and the recording is of one build. Status
/// and headers are still compared. The bodies of both nodes are compared
/// where both serve the same build: `live/http_diff.py`.
const BODY_OF_THE_BUILD: &[&str] = &["x-admin /", "x-admin / as a browser", "x-admin /index.html"];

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
                different.push(format!("{name}: closed without a reply; C++ answered {}", exchange["status"]));
            }
            continue;
        };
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
        let expected_headers: Vec<(String, String)> = exchange["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| (h[0].as_str().unwrap().to_string(), h[1].as_str().unwrap().to_string()))
            .collect();
        let body_equal = match exchange["body"].as_str() {
            _ if BODY_OF_THE_BUILD.contains(&name) => !reply.body.is_empty(),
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
                    .map(|b| format!("{:?}", String::from_utf8_lossy(&unhex(b)).chars().take(160).collect::<String>()))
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
