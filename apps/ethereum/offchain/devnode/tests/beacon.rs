//! THE TEST BEACON CHAIN (`serve --beacon`): what it answers on a light
//! client's two routes is read here AS THE RELAYER READS A BEACON NODE (the
//! relayer's own file, `apps/eth-relay/offchain/relayer/src/witness.rs`)
//! and checked AS THE RELAY'S VALIDATOR CHECKS IT (`Witness::check`, the
//! committee's BLS signature and every branch): so a relay set up with the
//! same network and the same test committee takes it.
//!
//! And the three things the walk relies on: a block is final only once
//! its slot is three slots back; a slot is never answered with two blocks;
//! the committee of a period is the one `dev_beacon` gives a relay.

// (The relayer's reading of a beacon node's answers; its own tests come
// with it, and run here too.)
#[allow(dead_code)]
#[path = "../../../../eth-relay/offchain/relayer/src/witness.rs"]
mod witness;
// (The relay's test committee, to say which key a period's is.)
#[allow(dead_code)]
#[path = "../../../../eth-relay/core/examples/make_fixture.rs"]
mod fixture;

use eth_devnode::{
    beacon::{self, Beacon},
    http,
    node::{self, Node},
    rpc,
};
use ethbridge_fixtures::{
    chain::{sign, Tx},
    vault,
};
use ethrelay_core::{
    hex, Committee, ExecutionProof, Fact, Fork, Layout, Network, UpdateFact, Witness, PERIOD,
};
use revm::primitives::Address;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_eth-devnode");
/// The test network's clock: slot 0 is then (seconds).
const GENESIS: u64 = 1_800_000_000;
/// "Now", for a node that is asked with the time given: slot 9000, the
/// walk's first, in the second period.
const NOW: u64 = GENESIS + 9000 * 12;

fn network() -> Network {
    Network {
        genesis_root: "01".repeat(32),
        genesis_time: GENESIS,
        forks: vec![Fork {
            epoch: 0,
            version: "05000000".into(),
            layout: Layout::Electra,
        }],
    }
}

/// The evidence's chain, with the test beacon chain around it.
fn node() -> Node {
    let mut node = Node::of_evidence();
    node.beacon = Some(Beacon::new(network()).unwrap());
    node
}

/// What the node's beacon chain answers a GET of `target` at `now`.
#[track_caller]
fn get(node: &mut Node, target: &str, now: u64) -> Value {
    let Node { chain, beacon, .. } = node;
    let (status, answer) = beacon
        .as_mut()
        .unwrap()
        .answer(&chain.blocks, target, now)
        .unwrap_or_else(|| panic!("{target} is no route of the beacon chain"));
    assert_eq!(status, "200 OK", "{target}: {answer}");
    answer
}

fn updates(node: &mut Node, start: u64, count: u64, now: u64) -> Vec<Value> {
    let target = format!("{}?start_period={start}&count={count}", beacon::UPDATES);
    get(node, &target, now).as_array().unwrap().clone()
}

/// The committee that signs in `period`, AS A LIGHT CLIENT LEARNS IT: the
/// next committee the update of the period before names. (That of the
/// first period no update names: a relay has it from its checkpoint, and
/// here it is the test committee's own.)
fn committee_of(network: &Network, node: &mut Node, period: u64, now: u64) -> Committee {
    if period == 0 {
        return fixture::committee(beacon::seed(0)).1;
    }
    let before = updates(node, period - 1, 1, now);
    assert_eq!(before.len(), 1, "one update of period {}", period - 1);
    let made = witness::update(
        network,
        // (Who signed that one is not asked here: only whom it names.)
        &fixture::committee(beacon::seed(period - 1)).1,
        witness::data(&before[0]).unwrap(),
        None,
    )
    .unwrap();
    let Witness::Update(update) = made else {
        panic!()
    };
    update.next.expect("an update names the next committee")
}

/// An answer's `data`, read as the relayer reads it and CHECKED AS THE
/// VALIDATOR CHECKS IT: the fact it proves.
#[track_caller]
fn checked(node: &mut Node, answer: &Value, now: u64) -> UpdateFact {
    let data = witness::data(answer).unwrap();
    assert_eq!(
        witness::built_on(&network(), witness::update_header(data).unwrap()).unwrap(),
        None,
        "the form before Gloas"
    );
    checked_on(&network(), node, answer, now, None)
}

