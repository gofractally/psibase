//! The program itself: `eth-devnode serve` on a port of the system's
//! choosing, asked over HTTP, and the two commands that give an address ETH
//! and coins. Every node started here is stopped here.
use eth_devnode::{http, node};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_eth-devnode");

/// A node of this test, and the folder its key file is in. Dropping it
/// stops the node and removes the folder, whatever the test did.
struct Started {
    child: Child,
    folder: PathBuf,
    key_file: PathBuf,
    port: u16,
    said: Value,
}
impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Starts a node funded for a TEST key (written here, holding nothing
/// anywhere) that this test wrote to a file of its own.
fn start(name: &str, more: &[&str]) -> Started {
    let folder = std::env::temp_dir().join(format!("eth-devnode-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let key_file = folder.join("funded.key");
    std::fs::write(&key_file, format!("{:064x}\n", 0xfa0ce7)).unwrap();
    let mut child = Command::new(PROGRAM)
        .args(["serve", "--key-file"])
        .arg(&key_file)
        .args(more)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
    Started {
        child,
        folder,
        key_file,
        port: said["port"].as_u64().unwrap() as u16,
        said,
    }
}

fn run(args: &[&str]) -> (bool, String, String) {
    let output = Command::new(PROGRAM).args(args).output().unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn the_node_is_asked_over_http_and_the_two_commands_give() {
    let node = start("give", &[]);
    let (port, key_file) = (node.port.to_string(), node.key_file.to_str().unwrap());
    assert!(node.said["devnode"].as_str().unwrap().contains("TEST TOOL"));
    assert_eq!(node.said["chainId"], node::CHAIN_ID);
    assert_eq!(
        http::call(node.port, "eth_chainId", json!([])).unwrap(),
        "0x539"
    );
    assert_eq!(
        http::call(node.port, "eth_blockNumber", json!([])).unwrap(),
        "0x2"
    );

    // Give an address ETH: it has it, in the block the command names.
    let her = "0x00000000000000000000000000000000000a11ce";
    let balance = || http::call(node.port, "eth_getBalance", json!([her, "latest"])).unwrap();
    assert_eq!(balance(), "0x0");
    let (ok, out, err) = run(&[
        "give-eth",
        "--port",
        &port,
        "--key-file",
        key_file,
        her,
        "1500000000000000000",
    ]);
    assert!(ok, "{err}");
    let given: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(given["block"], 3);
    assert_eq!(balance(), "0x14d1120d7b160000");
    let receipt = http::call(
        node.port,
        "eth_getTransactionReceipt",
        json!([given["hash"]]),
    )
    .unwrap();
    assert_eq!(receipt["status"], "0x1");
    assert_eq!(receipt["from"], node.said["funded"]);
    assert_eq!(receipt["to"], her);

    // Give it coins, of each kind: the coin says it holds them.
    let held = |coin: &Value| {
        let data = format!("0x70a08231{:0>64}", &her[2..]);
        http::call(
            node.port,
            "eth_call",
            json!([{ "to": coin, "data": data }, "latest"]),
        )
        .unwrap()
    };
    for (coin, units, word) in [
        ("TestCoin", "2000000000000000000", "1bc16d674ec80000"),
        ("TetherLike", "2500000", "2625a0"),
    ] {
        let coin = &node.said["coins"][coin];
        let (ok, _, err) = run(&[
            "give-coins",
            "--port",
            &port,
            "--key-file",
            key_file,
            coin.as_str().unwrap(),
            her,
            units,
        ]);
        assert!(ok, "{err}");
        assert_eq!(held(coin), format!("0x{word:0>64}"));
    }
    assert_eq!(
        http::call(node.port, "eth_blockNumber", json!([])).unwrap(),
        "0x5"
    );

    // More coins than there are: the command says it failed, and gives
    // nothing. (The transaction is in a block, failed, as on Ethereum.)
    let coin = &node.said["coins"]["TetherLike"];
    let (ok, _, err) = run(&[
        "give-coins",
        "--port",
        &port,
        "--key-file",
        key_file,
        coin.as_str().unwrap(),
        her,
        "9000000000000000000000",
    ]);
    assert!(!ok);
    assert!(err.contains("failed: nothing was given"), "{err}");
    assert_eq!(held(coin), format!("0x{:0>64}", "2625a0"));
}

#[test]
fn any_origin_may_ask_and_only_what_http_allows_is_answered() {
    let node = start("http", &["--chain-id", "11155111", "--port", "0"]);
    assert_eq!(node.said["chainId"], 11155111u64);
    assert_eq!(
        http::call(node.port, "eth_chainId", json!([])).unwrap(),
        "0xaa36a7"
    );

    // A page's preflight, and the answer to its request: any origin.
    let (status, headers, body) = http::ask(node.port, "OPTIONS", b"").unwrap();
    assert!(status.contains("204"), "{status}");
    assert!(
        headers.contains("access-control-allow-origin: *"),
        "{headers}"
    );
    assert!(
        headers.contains("access-control-allow-headers: *"),
        "{headers}"
    );
    assert!(
        headers.contains("access-control-allow-methods: get, post, options"),
        "{headers}"
    );
    assert!(body.is_empty());
    let request = json!([
        { "jsonrpc": "2.0", "id": 1, "method": "eth_blockNumber" },
        { "jsonrpc": "2.0", "id": 2, "method": "eth_gasPrice", "params": [] },
    ]);
    let (status, headers, body) =
        http::ask(node.port, "POST", request.to_string().as_bytes()).unwrap();
    assert!(status.contains("200"), "{status}");
    assert!(
        headers.contains("access-control-allow-origin: *"),
        "{headers}"
    );
    assert!(
        headers.contains("content-type: application/json"),
        "{headers}"
    );
    let answers: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        answers[0],
        json!({ "jsonrpc": "2.0", "id": 1, "result": "0x2" })
    );
    assert_eq!(answers[1]["id"], 2);

    // A batch as large as a wallet may make it (just under 1 MiB) is taken.
    let filler = "0".repeat(980);
    let many: Vec<Value> = (0..1000)
        .map(|n| json!({ "jsonrpc": "2.0", "id": n, "method": "eth_chainId", "filler": filler }))
        .collect();
    let large = json!(many).to_string();
    assert!(
        large.len() > 1_000_000 && large.len() < 1 << 20,
        "{}",
        large.len()
    );
    let (status, _, body) = http::ask(node.port, "POST", large.as_bytes()).unwrap();
    assert!(status.contains("200"), "{status}");
    let answers: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answers.as_array().unwrap().len(), 1000);
    assert_eq!(
        answers[999],
        json!({ "jsonrpc": "2.0", "id": 999, "result": "0xaa36a7" })
    );

    // What is not a request.
    let (status, _, body) = http::ask(node.port, "GET", b"").unwrap();
    assert!(status.contains("200"), "{status}");
    assert!(String::from_utf8(body).unwrap().contains("TEST TOOL"));
    let (status, _, _) = http::ask(node.port, "DELETE", b"").unwrap();
    assert!(status.contains("405"), "{status}");
    let (status, _, body) = http::ask(node.port, "POST", b"not json").unwrap();
    assert!(status.contains("200"), "{status}");
    let said: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(said["error"]["code"], -32700);
}

#[test]
fn a_command_says_what_it_was_not_given_and_never_the_key() {
    let node = start("refusals", &[]);
    let (port, key_file) = (node.port.to_string(), node.key_file.to_str().unwrap());
    let key = std::fs::read_to_string(&node.key_file).unwrap();
    let her = "0x00000000000000000000000000000000000a11ce";
    let bad_key = node.folder.join("bad.key");
    std::fs::write(&bad_key, "not a key at all").unwrap();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec![], "which command?"),
        (vec!["mine"], "is not a command"),
        (vec!["serve"], "--key-file <file> is needed"),
        (
            vec!["serve", "--key-file", "/nonexistent/key"],
            "/nonexistent/key",
        ),
        (
            vec!["serve", "--key-file", bad_key.to_str().unwrap()],
            "does not hold a key",
        ),
        (
            vec!["serve", "--key-file", key_file, "--port", "high"],
            "is not a port",
        ),
        (
            vec!["give-eth", "--key-file", key_file, her, "1"],
            "--port <port> is needed",
        ),
        (
            vec!["give-eth", "--port", &port, "--key-file", key_file, her],
            "was not given what it needs",
        ),
        (
            vec![
                "give-eth",
                "--port",
                &port,
                "--key-file",
                key_file,
                "0x12",
                "1",
            ],
            "is not an address",
        ),
        (
            vec![
                "give-eth",
                "--port",
                &port,
                "--key-file",
                key_file,
                her,
                "1.5",
            ],
            "is not an amount",
        ),
        (
            vec![
                "give-coins",
                "--port",
                &port,
                "--key-file",
                key_file,
                her,
                "1",
            ],
            "was not given what it needs",
        ),
        // A node that is not there (port 9 is nobody's).
        (
            vec!["give-eth", "--port", "9", "--key-file", key_file, her, "1"],
            "did not answer",
        ),
    ];
    for (args, why) in cases {
        let (ok, out, err) = run(&args);
        assert!(!ok, "{args:?}");
        assert!(err.contains(why), "{args:?}: {err}");
        assert!(!out.contains(key.trim()) && !err.contains(key.trim()));
    }
    // Nothing above made a block, and what the node said at the start does
    // not hold the key either.
    assert_eq!(
        http::call(node.port, "eth_blockNumber", json!([])).unwrap(),
        "0x2"
    );
    assert!(!node.said.to_string().contains(key.trim()));
    let (ok, out, _) = run(&["help"]);
    assert!(ok && out.contains("TEST TOOL"));
}

#[test]
fn a_stopped_node_leaves_nothing_listening() {
    let node = start("stopped", &[]);
    let port = node.port;
    assert!(http::call(port, "eth_chainId", json!([])).is_ok());
    drop(node);
    let said = http::call(port, "eth_chainId", json!([])).unwrap_err();
    assert!(said.contains("did not answer"), "{said}");
}
