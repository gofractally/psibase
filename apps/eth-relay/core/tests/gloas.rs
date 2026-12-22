//! The rules of a schedule with a Gloas fork that only MADE evidence can
//! show: evidence that is right in every part but the one under test, which
//! no real chain gives. Made as the test evidence is made
//! (`examples/make_fixture.rs`: one known key, 512 times; the signatures
//! are real and are checked), on the second test network, whose Gloas fork
//! is at slot 9024.
#[allow(dead_code)]
#[path = "../examples/make_fixture.rs"]
mod make_fixture;
use blst::min_pk::SecretKey;
use ethrelay_core::*;
use make_fixture::{beacon, built_on, committee, gloas_network, merkle, payload, sign};
use serde_json::Value;

/// The first slot of the Gloas fork.
const FORK: u64 = make_fixture::GLOAS_EPOCH * 32;

fn fixture() -> Value {
    serde_json::from_str(&std::fs::read_to_string(make_fixture::RELAY_FIXTURE).unwrap()).unwrap()
}
/// Block 3 of the test chain (a header of 17 members) and the made-up
/// block 5 (23 members).
fn blocks() -> [Value; 2] {
    let f = fixture();
    [
        f["evm"]["completed"]["block"].clone(),
        f["gloas"]["blocks"]["five"].clone(),
    ]
}
fn refused<T: std::fmt::Debug>(checked: Result<T>, why: &str) {
    assert_eq!(checked.unwrap_err(), why);
}

/// A beacon block body that holds `block` in BOTH forms, each at its own
/// place: its payload header at 25 and its hash at 2856. Its root, and the
/// proof of each form under it.
fn both(block: &Value) -> (String, ExecutionProof, ExecutionProof) {
    let (old, root) = payload(block);
    let (new, hash) = built_on(block);
    let leaves = [(EXECUTION_PAYLOAD, root), (BUILT_ON_BLOCK_HASH, hash)];
    let (body, at_payload) = merkle(EXECUTION_PAYLOAD, &leaves);
    let (same, at_hash) = merkle(BUILT_ON_BLOCK_HASH, &leaves);
    assert_eq!(body, same);
    (
        hex(body),
        ExecutionProof::Payload(Execution {
            branch: at_payload,
            ..old
        }),
        ExecutionProof::BuiltOn(BuiltOn {
            branch: at_hash,
            ..new
        }),
    )
}
/// A checkpoint of `slot` whose beacon block has the body `body`, with the
/// committee under the state at `place`.
fn checkpoint(slot: u64, place: u64, body: &str, execution: &ExecutionProof) -> Bootstrap {
    let (_, a) = committee(41);
    let (state, committee_branch) = merkle(place, &[(place, a.root().unwrap())]);
    Bootstrap {
        network: gloas_network(),
        header: beacon(slot, state, body.into()),
        committee: a,
        committee_branch,
        execution: execution.clone(),
    }
}
/// Finality of a beacon block with the body `body`, in every part as the
/// one who makes it chooses: `slots` are the finalized, the attested and
/// the signature's; the finalized root is under the attested state at
/// `place`; the signature is made as on the network `signed_on`. The
/// witness names the second test network.
fn finality(
    slots: [u64; 3],
    place: u64,
    signed_on: &Network,
    body: &str,
    execution: &ExecutionProof,
) -> Update {
    let (key, a): (SecretKey, Committee) = committee(41);
    let finalized = beacon(slots[0], [9; 32], body.into());
    let (state, finality_branch) = merkle(place, &[(place, finalized.root().unwrap())]);
    let attested = beacon(slots[1], state, "00".repeat(32));
    let signature = sign(signed_on, &key, &attested, slots[2]);
    Update {
        network: gloas_network(),
        committee: a,
        attested,
        finalized,
        finality_branch,
        signature_slot: slots[2],
        bits: "ff".repeat(64),
        signature,
        next: None,
        next_branch: vec![],
        execution: execution.clone(),
    }
}
/// The second test network as it would be were its Gloas fork at `epoch`.
fn forked_at(epoch: u64) -> Network {
    let mut network = gloas_network();
    network.forks[1].epoch = epoch;
    network
}

/// EACH FORM ONLY ON ITS SIDE OF THE FORK. A body that holds a block in
/// both forms, each under a true branch, is read by the form of its
/// slot's fork and by no other: the payload header before the fork, the
/// header built on after it. For a checkpoint, and for the finalized
/// block of an update.
///
/// The fault this catches: the form taken from the witness alone. Nothing
/// else refuses these: every branch here is true.
#[test]
fn a_body_that_holds_both_forms_is_read_only_in_the_form_of_its_slot() {
    const OLD: &str = "Before Gloas the execution proof is the payload header";
    const NEW: &str = "A Gloas slot has no execution payload header: prove the header it builds on";
    let network = gloas_network();
    for block in blocks() {
        let (body, old, new) = both(&block);
        let number = block["number"].as_u64().unwrap();
        for (slot, layout) in [(FORK - 1, Layout::Electra), (FORK, Layout::Gloas)] {
            let place = layout.current_committee();
            let (right, wrong, why) = match layout {
                Layout::Gloas => (&new, &old, NEW),
                _ => (&old, &new, OLD),
            };
            let fact = checkpoint(slot, place, &body, right).check().unwrap();
            assert_eq!(fact.execution.block_number, number);
            refused(checkpoint(slot, place, &body, wrong).check(), why);

            // The finalized block of an update attested and signed after
            // the fork: its form is that of ITS slot.
            let slots = [slot, FORK + 8, FORK + 9];
            let place = Layout::Gloas.finalized_root();
            let fact = finality(slots, place, &network, &body, right)
                .check()
                .unwrap();
            assert_eq!(fact.execution.block_number, number);
            refused(finality(slots, place, &network, &body, wrong).check(), why);
        }
    }
}