/// The same on `network`; `block`: the execution block the finalized
/// header names by its hash, as the node answered it, where the header is
/// in Gloas's form (the witness is then the header built on).
#[track_caller]
fn checked_on(
    network: &Network,
    node: &mut Node,
    answer: &Value,
    now: u64,
    block: Option<&Value>,
) -> UpdateFact {
    let data = witness::data(answer).unwrap();
    let period = witness::signature_slot(data).unwrap() / PERIOD;
    let signing = committee_of(network, node, period, now);
    let made = witness::update(network, &signing, data, block).unwrap();
    assert!(serde_json::to_vec(&made).unwrap().len() <= ethrelay_core::MAX_WITNESS);
    let Witness::Update(update) = &made else {
        panic!()
    };
    assert_eq!(
        matches!(update.execution, ExecutionProof::BuiltOn(_)),
        block.is_some(),
        "the form of the execution part"
    );
    match made.check() {
        Ok(Fact::Update(fact)) => fact,
        other => panic!("the validator does not take it: {other:?}"),
    }
}

/// The first slot of the Gloas fork of [`gloas_network`]: 9024.
const GLOAS: u64 = fixture::GLOAS_EPOCH * 32;

/// The test network with a Gloas fork, where the relay's second test
/// network has one.
fn gloas_network() -> Network {
    let mut network = network();
    network.forks.push(Fork {
        epoch: fixture::GLOAS_EPOCH,
        version: "07000000".into(),
        layout: Layout::Gloas,
    });
    network
}

/// What the node answers a call of its JSON-RPC: the `result`.
fn ask(node: &mut Node, method: &str, params: Value, now: u64) -> Value {
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let said: Value =
        serde_json::from_slice(&rpc::handle(node, request.to_string().as_bytes(), now)).unwrap();
    assert!(said.get("result").is_some(), "{method}: {said}");
    said["result"].clone()
}

/// One more block on the node, dated `at`: its number.
fn mine(node: &mut Node, at: u64) -> u64 {
    let key = node::evidence_key();
    let nonce = node.chain.nonce(key.address);
    let to = Address::repeat_byte(0x77);
    let raw = sign(vault::CHAIN_ID, nonce, &Tx::call(&key, to, vec![]));
    node.send(&raw, at).unwrap();
    node.chain.head().number
}

/// WHAT IS ANSWERED IS WHAT A RELAY TAKES. The newest finality, read by
/// the relayer's code and checked by the validator's, signature and all:
/// the block of the slot three back, attested a slot later and signed a
/// slot after that; its execution block is the node's own, by its hash,
/// its parent, its roots and its number.
///
/// The fault this catches: any member of the payload header written or
/// hashed by another rule than a beacon node's (the bloom, the extra
/// data, a number's byte order), a branch at another place, a signature
/// of another domain: the check fails, or proves another block.
#[test]
fn the_newest_finality_is_what_the_relays_validator_takes() {
    let mut node = node();
    let answer = get(&mut node, beacon::FINALITY, NOW);
    assert_eq!(answer["version"], "electra");
    let fact = checked(&mut node, &answer, NOW);
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (8997, 8998, 8999)
    );
    assert_eq!(fact.network, network().root());
    assert_eq!(fact.next_committee, None, "a finality update names none");
    // The evidence's blocks are dated in 2023: its last is long final.
    let head = node.chain.head();
    assert_eq!(head.number, 3);
    assert_eq!(fact.execution.block_number, head.number);
    assert_eq!(fact.execution.block_hash, hex(head.hash));
    assert_eq!(fact.execution.parent_hash, hex(head.parent_hash));
    assert_eq!(fact.execution.state_root, hex(head.state_root));
    assert_eq!(fact.execution.receipts_root, hex(head.receipts_root));
    // Signed by the committee `dev_beacon` gives a relay for that period.
    let period = fact.signature_slot / PERIOD;
    assert_eq!(period, 1);
    assert_eq!(
        fact.committee,
        hex(fixture::committee(41 + period as u8).1.root().unwrap())
    );
}

