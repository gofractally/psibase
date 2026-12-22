//! EVIDENCE MODE: the development node on the bridge's test evidence's own
//! chain. What a wallet asks of it is answered from that chain: the vault
//! keeps the one payment its batch 2 could not deliver, the two coins are
//! the contracts the evidence file names, and a transaction of the funded
//! account (the evidence's deployer, whose key the generator's library
//! makes: no key is written here) is in a block after the evidence's last.
//! First asked of the node's own answering code, then of the program.
use eth_devnode::{
    http,
    node::{self, Node},
    rpc,
};
use ethbridge_fixtures::{
    abi,
    chain::{sign, Tx},
    vault,
};
use revm::primitives::{Address, U256};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

const NOW: u64 = 1_800_000_000;
const PROGRAM: &str = env!("CARGO_BIN_EXE_eth-devnode");
/// The file the bridge's and the relay's tests read: the evidence, with
/// its proofs. READ ONLY here.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../eth-relay/core/fixtures/relay-fixture.json"
);
/// What the vault's `claimable(address,address)` is called by.
const CLAIMABLE: &str = "d4570c1c";
/// Where the evidence's batches pay.
const RECIPIENT: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
/// Somebody else (nobody's address on a chain in memory).
const OTHER: &str = "0x70997970c51812dc3a010c7d01b50e0d17dc79c8";

fn fixture() -> Value {
    let mut file: Value = serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap();
    file["evm"].take()
}
fn hex_of(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}
fn address(text: &str) -> Address {
    Address::from_slice(&hex::decode(text.trim_start_matches("0x")).unwrap())
}
fn number(value: &Value) -> U256 {
    let text = value.as_str().unwrap_or_else(|| panic!("{value} is text"));
    U256::from_str_radix(text.strip_prefix("0x").unwrap(), 16).unwrap()
}
#[track_caller]
fn result(node: &mut Node, method: &str, params: Value) -> Value {
    let request = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    let mut answer: Value =
        serde_json::from_slice(&rpc::handle(node, request.to_string().as_bytes(), NOW)).unwrap();
    assert!(answer.get("error").is_none(), "{method}: {answer}");
    answer["result"].take()
}
/// An `eth_call`'s answer: its bytes.
#[track_caller]
fn read(node: &mut Node, to: Address, data: &[u8]) -> Vec<u8> {
    let call = json!([{ "to": hex_of(to.as_slice()), "data": hex_of(data) }, "latest"]);
    let said = result(node, "eth_call", call);
    hex::decode(said.as_str().unwrap().strip_prefix("0x").unwrap()).unwrap()
}
/// `claimable(coin, recipient)`, as a wallet's read writes it: the
/// selector and the two addresses, each in a word.
fn claimable(coin: Address, recipient: Address) -> Vec<u8> {
    let mut data = hex::decode(CLAIMABLE).unwrap();
    for address in [coin, recipient] {
        data.extend_from_slice(&[0; 12]);
        data.extend_from_slice(address.as_slice());
    }
    data
}
/// An ABI `string` answer.
fn string(answer: &[u8]) -> String {
    let length = U256::from_be_slice(&answer[32..64]).to::<usize>();
    String::from_utf8(answer[64..64 + length].to_vec()).unwrap()
}
#[track_caller]
fn word(answer: &[u8]) -> U256 {
    assert_eq!(answer.len(), 32, "{}", hex::encode(answer));
    U256::from_be_slice(answer)
}