/// A BRANCH ONE SIBLING SHORT IS REFUSED, EVEN ONE THAT REACHES THE ROOT.
/// Here the hash is put one level higher in the body than Gloas has it
/// (at 1832, where 2856's path arrives a step early), the committee one
/// level higher in the state (1921 for 2945), and the finalized root one
/// level higher (479 for 735): the shorter branch of each leads to the
/// root, and is refused for its length.
///
/// The fault this catches: a branch checked by where it ends and not by
/// how long it is, which lets a node of the tree stand for a member.
#[test]
fn a_branch_one_sibling_short_is_refused_though_it_reaches_the_root() {
    let higher = |place: u64| {
        let depth = 63 - place.leading_zeros();
        (1 << (depth - 1)) | (place & ((1 << (depth - 1)) - 1))
    };
    assert_eq!(
        [
            higher(BUILT_ON_BLOCK_HASH),
            higher(Layout::Gloas.current_committee()),
            higher(Layout::Gloas.finalized_root())
        ],
        [1832, 1921, 479]
    );
    let network = gloas_network();
    let [_, block] = blocks();
    let (proof, hash) = built_on(&block);
    let at = |place: u64| {
        let (body, branch) = merkle(place, &[(place, hash)]);
        let proof = BuiltOn {
            branch,
            ..proof.clone()
        };
        (hex(body), ExecutionProof::BuiltOn(proof))
    };
    let (body, right) = at(BUILT_ON_BLOCK_HASH);
    let (short_body, short) = at(higher(BUILT_ON_BLOCK_HASH));
    let committee_place = Layout::Gloas.current_committee();
    let finality_place = Layout::Gloas.finalized_root();
    let slots = [FORK + 16, FORK + 18, FORK + 19];

    // As Gloas has them: taken.
    checkpoint(FORK + 16, committee_place, &body, &right)
        .check()
        .unwrap();
    finality(slots, finality_place, &network, &body, &right)
        .check()
        .unwrap();

    // The execution branch, 10 siblings for 11.
    let made = checkpoint(FORK + 16, committee_place, &short_body, &short);
    let ExecutionProof::BuiltOn(proof) = &made.execution else {
        panic!()
    };
    assert_eq!(proof.branch.len(), 10);
    refused(made.check(), "Merkle branch length");
    let made = finality(slots, finality_place, &network, &short_body, &short);
    refused(made.check(), "Merkle branch length");

    // The committee's branch, 10 for 11.
    let made = checkpoint(FORK + 16, higher(committee_place), &body, &right);
    assert_eq!(made.committee_branch.len(), 10);
    refused(made.check(), "Merkle branch length");

    // The finality branch, 8 for 9.
    let made = finality(slots, higher(finality_place), &network, &body, &right);
    assert_eq!(made.finality_branch.len(), 8);
    refused(made.check(), "Merkle branch length");

    // And a true branch with its last sibling left off.
    let mut made = checkpoint(FORK + 16, committee_place, &body, &right);
    let ExecutionProof::BuiltOn(proof) = &mut made.execution else {
        panic!()
    };
    proof.branch.pop();
    refused(made.check(), "Merkle branch length");
}