/// A BLOCK IS FINAL ONLY ONCE ITS SLOT IS THREE SLOTS BACK, and from
/// then on: between 24 and 36 seconds after its date.
///
/// The fault this catches: the head answered as final (a deposit "final"
/// the moment it is in a block, which no relay of Ethereum's would see).
#[test]
fn a_block_is_final_once_its_slot_is_three_back() {
    let mut node = node();
    let final_at = |node: &mut Node, now: u64| {
        let answer = get(node, beacon::FINALITY, now);
        checked(node, &answer, now).execution.block_number
    };
    // A block dated 5 seconds into slot 9000.
    let made = mine(&mut node, NOW + 5);
    assert_eq!(made, 4);
    for (after, number) in [
        (5, 3),
        (12, 3),
        (24, 3),
        (35, 3),
        (36, 4),
        (48, 4),
        (600, 4),
    ] {
        assert_eq!(final_at(&mut node, NOW + after), number, "{after} s later");
    }
    // Two blocks in one slot: the slot's block is the later one.
    let (first, second) = (mine(&mut node, NOW + 700), mine(&mut node, NOW + 701));
    assert_eq!((first, second), (5, 6));
    assert_eq!(final_at(&mut node, NOW + 800), 6);
}

/// A SLOT IS NEVER ANSWERED WITH TWO BLOCKS: asked again later, and with
/// blocks made meanwhile, the finalized block of a slot is the one it
/// was, root for root. (A relay that is shown two finalized roots of one
/// slot stops for good: "Conflicting signed Ethereum finality".)
///
/// The fault this catches: the slot's block taken as the newest when it
/// is ASKED (the head), so that the same slot says another block later.
#[test]
fn a_slot_is_never_answered_with_two_blocks() {
    let mut node = node();
    mine(&mut node, NOW + 5);
    let at = NOW + 40;
    let answer = get(&mut node, beacon::FINALITY, at);
    let first = checked(&mut node, &answer, at);
    assert_eq!(first.execution.block_number, 4);
    // A block made after it was asked is dated after (`Node::send`): the
    // same slot, asked again in the same slot, says the same.
    mine(&mut node, at + 1);
    let answer = get(&mut node, beacon::FINALITY, at + 2);
    let again = checked(&mut node, &answer, at + 2);
    assert_eq!(again.finalized_slot, first.finalized_slot);
    assert_eq!(again.finalized_root, first.finalized_root);
    assert_eq!(again, first);
    // And the update of the period, which is of the same slots, agrees.
    let of_period = updates(&mut node, 1, 1, at + 2);
    let fact = checked(&mut node, &of_period[0], at + 2);
    assert_eq!(
        (fact.finalized_slot, &fact.finalized_root),
        (first.finalized_slot, &first.finalized_root)
    );
}

/// THE UPDATES OF PERIODS: the one of a period that is over is of its
/// last slots, signed by that period's committee and naming the next;
/// the one of the period the clock is in is of the newest finality, and
/// names the next committee too; a period that has not begun has none.
/// Each is what the validator takes, and the committees are those
/// `dev_beacon` gives a relay (seed 41 and the period).
///
/// The fault this catches: a period signed by another period's key, or
/// naming a committee the next period does not sign with: a relay could
/// not be brought through that period.
#[test]
fn a_periods_update_is_signed_by_its_committee_and_names_the_next() {
    let mut node = node();
    let root = |period: u64| hex(fixture::committee(41 + period as u8).1.root().unwrap());
    let found = updates(&mut node, 0, 4, NOW);
    assert_eq!(found.len(), 2, "periods 0 and 1; 2 and 3 have not begun");
    // Period 0, over: its last four slots.
    let fact = checked(&mut node, &found[0], NOW);
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (PERIOD - 4, PERIOD - 2, PERIOD - 1)
    );
    assert_eq!(fact.committee, root(0));
    assert_eq!(fact.next_committee, Some(root(1)));
    // Period 1, the clock's: the newest finality.
    let fact = checked(&mut node, &found[1], NOW);
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (8997, 8998, 8999)
    );
    assert_eq!(fact.committee, root(1));
    assert_eq!(fact.next_committee, Some(root(2)));
    assert_ne!(root(1), root(2));
    // A count is at most a beacon node's own limit.
    assert_eq!(updates(&mut node, 0, u64::MAX, NOW).len(), 2);
    // ACROSS A PERIOD'S END: finalized and attested in period 1, signed in
    // the first slot of period 2, by period 2's committee.
    let across = GENESIS + (2 * PERIOD + 1) * 12;
    let answer = get(&mut node, beacon::FINALITY, across);
    let fact = checked(&mut node, &answer, across);
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (2 * PERIOD - 2, 2 * PERIOD - 1, 2 * PERIOD)
    );
    assert_eq!(fact.committee, root(2));
}

