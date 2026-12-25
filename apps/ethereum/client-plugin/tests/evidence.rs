//! WHAT A PERSON'S OWN PROOF IS MADE OF (`evidence`, `trie`), held to what
//! the plugin did not make:
//! - Ethereum's own answers of 21 December 2026 (`tests/data`, whose
//!   README says where each is from): a finality update of mainnet's sync
//!   committee, whose SIGNATURE IS CHECKED HERE by the relay's validator's
//!   own code (`ethrelay_core` with `bls`, which the tests link and the
//!   wasm does not); three of mainnet's headers, which hash into one
//!   another and into what that update proves; and every receipt of one
//!   mainnet block, whose trie has the root its header names;
//! - the bridge's test evidence (`relay-fixture.json`), whose vault and
//!   deposits are the checked-in contract's, run in an EVM;
//! - the validator's check itself, for every witness the tree keeps.
//!
//! Nothing here asks anybody: these are the rules. That they are applied
//! before anything is published is `tests/own.rs`.

use ethereum_client_plugin::evidence::{self, Relay};
use ethereum_client_plugin::trie;
use ethrelay_core::{
    keccak, Bootstrap, Committee, Fact, Network, ReceiptProof, Update, Witness, PERIOD,
};
use serde_json::{json, Value};

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}
fn fixture() -> Value {
    json_of(include_str!(
        "../../../eth-relay/core/fixtures/relay-fixture.json"
    ))
}

/// Mainnet as the relay's own saved checkpoint has it: its genesis and
/// its fork schedule from Deneb on.
fn mainnet() -> Network {
    let saved = include_str!("../../../eth-relay/core/fixtures/mainnet-bootstrap.json");
    let Witness::Bootstrap(Bootstrap { network, .. }) = serde_json::from_str(saved).unwrap() else {
        panic!()
    };
    network
}
/// `light_client/finality_update`, as mainnet answered: slot 15,923,904
/// is final, signed at 15,923,973, in period 1943.
fn finality() -> Value {
    json_of(include_str!("data/mainnet-finality.json"))
}
/// `light_client/updates?start_period=1942&count=1`, as answered: the
/// update of period 1942, which names the committee of 1943.
fn update_1942() -> Value {
    json_of(include_str!("data/mainnet-update-1942.json"))[0].take()
}
/// The committee of period 1942: what the update of 1941 names as next.
fn committee_1942() -> Committee {
    let answer = json_of(include_str!("data/mainnet-committee-1942.json"));
    evidence::next_committee(&answer[0]["data"]).unwrap()
}
fn committee_1943() -> Committee {
    evidence::next_committee(&update_1942()["data"]).unwrap()
}
/// `eth_getBlockByNumber` of mainnet's blocks 26,683,310 to 26,683,312,
/// as answered (their lists emptied): the last is the block the finality
/// update above proves.
fn headers() -> Vec<Value> {
    json_of(include_str!("data/mainnet-headers.json"))
        .as_array()
        .unwrap()
        .clone()
}
/// Mainnet's block 26,683,286: its header and its six receipts.
fn block() -> (Value, Vec<Value>) {
    let mut saved = json_of(include_str!("data/mainnet-block-26683286.json"));
    let receipts = saved["receipts"].as_array().unwrap().clone();
    (saved["block"].take(), receipts)
}
fn plain(value: &Value) -> String {
    value.as_str().unwrap().trim_start_matches("0x").to_string()
}

// ---------------------------------------------------------------------------
// A FINALITY UPDATE
// ---------------------------------------------------------------------------

/// The faults this catches: a witness made of a beacon node's answer that
/// the validator would refuse (a member read wrongly, the payload header's
/// roots, a branch at the wrong place); a fact said here that is not the
/// one the validator makes of it (the claim would not be found, and the
/// transaction refused); a committee taken from the wrong update.
#[test]
fn mainnets_finality_update_becomes_a_witness_the_validator_takes_signature_and_all() {
    let network = mainnet();
    let answer = finality();
    let data = evidence::data(&answer).unwrap();
    assert_eq!(evidence::signature_slot(data).unwrap() / PERIOD, 1943);
    // (Before Gloas the update holds all of the witness.)
    assert_eq!(evidence::built_on(&network, data).unwrap(), None);
    let (update, fact) = evidence::update(&network, &committee_1943(), data, None).unwrap();
    assert_eq!(
        (fact.finalized_slot, fact.execution.block_number),
        (15_923_904, 26_683_312)
    );
    assert_eq!(
        fact.execution.block_hash,
        "93d2a0165a9825020b332bcf19380c685f9d2745018e55869babf5d12256857b"
    );
    // THE VALIDATOR'S OWN CHECK, with mainnet's committee's signature:
    // the same fact.
    let witness = Witness::Update(update);
    assert_eq!(witness.check().unwrap(), Fact::Update(fact.clone()));
    assert_eq!(evidence::checked(&witness).unwrap(), Fact::Update(fact));
    assert!(serde_json::to_vec(&witness).unwrap().len() <= ethrelay_core::MAX_WITNESS);

    // Signed by another period's committee: every branch still holds, and
    // only the signature tells. THAT IS THE VALIDATOR'S TO FIND: here the
    // committee is held to the root the relay holds ([`Relay::after`]).
    let (update, _) = evidence::update(&network, &committee_1942(), data, None).unwrap();
    assert_eq!(
        Witness::Update(update).check().unwrap_err(),
        "Invalid Ethereum BLS signature"
    );
}