/// AN UPDATE SIGNED ACROSS THE FORK: attested at the last slot before it
/// and signed two slots later, after it (the slot between has no block).
/// Its branches are under a state of BEFORE the fork, at Electra's
/// places, and its signature's domain has Gloas's version: each by the
/// fork of its own slot.
///
/// The faults this catches: the domain taking the version of the attested
/// slot's fork; the branches read at the places of the signature slot's
/// fork.
#[test]
fn an_update_signed_across_the_fork_has_each_part_by_the_fork_of_its_own_slot() {
    let network = gloas_network();
    let [block, _] = blocks();
    let (body, old, _) = both(&block);
    let slots = [FORK - 14, FORK - 1, FORK + 1];
    let before = Layout::Electra.finalized_root();
    let after = Layout::Gloas.finalized_root();

    // Made right: the state as before the fork, signed as after it.
    let fact = finality(slots, before, &network, &body, &old)
        .check()
        .unwrap();
    assert_eq!(
        (fact.attested_slot, fact.signature_slot),
        (FORK - 1, FORK + 1)
    );

    // Signed with the version of the attested slot's side (as on a
    // network whose fork is still an epoch away).
    let late = forked_at(make_fixture::GLOAS_EPOCH + 1);
    assert_ne!(
        late.signing_root(&beacon(0, [0; 32], "00".repeat(32)), FORK + 1)
            .unwrap(),
        network
            .signing_root(&beacon(0, [0; 32], "00".repeat(32)), FORK + 1)
            .unwrap()
    );
    refused(
        finality(slots, before, &late, &body, &old).check(),
        "Invalid Ethereum BLS signature",
    );
    // The state as after the fork (the places of the signature's side).
    refused(
        finality(slots, after, &network, &body, &old).check(),
        "Merkle branch length",
    );

    // The slot before the signature's decides, not the signature's own:
    // signed AT the fork's first slot, the version is still the old one.
    let at_the_fork = [FORK - 14, FORK - 1, FORK];
    finality(at_the_fork, before, &late, &body, &old)
        .check()
        .unwrap();
    assert_eq!(
        network
            .signing_root(&beacon(0, [0; 32], "00".repeat(32)), FORK)
            .unwrap(),
        late.signing_root(&beacon(0, [0; 32], "00".repeat(32)), FORK)
            .unwrap()
    );
}

/// THE VERSION OF THE WRONG SIDE OF THE FORK, on each side, with nothing
/// across it: an update wholly after the fork signed with the old
/// version, and one wholly before it signed with Gloas's.
#[test]
fn a_signature_under_the_version_of_the_other_side_of_the_fork_is_refused() {
    let network = gloas_network();
    let never = forked_at(u64::MAX / 64);
    let always = forked_at(1);
    let [block, _] = blocks();
    let (body, old, new) = both(&block);

    let slots = [FORK + 16, FORK + 18, FORK + 19];
    let place = Layout::Gloas.finalized_root();
    finality(slots, place, &network, &body, &new)
        .check()
        .unwrap();
    refused(
        finality(slots, place, &never, &body, &new).check(),
        "Invalid Ethereum BLS signature",
    );

    let slots = [FORK - 20, FORK - 18, FORK - 17];
    let place = Layout::Electra.finalized_root();
    finality(slots, place, &network, &body, &old)
        .check()
        .unwrap();
    refused(
        finality(slots, place, &always, &body, &old).check(),
        "Invalid Ethereum BLS signature",
    );
}

/// A STATE OF AFTER THE FORK IS NOT READ AT ELECTRA'S PLACES, nor one of
/// before it at Gloas's: the made evidence's counterpart of the saved
/// Sepolia updates read with the wrong schedule.
#[test]
fn a_branch_at_the_places_of_the_other_side_of_the_fork_is_refused() {
    let network = gloas_network();
    let [block, _] = blocks();
    let (body, old, new) = both(&block);
    let after = [FORK + 16, FORK + 18, FORK + 19];
    let before = [FORK - 20, FORK - 18, FORK - 17];
    let electra = Layout::Electra.finalized_root();
    let gloas = Layout::Gloas.finalized_root();
    refused(
        finality(after, electra, &network, &body, &new).check(),
        "Merkle branch length",
    );
    refused(
        finality(before, gloas, &network, &body, &old).check(),
        "Merkle branch length",
    );
    refused(
        checkpoint(FORK, Layout::Electra.current_committee(), &body, &new).check(),
        "Merkle branch length",
    );
    refused(
        checkpoint(FORK - 1, Layout::Gloas.current_committee(), &body, &old).check(),
        "Merkle branch length",
    );
}

/// THE TEST BEACON (`dev_beacon`, which the walks run) PROVES AT EVERY
/// SLOT ACROSS THE FORK what the validator takes: a checkpoint and an
/// update for each slot from well before the fork to well after it, each
/// part in the form of the fork of its slot.
#[test]
fn the_test_beacon_proves_at_every_slot_across_the_fork() {
    let network = gloas_network();
    let (key, a) = committee(41);
    let (_, b) = committee(42);
    let [block, _] = blocks();
    let mut forms = vec![];
    for slot in FORK - 5..=FORK + 2 {
        let made = make_fixture::bootstrap(&network, &a, slot, &block);
        assert_eq!(
            matches!(made.execution, ExecutionProof::BuiltOn(_)),
            slot >= FORK
        );
        made.check().unwrap();
        // (Finalized at `slot`, attested two slots later, signed three.)
        let made = make_fixture::update(&network, &a, &key, &b, slot, &block);
        forms.push((
            matches!(made.execution, ExecutionProof::BuiltOn(_)),
            made.finality_branch.len(),
            made.next_branch.len(),
        ));
        let fact = made.check().unwrap();
        assert_eq!(fact.finalized_slot, slot);
        assert!(fact.next_committee.is_some());
    }
    assert_eq!(
        forms,
        [
            (false, 7, 6),
            (false, 7, 6),
            (false, 7, 6),
            // Attested at the fork or after it, finalized before it.
            (false, 9, 11),
            (false, 9, 11),
            (true, 9, 11),
            (true, 9, 11),
            (true, 9, 11),
        ]
    );
}