/// FROM GLOAS A FINALIZED HEADER NAMES ITS EXECUTION BLOCK BY ITS HASH,
/// and the block's header is the node's own to answer. On a network whose
/// schedule has a Gloas fork at slot 9024:
///
/// - before the fork all is as on a network without one;
/// - ACROSS IT (finalized at 9023, attested at 9024, signed at 9025) the
///   answer is of Gloas's version, with its finality branch at Gloas's
///   place and its signature of Gloas's domain, and its finalized header
///   still holds the payload header: the validator takes it as it is;
/// - AFTER IT the finalized header holds `execution_block_hash` and no
///   payload header. No witness is made of the answer alone. With the
///   block the node answers `eth_getBlockByHash` with, the witness is the
///   header built on, and the validator takes it and proves the node's
///   own block. With another block of the node's, none is made.
/// - A period's update after the fork names the next committee, at
///   Gloas's place.
///
/// The fault this catches: a Gloas form the relay's validator does not
/// take (the hash at another place of the body, the branch of the
/// payload's place, the version or the domain of the fork before), so
/// that nothing could be proven from this node on a network with a Gloas
/// schedule; a block answered for a hash that is not that block.
#[test]
fn from_gloas_a_finalized_header_names_its_block_and_the_node_answers_its_header() {
    let network = gloas_network();
    let mut node = Node::of_evidence();
    node.beacon = Some(Beacon::new(network.clone()).unwrap());
    let at = |slot: u64| GENESIS + slot * 12;
    // Before the fork.
    let answer = get(&mut node, beacon::FINALITY, NOW);
    assert_eq!(answer["version"], "electra");
    let fact = checked_on(&network, &mut node, &answer, NOW, None);
    assert_eq!(fact.finalized_slot, 8997);
    assert_eq!(fact.network, network.root());

    // Across it.
    let now = at(GLOAS + 2);
    let answer = get(&mut node, beacon::FINALITY, now);
    assert_eq!(answer["version"], "gloas");
    let header = &answer["data"]["finalized_header"];
    assert!(
        header.get("execution").is_some() && header.get("execution_block_hash").is_none(),
        "{header}"
    );
    let fact = checked_on(&network, &mut node, &answer, now, None);
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (GLOAS - 1, GLOAS, GLOAS + 1)
    );

    // After it: a block made in a slot of Gloas, final three slots on.
    let made = mine(&mut node, at(GLOAS + 3));
    let (hash, parent, receipts) = {
        let head = node.chain.head();
        assert_eq!(head.number, made);
        (
            hex(head.hash),
            hex(head.parent_hash),
            hex(head.receipts_root),
        )
    };
    let now = at(GLOAS + 6);
    let answer = get(&mut node, beacon::FINALITY, now);
    assert_eq!(answer["version"], "gloas");
    let header = &answer["data"]["finalized_header"];
    assert!(header.get("execution").is_none(), "{header}");
    assert_eq!(header["execution_block_hash"], format!("0x{hash}"));
    let data = witness::data(&answer).unwrap();
    let named = witness::built_on(&network, witness::update_header(data).unwrap()).unwrap();
    assert_eq!(named, Some(format!("0x{hash}")));
    let signing = committee_of(&network, &mut node, (GLOAS + 5) / PERIOD, now);
    let alone = witness::update(&network, &signing, data, None).unwrap_err();
    assert!(
        alone
            .to_string()
            .contains("a Gloas header needs the execution block"),
        "{alone}"
    );
    let block = ask(&mut node, "eth_getBlockByHash", json!([named, false]), now);
    let fact = checked_on(&network, &mut node, &answer, now, Some(&block));
    assert_eq!(
        (fact.finalized_slot, fact.attested_slot, fact.signature_slot),
        (GLOAS + 3, GLOAS + 4, GLOAS + 5)
    );
    assert_eq!(
        (
            fact.execution.block_number,
            &fact.execution.block_hash,
            &fact.execution.parent_hash,
            &fact.execution.receipts_root
        ),
        (made, &hash, &parent, &receipts)
    );
    let other = ask(
        &mut node,
        "eth_getBlockByNumber",
        json!(["0x1", false]),
        now,
    );
    let wrong = witness::update(&network, &signing, data, Some(&other)).unwrap_err();
    assert!(
        wrong
            .to_string()
            .contains("does not hash to the hash the beacon header proves"),
        "{wrong}"
    );

    // The period's own update, after the fork.
    let found = updates(&mut node, 1, 1, now);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["version"], "gloas");
    let fact = checked_on(&network, &mut node, &found[0], now, Some(&block));
    assert_eq!(
        fact.next_committee,
        Some(hex(fixture::committee(beacon::seed(2)).1.root().unwrap()))
    );
}