/// Every finality update the tree keeps (the test beacon chain's, on both
/// test networks, across a fork and a rotation; Sepolia's after its Gloas
/// fork; mainnet's): what is checked here says the fact the validator
/// says. And each altered in each of its parts is refused here in the
/// validator's own words, but for the signature, which only it reads.
///
/// The faults this catches: a check left out here (a transaction would be
/// paid for and refused); a fact that differs.
#[test]
fn what_is_checked_here_is_what_the_validator_checks_less_the_signature() {
    let fixture = fixture();
    let mut updates: Vec<(String, Witness)> = vec![];
    for (set, proofs) in [
        ("", &fixture["proofs"]),
        ("gloas ", &fixture["gloas"]["proofs"]),
    ] {
        for (name, proof) in proofs.as_object().unwrap() {
            let witness: Witness = serde_json::from_value(proof["witness"].clone()).unwrap();
            updates.push((format!("{set}{name}"), witness));
        }
    }
    for (name, saved) in [
        (
            "sepolia-before",
            include_str!("../../../eth-relay/core/fixtures/sepolia-before.json"),
        ),
        (
            "sepolia-after",
            include_str!("../../../eth-relay/core/fixtures/sepolia-after.json"),
        ),
        (
            "mainnet-finality",
            include_str!("../../../eth-relay/core/fixtures/mainnet-finality.json"),
        ),
    ] {
        updates.push((name.to_string(), serde_json::from_str(saved).unwrap()));
    }
    let (mut seen, mut without_next) = (0, 0);
    for (name, witness) in &updates {
        let here = evidence::checked(witness);
        match witness {
            // (What sets the bridge up is not a client's to publish.)
            Witness::Bootstrap(_) | Witness::Account(_) => {
                assert!(here.unwrap_err().contains("operator"), "{name}");
                continue;
            }
            _ => assert_eq!(here, witness.check(), "{name}"),
        }
        let Witness::Update(update) = witness else {
            continue;
        };
        seen += 1;
        let altered: Vec<(&str, Update)> = vec![
            ("the finality branch", {
                let mut u = update.clone();
                u.finality_branch[0] = "11".repeat(32);
                u
            }),
            ("the finalized header", {
                let mut u = update.clone();
                u.finalized.proposer_index += 1;
                u
            }),
            ("the attested state", {
                let mut u = update.clone();
                u.attested.state_root = "22".repeat(32);
                u
            }),
            ("the slots' order", {
                let mut u = update.clone();
                u.signature_slot = u.attested.slot;
                u
            }),
            ("an attested header before the finalized one", {
                let mut u = update.clone();
                u.attested.slot = u.finalized.slot - 1;
                u
            }),
            ("a finalized header of slot 0", {
                let mut u = update.clone();
                u.finalized.slot = 0;
                u
            }),
            ("too few signers", {
                let mut u = update.clone();
                u.bits = format!("{}{}", "ff".repeat(42), "00".repeat(22));
                u
            }),
            ("a key that is not one", {
                let mut u = update.clone();
                u.committee.pubkeys[7] = "abcd".to_string();
                u
            }),
            ("the execution block", {
                let mut u = update.clone();
                match &mut u.execution {
                    ethrelay_core::ExecutionProof::Payload(e) => e.fields[3] = "33".repeat(32),
                    ethrelay_core::ExecutionProof::BuiltOn(b) => b.branch[0] = "33".repeat(32),
                }
                u
            }),
            ("the network", {
                let mut u = update.clone();
                u.network.forks.clear();
                u
            }),
        ];
        for (what, update) in altered {
            let witness = Witness::Update(update);
            let (here, there) = (evidence::checked(&witness), witness.check());
            assert!(here.is_err(), "{name}, {what}: taken here");
            assert_eq!(here, there, "{name}, {what}");
        }
        // The next committee's branch, where it names one.
        if update.next.is_some() {
            let mut u = update.clone();
            u.next_branch[0] = "44".repeat(32);
            let witness = Witness::Update(u);
            assert_eq!(evidence::checked(&witness), witness.check(), "{name}");
            assert_eq!(
                evidence::checked(&witness).unwrap_err(),
                "Merkle branch mismatch",
                "{name}"
            );
        }
        // A next committee's branch where no next committee is named.
        if update.next.is_none() {
            let mut u = update.clone();
            u.next_branch = vec!["44".repeat(32)];
            let witness = Witness::Update(u);
            assert_eq!(evidence::checked(&witness), witness.check(), "{name}");
            assert_eq!(
                evidence::checked(&witness).unwrap_err(),
                "Unexpected next committee branch",
                "{name}"
            );
            without_next += 1;
        }
        // TWO THIRDS, TO THE SIGNER: 341 of the 512 are too few, and 342
        // are enough (the validator then reads the signature, which these
        // 342 did not make).
        let signed_by = |count: usize| {
            let mut bits = [0u8; 64];
            for signer in 0..count {
                bits[signer / 8] |= 1 << (signer % 8);
            }
            hex::encode(bits)
        };
        let mut u = update.clone();
        u.bits = signed_by(341);
        let witness = Witness::Update(u);
        assert_eq!(evidence::checked(&witness), witness.check(), "{name}");
        assert_eq!(
            evidence::checked(&witness).unwrap_err(),
            "Sync committee lacks supermajority",
            "{name}"
        );
        let mut u = update.clone();
        u.bits = signed_by(342);
        let witness = Witness::Update(u);
        assert!(evidence::checked(&witness).is_ok(), "{name}");
        assert!(witness.check().is_err(), "{name}");
        // A signature of another length than a signature's.
        let mut u = update.clone();
        u.signature = "ab".repeat(95);
        let witness = Witness::Update(u);
        assert!(evidence::checked(&witness).is_err(), "{name}");
        assert_eq!(evidence::checked(&witness), witness.check(), "{name}");
        // THE SIGNATURE ALONE: the validator refuses it, and nothing here
        // reads it beyond its length.
        let mut u = update.clone();
        let mut signature = hex::decode(&u.signature).unwrap();
        signature[95] ^= 1;
        u.signature = hex::encode(signature);
        let witness = Witness::Update(u);
        assert!(witness.check().is_err(), "{name}");
        assert!(evidence::checked(&witness).is_ok(), "{name}");
    }
    assert_eq!(seen, 9, "every update the tree keeps was held");
    assert!(without_next > 0, "no update without a next committee");
}