#[test]
fn the_chain_is_the_evidences_own_and_its_vault_says_what_it_keeps() {
    let mut node = Node::of_evidence();
    let evm = fixture();
    let evidence = node.evidence.as_ref().expect("evidence mode");
    let (vault, refuser) = (evidence.vault, evidence.refuser);

    // The chain: 1337.
    assert_eq!(result(&mut node, "eth_chainId", json!([])), "0x539");
    assert_eq!(vault::CHAIN_ID, 1337);

    // Its contracts are where the evidence file says they are.
    assert_eq!(hex::encode(vault), evm["vault"].as_str().unwrap());
    assert_eq!(hex::encode(refuser), evm["refuser"].as_str().unwrap());
    assert_eq!(
        hex::encode(node.test_coin),
        evm["coins"][0]["contract"].as_str().unwrap()
    );
    assert_eq!(
        hex::encode(node.tether_like),
        evm["coins"][1]["contract"].as_str().unwrap()
    );

    // WHAT THE VAULT KEEPS: batch 2's payment of 50000 units of ETH to the
    // receiver that refuses ETH, in wei (a unit is 10^10 wei); nothing of a
    // coin for an address every payment reached; nothing for anybody else.
    let kept = read(&mut node, vault, &claimable(Address::ZERO, refuser));
    assert_eq!(
        word(&kept),
        U256::from(50_000u64) * U256::from(10).pow(U256::from(10))
    );
    assert_eq!(evm["kept"]["payments"][0]["amount"], 50_000);
    let reached = address(RECIPIENT);
    let (test, tether) = (node.test_coin, node.tether_like);
    assert_eq!(
        word(&read(&mut node, vault, &claimable(test, reached))),
        U256::ZERO
    );
    assert_eq!(
        word(&read(&mut node, vault, &claimable(Address::ZERO, reached))),
        U256::ZERO
    );
    assert_eq!(
        word(&read(&mut node, vault, &claimable(tether, refuser))),
        U256::ZERO
    );

    // It is after the evidence's three blocks, and its last block is the
    // one the batches' proofs are of.
    assert_eq!(result(&mut node, "eth_blockNumber", json!([])), "0x3");
    let head = result(&mut node, "eth_getBlockByNumber", json!(["latest", false]));
    assert_eq!(
        head["hash"].as_str().unwrap().trim_start_matches("0x"),
        evm["completed_kept"]["block"]["hash"].as_str().unwrap()
    );

    // The two coins say of themselves what the plain node's say: they are
    // the same checked-in code.
    let funded = node.funded;
    for (coin, record, name, symbol, decimals) in [
        (test, node::TEST_COIN, "Test Coin", "TEST", 18u8),
        (tether, node::TETHER_LIKE, "Tether USD", "USDT", 6),
    ] {
        assert_eq!(node.chain.code(coin), node::code(record, "runtime"));
        let said = |node: &mut Node, what: &str| read(node, coin, &abi::call(what, &[]));
        assert_eq!(string(&said(&mut node, "name()")), name);
        assert_eq!(string(&said(&mut node, "symbol()")), symbol);
        assert_eq!(word(&said(&mut node, "decimals()")), U256::from(decimals));
        // What the vault holds of it is what was deposited, less what the
        // batches paid out: 5 less 3 and 1; 250 less 200.
        let held = |node: &mut Node, by: Address| {
            word(&read(
                node,
                coin,
                &abi::call("balanceOf(address)", &[abi::address(by)]),
            ))
        };
        let in_vault = match decimals {
            18 => U256::from(100_000_000u64) * U256::from(10).pow(U256::from(10)),
            _ => U256::from(50_000_000u64),
        };
        assert_eq!(held(&mut node, vault), in_vault);
        // THE FUNDED ACCOUNT (the evidence's deployer) holds enough of
        // each for a walk's faucet: far more than 1000 whole coins.
        assert!(held(&mut node, funded) > node::whole(900_000, decimals));
    }
    let eth = number(&result(
        &mut node,
        "eth_getBalance",
        json!([hex_of(funded.as_slice()), "latest"]),
    ));
    assert!(eth > node::whole(900, 18), "{eth}");
}

#[test]
fn a_transaction_of_the_evidences_deployer_is_in_a_block_after_its_last() {
    let mut node = Node::of_evidence();
    let key = node::evidence_key();
    assert_eq!(key.address, node.funded);
    let to = address(OTHER);
    let balance = |node: &mut Node| {
        number(&result(
            node,
            "eth_getBalance",
            json!([hex_of(to.as_slice()), "latest"]),
        ))
    };
    assert_eq!(balance(&mut node), U256::ZERO);
    let nonce = number(&result(
        &mut node,
        "eth_getTransactionCount",
        json!([hex_of(key.address.as_slice()), "pending"]),
    ))
    .to::<u64>();
    let two_eth = node::whole(2, 18);
    let raw = sign(
        vault::CHAIN_ID,
        nonce,
        &Tx::call(&key, to, vec![]).value(two_eth),
    );
    let hash = result(&mut node, "eth_sendRawTransaction", json!([hex_of(&raw)]));
    let receipt = result(&mut node, "eth_getTransactionReceipt", json!([hash]));
    assert_eq!(receipt["status"], "0x1");
    // (The evidence's blocks are 1 to 3, dated in 2023; this one is dated
    // when it was sent.)
    assert_eq!(receipt["blockNumber"], "0x4");
    let block = result(&mut node, "eth_getBlockByNumber", json!(["0x4", false]));
    assert_eq!(number(&block["timestamp"]), U256::from(NOW));
    assert_eq!(balance(&mut node), two_eth);
    // What the vault keeps is as it was: nothing here touched it.
    let evidence = node.evidence.as_ref().unwrap();
    let (vault, refuser) = (evidence.vault, evidence.refuser);
    assert_eq!(
        word(&read(&mut node, vault, &claimable(Address::ZERO, refuser))),
        U256::from(500_000_000_000_000u64)
    );
    // A receipt of the evidence itself is still found: its blocks are
    // indexed as a plain node's are.
    let first = hex_of(node.chain.blocks[3].receipts[0].transaction_hash.as_slice());
    let executed = result(&mut node, "eth_getTransactionReceipt", json!([first]));
    assert_eq!(executed["blockNumber"], "0x3");
    assert_eq!(executed["to"], hex_of(vault.as_slice()));
}