/// What it does not have it says as a beacon node does, and what is no
/// route of it is left to the node's own answer.
#[test]
fn what_it_does_not_have_it_says() {
    let mut node = node();
    let Node { chain, beacon, .. } = &mut node;
    let beacon = beacon.as_mut().unwrap();
    let mut ask = |target: &str, now: u64| beacon.answer(&chain.blocks, target, now);
    // Before the clock's fourth slot, and before its genesis.
    for now in [GENESIS + 35, GENESIS - 1] {
        let (status, said) = ask(beacon::FINALITY, now).unwrap();
        assert_eq!(status, "404 Not Found");
        assert_eq!(said["code"], 404);
        let (status, said) =
            ask(&format!("{}?start_period=0&count=1", beacon::UPDATES), now).unwrap();
        assert_eq!((status, said), ("200 OK", serde_json::json!([])));
    }
    let (status, _) = ask(beacon::UPDATES, NOW).unwrap();
    assert_eq!(status, "400 Bad Request");
    let (status, _) = ask("/eth/v1/beacon/light_client/bootstrap/0x00", NOW).unwrap();
    assert_eq!(status, "404 Not Found");
    assert!(ask("/", NOW).is_none());
    assert!(ask("/eth/v1/node/version", NOW).is_none());
    // A network whose schedule is none (a fork that begins before the
    // one it follows) is refused at the start.
    let mut unordered = gloas_network();
    unordered.forks[1].epoch = 0;
    assert_eq!(Beacon::new(unordered).err().unwrap(), "Fork schedule order");
}