/// The relay's own rules for an update (apps/eth-relay/service), as they
/// are applied here before a transaction is spent: mainnet's relay in
/// period 1942, which was never shown the next committee, is brought to
/// 1943 by the update of 1942 and then the finality update, in that
/// order and no other; and what would be refused, or would STOP the
/// relay for good, is said.
///
/// The faults this catches: a finality update offered that the relay
/// refuses ("Unauthenticated signing committee or skipped period"); a
/// beacon node's committee taken on its word; an update published that
/// names another block for the slot the relay holds, which stops the
/// relay for everybody.
#[test]
fn an_update_is_offered_only_where_the_relays_own_rules_take_it() {
    let network = mainnet();
    let root = |committee: &Committee| hex::encode(committee.root().unwrap());
    let (c42, c43) = (committee_1942(), committee_1943());
    let period = update_1942();
    let period = evidence::data(&period).unwrap();
    assert_eq!(evidence::signature_slot(period).unwrap() / PERIOD, 1942);
    let (_, of_1942) = evidence::update(&network, &c42, period, None).unwrap();
    let answer = finality();
    let (_, last) =
        evidence::update(&network, &c43, evidence::data(&answer).unwrap(), None).unwrap();
    // (The relay came into 1942 by the very block that period's update
    // names as final, shown without a next committee: as a beacon node's
    // `finality_update` shows one.)
    let behind = Relay {
        network: network.clone(),
        period: 1942,
        current: root(&c42),
        next: None,
        slot: of_1942.finalized_slot,
        root: of_1942.finalized_root.clone(),
    };
    // The finality update alone: signed in 1943, for which the relay
    // holds no committee yet.
    let refused = behind.after(&last).unwrap_err();
    assert!(refused.contains("holds no committee"), "{refused}");
    // The update of 1942 first: the relay learns the next committee.
    let taught = behind.after(&of_1942).unwrap();
    assert_eq!(
        (
            taught.period,
            taught.current.as_str(),
            taught.next.as_deref()
        ),
        (1942, root(&c42).as_str(), Some(root(&c43).as_str()))
    );
    // Then finality: the relay is in 1943, with its committee.
    let now = taught.after(&last).unwrap();
    assert_eq!(
        (now.period, now.current.as_str(), now.slot),
        (1943, root(&c43).as_str(), 15_923_904)
    );
    assert_eq!(now.root, last.finalized_root);
    // The same again changes nothing and is taken (a proof sent twice).
    assert_eq!(now.after(&last).unwrap(), now);

    // A RELAY THAT HOLDS A LATER BLOCK OF 1942 and was never shown the
    // next committee takes neither: the period's update is of a block
    // before the one it holds (mainnet's is of the period's first slot).
    let mut late = behind.clone();
    late.slot += 64;
    let refused = late.after(&of_1942).unwrap_err();
    assert!(
        refused.contains("before the one the relay holds"),
        "{refused}"
    );
    assert!(late.after(&last).is_err());

    // A COMMITTEE THE RELAY DOES NOT HOLD for the period.
    let mut other = taught.clone();
    other.next = Some("ab".repeat(32));
    let refused = other.after(&last).unwrap_err();
    assert!(refused.contains("another committee"), "{refused}");
    // Another network than the relay follows.
    let mut elsewhere = taught.clone();
    elsewhere.network.genesis_time += 1;
    let refused = elsewhere.after(&last).unwrap_err();
    assert!(refused.contains("another Ethereum network"), "{refused}");
    // Finality before what the relay holds.
    let mut ahead = now.clone();
    ahead.slot += 1;
    assert!(ahead.after(&last).is_err());
    // ANOTHER BLOCK FOR THE SLOT THE RELAY HOLDS: never published.
    let mut forked = now.clone();
    forked.root = "cd".repeat(32);
    let refused = forked.after(&last).unwrap_err();
    assert!(refused.contains("would stop the relay"), "{refused}");
    // Another next committee than the one held: the same.
    let mut conflicting = taught.clone();
    conflicting.next = Some("ef".repeat(32));
    let refused = conflicting.after(&of_1942).unwrap_err();
    assert!(refused.contains("would stop the relay"), "{refused}");
}