/// A node of this test. Dropping it stops it, whatever the test did.
struct Started {
    child: Child,
    port: u16,
    said: Value,
}
impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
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
fn the_program_serves_the_evidence_with_no_key_file_and_its_faucet_gives() {
    let mut child = Command::new(PROGRAM)
        .args(["serve", "--evidence", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
    let node = Started {
        port: said["port"].as_u64().unwrap() as u16,
        child,
        said,
    };
    let evm = fixture();
    let with_0x = |value: &Value| format!("0x{}", value.as_str().unwrap());

    // The line it says: what a plain node's has, and the evidence's own.
    assert!(node.said["devnode"].as_str().unwrap().contains("TEST TOOL"));
    assert_eq!(node.said["evidence"], true);
    assert_eq!(node.said["chainId"], 1337);
    assert_eq!(node.said["vault"], with_0x(&evm["vault"]));
    assert_eq!(node.said["refuser"], with_0x(&evm["refuser"]));
    assert_eq!(
        node.said["coins"]["TestCoin"],
        with_0x(&evm["coins"][0]["contract"])
    );
    assert_eq!(
        node.said["coins"]["TetherLike"],
        with_0x(&evm["coins"][1]["contract"])
    );
    assert_eq!(
        http::call(node.port, "eth_chainId", json!([])).unwrap(),
        "0x539"
    );
    let kept = format!(
        "0x{CLAIMABLE}{:0>64}{:0>64}",
        "",
        evm["refuser"].as_str().unwrap()
    );
    assert_eq!(
        http::call(
            node.port,
            "eth_call",
            json!([{ "to": node.said["vault"], "data": kept }, "latest"]),
        )
        .unwrap(),
        format!("0x{:064x}", 500_000_000_000_000u64)
    );

    // Its faucet, with --evidence in place of a key file: ETH, and each
    // coin, to an address that held nothing.
    let port = node.port.to_string();
    let (ok, out, err) = run(&["give-eth", "--evidence", "--port", &port, OTHER, "1000"]);
    assert!(ok, "{err}");
    let given: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(given["block"], 4);
    assert_eq!(
        http::call(node.port, "eth_getBalance", json!([OTHER, "latest"])).unwrap(),
        "0x3e8"
    );
    for (coin, units, word) in [
        ("TestCoin", "1000000000000000000000", "3635c9adc5dea00000"),
        ("TetherLike", "250500000", "eee53a0"),
    ] {
        let coin = &node.said["coins"][coin];
        let (ok, _, err) = run(&[
            "give-coins",
            "--evidence",
            "--port",
            &port,
            coin.as_str().unwrap(),
            OTHER,
            units,
        ]);
        assert!(ok, "{err}");
        let data = format!("0x70a08231{:0>64}", &OTHER[2..]);
        assert_eq!(
            http::call(
                node.port,
                "eth_call",
                json!([{ "to": coin, "data": data }, "latest"]),
            )
            .unwrap(),
            format!("0x{word:0>64}")
        );
    }

    // What evidence mode refuses, before anything is done.
    for (args, why) in [
        (
            vec!["serve", "--evidence", "--chain-id", "1"],
            "the test evidence's chain is 1337",
        ),
        (
            vec!["serve", "--evidence", "--key-file", "/nonexistent/key"],
            "--evidence takes no --key-file",
        ),
        (
            vec![
                "give-eth",
                "--evidence",
                "--key-file",
                "/nonexistent/key",
                "--port",
                &port,
                OTHER,
                "1",
            ],
            "--evidence takes no --key-file",
        ),
        (
            vec!["give-eth", "--evidence", OTHER, "1"],
            "--port <port> is needed",
        ),
    ] {
        let (ok, _, err) = run(&args);
        assert!(!ok, "{args:?}");
        assert!(err.contains(why), "{args:?}: {err}");
    }
    assert_eq!(
        http::call(node.port, "eth_blockNumber", json!([])).unwrap(),
        "0x6"
    );
}