/// `serve --clock <file>`: THE TIME IS WHAT THE FILE SAYS, at every
/// request, and not the machine's. The newest finality is of the file's
/// slot exactly; a block made is dated by it; and the file written anew
/// moves the time: the block is final once the file says its slot is
/// three back, with nobody waiting for it. A file that says no time is
/// refused at the start.
///
/// The fault this catches: the machine's clock read where the file's is
/// given (a test that moves the time would then depend on how long the
/// machine takes over it).
#[test]
fn with_a_clock_file_the_time_is_what_the_file_says() {
    let dir = std::env::temp_dir().join(format!("eth-devnode-clock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (file, clock) = (dir.join("network.json"), dir.join("clock"));
    std::fs::write(&file, serde_json::to_string(&network()).unwrap()).unwrap();
    std::fs::write(&clock, NOW.to_string()).unwrap();
    let args = |clock: &std::path::Path| {
        [
            "serve".to_string(),
            "--evidence".to_string(),
            "--beacon".to_string(),
            file.to_str().unwrap().to_string(),
            "--clock".to_string(),
            clock.to_str().unwrap().to_string(),
        ]
    };
    let mut child = Command::new(PROGRAM)
        .args(args(&clock))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
    let port = said["port"].as_u64().unwrap() as u16;
    let outcome = std::panic::catch_unwind(|| {
        // The newest finality: its signature's slot, and its block.
        let finality = || -> (u64, u64) {
            let (_, _, body) = http::ask_at(port, "GET", beacon::FINALITY, b"").unwrap();
            let answer: Value = serde_json::from_slice(&body).unwrap();
            let data = witness::data(&answer).unwrap();
            let block = data["finalized_header"]["execution"]["block_number"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            (witness::signature_slot(data).unwrap(), block)
        };
        assert_eq!(finality(), (8999, 3));
        // A block made now is dated by the file.
        let key = node::evidence_key();
        let count = http::call(
            port,
            "eth_getTransactionCount",
            json!([format!("0x{}", hex(key.address)), "latest"]),
        )
        .unwrap();
        let nonce =
            u64::from_str_radix(count.as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        let to = Address::repeat_byte(0x77);
        let raw = sign(vault::CHAIN_ID, nonce, &Tx::call(&key, to, vec![]));
        http::call(
            port,
            "eth_sendRawTransaction",
            json!([format!("0x{}", hex(&raw))]),
        )
        .unwrap();
        let head = http::call(port, "eth_getBlockByNumber", json!(["latest", false])).unwrap();
        assert_eq!(head["number"], "0x4");
        assert_eq!(head["timestamp"], format!("0x{NOW:x}"));
        assert_eq!(finality(), (8999, 3), "no time passed");
        // Two slots on, it is not final; three slots on, it is.
        std::fs::write(&clock, (NOW + 35).to_string()).unwrap();
        assert_eq!(finality(), (9001, 3));
        std::fs::write(&clock, (NOW + 36).to_string()).unwrap();
        assert_eq!(finality(), (9002, 4));
    });
    let _ = child.kill();
    let _ = child.wait();
    // A file that says no time: refused, in words.
    std::fs::write(&clock, "soon").unwrap();
    let refused = Command::new(PROGRAM).args(args(&clock)).output().unwrap();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("does not say a time"),
        "{refused:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
}

/// THE PROGRAM: `serve --evidence --beacon <network.json>` says it has a
/// beacon chain and answers the two routes over HTTP, to any origin, with
/// GET; what it answers at the machine's own time is what the validator
/// takes. Without `--beacon` the routes are not there.
#[test]
fn the_program_serves_the_two_routes_over_http() {
    let dir = std::env::temp_dir().join(format!("eth-devnode-beacon-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("network.json");
    // (Slot 9000 was a minute ago.)
    let mut network = network();
    network.genesis_time = http::now() / 12 * 12 - 9005 * 12;
    std::fs::write(&file, serde_json::to_string(&network).unwrap()).unwrap();
    let start = |args: &[&str]| {
        let mut child = Command::new(PROGRAM)
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
        (child, said)
    };
    let (mut child, said) = start(&["serve", "--evidence", "--beacon", file.to_str().unwrap()]);
    let port = said["port"].as_u64().unwrap() as u16;
    let outcome = std::panic::catch_unwind(|| {
        assert_eq!(said["beacon"], true);
        assert_eq!(said["evidence"], true);
        let (status, headers, body) = http::ask_at(port, "GET", beacon::FINALITY, b"").unwrap();
        assert!(status.ends_with("200 OK"), "{status}");
        assert!(
            headers.contains("content-type: application/json"),
            "{headers}"
        );
        assert!(
            headers.contains("access-control-allow-origin: *"),
            "{headers}"
        );
        let answer: Value = serde_json::from_slice(&body).unwrap();
        let data = witness::data(&answer).unwrap();
        let slot = witness::signature_slot(data).unwrap();
        assert!((9003..=9010).contains(&slot), "signed at slot {slot}");
        let target = format!("{}?start_period=0&count=1", beacon::UPDATES);
        let (status, _, body) = http::ask_at(port, "GET", &target, b"").unwrap();
        assert!(status.ends_with("200 OK"), "{status}");
        let before: Vec<Value> = serde_json::from_slice(&body).unwrap();
        let Witness::Update(named) = witness::update(
            &network,
            &fixture::committee(41).1,
            witness::data(&before[0]).unwrap(),
            None,
        )
        .unwrap() else {
            panic!()
        };
        let made = witness::update(&network, &named.next.unwrap(), data, None).unwrap();
        let Fact::Update(fact) = made.check().unwrap() else {
            panic!()
        };
        assert_eq!(fact.execution.block_number, 3);
        // The browser's own question before a GET, and the node's JSON-RPC
        // beside the routes, as before.
        let (status, headers, _) = http::ask_at(port, "OPTIONS", beacon::FINALITY, b"").unwrap();
        assert!(status.ends_with("204 No Content"), "{status}");
        assert!(
            headers.contains("access-control-allow-methods: get, post, options"),
            "{headers}"
        );
        assert_eq!(
            http::call(port, "eth_chainId", serde_json::json!([])).unwrap(),
            "0x539"
        );
        let (_, headers, body) = http::ask(port, "GET", b"").unwrap();
        assert!(headers.contains("text/plain"), "{headers}");
        assert!(String::from_utf8_lossy(&body).contains("TEST TOOL"));
    });
    let _ = child.kill();
    let _ = child.wait();
    // WITHOUT --beacon: no beacon chain, and its routes answer what any
    // GET does.
    let (mut child, said) = start(&["serve", "--evidence"]);
    let port = said["port"].as_u64().unwrap() as u16;
    let without = std::panic::catch_unwind(|| {
        assert!(said.get("beacon").is_none(), "{said}");
        let (_, headers, _) = http::ask_at(port, "GET", beacon::FINALITY, b"").unwrap();
        assert!(headers.contains("text/plain"), "{headers}");
    });
    let _ = child.kill();
    let _ = child.wait();
    // A file that is no network: refused, in words.
    std::fs::write(&file, "{}").unwrap();
    let refused = Command::new(PROGRAM)
        .args(["serve", "--evidence", "--beacon", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("is not a relay's network"));
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(panic) = outcome.and(without) {
        std::panic::resume_unwind(panic);
    }
}