// ---------------------------------------------------------------------------
// THE HEADERS
// ---------------------------------------------------------------------------

/// WHAT MUST HOLD: a header that does not link is refused.
///
/// Mainnet's three headers link into the block the finality update
/// proves, each by its own hash, which is made here. The faults this
/// catches: the node's `hash` member believed; a member of the header
/// altered (the receipts root above all: a made-up root would then be
/// "proven"); another block answered; a header of a form this code does
/// not know, encoded short.
#[test]
fn a_header_is_taken_only_if_it_hashes_to_what_its_child_names() {
    let answer = finality();
    let (_, proven) = evidence::update(
        &mainnet(),
        &committee_1943(),
        evidence::data(&answer).unwrap(),
        None,
    )
    .unwrap();
    let blocks = headers();
    // The block finality proves, then its parent, then that one's.
    let (_, top) = evidence::header(&blocks[2], &proven.execution.block_hash).unwrap();
    assert_eq!(top, proven.execution);
    let (encoded, middle) = evidence::header(&blocks[1], &top.parent_hash).unwrap();
    let (_, bottom) = evidence::header(&blocks[0], &middle.parent_hash).unwrap();
    assert_eq!(
        (top.block_number, middle.block_number, bottom.block_number),
        (26_683_312, 26_683_311, 26_683_310)
    );
    // What a step of it carries is what the validator reads.
    let step = evidence::header_step(&encoded, &top.block_hash).unwrap();
    assert_eq!(step["fact"]["fact"]["block_hash"], json!(middle.block_hash));
    assert_eq!(step["child"], json!(top.block_hash));
    assert_eq!(
        Witness::Header(encoded.clone()).check().unwrap(),
        Fact::Header(middle.clone())
    );

    // ANOTHER BLOCK in its place.
    let refused = evidence::header(&blocks[0], &top.parent_hash).unwrap_err();
    assert!(refused.contains("does not hash to"), "{refused}");
    // ONE MEMBER ALTERED, the node's `hash` member still saying the hash
    // that is wanted.
    for member in [
        "receiptsRoot",
        "stateRoot",
        "parentHash",
        "gasUsed",
        "requestsHash",
    ] {
        let mut lying = blocks[1].clone();
        let was = lying[member].as_str().unwrap().to_string();
        let last = if was.ends_with('1') { "2" } else { "1" };
        lying[member] = json!(format!("{}{last}", &was[..was.len() - 1]));
        assert_eq!(plain(&lying["hash"]), top.parent_hash);
        let refused = evidence::header(&lying, &top.parent_hash).unwrap_err();
        assert!(refused.contains("does not hash to"), "{member}: {refused}");
    }
    // A member left out.
    let mut short = blocks[1].clone();
    short.as_object_mut().unwrap().remove("requestsHash");
    assert!(evidence::header(&short, &top.parent_hash).is_err());
}

// ---------------------------------------------------------------------------
// THE RECEIPTS
// ---------------------------------------------------------------------------

/// The witness of log `log` of the receipt at `place`, as `receipt_steps`
/// makes one.
fn proof_of(receipts: &[Value], place: usize, log: u32) -> ReceiptProof {
    let items: Vec<Vec<u8>> = receipts
        .iter()
        .map(|receipt| evidence::receipt_item(receipt).unwrap())
        .collect();
    let built = trie::list(&items, Some(place), keccak);
    ReceiptProof {
        receipts_root: hex::encode(built.root),
        transaction_index: place as u64,
        log_index: log,
        nodes: built.nodes.iter().map(hex::encode).collect(),
    }
}

/// WHAT MUST HOLD: a receipt whose trie root is not the header's is never
/// published.
///
/// The six receipts of mainnet's block 26,683,286 make the root its
/// header names, and every log of every one is proven to the validator's
/// own code and says what the node said. The same receipts with one
/// altered, one left out, two swapped or one more are not that block's,
/// and no step is made of them.
///
/// The faults this catches: a receipt encoded in another form than the
/// trie holds (its type's byte, its status, a log); the root never held
/// to the header's, so that a node's made-up deposit would be published;
/// a proof whose nodes the validator does not take.
#[test]
fn a_blocks_receipts_are_taken_only_if_their_trie_has_the_headers_root() {
    let (block, receipts) = block();
    let (_, header) = evidence::header(&block, block["hash"].as_str().unwrap()).unwrap();
    assert_eq!(header.block_number, 26_683_286);
    let vault = [0xaa; 20];
    // As answered: the header's root. (No deposit of the bridge's vault
    // is in a mainnet block: no step, and no refusal.)
    let hash = &header.block_hash;
    let made = evidence::receipt_steps(&receipts, 3, &header.receipts_root, hash, &[], &vault);
    assert_eq!(made, Ok(vec![]));
    // Every log of every receipt: proven, and what the node said.
    let mut logs = 0;
    for (place, receipt) in receipts.iter().enumerate() {
        for (index, log) in receipt["logs"].as_array().unwrap().iter().enumerate() {
            let proof = proof_of(&receipts, place, index as u32);
            assert_eq!(proof.receipts_root, header.receipts_root);
            let fact = proof.check().unwrap();
            assert_eq!(fact.address, plain(&log["address"]));
            assert_eq!(fact.data, plain(&log["data"]));
            assert_eq!(
                fact.topics,
                log["topics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(plain)
                    .collect::<Vec<_>>()
            );
            logs += 1;
        }
    }
    assert_eq!(logs, 108);

    let refused = |receipts: &[Value]| {
        let said = evidence::receipt_steps(receipts, 3, &header.receipts_root, hash, &[], &vault)
            .unwrap_err();
        assert!(said.contains("are not this block's"), "{said}");
    };
    // ONE LOG'S DATA ALTERED by a digit.
    let mut lying = receipts.clone();
    let data = lying[3]["logs"][0]["data"].as_str().unwrap().to_string();
    let last = if data.ends_with('0') { "1" } else { "0" };
    lying[3]["logs"][0]["data"] = json!(format!("{}{last}", &data[..data.len() - 1]));
    refused(&lying);
    // A log's emitter altered: a deposit "from the vault" that is not.
    let mut lying = receipts.clone();
    lying[3]["logs"][0]["address"] = json!(format!("0x{}", "aa".repeat(20)));
    refused(&lying);
    // A failed transaction said to have done what it said.
    let mut lying = receipts.clone();
    lying[2]["status"] = json!("0x0");
    refused(&lying);
    // One left out, two swapped, one more.
    refused(&receipts[..5]);
    let mut swapped = receipts.clone();
    swapped.swap(1, 2);
    refused(&swapped);
    let mut more = receipts.clone();
    more.push(receipts[5].clone());
    refused(&more);
    // A place beyond the block's receipts.
    let said = evidence::receipt_steps(&receipts, 6, &header.receipts_root, hash, &[], &vault);
    assert!(said.unwrap_err().contains("no receipt at"));
}

/// A receipt as an Ethereum node answers it, of the test evidence's
/// deposit: its one log is the fixture's proven fact.
fn receipt_of(fact: &Value) -> Value {
    json!({
        "type": "0x2", "status": "0x1", "cumulativeGasUsed": "0x5208",
        "logsBloom": format!("0x{}", "00".repeat(256)),
        "logs": [{
            "address": format!("0x{}", fact["address"].as_str().unwrap()),
            "topics": fact["topics"].as_array().unwrap().iter()
                .map(|topic| json!(format!("0x{}", topic.as_str().unwrap()))).collect::<Vec<_>>(),
            "data": format!("0x{}", fact["data"].as_str().unwrap()),
        }],
    })
}

/// WHAT MUST HOLD: a deposit of another vault's is refused.
///
/// The test evidence's deposit (the checked-in vault's own event, run in
/// an EVM) is a deposit into that vault, by the rule the bridge's service
/// reads one with, and is no deposit into any other. The same event of
/// another contract, the vault's other events and a log with a second
/// topic are none.
///
/// The faults this catches: the emitter not compared (anybody's contract
/// can write the event, with any account and any amount in it); another
/// event of the vault's read as a deposit.
#[test]
fn a_deposit_is_one_only_by_the_bridges_own_rule_for_its_own_vault() {
    let fixture = fixture();
    let vault: [u8; 20] = hex::decode(fixture["evm"]["vault"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let fact = &fixture["proofs"]["deposit"]["fact"]["fact"];
    let receipt = receipt_of(fact);
    let found = evidence::deposits(&receipt, &vault);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].log, found[0].id, found[0].units, found[0].coin),
        (0, 1, 1_000_000, [0; 20])
    );
    // (The account it is for: the walk's `alicesmith`.)
    assert_eq!(
        psibase::AccountNumber::new(found[0].owner).to_string(),
        "alicesmith"
    );
    // A coin's deposit names the coin.
    let coin = evidence::deposits(
        &receipt_of(&fixture["proofs"]["deposit_coin"]["fact"]["fact"]),
        &vault,
    );
    assert_eq!(
        hex::encode(coin[0].coin),
        fixture["evm"]["coins"][0]["contract"].as_str().unwrap()
    );

    // ANOTHER VAULT'S: the bridge is bound to a vault that differs in one
    // bit, and the very same event is nothing to it.
    let mut other = vault;
    other[19] ^= 1;
    assert_eq!(evidence::deposits(&receipt, &other), vec![]);
    // The same event, written by another contract.
    let mut elsewhere = receipt.clone();
    elsewhere["logs"][0]["address"] = json!(format!("0x{}", hex::encode(other)));
    assert_eq!(evidence::deposits(&elsewhere, &vault), vec![]);
    // The vault's other events: a coin's registration, a batch's execution.
    for name in ["registered_coin", "completed", "config"] {
        let event = receipt_of(&fixture["proofs"][name]["fact"]["fact"]);
        assert_eq!(evidence::deposits(&event, &vault), vec![], "{name}");
    }
    // A second topic.
    let mut indexed = receipt.clone();
    let topic = indexed["logs"][0]["topics"][0].clone();
    indexed["logs"][0]["topics"]
        .as_array_mut()
        .unwrap()
        .push(topic);
    assert_eq!(evidence::deposits(&indexed, &vault), vec![]);
    // Two deposits in one transaction, after a stranger's log: both, each
    // by its place among the logs.
    let mut twice = receipt.clone();
    let (log, strange) = (receipt["logs"][0].clone(), elsewhere["logs"][0].clone());
    twice["logs"] = json!([strange, log, log]);
    let found = evidence::deposits(&twice, &vault);
    assert_eq!(found.iter().map(|d| d.log).collect::<Vec<_>>(), vec![1, 2]);
}

/// WHAT OF A RECEIPT CANNOT BE READ IS SAID, and nothing is made of it: a
/// receipt is an outside node's answer, and each part of it is read to its
/// form before it is encoded.
///
/// The fault this catches: a part of another form encoded as it came (a
/// bloom filter of another length, a topic that is not a word, a type
/// that is no type's byte), so that what is hashed is not what a receipts
/// trie holds and the refusal, where there is one, speaks of the block's
/// root and not of the node's answer.
#[test]
fn a_receipt_whose_parts_cannot_be_read_is_refused_in_words() {
    let fixture = fixture();
    let receipt = receipt_of(&fixture["proofs"]["deposit"]["fact"]["fact"]);
    assert!(evidence::receipt_item(&receipt).is_ok());
    let gone = |from: &mut Value, name: &str| {
        from.as_object_mut().unwrap().remove(name);
    };
    #[allow(clippy::type_complexity)]
    let cases: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
        (
            "a status that is no number",
            Box::new(|r| r["status"] = json!("yes")),
            "a receipt's `status` is not a number",
        ),
        (
            "no status",
            Box::new(|r| gone(r, "status")),
            "a receipt's `status` is not a number",
        ),
        (
            "no gas used",
            Box::new(|r| r["cumulativeGasUsed"] = json!(null)),
            "a receipt's `cumulativeGasUsed` is not a number",
        ),
        (
            "a bloom filter a byte short",
            Box::new(|r| r["logsBloom"] = json!(format!("0x{}", "00".repeat(255)))),
            "a receipt's `logsBloom` cannot be read",
        ),
        (
            "a bloom filter a byte long",
            Box::new(|r| r["logsBloom"] = json!(format!("0x{}", "00".repeat(257)))),
            "a receipt's `logsBloom` cannot be read",
        ),
        (
            "a type that is no type's byte",
            Box::new(|r| r["type"] = json!("0x80")),
            "a receipt's type cannot be read",
        ),
        (
            "a type that is no number",
            Box::new(|r| r["type"] = json!("two")),
            "a receipt's type cannot be read",
        ),
        (
            "no logs",
            Box::new(|r| gone(r, "logs")),
            "a receipt has no logs",
        ),
        (
            "logs that are no list",
            Box::new(|r| r["logs"] = json!("0x")),
            "a receipt has no logs",
        ),
        (
            "a log without topics",
            Box::new(|r| gone(&mut r["logs"][0], "topics")),
            "a log has no topics",
        ),
        (
            "a topic of 31 bytes",
            Box::new(|r| r["logs"][0]["topics"][0] = json!(format!("0x{}", "11".repeat(31)))),
            "a log's topic is not 32 bytes",
        ),
        (
            "an emitter of 19 bytes",
            Box::new(|r| r["logs"][0]["address"] = json!(format!("0x{}", "11".repeat(19)))),
            "a receipt's `address` cannot be read",
        ),
        (
            "data that is not hex",
            Box::new(|r| r["logs"][0]["data"] = json!("0xzz")),
            "a receipt's `data` cannot be read",
        ),
    ];
    for (what, alter, said) in cases {
        let mut altered = receipt.clone();
        alter(&mut altered);
        assert_eq!(
            evidence::receipt_item(&altered),
            Err(said.to_string()),
            "{what}"
        );
    }
    // (A type's byte: every one below 0x80 is one, and is written before
    // the receipt; a receipt of no type, or of type 0, has none.)
    let typed = |kind: Value| {
        let mut receipt = receipt.clone();
        receipt["type"] = kind;
        evidence::receipt_item(&receipt).unwrap()
    };
    let legacy = typed(json!("0x0"));
    assert_eq!(typed(Value::Null), legacy);
    assert_eq!(typed(json!("0x7f")), [&[0x7f][..], &legacy[..]].concat());
}

/// A RECEIPT LARGER THAN THE RELAY'S VALIDATOR READS IS NO STEP. A
/// receipt's proof holds the whole receipt, and the validator reads a
/// trie's node of 32,768 bytes at most: where the transaction that
/// deposited also wrote a great deal else, its receipt cannot be proven
/// to the relay, and the transaction that carried the proof would be
/// paid for and refused.
///
/// The fault this catches: such a proof offered to be published (the
/// witness not checked here as the validator checks it).
#[test]
fn a_receipt_larger_than_the_validator_reads_is_no_step() {
    let fixture = fixture();
    let vault: [u8; 20] = hex::decode(fixture["evm"]["vault"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let deposit = receipt_of(&fixture["proofs"]["deposit"]["fact"]["fact"]);
    let deposits = evidence::deposits(&deposit, &vault);
    assert_eq!(deposits.len(), 1);
    // The same transaction, which also wrote a stranger's log of `bytes`
    // bytes: the one receipt of a block whose header names its root.
    let beside = |bytes: usize| {
        let mut receipt = deposit.clone();
        receipt["logs"].as_array_mut().unwrap().push(json!({
            "address": format!("0x{}", "bb".repeat(20)),
            "topics": [],
            "data": format!("0x{}", "00".repeat(bytes)),
        }));
        let item = evidence::receipt_item(&receipt).unwrap();
        let root = hex::encode(trie::list(&[item], Some(0), keccak).root);
        evidence::receipt_steps(&[receipt], 0, &root, &"ee".repeat(32), &deposits, &vault)
    };
    assert_eq!(beside(30_000).unwrap().len(), 1);
    assert_eq!(
        beside(40_000).unwrap_err(),
        "the receipt's proof is not one the relay's validator takes: Trie node size limit"
    );
}

/// EVERY RECEIPT OF EVERY BLOCK of a folder of real blocks makes the root
/// its block's header names. NOT RUN BY `cargo test`: it reads what was
/// fetched from public nodes, which is not in the tree (`tests/data`'s
/// README says how it is fetched). `ETH_REAL_BLOCKS=<folder> cargo test
/// -p ethereum-client-plugin --test evidence -- --ignored`: the folder
/// holds `blocks.json` (a batch's answers to `eth_getBlockByNumber`) and
/// `receipts-<number>.json` (each `eth_getBlockReceipts`).
#[test]
#[ignore]
fn every_block_of_a_folder_of_real_blocks_has_the_root_its_header_names() {
    let folder =
        std::path::PathBuf::from(std::env::var("ETH_REAL_BLOCKS").expect("ETH_REAL_BLOCKS"));
    let read = |name: &str| json_of(&std::fs::read_to_string(folder.join(name)).unwrap());
    let (mut blocks, mut count, mut kinds) = (0, 0, std::collections::BTreeMap::new());
    for answer in read("blocks.json").as_array().unwrap() {
        let block = &answer["result"];
        let number = u64::from_str_radix(plain(&block["number"]).as_str(), 16).unwrap();
        let (_, header) = evidence::header(block, block["hash"].as_str().unwrap()).unwrap();
        let receipts = read(&format!("receipts-{number}.json"))["result"]
            .as_array()
            .unwrap()
            .clone();
        let vault = [0xaa; 20];
        let hash = &header.block_hash;
        evidence::receipt_steps(&receipts, 0, &header.receipts_root, hash, &[], &vault)
            .unwrap_or_else(|why| panic!("block {number}: {why}"));
        for receipt in &receipts {
            *kinds.entry(plain(&receipt["type"])).or_insert(0) += 1;
        }
        blocks += 1;
        count += receipts.len();
    }
    println!("{blocks} blocks, {count} receipts, by type {kinds:?}: every root is its header's");
}

/// A RECEIPT OF EACH KIND IS ENCODED AS MAINNET'S OWN TRIE HOLDS IT. Five
/// receipts of mainnet's block 26,685,878, each with the nodes of that
/// block's receipts trie that prove it (`tests/data`, whose README says
/// where they are from): one from before receipts had a type (it has no
/// type's byte), one of type 2, one of type 3, one of type 4, and one
/// that FAILED and has no logs. The block's header hashes to its hash and
/// names the root; THE VALIDATOR'S OWN TRIE READER, from that root, finds
/// at each receipt's place exactly what is made of the node's answer
/// here.
///
/// The faults this catches: a receipt of another kind than the newest
/// encoded in another form than its block holds it (a type's byte
/// written for a receipt that has none, or left out; a failed status
/// written as a byte of zero); such a deposit's block would then never
/// be proven from an app.
#[test]
fn a_receipt_of_each_kind_is_encoded_as_mainnets_own_trie_holds_it() {
    let saved = json_of(include_str!("data/mainnet-receipts-26685878.json"));
    let block = &saved["block"];
    let (_, header) = evidence::header(block, block["hash"].as_str().unwrap()).unwrap();
    assert_eq!(header.block_number, 26_685_878);
    let root: [u8; 32] = hex::decode(&header.receipts_root)
        .unwrap()
        .try_into()
        .unwrap();
    let mut kinds = vec![];
    for kept in saved["receipts"].as_array().unwrap() {
        let place = kept["place"].as_u64().unwrap();
        let nodes: Vec<String> = kept["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|node| node.as_str().unwrap().to_string())
            .collect();
        let held = ethrelay_core::trie_value(root, &trie::key(place), &nodes)
            .unwrap_or_else(|why| panic!("place {place}: {why}"));
        let receipt = &kept["receipt"];
        assert_eq!(
            hex::encode(evidence::receipt_item(receipt).unwrap()),
            hex::encode(held),
            "the receipt at {place}"
        );
        kinds.push((
            plain(&receipt["type"]),
            plain(&receipt["status"]),
            receipt["logs"].as_array().unwrap().len(),
        ));
    }
    kinds.sort();
    let kinds: Vec<(&str, &str, usize)> = kinds
        .iter()
        .map(|(kind, status, logs)| (kind.as_str(), status.as_str(), *logs))
        .collect();
    assert_eq!(
        kinds,
        [
            ("0", "1", 1),
            ("2", "1", 1),
            ("3", "1", 3),
            ("4", "0", 0),
            ("4", "1", 4)
        ]
    );
}

/// KEEPS RECEIPTS OF A REAL BLOCK, each with the nodes of the block's
/// receipts trie that prove it: writes
/// `tests/data/mainnet-receipts-<number>.json`. NOT RUN BY `cargo test`:
/// like the test above it reads a folder of what public nodes answered.
/// `ETH_REAL_BLOCKS=<folder> ETH_KEEP=<number>:<place>,<place> cargo test
/// -p ethereum-client-plugin --test evidence -- --ignored keeps_`. The
/// trie is built of EVERY receipt of the block, and its root must be the
/// one the block's header names before anything is written.
#[test]
#[ignore]
fn keeps_receipts_of_a_real_block_with_the_nodes_that_prove_them() {
    let folder =
        std::path::PathBuf::from(std::env::var("ETH_REAL_BLOCKS").expect("ETH_REAL_BLOCKS"));
    let keep = std::env::var("ETH_KEEP").expect("ETH_KEEP");
    let (number, places) = keep.split_once(':').expect("<number>:<place>,<place>");
    let number: u64 = number.parse().unwrap();
    let read = |name: &str| json_of(&std::fs::read_to_string(folder.join(name)).unwrap());
    let mut block = read("blocks.json")
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| answer["result"].clone())
        .find(|block| u64::from_str_radix(plain(&block["number"]).as_str(), 16) == Ok(number))
        .expect("the block is in blocks.json");
    let (_, header) = evidence::header(&block, block["hash"].as_str().unwrap()).unwrap();
    let receipts = read(&format!("receipts-{number}.json"))["result"]
        .as_array()
        .unwrap()
        .clone();
    let items: Vec<Vec<u8>> = receipts
        .iter()
        .map(|receipt| evidence::receipt_item(receipt).unwrap())
        .collect();
    let mut kept = vec![];
    for place in places.split(',') {
        let place: usize = place.parse().unwrap();
        let built = trie::list(&items, Some(place), keccak);
        assert_eq!(hex::encode(built.root), header.receipts_root);
        let receipt = &receipts[place];
        // (Cut to what a receipts trie holds, and what names it.)
        let logs: Vec<Value> = receipt["logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|log| json!({ "address": log["address"], "topics": log["topics"], "data": log["data"] }))
            .collect();
        kept.push(json!({
            "place": place,
            "receipt": {
                "transactionHash": receipt["transactionHash"],
                "type": receipt["type"],
                "status": receipt["status"],
                "cumulativeGasUsed": receipt["cumulativeGasUsed"],
                "logsBloom": receipt["logsBloom"],
                "logs": logs,
            },
            "nodes": built.nodes.iter().map(hex::encode).collect::<Vec<_>>(),
        }));
    }
    for list in ["transactions", "withdrawals", "uncles"] {
        block[list] = json!([]);
    }
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/data/mainnet-receipts-{number}.json"));
    let text = serde_json::to_string_pretty(&json!({ "block": block, "receipts": kept })).unwrap();
    std::fs::write(&out, text + "\n").unwrap();
    println!(
        "{} receipts of block {number} kept in {}",
        kept.len(),
        out.display()
    );
}
