//! Relay between two simulated chains (gofractally/psibase#2448): a
//! message sent on one is accepted on the other by the service it is
//! for, once, before it expires; one that expires unaccepted is voided,
//! once, in its window, and its sender is told; and everything that is
//! not exactly a proven message is refused.
//!
//! Each chain here has a producer with a real key and runs BFT with it.
//! The chains do not sign; the test makes the producer's signatures with
//! its key over the chains' real headers (`relay_testing`). A claim's
//! digest is a claim of the transaction, the claim is an argument of the
//! action, and the claim with its proof is beside the transaction, where
//! `verify-rly` checks it before any action runs.

use psibase::*;
use relay_core::{
    message_leaf, ChainId, ChannelId, CheckpointClaim, EventsClaim, Record, RelayClaim, RelayProof,
    Voided, VOID_WINDOW,
};
use relay_testing::{receivable, receivable_by_block, register, Receivable, TestChain, RANGE};

const ALICE: AccountNumber = account!("alice");
const ECHO: AccountNumber = account!("rly-echo");
const DAY: i64 = 86_400;

fn two_chains() -> (TestChain, TestChain) {
    let a = TestChain::boot(1, &["RelayTest"]);
    let b = TestChain::boot(2, &["RelayTest"]);
    assert_ne!(a.id, b.id);
    a.new_account(ALICE).unwrap();
    b.new_account(ALICE).unwrap();
    (a, b)
}

/// `of` is registered on `on`, and rly-echo there declares that channel
/// as the one it listens to `of` on.
fn heard(on: &TestChain, of: &TestChain) -> ChannelId {
    let channel = register(on, of, ALICE).unwrap();
    crate::Wrapper::push_from(&on.chain, ALICE)
        .listen(of.id, channel)
        .get()
        .unwrap();
    channel
}

fn send_to(on: &TestChain, to: &ChainId, service: AccountNumber, payload: &[u8], days: u16) -> u64 {
    // (The pusher finishes the block: the message's block is then the head.)
    crate::Wrapper::push_from(&on.chain, ALICE)
        .send(*to, service, payload.to_vec(), days)
        .get()
        .unwrap()
}

fn send(on: &TestChain, to: &ChainId, payload: &[u8]) -> u64 {
    send_to(on, to, ECHO, payload, 1)
}

/// The block a message is in, as the sending chain's merkle service says.
fn block_of(on: &TestChain, to: &ChainId, seq: u64) -> u32 {
    let key = relay_core::hex(&relay_core::message_key(to, seq));
    let names = on.query(
        account!("merkle"),
        &format!("events(emitter: \"relay\", key: \"{key}\") {{ block }}"),
    );
    names["events"]
        .as_array()
        .and_then(|names| names.last())
        .and_then(|name| name["block"].as_u64())
        .expect("the message's event") as u32
}

/// Sends one message from `a` and gets `a` past its checkpoint.
fn sent_and_provable(a: &TestChain, b: &TestChain, payload: &[u8]) -> u64 {
    let seq = send(a, &b.id, payload);
    a.produce_to(a.checkpoint_after(a.head()));
    seq
}

/// What rly-echo has accepted and kept, in the order it did.
fn received(on: &TestChain) -> Vec<crate::tables::Received> {
    let count = crate::Wrapper::push_from(&on.chain, ALICE)
        .count()
        .get()
        .unwrap();
    (0..count)
        .map(|number| {
            crate::Wrapper::push_from(&on.chain, ALICE)
                .received(number)
                .get()
                .unwrap()
                .unwrap()
        })
        .collect()
}

fn got(from: &TestChain, to: &TestChain, channel: ChannelId, seq: u64) -> Receivable {
    receivable(from, to, channel, seq).expect("the message is proven to its checkpoint")
}

/// THE BODY OF A MESSAGE, from the service that sent it: rly-echo's
/// public query, the one every sending service answers. Relay has only
/// the body's hash.
fn body_of(from: &TestChain, to: &ChainId, seq: u64) -> Vec<u8> {
    let reply = from.query(
        ECHO,
        &format!(
            "relayBody(toChain: \"{}\", seq: \"{seq}\")",
            relay_core::hex(&to[..])
        ),
    );
    reply["relayBody"]
        .as_str()
        .and_then(relay_core::unhex)
        .unwrap_or_default()
}

/// rly-echo's receiving action for a message, with a body, sent by
/// anyone.
fn receiving_with(channel: ChannelId, got: &Receivable, body: &[u8]) -> Action {
    crate::Wrapper::pack_from(ALICE).receive(
        channel,
        got.checkpoint.clone(),
        got.events.clone(),
        got.record.clone(),
        body.to_vec(),
    )
}

/// The same, with the body the sending service on `from` gives.
fn receiving(from: &TestChain, channel: ChannelId, got: &Receivable) -> Action {
    receiving_with(
        channel,
        got,
        &body_of(from, &got.record.toChain, got.record.seq),
    )
}

fn voiding(channel: ChannelId, got: &Receivable) -> Action {
    relay::Wrapper::pack_from(ALICE).void(
        channel,
        got.checkpoint.clone(),
        got.events.clone(),
        got.record.clone(),
    )
}

/// What an action of a transaction answered, wherever it is in the trace.
fn answer_of(trace: &TransactionTrace, service: AccountNumber, method: &str) -> Option<Vec<u8>> {
    fn within<'a>(
        action: &'a ActionTrace,
        service: AccountNumber,
        method: MethodNumber,
    ) -> Option<&'a ActionTrace> {
        if action.action.service == service && action.action.method == method {
            return Some(action);
        }
        action
            .inner_traces
            .iter()
            .find_map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(inner) => within(inner, service, method),
                _ => None,
            })
    }
    trace
        .action_traces
        .iter()
        .find_map(|action| within(action, service, MethodNumber::from(method)))
        .map(|action| action.raw_retval.clone())
}

/// Posts rly-echo's `receive` for message `seq` with its claims and
/// proofs. True: accepted now. False: it had been processed already.
fn receive(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    seq: u64,
) -> Result<bool, psibase::Error> {
    let got = got(from, to, channel, seq);
    let trace = to.post(&got.proofs, vec![receiving(from, channel, &got)]);
    let answered =
        answer_of(&trace, ECHO, "receive").and_then(|bytes| psio::from_pssz::<bool>(&bytes).ok());
    trace.ok()?;
    Ok(answered.expect("receive answers"))
}

/// (processed, voided): what relay on `on` holds of message `seq` under
/// a channel.
fn held(on: &TestChain, channel: ChannelId, seq: u64) -> (bool, bool) {
    let reply = on.query(
        relay::SERVICE,
        &format!(
            "processed(channel: \"{}\", seq: \"{seq}\") {{ processed voided }}",
            relay_core::hex(&channel[..])
        ),
    );
    (
        reply["processed"]["processed"].as_bool().unwrap(),
        reply["processed"]["voided"].as_bool().unwrap(),
    )
}

fn has_checkpoint(on: &TestChain, of: &ChainId, number: u32) -> bool {
    on.query(
        relay::SERVICE,
        &format!(
            "hasCheckpoint(chain: \"{}\", number: {number})",
            relay_core::hex(&of[..])
        ),
    )["hasCheckpoint"]
        .as_bool()
        .unwrap()
}

fn refused(trace: TransactionTrace, why: &str) {
    let Err(error) = trace.ok() else {
        panic!("accepted; expected: {why}")
    };
    let error = error.to_string();
    assert!(
        error.contains(why),
        "refused with: {error}\nexpected: {why}"
    );
}

/// Record `seq` with its checkpoint's claim and proof, whether or not
/// the receiving chain holds that checkpoint.
fn receivable_with_checkpoint(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    seq: u64,
) -> Receivable {
    let mut got = got(from, to, channel, seq);
    if got.checkpoint.is_none() {
        let (claim, proof) = from.checkpoint(got.events.checkpoint, &to.consensus_held(&channel));
        got.checkpoint = Some(claim.clone());
        got.proofs.insert(
            0,
            (RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)),
        );
    }
    got
}

/// The receiving action with the claims of `proofs` as its arguments.
fn receiving_of(
    from: &TestChain,
    channel: ChannelId,
    proofs: &[(RelayClaim, RelayProof)],
    record: &Record,
) -> Action {
    let body = body_of(from, &record.toChain, record.seq);
    let checkpoint = proofs.iter().find_map(|(claim, _)| {
        if let RelayClaim::Checkpoint(claim) = claim {
            Some(claim.clone())
        } else {
            None
        }
    });
    let events = proofs
        .iter()
        .find_map(|(claim, _)| {
            if let RelayClaim::Events(claim) = claim {
                Some(claim.clone())
            } else {
                None
            }
        })
        .expect("an events claim");
    crate::Wrapper::pack_from(ALICE).receive(
        channel,
        checkpoint,
        events,
        record.clone(),
        body.to_vec(),
    )
}

/// A MESSAGE SENT ON ONE CHAIN IS ACCEPTED ON THE OTHER, ONCE, in both
/// directions, by the service it is for, with the sending chain and the
/// sending service as relay gives them. Received again, it answers "no"
/// and does nothing: that is not a failure.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_accepted_once(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    let b_on_a = heard(&a, &b);

    // (Wherever the chain's boot ended: start just after a checkpoint, so
    // that the message's block is not the one before its checkpoint.)
    a.produce_to(a.checkpoint_after(a.head()));
    let seq = send(&a, &b.id, b"hello from a");
    assert_eq!(seq, 0);
    // NOT PROVABLE UNTIL THE CHECKPOINT AFTER ITS BLOCK: computed from
    // the block the message is in, not assumed.
    let block = block_of(&a, &b.id, seq);
    let checkpoint = a.checkpoint_after(block);
    assert!(
        a.head() < checkpoint,
        "the message's block {block}, the head {}, the checkpoint {checkpoint}",
        a.head()
    );
    a.produce_to(checkpoint - 1);
    assert_eq!(a.head(), checkpoint - 1);
    assert!(
        receivable(&a, &b, a_on_b, 0).is_none(),
        "one block before its checkpoint"
    );
    a.produce_to(checkpoint);
    assert!(receivable(&a, &b, a_on_b, 0).is_some(), "at its checkpoint");
    assert_eq!(held(&b, a_on_b, 0), (false, false));
    assert!(receive(&a, &b, a_on_b, 0)?);
    let kept = received(&b);
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (
            kept[0].channel,
            kept[0].fromChain,
            kept[0].fromService,
            kept[0].notice,
            kept[0].body.as_slice()
        ),
        (a_on_b, a.id, ECHO, false, b"hello from a".as_slice())
    );
    assert_eq!(held(&b, a_on_b, 0), (true, false));

    // AGAIN: the same proof, the same action. It goes through and says no.
    assert!(!receive(&a, &b, a_on_b, 0)?);
    assert_eq!(received(&b).len(), 1);
    // With more after it in the same transaction, which is done.
    let again = got(&a, &b, a_on_b, 0);
    assert!(
        again.checkpoint.is_none(),
        "the checkpoint's range root is held: its claim is not needed again"
    );
    b.post(
        &again.proofs,
        vec![
            receiving(&a, a_on_b, &again),
            crate::Wrapper::pack_from(ALICE).count(),
        ],
    )
    .ok()?;

    // The other way, several messages, in any order.
    for payload in [b"one".as_slice(), b"two", b"three"] {
        send(&b, &a.id, payload);
    }
    b.produce_to(b.checkpoint_after(b.head()));
    for seq in [2, 0, 1] {
        assert!(receive(&b, &a, b_on_a, seq)?);
    }
    let kept: Vec<Vec<u8>> = received(&a)
        .into_iter()
        .map(|message| message.body)
        .collect();
    assert_eq!(
        kept,
        vec![b"three".to_vec(), b"one".to_vec(), b"two".to_vec()]
    );

    // What the queries say.
    assert_eq!(
        b.query(relay::SERVICE, "chainId")["chainId"],
        relay_core::hex(&b.id[..])
    );
    assert_eq!(
        b.query(
            relay::SERVICE,
            &format!(
                "listening(service: \"rly-echo\", chain: \"{}\")",
                relay_core::hex(&a.id[..])
            )
        )["listening"],
        relay_core::hex(&a_on_b[..])
    );
    let times = b.query(
        relay::SERVICE,
        "times { now voidWindow maxDays clockMargin }",
    );
    assert_eq!(
        times["times"],
        serde_json::json!({ "now": b.now().to_string(), "voidWindow": 7 * DAY, "maxDays": 22, "clockMargin": DAY })
    );
    Ok(())
}

/// THE MESSAGE CARRIES ITS EXPIRY, set by the sending chain's relay from
/// its own block time and the days asked: 1 to 22. Only relay names the
/// sender, and a service's message never reads as a notice.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_carries_its_expiry(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let sent_at = a.now();
    let seq = send_to(&a, &b.id, ECHO, b"three days", 3);
    let sent_in = a.head();
    a.produce_to(a.checkpoint_after(a.head()));
    let message = got(&a, &b, channel, seq).record;
    assert_eq!(message.expires, sent_at + 3 * DAY);
    assert_eq!(
        (
            message.fromChain,
            message.toChain,
            message.fromService,
            message.toService
        ),
        (a.id, b.id, ECHO, ECHO)
    );
    assert_ne!(message.fromService, relay::SERVICE);
    // The proof is kept the void window and the clock margin longer.
    let kept = a.query(
        account!("merkle"),
        &format!("blockEvents(block: {sent_in}) {{ emitter expires }}"),
    );
    let of_relay = kept["blockEvents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["emitter"] == "relay")
        .expect("relay's event");
    assert_eq!(of_relay["expires"], sent_at + (3 + 7 + 1) * DAY);

    let days = |days: u16| {
        crate::Wrapper::push_from(&a.chain, ALICE)
            .send(b.id, ECHO, vec![1], days)
            .get()
    };
    assert!(days(0)
        .unwrap_err()
        .to_string()
        .contains("a message lives 1 to 22 days"));
    assert!(days(23)
        .unwrap_err()
        .to_string()
        .contains("a message lives 1 to 22 days"));
    days(22)?;
    Ok(())
}

/// EVERYTHING THAT IS NOT EXACTLY THE PROVEN MESSAGE IS REFUSED, and
/// nothing is recorded by any of it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn what_is_not_proven_is_refused(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let seq = sent_and_provable(&a, &b, b"proven");
    let Receivable { proofs, record, .. } = got(&a, &b, channel, seq);
    let action = receiving_of(&a, channel, &proofs, &record);
    // A transaction of altered claims and proofs, with the action that
    // goes with those claims.
    let tried = |bad: &Vec<(RelayClaim, RelayProof)>| {
        b.post(bad, vec![receiving_of(&a, channel, bad, &record)])
    };
    let with = |record: Record| b.post(&proofs, vec![receiving_of(&a, channel, &proofs, &record)]);

    // NO PROOF AT ALL: the action alone; and the checkpoint's alone.
    refused(
        b.post(&[], vec![action.clone()]),
        "carries no checkpoint claim",
    );
    refused(
        b.post(&proofs[..1], vec![action.clone()]),
        "carries no events claim",
    );

    // AN ALTERED RECORD: any member.
    refused(
        with(Record {
            bodyHash: psibase::sha256(b"forged"),
            ..record.clone()
        }),
        "not among the leaves proven",
    );
    refused(
        with(Record {
            fromService: ALICE,
            ..record.clone()
        }),
        "not among the leaves proven",
    );
    refused(
        with(Record {
            seq: seq + 1,
            ..record.clone()
        }),
        "not among the leaves proven",
    );
    refused(
        with(Record {
            expires: record.expires + 30 * DAY,
            ..record.clone()
        }),
        "not among the leaves proven",
    );
    refused(
        with(Record {
            fromService: relay::SERVICE,
            ..record.clone()
        }),
        "not among the leaves proven",
    );
    // For another service: that one is not the caller.
    refused(
        with(Record {
            toService: ALICE,
            ..record.clone()
        }),
        "only the service a message is for accepts it",
    );

    // A PATH THAT DOES NOT VERIFY: refused by the verify service, before
    // relay runs.
    let mut bad = proofs.clone();
    if let RelayProof::Events(proof) = &mut bad[1].1 {
        proof.siblings[0][0] ^= 1;
    }
    refused(tried(&bad), "not under the range root");
    // A LEAF THE PROOF DOES NOT COVER, claimed.
    let mut bad = proofs.clone();
    if let RelayClaim::Events(claim) = &mut bad[1].0 {
        claim.leaves[0] = message_leaf(&record.toChain, seq, b"forged");
    }
    refused(tried(&bad), "not under its partition's root");
    // A RANGE ROOT THE CHECKPOINT DOES NOT HAVE, claimed.
    let mut bad = proofs.clone();
    if let RelayClaim::Checkpoint(claim) = &mut bad[0].0 {
        claim.rangeRoot[0] ^= 1;
    }
    refused(tried(&bad), "range-root leaf is not under");
    // A PROOF OF THE OTHER KIND beside a claim.
    let bad = vec![
        (proofs[0].0.clone(), proofs[1].1.clone()),
        proofs[1].clone(),
    ];
    refused(tried(&bad), "not of the claim's kind");

    // A HEADER NOT SIGNED BY THE CONSENSUS HELD: the commit made with
    // another key.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.confirm.commits[0].signature = relay_testing::Key::new(9).sign(&[7u8; 32].into());
    }
    assert!(
        tried(&bad).ok().is_err(),
        "a commit not signed by the producer's key"
    );
    // The right key over another block.
    let RelayClaim::Checkpoint(true_checkpoint) = proofs[0].0.clone() else {
        panic!()
    };
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.confirm.commits[0].signature = a.confirm(true_checkpoint.checkpoint - 1).commits[0]
            .signature
            .clone();
    }
    assert!(tried(&bad).ok().is_err(), "a commit for another block");
    // No commit.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.confirm.commits.clear();
    }
    refused(tried(&bad), "deciding share");
    // AN ALTERED HEADER: its id is no longer what was signed.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        let at = proof.headers[0].len() - 1;
        proof.headers[0][at] ^= 1;
    }
    assert!(tried(&bad).ok().is_err(), "an altered header");
    // ANOTHER SET OF PRODUCERS given as the consensus.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.consensus = psio::to_pssz(&b.consensus_at(b.head()));
    }
    refused(tried(&bad), "not the one the claim names");

    // AN ACTION WHOSE CLAIM IS NOT ONE THE TRANSACTION CARRIES. The true
    // claims and proofs are there, and pass; the action is given another
    // claim: one more leaf (and the forged message it would cover),
    // another range root, another checkpoint.
    let RelayClaim::Events(true_events) = proofs[1].0.clone() else {
        panic!()
    };
    let forged = Record {
        bodyHash: psibase::sha256(b"forged"),
        ..record.clone()
    };
    let mut more = true_events.clone();
    more.leaves.push(message_leaf(
        &forged.toChain,
        forged.seq,
        &psio::to_pssz(&forged),
    ));
    let receive_with = |checkpoint: &CheckpointClaim, events: &EventsClaim, record: &Record| {
        vec![crate::Wrapper::pack_from(ALICE).receive(
            channel,
            Some(checkpoint.clone()),
            events.clone(),
            record.clone(),
            b"proven".to_vec(),
        )]
    };
    refused(
        b.post(&proofs, receive_with(&true_checkpoint, &more, &forged)),
        "carries no events claim that is the one given",
    );
    let mut other_root = true_checkpoint.clone();
    other_root.rangeRoot[0] ^= 1;
    refused(
        b.post(&proofs, receive_with(&other_root, &true_events, &record)),
        "carries no checkpoint claim that is the one given",
    );
    let mut other_block = true_checkpoint.clone();
    other_block.checkpoint += RANGE;
    refused(
        b.post(&proofs, receive_with(&other_block, &true_events, &record)),
        "carries no checkpoint claim that is the one given",
    );

    // THE RIGHT DIGEST, AND A PROOF FOR ANOTHER CLAIM. The transaction's
    // claim is the digest of the true claim; the claim proof holds an
    // altered claim and its proof. The verify service hashes the claim it
    // is given.
    let mut altered = true_events.clone();
    altered.leaves[0] = message_leaf(&record.toChain, seq, b"forged");
    // A relay claim names the code this chain's `verify-rly` holds, by
    // its hash.
    let checker = b.relay_checker();
    let digests = || b.relay_claims(&proofs);
    let honest = |at: usize| relay_core::ClaimProof::pack(&proofs[at].0, &proofs[at].1);
    refused(
        b.post_raw(
            digests(),
            vec![
                honest(0),
                relay_core::ClaimProof::pack(&RelayClaim::Events(altered), &proofs[1].1),
            ],
            vec![action.clone()],
        ),
        "the claim proof is for another claim than the transaction's",
    );
    // THE DIGEST IS OF THE VARIANT, not of the bare claim: a transaction
    // whose claim is the hash of the claim's own bytes proves nothing.
    let bare = Claim {
        verifier: checker,
        rawData: psibase::sha256(&psio::to_pssz(&true_checkpoint))
            .to_vec()
            .into(),
    };
    refused(
        b.post_raw(
            vec![bare, proofs[1].0.to_claim(&checker)],
            vec![honest(0), honest(1)],
            vec![action.clone()],
        ),
        "the claim proof is for another claim than the transaction's",
    );
    // The claim's bytes themselves: not a digest.
    let whole = Claim {
        verifier: checker,
        rawData: psio::to_pssz(&proofs[0].0).into(),
    };
    refused(
        b.post_raw(
            vec![whole, proofs[1].0.to_claim(&checker)],
            vec![honest(0), honest(1)],
            vec![action.clone()],
        ),
        "the claim proof is for another claim than the transaction's",
    );

    // Nothing was recorded or saved by any of that.
    assert_eq!(held(&b, channel, seq), (false, false));
    assert!(!has_checkpoint(&b, &a.id, true_checkpoint.checkpoint));
    assert_eq!(received(&b), vec![]);
    // And the proof as it is, is accepted.
    b.post(&proofs, vec![action]).ok()?;
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// A MESSAGE NAMES ITS CHAIN and is refused on any other: a message for
/// chain B, fully proven, posted on a third chain that has registered A.
/// And a claim about ANOTHER CHAIN is not one for this channel.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_refused_on_another_chain(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let c = TestChain::boot(3, &["RelayTest"]);
    c.new_account(ALICE).unwrap();
    let a_on_c = heard(&c, &a);
    let a_on_b = heard(&b, &a);
    let seq = sent_and_provable(&a, &b, b"for b only");

    // On C, which holds a channel for A: proven, and not for C.
    let proven = a
        .messages(&b.id, seq..seq + 1)
        .pop()
        .expect("proven to its checkpoint");
    let (claim, proof) = a.checkpoint(proven.checkpoint, &c.consensus_held(&a_on_c));
    let for_b = vec![
        (RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)),
        (
            RelayClaim::Events(proven.claim.clone()),
            RelayProof::Events(proven.proof.clone()),
        ),
    ];
    refused(
        c.post(
            &for_b,
            vec![receiving_of(&a, a_on_c, &for_b, &proven.messages[0])],
        ),
        "for another chain",
    );
    assert_eq!(received(&c), vec![]);

    // On B, what chain C proves, offered on the channel for A.
    heard(&b, &c);
    let from_c = sent_and_provable(&c, &b, b"from c");
    let c_on_b = b.channel_of(&c.id).unwrap();
    let of_c = got(&c, &b, c_on_b, from_c);
    // All of it as it is: C's checkpoint is not one of the channel's chain.
    refused(
        b.post(&of_c.proofs, vec![receiving(&a, a_on_b, &of_c)]),
        "the checkpoint claim is of another chain than the channel's",
    );
    // A's checkpoint, and C's events and message.
    let of_a = got(&a, &b, a_on_b, seq);
    let mixed = vec![of_a.proofs[0].clone(), of_c.proofs[1].clone()];
    refused(
        b.post(&mixed, vec![receiving_of(&a, a_on_b, &mixed, &of_c.record)]),
        "the events claim is of another chain than the channel's",
    );
    // A's claims, and C's message.
    refused(
        b.post(
            &of_a.proofs,
            vec![receiving_of(&a, a_on_b, &of_a.proofs, &of_c.record)],
        ),
        "a message is not from the channel's chain",
    );
    // C's checkpoint claim, with A's events and message.
    let mixed = vec![of_c.proofs[0].clone(), of_a.proofs[1].clone()];
    refused(
        b.post(&mixed, vec![receiving_of(&a, a_on_b, &mixed, &of_a.record)]),
        "the checkpoint claim is of another chain than the channel's",
    );
    // Renamed to chain A: it does not start from the consensus held for A,
    // and its proof no longer fits it.
    let RelayClaim::Checkpoint(mut renamed) = of_c.proofs[0].0.clone() else {
        panic!()
    };
    renamed.chain = a.id;
    let mixed = vec![
        (RelayClaim::Checkpoint(renamed), of_c.proofs[0].1.clone()),
        of_a.proofs[1].clone(),
    ];
    assert!(b
        .post(&mixed, vec![receiving_of(&a, a_on_b, &mixed, &of_a.record)])
        .ok()
        .is_err());
    assert_eq!(received(&b), vec![]);
    assert_eq!(held(&b, a_on_b, seq), (false, false));
    Ok(())
}

/// AN EVENT WHOSE EMITTER IS NOT RELAY is not a message: another service
/// emits, through the merkle service, the very key and bytes relay would
/// have, and it is proven to the checkpoint like any event; relay does
/// not find its own leaf among the leaves proven.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn an_event_not_emitted_by_relay_is_refused(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let forged = Record {
        fromChain: a.id,
        toChain: b.id,
        seq: 0,
        fromService: ECHO,
        toService: ECHO,
        expires: b.now() + DAY,
        bodyHash: psibase::sha256(b"forged"),
    };
    let (key, bytes) = (relay_core::message_key(&b.id, 0), psio::to_pssz(&forged));
    crate::Wrapper::push_from(&a.chain, ALICE)
        .emitRaw(key.clone(), bytes)
        .get()
        .unwrap();
    let checkpoint = a.checkpoint_after(a.head());
    a.produce_to(checkpoint);

    // The forger's event, proven as what it is: emitter rly-echo.
    let reply = a.query(
        account!("merkle"),
        &format!("proofs(relay: \"rly-echo\", keys: [\"{}\"], changesKnown: 0, checkpointsHeld: [{checkpoint}]) {{ proven {{ checkpoint claim proof }} }}", relay_core::hex(&key)),
    );
    let proven = &reply["proofs"]["proven"][0];
    let unhex = |value: &serde_json::Value| relay_core::unhex(value.as_str().unwrap()).unwrap();
    let events_claim: RelayClaim = psio::from_pssz(&unhex(&proven["claim"])).unwrap();
    let events_proof: RelayProof = psio::from_pssz(&unhex(&proven["proof"])).unwrap();
    let (claim, proof) = a.checkpoint(checkpoint, &b.consensus_held(&channel));
    let proofs = vec![
        (RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)),
        (events_claim, events_proof),
    ];
    // The proofs are true, and verify. Relay computes the leaf a message
    // of its own would have, and it is not there.
    refused(
        b.post(&proofs, vec![receiving_of(&a, channel, &proofs, &forged)]),
        "not among the leaves proven",
    );
    assert_eq!(received(&b), vec![]);
    Ok(())
}

/// A RECEIVER THAT FAILS UNDOES ONLY ITS OWN TRANSACTION. The message is
/// not processed, nothing of the transaction stays (not the checkpoint
/// either), and THE SAME PROOF IS ACCEPTED LATER. A receiver that always
/// fails for one message stops no other message, before or after it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_failing_receiver_rolls_back_and_stops_nobody(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let before = send(&a, &b.id, b"before");
    let bad = send(&a, &b.id, b"fail: refused by the receiver");
    let after = send(&a, &b.id, b"after");
    a.produce_to(a.checkpoint_after(a.head()));

    // The failing one, first: its transaction is undone, every time.
    for _ in 0..2 {
        let error = receive(&a, &b, channel, bad).unwrap_err().to_string();
        assert!(error.contains("refused by its receiver"), "{error}");
        assert_eq!(held(&b, channel, bad), (false, false));
    }
    let checkpoint = got(&a, &b, channel, bad)
        .checkpoint
        .expect("the checkpoint went with the failed transaction too")
        .checkpoint;
    assert!(!has_checkpoint(&b, &a.id, checkpoint));

    // A transaction that accepts and then fails in a LATER action: undone
    // whole; and the same claims, proofs and action alone are accepted.
    let good = got(&a, &b, channel, after);
    let failing = relay::Wrapper::pack_from(ALICE).endorse(channel);
    refused(
        b.post(&good.proofs, vec![receiving(&a, channel, &good), failing]),
        "only this chain's producers endorse a channel",
    );
    assert_eq!(held(&b, channel, after), (false, false));
    assert_eq!(received(&b), vec![]);
    b.post(&good.proofs, vec![receiving(&a, channel, &good)])
        .ok()?;
    assert_eq!(held(&b, channel, after), (true, false));

    // The one before it, after it.
    assert!(receive(&a, &b, channel, before)?);
    // A later message.
    let later = sent_and_provable(&a, &b, b"later");
    assert!(receive(&a, &b, channel, later)?);
    let kept: Vec<Vec<u8>> = received(&b)
        .into_iter()
        .map(|message| message.body)
        .collect();
    assert_eq!(
        kept,
        vec![b"after".to_vec(), b"before".to_vec(), b"later".to_vec()]
    );
    // The failing one fails still, and is still not processed.
    assert!(receive(&a, &b, channel, bad).is_err());
    assert_eq!(held(&b, channel, bad), (false, false));
    Ok(())
}

/// NO MESSAGE WAITS ON ANOTHER. Messages of two services, each under a
/// checkpoint of its own, are accepted in an order that is not the order
/// sent, with one never accepted at all. An account with no service
/// accepts its own message by calling relay itself.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn messages_are_accepted_in_any_order(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    relay::Wrapper::push_from(&b.chain, ALICE)
        .listen(a.id, channel)
        .get()?;
    let payloads: [(&[u8], AccountNumber); 5] = [
        (b"zero", ECHO),
        (b"one", ECHO),
        (b"alice's", ALICE),
        (b"three", ECHO),
        (b"four", ECHO),
    ];
    for (payload, to) in payloads {
        send_to(&a, &b.id, to, payload, 1);
        a.produce_to(a.checkpoint_after(a.head()));
    }
    // Accepted: 3, then 0, then alice's 2, then 4. Never 1.
    assert!(receive(&a, &b, channel, 3)?);
    assert!(receive(&a, &b, channel, 0)?);
    let hers = got(&a, &b, channel, 2);
    let accept = relay::Wrapper::pack_from(ALICE).accept(
        channel,
        hers.checkpoint.clone(),
        hers.events.clone(),
        hers.record.clone(),
    );
    let trace = b.post(&hers.proofs, vec![accept.clone()]);
    let answered: Option<Record> =
        psio::from_pssz(&answer_of(&trace, relay::SERVICE, "accept").unwrap()).unwrap();
    trace.ok()?;
    assert_eq!(answered, Some(hers.record.clone()));
    // Again, by her: a value, not a failure.
    let hers = got(&a, &b, channel, 2);
    let trace = b.post(
        &hers.proofs,
        vec![relay::Wrapper::pack_from(ALICE).accept(
            channel,
            hers.checkpoint.clone(),
            hers.events.clone(),
            hers.record.clone(),
        )],
    );
    assert_eq!(
        psio::from_pssz::<Option<Record>>(&answer_of(&trace, relay::SERVICE, "accept").unwrap())
            .unwrap(),
        None
    );
    trace.ok()?;
    assert!(receive(&a, &b, channel, 4)?);

    let kept: Vec<Vec<u8>> = received(&b)
        .into_iter()
        .map(|message| message.body)
        .collect();
    assert_eq!(
        kept,
        vec![b"three".to_vec(), b"zero".to_vec(), b"four".to_vec()]
    );
    let processed: Vec<bool> = (0..5).map(|seq| held(&b, channel, seq).0).collect();
    assert_eq!(processed, vec![true, false, true, true, true]);
    Ok(())
}

/// ONLY THE SERVICE A MESSAGE IS FOR ACCEPTS IT, AND ONLY ON THE CHANNEL
/// IT DECLARED. A service declares one channel for a chain; the same
/// again is harmless, another is refused. With two channels of one chain
/// here, what the other channel proves counts for nothing for that
/// service: not an accept, not a void.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_counts_only_for_its_service_on_its_declared_channel(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let x = register(&b, &a, ALICE)?;
    let listening = |service: AccountNumber| {
        relay::Wrapper::push_from(&b.chain, ALICE)
            .listening(service, a.id)
            .get()
            .unwrap()
    };
    assert_eq!(listening(ECHO), None);
    let zero = sent_and_provable(&a, &b, b"before the change");

    // NO CHANNEL DECLARED: nothing is accepted for the service. (By the
    // action of rly-echo that declares nothing itself: its `receive`
    // would declare the channel this chain uses for that chain.)
    let proven = got(&a, &b, x, zero);
    let undeclared = crate::Wrapper::pack_from(ALICE).receiveUnchecked(
        x,
        proven.checkpoint.clone(),
        proven.events.clone(),
        proven.record.clone(),
        body_of(&a, &b.id, zero),
    );
    refused(
        b.post(&proven.proofs, vec![undeclared]),
        "has declared no channel for that chain",
    );

    // A second channel of the same chain: registered after its producers
    // changed.
    a.change_producers(11);
    let y = register(&b, &a, ALICE)?;
    assert_ne!(x, y);
    let one = sent_and_provable(&a, &b, b"after the change");

    // DECLARING: a channel that is of that chain; once; the same again
    // does nothing; another is refused.
    let declare = |chain: ChainId, channel: ChannelId| {
        crate::Wrapper::push_from(&b.chain, ALICE)
            .listen(chain, channel)
            .get()
    };
    assert!(declare(a.id, [9u8; 32].into())
        .unwrap_err()
        .to_string()
        .contains("there is no such channel"));
    assert!(declare([9u8; 32].into(), x)
        .unwrap_err()
        .to_string()
        .contains("that channel is of another chain"));
    declare(a.id, x)?;
    declare(a.id, x)?;
    assert!(declare(a.id, y)
        .unwrap_err()
        .to_string()
        .contains("has declared another channel for that chain"));
    assert_eq!((listening(ECHO), listening(ALICE)), (Some(x), None));

    // ANOTHER CALLER: alice, bob, with the true proof.
    let bob = account!("bob");
    b.new_account(bob).unwrap();
    for caller in [ALICE, bob] {
        let accept = relay::Wrapper::pack_from(caller).accept(
            x,
            proven.checkpoint.clone(),
            proven.events.clone(),
            proven.record.clone(),
        );
        refused(
            b.post(&proven.proofs, vec![accept]),
            "only the service a message is for accepts it",
        );
    }

    // THE OTHER CHANNEL: message 1 is truly proven on Y. For rly-echo it
    // is nothing there.
    let on_y = got(&a, &b, y, one);
    refused(
        b.post(&on_y.proofs, vec![receiving(&a, y, &on_y)]),
        "listens to that chain on another channel",
    );
    assert_eq!(held(&b, x, one), (false, false));
    // Nor is it voided there, in its window.
    b.at(on_y.record.expires);
    let on_y = got(&a, &b, y, one);
    refused(
        b.post(&on_y.proofs, vec![voiding(y, &on_y)]),
        "listens to that chain on another channel",
    );
    // A service that declared nothing has nothing voided either.
    let hers = send_to(&a, &b.id, ALICE, b"alice declared nothing", 1);
    a.produce_to(a.checkpoint_after(a.head()));
    let hers = got(&a, &b, x, hers);
    b.at(hers.record.expires);
    refused(
        b.post(&hers.proofs, vec![voiding(x, &hers)]),
        "has declared no channel for that chain",
    );

    // On the declared channel X, which follows the change of producers
    // with the checkpoint's proof: voided there (it has expired).
    let on_x = got(&a, &b, x, one);
    b.post(&on_x.proofs, vec![voiding(x, &on_x)]).ok()?;
    assert_eq!(held(&b, x, one), (true, true));
    // The record is under X, the message's own channel. Nothing is held
    // under Y.
    assert_eq!(held(&b, y, one), (false, false));
    assert_eq!(received(&b), vec![]);
    Ok(())
}

/// VOID, ON ONE CLOCK. A message that expired unaccepted is voided in
/// the seven days after its expiry and at no other time, once; never
/// after it was accepted; and it is not accepted after it was voided.
/// The instants, on the receiving chain's block time: one second before
/// the expiry, the expiry, one second before the window ends, the end.
/// After the window the records are dropped, two for each new one, and
/// the message is then neither accepted nor voided.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_voided_only_in_its_window_and_once(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (mut a, b) = two_chains();
    let channel = heard(&b, &a);
    // Four messages in one block: one expiry.
    a.chain.set_auto_block_start(false);
    a.chain.start_block();
    for payload in [b"m0".as_slice(), b"m1", b"m2", b"m3"] {
        send(&a, &b.id, payload);
    }
    a.chain.start_block();
    a.chain.set_auto_block_start(true);
    a.produce_to(a.checkpoint_after(a.head()));
    let expires = got(&a, &b, channel, 0).record.expires;
    assert!((0..4).all(|seq| got(&a, &b, channel, seq).record.expires == expires));
    // (A posted transaction ends its block, and the next block is a
    // second later. So at each instant below the transactions are pushed
    // into the one open block, whose time is exactly that instant.)
    // Each brings the checkpoint's claim: whether it is held by then
    // does not matter.
    let all: Vec<Receivable> = (0..4)
        .map(|seq| receivable_with_checkpoint(&a, &b, channel, seq))
        .collect();
    let void_now = |seq: u64| {
        b.post_in_block(
            &all[seq as usize].proofs,
            vec![voiding(channel, &all[seq as usize])],
        )
    };
    let receive_now = |seq: u64| -> Result<bool, psibase::Error> {
        let trace = b.post_in_block(
            &all[seq as usize].proofs,
            vec![receiving(&a, channel, &all[seq as usize])],
        );
        let answered = answer_of(&trace, ECHO, "receive")
            .and_then(|bytes| psio::from_pssz::<bool>(&bytes).ok());
        trace.ok()?;
        Ok(answered.unwrap())
    };
    let void = |seq: u64| {
        let got = got(&a, &b, channel, seq);
        b.post(&got.proofs, vec![voiding(channel, &got)])
    };

    // ONE SECOND BEFORE THE EXPIRY: not voided; accepted.
    b.at(expires - 1);
    refused(void_now(1), "the message has not expired");
    assert!(receive_now(0)?);

    // AT THE EXPIRY: not accepted; voided, once.
    b.at(expires);
    assert!(receive_now(1)
        .unwrap_err()
        .to_string()
        .contains("the message has expired"));
    void_now(1).ok()?;
    // (Again, as another transaction: with an action more.)
    let again = b.post_in_block(
        &all[1].proofs,
        vec![
            voiding(channel, &all[1]),
            crate::Wrapper::pack_from(ALICE).count(),
        ],
    );
    refused(again, "the message has been processed");
    // Never after it was accepted.
    refused(void_now(0), "the message has been processed");
    // And not accepted after it was voided: it answers "processed".
    assert!(!receive_now(1)?);

    // ONE SECOND BEFORE THE WINDOW ENDS: voided.
    b.at(expires + VOID_WINDOW - 1);
    void_now(2).ok()?;
    // AT ITS END: neither.
    b.at(expires + VOID_WINDOW);
    refused(
        void_now(3),
        "the time in which the message could be voided has passed",
    );
    assert!(receive_now(3)
        .unwrap_err()
        .to_string()
        .contains("the message has expired"));
    b.chain.start_block();
    assert_eq!(
        (
            held(&b, channel, 0),
            held(&b, channel, 1),
            held(&b, channel, 2),
            held(&b, channel, 3)
        ),
        ((true, false), (true, true), (true, true), (false, false))
    );
    assert_eq!(received(&b).len(), 1);

    // THE RECORDS ARE DROPPED, TWO FOR EACH NEW ONE, oldest expiry and
    // lowest number first. Three are kept: 0, 1, 2.
    let kept = |seqs: std::ops::Range<u64>| -> Vec<bool> {
        seqs.map(|seq| held(&b, channel, seq).0).collect()
    };
    assert_eq!(kept(0..3), vec![true, true, true]);
    for payload in [b"n4".as_slice(), b"n5"] {
        send_to(&a, &b.id, ECHO, payload, 22);
    }
    a.produce_to(a.checkpoint_after(a.head()));
    assert!(receive(&a, &b, channel, 4)?);
    assert_eq!(
        kept(0..3),
        vec![false, false, true],
        "two dropped for the one written"
    );
    assert!(receive(&a, &b, channel, 5)?);
    assert_eq!(kept(0..3), vec![false, false, false]);
    assert_eq!(kept(4..6), vec![true, true], "theirs are not expired");

    // WITH THE RECORD GONE the message is still neither accepted nor
    // voided: its time has passed.
    assert!(receive(&a, &b, channel, 0)
        .unwrap_err()
        .to_string()
        .contains("the message has expired"));
    refused(
        void(0),
        "the time in which the message could be voided has passed",
    );
    refused(
        void(1),
        "the time in which the message could be voided has passed",
    );
    // That it was voided is kept for good.
    assert_eq!(
        (
            held(&b, channel, 1),
            held(&b, channel, 2),
            held(&b, channel, 0)
        ),
        ((false, true), (false, true), (false, false))
    );
    Ok(())
}

/// THE SENDER IS TOLD OF A VOID: a notice, a message from relay itself
/// to the service that sent the voided message, on its own chain. It
/// names the message by its number and the hash of its bytes, it is
/// accepted like any message, it can be sent again at any time (the
/// service keeps its own account of what it has undone), and a notice is
/// never voided.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_sender_is_told_of_a_void(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    let b_on_a = heard(&a, &b);
    send(&a, &b.id, b"another");
    let seq = sent_and_provable(&a, &b, b"never accepted");
    let lost = got(&a, &b, a_on_b, seq);
    assert_eq!(seq, 1);

    // A void needs the message proven, exactly as an accept does: a
    // message relay on A never sent is not voided.
    b.at(lost.record.expires);
    let never = Record {
        seq: 7,
        ..lost.record.clone()
    };
    refused(
        b.post(
            &lost.proofs,
            vec![relay::Wrapper::pack_from(ALICE).void(
                a_on_b,
                lost.checkpoint.clone(),
                lost.events.clone(),
                never,
            )],
        ),
        "not among the leaves proven",
    );
    refused(
        b.post(&[], vec![voiding(a_on_b, &lost)]),
        "carries no checkpoint claim",
    );
    // Nothing voided was ever told.
    let notify = |seq: u64| {
        relay::Wrapper::push_from(&b.chain, ALICE)
            .notify(a_on_b, seq)
            .get()
    };
    assert!(notify(seq)
        .unwrap_err()
        .to_string()
        .contains("no such message was voided on that channel"));

    // VOIDED, by anyone (alice), and with no body: the notice is message
    // 0 from B to A, a record from relay itself to the service that
    // sent the voided message. Its body is rebuilt from the voided
    // message's number and body hash.
    let told_at = b.now();
    b.post(&lost.proofs, vec![voiding(a_on_b, &lost)]).ok()?;
    b.produce_to(b.checkpoint_after(b.head()));
    let notice = got(&b, &a, b_on_a, 0);
    let told = Voided {
        seq,
        bodyHash: psibase::sha256(b"never accepted"),
    };
    assert_eq!(told.bodyHash, lost.record.bodyHash);
    assert_eq!(
        notice.record,
        Record {
            fromChain: b.id,
            toChain: a.id,
            seq: 0,
            fromService: relay::SERVICE,
            toService: ECHO,
            expires: told_at + 22 * DAY,
            bodyHash: psibase::sha256(&told.body())
        }
    );
    // Accepted at home through the same receiving action, with the body
    // anyone rebuilds. Another body is not the notice's.
    let wrong = Voided {
        seq: 0,
        bodyHash: told.bodyHash,
    };
    refused(
        a.post(
            &notice.proofs,
            vec![receiving_with(b_on_a, &notice, &wrong.body())],
        ),
        "the body given is not the body of that message",
    );
    a.post(
        &notice.proofs,
        vec![receiving_with(b_on_a, &notice, &told.body())],
    )
    .ok()?;
    let kept = received(&a);
    assert_eq!(
        (
            kept.len(),
            kept[0].notice,
            kept[0].fromChain,
            kept[0].fromService
        ),
        (1, true, b.id, relay::SERVICE)
    );
    assert_eq!(psio::from_pssz::<Voided>(&kept[0].body).unwrap(), told);
    // The home service has the voided message's own body: it sent it.
    assert_eq!(psibase::sha256(&body_of(&a, &b.id, seq)), told.bodyHash);

    // TOLD AGAIN, by anyone, as often as asked: a new record each time,
    // with the same body.
    notify(seq)?;
    b.produce_to(b.checkpoint_after(b.head()));
    let again = got(&b, &a, b_on_a, 1);
    assert_eq!(
        (again.record.fromService, again.record.bodyHash),
        (relay::SERVICE, psibase::sha256(&told.body()))
    );
    a.post(
        &again.proofs,
        vec![receiving_with(b_on_a, &again, &told.body())],
    )
    .ok()?;
    assert_eq!(
        received(&a).len(),
        2,
        "relay delivers each notice; the service is the one that knows it has heard it before"
    );

    // A NOTICE IS NEVER VOIDED, whatever the time.
    notify(seq)?;
    b.produce_to(b.checkpoint_after(b.head()));
    let third = got(&b, &a, b_on_a, 2);
    a.at(third.record.expires);
    let third = got(&b, &a, b_on_a, 2);
    refused(
        a.post(&third.proofs, vec![voiding(b_on_a, &third)]),
        "a notice is not voided",
    );
    // A message that was not voided is not one that can be told of.
    assert!(notify(0).is_err());
    Ok(())
}

/// THE BODY IS THE RECEIVING SERVICE'S TO CHECK. Relay answers a record:
/// that the sending service sent a message with this body hash. The
/// body comes from whoever calls. rly-echo's `receive` requires that
/// what it was handed has the record's hash, and refuses anything else;
/// a body of any size passes through, since relay never holds it. A
/// receiving action that does NOT check (`receiveUnchecked`, there to
/// show it) takes whatever it is handed, with a true record beside it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_body_is_checked_by_the_service_that_receives(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let big = vec![7u8; 5000];
    let seq = sent_and_provable(&a, &b, &big);
    let other = sent_and_provable(&a, &b, b"pay alice 5");
    let got_big = got(&a, &b, channel, seq);
    assert_eq!(got_big.record.bodyHash, psibase::sha256(&big));
    assert_eq!(
        psio::to_pssz(&got_big.record).len(),
        129,
        "the record is the same size whatever the body"
    );

    // Another body, an empty one, the right one with a byte more.
    for wrong in [
        b"pay mallory 5000".to_vec(),
        Vec::new(),
        [big.clone(), vec![0]].concat(),
    ] {
        refused(
            b.post(
                &got_big.proofs,
                vec![receiving_with(channel, &got_big, &wrong)],
            ),
            "the body given is not the body of that message",
        );
    }
    assert_eq!(
        held(&b, channel, seq),
        (false, false),
        "a refused body undoes the accept: the message is as it was"
    );
    // The body the sending service gives.
    assert_eq!(body_of(&a, &b.id, seq), big);
    b.post(&got_big.proofs, vec![receiving(&a, channel, &got_big)])
        .ok()?;
    assert_eq!(received(&b)[0].body, big);

    // WITHOUT THE CHECK: a true record, and a body that is not its own,
    // are taken together.
    let got_other = got(&a, &b, channel, other);
    let unchecked = crate::Wrapper::pack_from(ALICE).receiveUnchecked(
        channel,
        got_other.checkpoint.clone(),
        got_other.events.clone(),
        got_other.record.clone(),
        b"pay mallory 5000".to_vec(),
    );
    b.post(&got_other.proofs, vec![unchecked]).ok()?;
    assert_eq!(
        received(&b)[1].body,
        b"pay mallory 5000".to_vec(),
        "what a service that does not check is left holding"
    );
    assert_eq!(
        held(&b, channel, other),
        (true, false),
        "and the true message is spent"
    );
    Ok(())
}

/// WHAT IS IN STATE. After a registration, an accept with its
/// checkpoint, an accept under the held checkpoint and a void: relay's
/// rows are the channel (hashes of consensus), the checkpoint's range
/// root from the CLAIM, a record a message of (channel, number, expiry),
/// the void's (who sent the message, its body hash) and the channel a
/// service listens on. No body of any message, either. NO BYTE OF ANY PROOF: no header, no signature, no
/// hash of a path, no consensus.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn state_holds_claims_and_no_proof(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    use relay::tables::*;
    let (a, b) = two_chains();
    let (descent_claim, descent_proof) = a.descent();
    let channel = heard(&b, &a);
    send(&a, &b.id, b"accepted");
    send(&a, &b.id, b"accepted under the held checkpoint");
    let lost = send(&a, &b.id, b"voided");
    a.produce_to(a.checkpoint_after(a.head()));
    let first = got(&a, &b, channel, 0);
    b.post(&first.proofs, vec![receiving(&a, channel, &first)])
        .ok()?;
    let second = got(&a, &b, channel, 1);
    b.post(&second.proofs, vec![receiving(&a, channel, &second)])
        .ok()?;
    let third = got(&a, &b, channel, lost);
    b.at(third.record.expires);
    b.post(&third.proofs, vec![voiding(channel, &third)]).ok()?;

    // EVERY ROW, as it is.
    let channels: Vec<Channel> = b
        .chain
        .open::<Channel, ChainTable>()
        .get_index_pk()
        .iter()
        .collect();
    let checkpoints: Vec<Checkpoint> = b
        .chain
        .open::<Checkpoint, CheckpointTable>()
        .get_index_pk()
        .iter()
        .collect();
    let processed: Vec<Processed> = b
        .chain
        .open::<Processed, ProcessedTable>()
        .get_index_pk()
        .iter()
        .collect();
    let voided: Vec<VoidedRow> = b
        .chain
        .open::<VoidedRow, VoidedTable>()
        .get_index_pk()
        .iter()
        .collect();
    let listens: Vec<Listen> = b
        .chain
        .open::<Listen, ListenTable>()
        .get_index_pk()
        .iter()
        .collect();
    let sent: Vec<Sent> = b
        .chain
        .open::<Sent, SentTable>()
        .get_index_pk()
        .iter()
        .collect();

    let claimed = first
        .checkpoint
        .clone()
        .expect("the first accept carried the checkpoint");
    assert_eq!(channels.len(), 1);
    assert_eq!(
        (channels[0].chain, channels[0].start, channels[0].consensus),
        (a.id, descent_claim.consensus, claimed.toConsensus)
    );
    // Each checkpoint kept is one a transaction claimed, with the
    // claim's range root.
    let claims: Vec<&CheckpointClaim> = [&first, &second, &third]
        .into_iter()
        .filter_map(|got| got.checkpoint.as_ref())
        .collect();
    assert!(!checkpoints.is_empty() && checkpoints.len() == claims.len());
    for row in &checkpoints {
        assert!(claims
            .iter()
            .any(|claim| (row.channel, row.checkpoint, row.rangeRoot)
                == (channel, claim.checkpoint, claim.rangeRoot)));
    }
    let expiry = first.record.expires;
    assert_eq!(
        processed,
        vec![
            Processed {
                channel,
                seq: 0,
                expires: expiry
            },
            Processed {
                channel,
                seq: 1,
                expires: second.record.expires
            },
            Processed {
                channel,
                seq: lost,
                expires: third.record.expires
            }
        ]
    );
    assert_eq!(
        voided,
        vec![VoidedRow {
            channel,
            seq: lost,
            fromService: ECHO,
            bodyHash: psibase::sha256(b"voided")
        }]
    );
    assert_eq!(
        listens,
        vec![Listen {
            service: ECHO,
            chain: a.id,
            channel
        }]
    );
    // (What relay sent: the count of its notices to A.)
    assert_eq!(sent.len(), 1);

    // ALL OF IT, as bytes: nothing of a proof is in them.
    let mut state: Vec<u8> = Vec::new();
    channels
        .iter()
        .for_each(|row| state.extend(psio::to_pssz(row)));
    checkpoints
        .iter()
        .for_each(|row| state.extend(psio::to_pssz(row)));
    processed
        .iter()
        .for_each(|row| state.extend(psio::to_pssz(row)));
    voided
        .iter()
        .for_each(|row| state.extend(psio::to_pssz(row)));
    listens
        .iter()
        .for_each(|row| state.extend(psio::to_pssz(row)));
    sent.iter().for_each(|row| state.extend(psio::to_pssz(row)));
    let within = |needle: &[u8]| state.windows(needle.len()).any(|window| window == needle);
    assert!(
        within(&claimed.rangeRoot[..]),
        "the range root, which is the claim's"
    );
    let mut parts = 0;
    for (_, proof) in first.proofs.iter().chain(&third.proofs) {
        match proof {
            RelayProof::Checkpoint(proof) => {
                assert!(!within(&proof.headers[0]), "a header");
                assert!(
                    !within(&proof.confirm.commits[0].signature),
                    "a commit's signature"
                );
                assert!(!within(&proof.consensus), "the consensus");
                parts += 3;
            }
            RelayProof::Events(proof) => {
                for sibling in proof
                    .siblings
                    .iter()
                    .chain(proof.paths.iter().flat_map(|path| &path.siblings))
                    .filter(|hash| **hash != [0u8; 32])
                {
                    assert!(!within(&sibling[..]), "a hash of a path");
                    parts += 1;
                }
            }
            RelayProof::Descent(_) | RelayProof::Block(_) => {}
        }
    }
    assert!(parts >= 4, "the proofs had parts to look for");
    assert!(!within(&descent_proof.first), "the first block's header");
    for change in &descent_proof.changes {
        assert!(!within(&change.started) && !within(&change.ended));
    }
    // Nor a byte of any message's body: relay was never given one.
    assert!(!within(b"accepted") && !within(b"voided"));
    Ok(())
}

/// A RECORD IS UNDER THE CHANNEL A MESSAGE COUNTS ON, AND TOUCHES NO
/// OTHER. Two channels of one chain here; another service listens on
/// the second and accepts a message there. The record lands under that
/// channel. A message with the same number on the first channel is
/// untouched: it is still accepted there, and one that expires is still
/// voided there. And "already processed" is answered only when a record
/// is held under the message's own channel, after every check: never in
/// place of a refusal.
///
/// (The attack this stands against: a channel of the same chain id made
/// with producers of the attacker's own, a service of the attacker's
/// listening on it, and a forged message with a true message's number
/// accepted there. A channel with made-up producers cannot be registered
/// in a test, since a registration is proven from the chain id; so the
/// second channel here is a true one, and what is shown is that a record
/// written under it is not one under the first.)
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_record_under_one_channel_touches_no_other(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let x = heard(&b, &a);
    a.change_producers(11);
    let y = register(&b, &a, ALICE)?;
    // alice, "another service", listens on Y.
    relay::Wrapper::push_from(&b.chain, ALICE)
        .listen(a.id, y)
        .get()?;
    let hers = send_to(&a, &b.id, ALICE, b"for the service on Y", 1);
    let echos = send(&a, &b.id, b"for rly-echo on X");
    let lost = send(&a, &b.id, b"for rly-echo, never accepted");
    a.produce_to(a.checkpoint_after(a.head()));

    // Accepted on Y by the service that listens there.
    let on_y = got(&a, &b, y, hers);
    b.post(
        &on_y.proofs,
        vec![relay::Wrapper::pack_from(ALICE).accept(
            y,
            on_y.checkpoint.clone(),
            on_y.events.clone(),
            on_y.record.clone(),
        )],
    )
    .ok()?;
    assert_eq!(
        (held(&b, y, hers), held(&b, x, hers)),
        ((true, false), (false, false)),
        "the record is under Y, and only there"
    );

    // "ALREADY PROCESSED" IS NOT THE ANSWER TO A FAILED CHECK. The record
    // for that number is held (under Y). An accept of it that fails a
    // check fails; it does not answer "nothing":
    let accept = |caller: AccountNumber, channel: ChannelId, got: &Receivable, message: Record| {
        relay::Wrapper::pack_from(caller).accept(
            channel,
            got.checkpoint.clone(),
            got.events.clone(),
            message,
        )
    };
    let on_y = got(&a, &b, y, hers);
    // by another caller;
    let bob = account!("bob");
    b.new_account(bob).unwrap();
    refused(
        b.post(
            &on_y.proofs,
            vec![accept(bob, y, &on_y, on_y.record.clone())],
        ),
        "only the service a message is for accepts it",
    );
    // without its proof;
    refused(
        b.post(&[], vec![accept(ALICE, y, &on_y, on_y.record.clone())]),
        "carries no events claim",
    );
    // with other bytes;
    refused(
        b.post(
            &on_y.proofs,
            vec![accept(
                ALICE,
                y,
                &on_y,
                Record {
                    bodyHash: psibase::sha256(b"forged"),
                    ..on_y.record.clone()
                },
            )],
        ),
        "not among the leaves proven",
    );
    // on another channel than its own.
    let on_x = got(&a, &b, x, hers);
    refused(
        b.post(
            &on_x.proofs,
            vec![accept(ALICE, x, &on_x, on_x.record.clone())],
        ),
        "listens to that chain on another channel",
    );
    // With every check passed, it is the answer.
    let trace = b.post(
        &on_y.proofs,
        vec![accept(ALICE, y, &on_y, on_y.record.clone())],
    );
    assert_eq!(
        psio::from_pssz::<Option<Record>>(&answer_of(&trace, relay::SERVICE, "accept").unwrap())
            .unwrap(),
        None
    );
    trace.ok()?;

    // rly-echo's messages, on X: accepted, and voided, as if Y were not
    // there.
    assert!(receive(&a, &b, x, echos)?);
    let never = got(&a, &b, x, lost);
    b.at(never.record.expires);
    b.post(&never.proofs, vec![voiding(x, &never)]).ok()?;
    assert_eq!(
        (held(&b, x, echos), held(&b, x, lost)),
        ((true, false), (true, true))
    );
    assert_eq!(
        (held(&b, y, echos), held(&b, y, lost)),
        ((false, false), (false, false))
    );
    Ok(())
}

/// A FIRST MESSAGE NEEDS NO TRANSACTION TO DECLARE A CHANNEL. A proof is
/// made for a channel whether or not the service has declared it; the
/// service declares in the very action that accepts (rly-echo: the
/// channel this chain endorsed, if it has declared none). So the first
/// message from a chain is received by one transaction. On a channel
/// that is not the endorsed one, with nothing declared, it is refused.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_first_message_is_received_with_no_declaration_before_it(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let listening = || {
        relay::Wrapper::push_from(&b.chain, ALICE)
            .listening(ECHO, a.id)
            .get()
            .unwrap()
    };
    let seq = sent_and_provable(&a, &b, b"the first from that chain");
    assert_eq!(listening(), None);

    // Proven for the channel, with nothing declared: what a carrier
    // fetches does not depend on a declaration.
    let first = got(&a, &b, channel, seq);
    // THE FIRST CONNECTION TO A NETWORK IS THE ONE USED (interim): no
    // producers' action. One action: the service declares and accepts.
    assert_eq!(
        relay::Wrapper::push_from(&b.chain, ALICE)
            .endorsed(a.id)
            .get()
            .unwrap(),
        Some(channel)
    );
    b.post(&first.proofs, vec![receiving(&a, channel, &first)])
        .ok()?;
    assert_eq!(listening(), Some(channel));
    assert_eq!(held(&b, channel, seq), (true, false));
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// A CHECKPOINT WITH NO MESSAGE: how a channel is brought current with
/// its chain's changes of producers when nothing is being accepted. The
/// claim is an argument and its digest a claim of the transaction, as
/// everywhere; a message under that checkpoint then needs no checkpoint
/// claim of its own.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_channel_is_brought_current_by_a_checkpoint_alone(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let before = b.consensus_held(&channel);
    a.change_producers(11);
    let seq = sent_and_provable(&a, &b, b"after the change");
    let pending = got(&a, &b, channel, seq);
    let claim = pending.checkpoint.clone().expect("not held yet");
    assert_eq!((claim.fromConsensus, claim.changes), (before, 1));

    // Without its proof; then with it.
    refused(
        b.post(
            &[],
            vec![relay::Wrapper::pack_from(ALICE).checkpoint(channel, claim.clone())],
        ),
        "carries no checkpoint claim that is the one given",
    );
    b.post(
        &pending.proofs[..1],
        vec![relay::Wrapper::pack_from(ALICE).checkpoint(channel, claim.clone())],
    )
    .ok()?;
    assert_eq!(b.consensus_held(&channel), claim.toConsensus);
    assert_ne!(claim.toConsensus, before);
    assert!(has_checkpoint(&b, &a.id, claim.checkpoint));
    // Again: skipped.
    b.post(
        &pending.proofs[..1],
        vec![relay::Wrapper::pack_from(ALICE).checkpoint(channel, claim)],
    )
    .ok()?;

    // The message, with its events claim alone.
    let ready = got(&a, &b, channel, seq);
    assert!(ready.checkpoint.is_none() && ready.proofs.len() == 1);
    b.post(&ready.proofs, vec![receiving(&a, channel, &ready)])
        .ok()?;
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// A billing service that answers every call, as its bytes. Mirrored: the
/// stand-in `storesInItsEnd` of
/// packages/system/Transact/test/Transact-test.cpp, byte for byte (its text
/// is beside the bytes there): 212 bytes, sha256
/// ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561.
const BILLING_STAND_IN: [u8; 212] = [
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60, 0x06, 0x7f, 0x7f, 0x7f,
    0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60,
    0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
    0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52, 0x65,
    0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03, 0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01,
    0x07, 0x23, 0x03, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
    0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x06, 0x63, 0x61, 0x6c,
    0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00,
    0x20, 0x02, 0x42, 0x80, 0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
    0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a,
    0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b, 0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40,
    0x41, 0x20, 0x41, 0x01, 0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
    0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72, 0x65, 0x64, 0x00, 0x41,
    0x20, 0x0b, 0x01, 0x01,
];
// The bytes name two methods by their numbers.
const _: () = {
    assert!(psibase::method_raw!("endTransaction") == 751193765800050688);
    assert!(psibase::method_raw!("canPushTransaction") == 326819000312659968);
};

fn a_stand_in_bills(on: &TestChain) {
    let biller = account!("biller");
    on.new_account(biller).unwrap();
    services::setcode::Wrapper::push_from(&on.chain, biller)
        .setCode(
            biller,
            0,
            0,
            BILLING_STAND_IN.len() as u32,
            psibase::code_not_compressed(&BILLING_STAND_IN).into(),
        )
        .get()
        .unwrap();
    on.as_producers(vec![
        services::transact::Wrapper::pack().setBillingService(biller)
    ])
    .ok()
    .unwrap();
    assert_eq!(
        services::transact::Wrapper::push_from(&on.chain, ALICE)
            .getBillingService()
            .get()
            .unwrap(),
        biller,
        "`transact` was told who bills"
    );
}

/// WHAT AN ACCEPT COSTS, printed (it asserts only that they are
/// accepted): the time of the `accept` action and what the transaction
/// stored, for the first message under a checkpoint (which saves the
/// range root) and for the ones after it; and what a claim as a digest
/// adds to a transaction.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_cost_of_an_accept(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (mut a, b) = two_chains();
    let channel = heard(&b, &a);
    // Only a service that bills is told what a transaction stored.
    a_stand_in_bills(&b);
    let count = 32u64;
    a.chain.set_auto_block_start(false);
    a.chain.start_block();
    for seq in 0..count {
        send_to(&a, &b.id, ECHO, &[seq as u8; 64], 1);
    }
    a.chain.start_block();
    a.chain.set_auto_block_start(true);
    a.produce_to(a.checkpoint_after(a.head()));

    let mut times = Vec::new();
    let mut stored = Vec::new();
    let mut sizes = Vec::new();
    for seq in 0..count {
        let got = got(&a, &b, channel, seq);
        let trace = b.post(&got.proofs, vec![receiving(&a, channel, &got)]);
        fn accept_in(action: &ActionTrace) -> Option<&ActionTrace> {
            if action.action.service == relay::SERVICE
                && action.action.method == MethodNumber::from("accept")
            {
                return Some(action);
            }
            action
                .inner_traces
                .iter()
                .find_map(|inner| match &inner.inner {
                    InnerTraceEnum::ActionTrace(inner) => accept_in(inner),
                    _ => None,
                })
        }
        times.push(
            trace
                .action_traces
                .iter()
                .find_map(accept_in)
                .expect("the accept action")
                .total_time
                .ticks() as f64
                / 1000.0,
        );
        stored.push(
            trace
                .storage_settled()
                .map(|settled| (settled.user.objectiveAdded, settled.user.objectiveRemoved)),
        );
        sizes.push(
            got.proofs
                .iter()
                .map(|(claim, proof)| {
                    (
                        psio::to_pssz(claim).len(),
                        relay_core::ClaimProof::pack(claim, proof).len(),
                    )
                })
                .collect::<Vec<_>>(),
        );
        trace.ok()?;
    }
    let mut later = times[1..].to_vec();
    later.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "AN ACCEPT: accept action, microseconds: the first under a checkpoint {:.1}; later ones least {:.1} middle {:.1}. Stored (added, removed), rly-echo's own row included: by the first {:?}, by a later one {:?}. Claims (bytes of the claim, bytes of the claim with its proof): the first {:?}, a later one {:?}",
        times[0],
        later[0],
        later[later.len() / 2],
        stored[0],
        stored[1],
        sizes[0],
        sizes[1],
    );
    Ok(())
}

/// A REGISTRATION IS A PROOF, not an assertion: without the claim that
/// the producers descend from the chain id it is refused; so is another
/// chain's line of descent under this chain's id, and a first block that
/// is not the chain's. An endorsement is made once, by this chain's
/// producers.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_registration_is_proven(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let (claim, proof) = a.descent();
    assert!(
        claim.changes >= 1,
        "the chain moved from its first producers to BFT"
    );
    assert!(!claim.anyOneProducer);
    let action = |chain: ChainId, claim: &relay_core::DescentClaim| {
        relay::Wrapper::pack_from(ALICE).register(chain, claim.clone())
    };

    refused(
        b.post(&[], vec![action(a.id, &claim)]),
        "carries no claim that these producers descend",
    );
    // A's proof under B's own id, and under another chain's id.
    let mut other = claim.clone();
    other.chain = [7u8; 32].into();
    refused(
        b.post(
            &[(
                RelayClaim::Descent(other.clone()),
                RelayProof::Descent(proof.clone()),
            )],
            vec![action(other.chain, &other)],
        ),
        "its id is not the chain id",
    );
    // A change left out.
    let mut short = proof.clone();
    short.changes.pop();
    let mut fewer = claim.clone();
    fewer.changes -= 1;
    refused(
        b.post(
            &[(
                RelayClaim::Descent(fewer.clone()),
                RelayProof::Descent(short),
            )],
            vec![action(a.id, &fewer)],
        ),
        "do not lead to the consensus",
    );
    // A change signed with another key.
    let mut forged = proof.clone();
    for change in &mut forged.changes {
        if let Some(signature) = &mut change.signature {
            *signature = relay_testing::Key::new(9).sign(&[7u8; 32].into());
        }
    }
    assert!(b
        .post(
            &[(
                RelayClaim::Descent(claim.clone()),
                RelayProof::Descent(forged)
            )],
            vec![action(a.id, &claim)]
        )
        .ok()
        .is_err());
    // The true claim and proof, and an action that says something else:
    // another chain id beside the claim, or a claim that is not the one
    // the transaction carries.
    let truly = [(
        RelayClaim::Descent(claim.clone()),
        RelayProof::Descent(proof.clone()),
    )];
    refused(
        b.post(&truly, vec![action([7u8; 32].into(), &claim)]),
        "the claim is of another chain than the one to register",
    );
    let mut more = claim.clone();
    more.changes += 1;
    refused(
        b.post(&truly, vec![action(a.id, &more)]),
        "carries no claim that these producers descend",
    );
    let mut any_one = claim.clone();
    any_one.verifiers.clear();
    refused(
        b.post(&truly, vec![action(a.id, &any_one)]),
        "carries no claim that these producers descend",
    );
    // A chain does not register itself.
    let (own, own_proof) = b.descent();
    refused(
        b.post(
            &[(
                RelayClaim::Descent(own.clone()),
                RelayProof::Descent(own_proof),
            )],
            vec![action(b.id, &own)],
        ),
        "does not register itself",
    );

    let channel = register(&b, &a, ALICE)?;
    assert_eq!(channel, relay_core::channel_id(&a.id, &claim.consensus));
    assert_eq!(b.channel_of(&a.id), Some(channel));
    let row = relay::Wrapper::push_from(&b.chain, ALICE)
        .channel(channel)
        .get()
        .unwrap()
        .unwrap();
    // THE FIRST CONNECTION TO A NETWORK IS THE ONE USED, at once (interim).
    assert!(row.descentProven && row.endorsed && !row.anyOneProducer);
    assert_eq!(
        (row.chain, row.consensus, row.changes),
        (a.id, claim.consensus, claim.changes)
    );
    // The same registration again.
    assert!(register(&b, &a, ALICE)
        .unwrap_err()
        .to_string()
        .contains("already registered"));

    // ENDORSING is this chain's producers' alone. The one in use again:
    // nothing, and not a failure.
    let producers_endorse = |channel: ChannelId| {
        b.as_producers(vec![relay::Wrapper::pack_from(
            services::producers::PRODUCER_ACCOUNT_STRONG,
        )
        .endorse(channel)])
            .ok()
    };
    assert!(relay::Wrapper::push_from(&b.chain, ALICE)
        .endorse(channel)
        .get()
        .unwrap_err()
        .to_string()
        .contains("only this chain's producers"));
    assert_eq!(
        relay::Wrapper::push_from(&b.chain, ALICE)
            .endorsed(a.id)
            .get()
            .unwrap(),
        Some(channel)
    );
    producers_endorse(channel).unwrap();
    // A SECOND CONNECTION TO THE SAME NETWORK (its producers have changed)
    // is not used, and cannot be chosen in the first one's place.
    a.change_producers(7);
    let second = register(&b, &a, ALICE)?;
    assert_ne!(second, channel);
    assert!(
        !relay::Wrapper::push_from(&b.chain, ALICE)
            .channel(second)
            .get()
            .unwrap()
            .unwrap()
            .endorsed
    );
    assert_eq!(
        relay::Wrapper::push_from(&b.chain, ALICE)
            .endorsed(a.id)
            .get()
            .unwrap(),
        Some(channel)
    );
    assert!(producers_endorse(second)
        .unwrap_err()
        .to_string()
        .contains("already endorsed"));
    assert_eq!(
        b.query(
            relay::SERVICE,
            &format!("endorsed(chain: \"{}\")", relay_core::hex(&a.id[..]))
        )["endorsed"],
        relay_core::hex(&channel[..])
    );
    Ok(())
}

/// THE RANGE TREE on a chain: a checkpoint block whose range held a
/// message carries the range-root leaf first in its tree; a range with no
/// merkle event gets none, and the range after a checkpoint that carried
/// a leaf gets none for that alone.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_range_root_is_made_only_for_a_range_with_an_event(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    // Start at a checkpoint, so the ranges below are whole.
    a.produce_to(a.checkpoint_after(a.head()));
    let quiet = a.checkpoint_after(a.head());
    a.produce_to(quiet);
    assert_eq!(
        a.header(quiet).eventMerkleRoot,
        [0u8; 32],
        "a range with no merkle event gets no leaf"
    );

    send(&a, &b.id, b"x");
    let block = a.head();
    let checkpoint = a.checkpoint_after(block);
    a.produce_to(checkpoint);
    let header = a.header(checkpoint);
    assert_ne!(header.eventMerkleRoot, [0u8; 32]);
    // The leaf: emitter merkle, key the checkpoint, value the root of the
    // full tree over the range's event roots.
    let leaves: Vec<Checksum256> = (checkpoint - RANGE..checkpoint)
        .map(|number| a.header(number).eventMerkleRoot)
        .collect();
    let root = merkle_core::range::range_root(&leaves);
    assert_eq!(
        header.eventMerkleRoot,
        merkle_core::range::range_root_leaf_hash(checkpoint, &root)
    );
    assert_ne!(a.header(block).eventMerkleRoot, [0u8; 32]);

    // The next range holds that leaf's block and no other event: no leaf.
    let next = checkpoint + RANGE;
    a.produce_to(next);
    assert_eq!(
        a.header(next).eventMerkleRoot,
        [0u8; 32],
        "a range-root leaf alone does not make the next range's leaf"
    );
    // And the one after is quiet again.
    a.produce_to(next + RANGE);
    assert_eq!(a.header(next + RANGE).eventMerkleRoot, [0u8; 32]);
    Ok(())
}

/// NOTHING OF A PROOF IS IN WHAT THE TRANSACTION RUNS: the trace of its
/// own actions (every action and inner call, its arguments and results)
/// holds no header, no signature and no path of the proofs that were
/// checked; they were beside the transaction, as a signature is, and
/// were given to the verify service alone.
/// And the same transaction with its proofs left out is refused before
/// any action runs: the proofs are consumed where claims are verified.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_proof_is_beside_the_transaction_not_in_it(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let seq = sent_and_provable(&a, &b, b"claims only");
    let Receivable { proofs, record, .. } = got(&a, &b, channel, seq);
    let actions = vec![receiving_of(&a, channel, &proofs, &record)];

    // Without its proofs: one claim proof for each claim is required.
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: actions.clone(),
        claims: b.relay_claims(&proofs),
    };
    b.chain.fill_tapos(&mut trx, 2);
    let bare = b.chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    assert!(bare.ok().is_err(), "claims with no proofs");
    assert_eq!(received(&b), vec![]);

    let trace = b.post(&proofs, actions);
    // The trace has two parts: the check of each claim proof by the
    // verify service, which is given the proof (that part is not run
    // again on replay, and is no part of the chain's state); and the
    // transaction's own actions. The second is what is looked at.
    let (checks, run): (Vec<&ActionTrace>, Vec<&ActionTrace>) = trace
        .action_traces
        .iter()
        .partition(|action| action.action.service == relay_core::VERIFY_RELAY);
    assert_eq!(checks.len(), 2, "one check for each claim");
    assert!(!run.is_empty());
    let ran: Vec<u8> = run
        .iter()
        .flat_map(|action| psio::to_pssz(*action))
        .collect();
    trace.clone().ok()?;
    assert_eq!(received(&b).len(), 1);
    let within = |needle: &[u8]| ran.windows(needle.len()).any(|window| window == needle);
    let RelayProof::Checkpoint(checkpoint) = &proofs[0].1 else {
        panic!()
    };
    let RelayProof::Events(events) = &proofs[1].1 else {
        panic!()
    };
    assert!(!within(&checkpoint.headers[0]), "a header");
    assert!(
        !within(&checkpoint.confirm.commits[0].signature),
        "a commit's signature"
    );
    assert!(!within(&checkpoint.consensus), "the consensus");
    // (A sibling that is the leaf of a block with no event is 32 zero
    // bytes, which are everywhere.)
    for sibling in events
        .siblings
        .iter()
        .filter(|sibling| **sibling != [0u8; 32])
    {
        assert!(!within(&sibling[..]), "a hash of a path");
    }
    // What it does hold: the message, and the claims, which are an
    // action's arguments.
    assert!(within(&psio::to_pssz(&record)));
    let RelayClaim::Checkpoint(claim) = &proofs[0].0 else {
        panic!()
    };
    assert!(within(&claim.rangeRoot[..]));
    Ok(())
}

/// WHICH CODE CHECKED A PROOF. A transaction's claim names the code that
/// checks it by the hash of that code, and the node runs that code and no
/// other. Relay counts a claim as its own only under the code its checker
/// `verify-rly` holds: the same 32 bytes under other code were checked by
/// that other code, whatever it answers, and prove nothing to relay.
///
/// The other code is stored here by an account that is no verify service
/// and whose code no claim of this chain's producers names. (A verify
/// service of this chain's own producers cannot be the stage: the node
/// refuses a put of code under an account whose code a producer's claim
/// names, in the words "a producer's claim names this verify service".)
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_proof_counts_as_checked_by_the_code_that_checked_it(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = heard(&b, &a);
    let first = sent_and_provable(&a, &b, b"one");
    let second = sent_and_provable(&a, &b, b"two");

    // Code that accepts every claim: it answers the one byte 01 to
    // whatever it is called with, which is what the node takes for a yes
    // and nothing else is. The entry point of doc/consensus/host-api.md,
    // section 9 (wat2wasm):
    // (module (import "env" "setRetval" (func $setRetval (param i32 i32)))
    //         (memory (export "memory") 1)
    //         (data (i32.const 0) "\01")
    //         (func (export "start") (param i64))
    //         (func (export "called") (param i64 i64 i64 i32 i32)
    //           (call $setRetval (i32.const 0) (i32.const 1)))
    //         (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024))
    let accepts_everything: Vec<u8> = vec![
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x17, 0x04, 0x60, 0x02, 0x7f, 0x7f,
        0x00, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x60, 0x01,
        0x7f, 0x01, 0x7f, 0x02, 0x11, 0x01, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52,
        0x65, 0x74, 0x76, 0x61, 0x6c, 0x00, 0x00, 0x03, 0x04, 0x03, 0x01, 0x02, 0x03, 0x05, 0x03,
        0x01, 0x00, 0x01, 0x07, 0x2b, 0x04, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00,
        0x05, 0x73, 0x74, 0x61, 0x72, 0x74, 0x00, 0x01, 0x06, 0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64,
        0x00, 0x02, 0x0d, 0x70, 0x73, 0x69, 0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f,
        0x63, 0x00, 0x03, 0x0a, 0x13, 0x03, 0x02, 0x00, 0x0b, 0x08, 0x00, 0x41, 0x00, 0x41, 0x01,
        0x10, 0x00, 0x0b, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x0b, 0x07, 0x01, 0x00, 0x41, 0x00,
        0x0b, 0x01, 0x01,
    ];
    let holder = account!("says-yes");
    b.new_account(holder).unwrap();
    services::setcode::Wrapper::push_from(&b.chain, holder)
        .setCode(
            holder,
            0,
            0,
            accepts_everything.len() as u32,
            psibase::code_not_compressed(&accepts_everything).into(),
        )
        .get()
        .unwrap();
    let other_code = b
        .chain
        .code_hash_of(holder)
        .expect("the account holds the code it stored");
    assert_ne!(
        Some(other_code),
        b.chain.code_hash_of(account!("verify-rly")),
        "the other code is not relay's checker"
    );

    // UNDER RELAY'S OWN CHECKER a proven message is taken.
    let one = got(&a, &b, channel, first);
    b.post(&one.proofs, vec![receiving(&a, channel, &one)])
        .ok()?;
    assert_eq!(received(&b).len(), 1);

    // THE SAME 32 BYTES UNDER THE OTHER CODE PROVE NOTHING. The node runs
    // the code each claim names: that code answers 01 to anything, to a
    // proof that is no proof too, so the node takes the transaction.
    // Relay looks for its claim under the code verify-rly holds, and does
    // not find it.
    let two = got(&a, &b, channel, second);
    let (proofs, actions) = (two.proofs.clone(), vec![receiving(&a, channel, &two)]);
    let under_another = |claim: &RelayClaim| Claim {
        verifier: other_code,
        rawData: claim.digest().to_vec().into(),
    };
    refused(
        b.post_raw(
            vec![under_another(&proofs[0].0), under_another(&proofs[1].0)],
            vec![vec![1], vec![2]],
            actions,
        ),
        "carries no checkpoint claim that is the one given",
    );
    assert_eq!(received(&b).len(), 1);

    // The refusal was for the code and not for the message: under relay's
    // own checker the same message is taken.
    b.post(&two.proofs, vec![receiving(&a, channel, &two)])
        .ok()?;
    assert_eq!(received(&b).len(), 2);
    Ok(())
}

// ---------------------------------------------------------------------------
// What a channel is called: the other chain's own name, proven
// ---------------------------------------------------------------------------

const BRANDING: AccountNumber = account!("branding");

/// A chain with the Branding service (not in the tester's own set: a
/// chain that wants a name on other chains installs it), and alice.
fn named_chain(seed: u8) -> TestChain {
    let chain = TestChain::boot(seed, &["RelayTest", "Branding"]);
    chain.new_account(ALICE).unwrap();
    chain
}

/// The chain's owner names the network: branding's own action, which
/// emits the name as a merkle event.
fn call_it(chain: &TestChain, name: &str) {
    chain
        .as_producers(vec![Action {
            sender: BRANDING,
            service: BRANDING,
            method: MethodNumber::from("setNetworkName"),
            rawData: psio::to_pssz(&(name.to_string(),)).into(),
        }])
        .ok()
        .unwrap();
}

/// (name, its time, the channels with the same name), as relay+1 says.
fn named(on: &TestChain, channel: ChannelId) -> (Option<String>, Option<String>, Vec<String>) {
    let reply = on.query(relay::SERVICE, "chains { channel name nameTime sameName }");
    let row = reply["chains"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["channel"] == relay_core::hex(&channel[..]))
        .expect("the channel")
        .clone();
    (
        row["name"].as_str().map(str::to_string),
        row["nameTime"].as_str().map(str::to_string),
        row["sameName"]
            .as_array()
            .unwrap()
            .iter()
            .map(|other| other.as_str().unwrap().to_string())
            .collect(),
    )
}

fn naming(channel: ChannelId, proof: &relay_testing::NameProof) -> Action {
    relay::Wrapper::pack_from(ALICE).setName(
        channel,
        proof.checkpoint.clone(),
        proof.events.clone(),
        proof.event.serial,
        proof.event.time,
        proof.event.name.clone(),
        proof.event.profile.clone(),
    )
}

/// A CHANNEL IS NAMED BY WHAT ITS CHAIN CALLS ITSELF, ON A PROOF. A
/// channel begins unnamed. The other chain's Branding service emits its
/// name; anyone proves that event on the channel, and relay stores the
/// name with the event's serial and time. A later name replaces it; the
/// same proof again, and AN OLDER PROOF, change nothing and are not
/// failures. Nothing but the proven event names a channel: other bytes,
/// a name too long, no proof.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest", "Branding"))]
fn a_channel_is_named_by_the_other_chains_proven_name(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = (named_chain(1), named_chain(2));
    let channel = register(&b, &a, ALICE)?;
    assert_eq!(
        named(&b, channel),
        (None, None, vec![]),
        "a channel begins unnamed"
    );

    let said_at = a.now();
    call_it(&a, "alphanet");
    assert!(
        relay_testing::name_proof(&a, &b, channel).is_none(),
        "not provable before its checkpoint"
    );
    a.produce_to(a.checkpoint_after(a.head()));
    let first = relay_testing::name_proof(&a, &b, channel).expect("the name event, proven");
    // The value is the Branding service's own: a serial from 1, the
    // emitting block's time, the name.
    assert_eq!(
        (first.event.serial, first.event.name.as_str()),
        (1, "alphanet")
    );
    assert!(first.event.time >= said_at && first.event.time <= a.now());

    // NOTHING BUT THE PROVEN EVENT. No proof; another name, serial or
    // time beside the true proof; a name longer than an account name.
    refused(
        b.post(&[], vec![naming(channel, &first)]),
        "carries no checkpoint claim",
    );
    let with = |serial: u32, time: i64, name: &str| {
        relay::Wrapper::pack_from(ALICE).setName(
            channel,
            first.checkpoint.clone(),
            first.events.clone(),
            serial,
            time,
            name.to_string(),
            Vec::new(),
        )
    };
    refused(
        b.post(&first.proofs, vec![with(1, first.event.time, "omega")]),
        "that name is not among the leaves proven",
    );
    refused(
        b.post(&first.proofs, vec![with(9, first.event.time, "alphanet")]),
        "that name is not among the leaves proven",
    );
    refused(
        b.post(
            &first.proofs,
            vec![with(1, first.event.time + 1, "alphanet")],
        ),
        "that name is not among the leaves proven",
    );
    refused(
        b.post(
            &first.proofs,
            // One character more than an account name may have (24).
            vec![with(1, first.event.time, "abcdefghijklmnopqrstuvwxy")],
        ),
        "that is not a name event",
    );
    assert_eq!(named(&b, channel).0, None);

    // PROVEN: named, with the time the other chain said it.
    b.post(&first.proofs, vec![naming(channel, &first)]).ok()?;
    assert_eq!(
        named(&b, channel),
        (
            Some("alphanet".to_string()),
            Some(first.event.time.to_string()),
            vec![]
        )
    );
    // The same proof again: nothing, and not a failure.
    let again = relay_testing::name_proof(&a, &b, channel).unwrap();
    assert!(again.checkpoint.is_none(), "its checkpoint is held now");
    b.post(&again.proofs, vec![naming(channel, &again)]).ok()?;

    // THE CHAIN RENAMES ITSELF: a higher serial replaces the name.
    call_it(&a, "betanetw");
    a.produce_to(a.checkpoint_after(a.head()));
    let second = relay_testing::name_proof(&a, &b, channel).unwrap();
    assert_eq!(
        (second.event.serial, second.event.name.as_str()),
        (2, "betanetw")
    );
    b.post(&second.proofs, vec![naming(channel, &second)])
        .ok()?;
    assert_eq!(named(&b, channel).0, Some("betanetw".to_string()));

    // AN OLDER PROOF, true as it is, takes nothing back.
    b.post(&again.proofs, vec![naming(channel, &again)]).ok()?;
    assert_eq!(
        named(&b, channel),
        (
            Some("betanetw".to_string()),
            Some(second.event.time.to_string()),
            vec![]
        )
    );
    let row = relay::Wrapper::push_from(&b.chain, ALICE)
        .channel(channel)
        .get()?
        .unwrap();
    assert_eq!(
        (row.name.as_str(), row.nameSerial, row.nameTime),
        ("betanetw", 2, second.event.time)
    );
    Ok(())
}

/// ONLY THE BRANDING SERVICE NAMES ITS CHAIN. Another service emits the
/// very key and bytes a name event has, and it is proven like any event;
/// relay computes the leaf branding's event would have and does not find
/// it. And a chain that has no Branding service proves no name.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest", "Branding"))]
fn a_name_from_another_emitter_is_refused(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let forged = relay_core::NameEvent {
        serial: 1,
        time: a.now(),
        name: "alphanet".to_string(),
        profile: Vec::new(),
    };
    crate::Wrapper::push_from(&a.chain, ALICE)
        .emitRaw(relay_core::NAME_KEY.to_vec(), psio::to_pssz(&forged))
        .get()
        .unwrap();
    a.produce_to(a.checkpoint_after(a.head()));

    // The forger's event is true, and proven as what it is: rly-echo's.
    let proof =
        relay_testing::name_proof_of(&a, &b, channel, ECHO).expect("rly-echo's event, proven");
    assert_eq!(proof.event, forged);
    refused(
        b.post(&proof.proofs, vec![naming(channel, &proof)]),
        "that name is not among the leaves proven",
    );
    assert_eq!(named(&b, channel).0, None);
    // This chain has no Branding service: nothing of its own to prove.
    assert!(relay_testing::name_proof(&a, &b, channel).is_none());
    Ok(())
}

/// TWO CHANNELS OF ONE CHAIN EACH KEEP THEIR OWN NAME: a name proven on
/// one is not the other's. A chain registered before and after it
/// renamed itself: the first channel holds the old name until the new
/// one is proven on it too.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest", "Branding"))]
fn two_channels_of_one_chain_each_keep_their_name(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = (named_chain(1), named_chain(2));
    let x = register(&b, &a, ALICE)?;
    call_it(&a, "alphanet");
    // Anyone may ask the chain to say its name again, but not at will:
    // it said it a moment ago, under these producers.
    let publish = || {
        a.post(
            &[],
            vec![Action {
                sender: ALICE,
                service: BRANDING,
                method: MethodNumber::from("publishName"),
                rawData: psio::to_pssz(&()).into(),
            }],
        )
    };
    refused(
        publish(),
        "the name was emitted less than seven days ago, and the producers have not changed since",
    );
    a.produce_to(a.checkpoint_after(a.head()));
    let on_x = relay_testing::name_proof(&a, &b, x).unwrap();
    b.post(&on_x.proofs, vec![naming(x, &on_x)]).ok()?;

    a.change_producers(11);
    let y = register(&b, &a, ALICE)?;
    assert_ne!(x, y);
    assert_eq!(
        (named(&b, x).0, named(&b, y).0),
        (Some("alphanet".to_string()), None),
        "the new channel begins unnamed"
    );
    // What was emitted under the old producers is not provable on Y: its
    // checkpoint is before the consensus Y starts from. THE PRODUCERS
    // HAVE CHANGED, so anyone may have the chain say its name once more.
    publish().ok()?;
    refused(
        publish(),
        "the name was emitted less than seven days ago, and the producers have not changed since",
    );
    a.produce_to(a.checkpoint_after(a.head()));
    let on_y = relay_testing::name_proof(&a, &b, y).unwrap();
    assert_eq!(
        (on_y.event.serial, on_y.event.name.as_str()),
        (2, "alphanet")
    );
    b.post(&on_y.proofs, vec![naming(y, &on_y)]).ok()?;
    // Both channels of the one chain hold the one name now, and each is
    // told of the other.
    assert_eq!(
        (named(&b, x).2, named(&b, y).2),
        (vec![relay_core::hex(&y[..])], vec![relay_core::hex(&x[..])])
    );

    // THE CHAIN RENAMES ITSELF, and the new name is proven on Y alone:
    // X keeps what was proven on X.
    call_it(&a, "betanetw");
    a.produce_to(a.checkpoint_after(a.head()));
    let on_y = relay_testing::name_proof(&a, &b, y).unwrap();
    b.post(&on_y.proofs, vec![naming(y, &on_y)]).ok()?;
    assert_eq!(
        (named(&b, x).0, named(&b, y).0),
        (Some("alphanet".to_string()), Some("betanetw".to_string()))
    );
    assert_eq!(
        (named(&b, x).2, named(&b, y).2),
        (Vec::<String>::new(), Vec::<String>::new())
    );
    // Proven on X as well (X follows the change of producers with it).
    let on_x = relay_testing::name_proof(&a, &b, x).unwrap();
    b.post(&on_x.proofs, vec![naming(x, &on_x)]).ok()?;
    assert_eq!(named(&b, x).0, Some("betanetw".to_string()));
    Ok(())
}

/// TWO CHANNELS WITH THE SAME NAME ARE BOTH REPORTED. A name is a chain's
/// own word and nothing stops two chains from saying the same: here two
/// different chains both call themselves "samename". Each channel names
/// the other in `sameName`, so that a page never shows that name alone.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest", "Branding"))]
fn two_channels_with_one_name_are_both_reported(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b, c) = (named_chain(1), named_chain(2), named_chain(3));
    let a_on_b = register(&b, &a, ALICE)?;
    let c_on_b = register(&b, &c, ALICE)?;
    for chain in [&a, &c] {
        call_it(chain, "samename");
        chain.produce_to(chain.checkpoint_after(chain.head()));
    }
    let of_a = relay_testing::name_proof(&a, &b, a_on_b).unwrap();
    b.post(&of_a.proofs, vec![naming(a_on_b, &of_a)]).ok()?;
    assert_eq!(
        named(&b, a_on_b),
        (
            Some("samename".to_string()),
            Some(of_a.event.time.to_string()),
            vec![]
        ),
        "alone so far"
    );
    let of_c = relay_testing::name_proof(&c, &b, c_on_b).unwrap();
    b.post(&of_c.proofs, vec![naming(c_on_b, &of_c)]).ok()?;
    assert_eq!(named(&b, a_on_b).2, vec![relay_core::hex(&c_on_b[..])]);
    assert_eq!(named(&b, c_on_b).2, vec![relay_core::hex(&a_on_b[..])]);
    // A's name proven on C's channel: it is not C's chain's. The proof
    // brings its checkpoint, and that is what is refused first.
    refused(
        b.post(&of_a.proofs, vec![naming(c_on_b, &of_a)]),
        "the checkpoint claim is of another chain than the channel's",
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// A message proven by its own block (RECENT-PROOF.md)
// ---------------------------------------------------------------------------

fn has_block_root(on: &TestChain, of: &ChainId, number: u32) -> bool {
    on.query(
        relay::SERVICE,
        &format!(
            "hasBlockRoot(chain: \"{}\", number: {number})",
            relay_core::hex(&of[..])
        ),
    )["hasBlockRoot"]
        .as_bool()
        .unwrap()
}

/// Posts rly-echo's `receive` for a message proven by its own block.
fn receive_by_block(
    from: &TestChain,
    to: &TestChain,
    channel: ChannelId,
    seq: u64,
    after: u32,
) -> Result<bool, psibase::Error> {
    let got = receivable_by_block(from, to, channel, seq, after)
        .expect("the message's block is produced");
    let trace = to.post(&got.proofs, vec![receiving(from, channel, &got)]);
    let answered =
        answer_of(&trace, ECHO, "receive").and_then(|bytes| psio::from_pssz::<bool>(&bytes).ok());
    trace.ok()?;
    Ok(answered.expect("receive answers"))
}

// A MESSAGE IS ACCEPTED ON THE PROOF OF ITS OWN BLOCK, before the
// checkpoint after it exists: the block's header, the producers' commits
// of that block, and the leaf's path to the header's event root. The
// receiving action and its arguments are what they are for a checkpoint.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_accepted_on_the_proof_of_its_own_block(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    a.produce_to(a.checkpoint_after(a.head()));
    let seq = send(&a, &b.id, b"at once");
    let block = block_of(&a, &b.id, seq);
    let checkpoint = a.checkpoint_after(block);
    assert!(
        a.head() < checkpoint,
        "the checkpoint after the message's block is not produced"
    );
    assert!(
        receivable(&a, &b, a_on_b, seq).is_none(),
        "nothing by a checkpoint yet"
    );

    assert!(receive_by_block(&a, &b, a_on_b, seq, 0)?);
    assert_eq!(received(&b).last().unwrap().body, b"at once".to_vec());
    assert_eq!(held(&b, a_on_b, seq), (true, false));
    // What was kept: the block's own event root, and no checkpoint.
    assert!(has_block_root(&b, &a.id, block));
    assert!(!has_checkpoint(&b, &a.id, checkpoint) && !has_checkpoint(&b, &a.id, block));
    // The block's root is held: its claim is not needed again.
    let again = receivable_by_block(&a, &b, a_on_b, seq, 0).unwrap();
    assert!(again.checkpoint.is_none() && again.proofs.len() == 1);
    assert!(
        !receive_by_block(&a, &b, a_on_b, seq, 0)?,
        "processed already"
    );

    // LATER, BY ITS CHECKPOINT: the same leaf. It is accepted once,
    // whichever proof came first.
    a.produce_to(checkpoint);
    assert!(!receive(&a, &b, a_on_b, seq)?);
    assert!(has_checkpoint(&b, &a.id, checkpoint));
    assert_eq!(received(&b).len(), 1);

    // And the other order: by the checkpoint first, then by the block.
    let seq = send(&a, &b.id, b"in no hurry");
    a.produce_to(a.checkpoint_after(a.head()));
    assert!(receive(&a, &b, a_on_b, seq)?);
    assert!(!receive_by_block(&a, &b, a_on_b, seq, 0)?);
    assert_eq!(received(&b).len(), 2);
    Ok(())
}

// THE PRODUCERS COMMITTED A LATER BLOCK: the proof is that block's
// commits and the headers back to the message's block, each naming the
// one before. A header that is not of that line is refused.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_block_is_proven_by_the_commits_of_a_later_block(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    a.produce_to(a.checkpoint_after(a.head()));
    let seq = send(&a, &b.id, b"three blocks on");
    let block = block_of(&a, &b.id, seq);
    assert!(
        receivable_by_block(&a, &b, a_on_b, seq, 2).is_none(),
        "the later block is not produced"
    );
    a.produce_to(block + 2);
    assert!(a.head() < a.checkpoint_after(block));

    let got = receivable_by_block(&a, &b, a_on_b, seq, 2).unwrap();
    let (RelayClaim::Block(claim), RelayProof::Block(proof)) = got.proofs[0].clone() else {
        panic!("a block claim first")
    };
    assert_eq!(
        (
            proof.headers.len(),
            proof.confirm.blockNum,
            claim.checkpoint
        ),
        (3, block + 2, block)
    );
    // A header left out: the line is broken.
    let mut broken = proof.clone();
    broken.headers.remove(1);
    refused(
        b.post(
            &[
                (RelayClaim::Block(claim.clone()), RelayProof::Block(broken)),
                got.proofs[1].clone(),
            ],
            vec![receiving(&a, a_on_b, &got)],
        ),
        "the proof's headers are not a chain",
    );
    // The commits of the block itself given for the later one.
    let mut other = proof.clone();
    other.confirm = a.confirm(block);
    assert!(b
        .post(
            &[
                (RelayClaim::Block(claim.clone()), RelayProof::Block(other)),
                got.proofs[1].clone()
            ],
            vec![receiving(&a, a_on_b, &got)]
        )
        .ok()
        .is_err());
    assert_eq!(held(&b, a_on_b, seq), (false, false));

    b.post(&got.proofs, vec![receiving(&a, a_on_b, &got)])
        .ok()?;
    assert_eq!(held(&b, a_on_b, seq), (true, false));
    assert!(has_block_root(&b, &a.id, block));
    Ok(())
}

// WHICH ROOT A CLAIM IS OF is its kind, and one kind is not taken for the
// other: a block's event root is not a checkpoint's range root, in the
// proof or in what relay holds.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_block_root_and_a_range_root_are_not_taken_for_each_other(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    // A message in the block before a checkpoint, and one IN the
    // checkpoint block: that block then has a range root (of the range
    // before it) and an event root of its own.
    a.produce_to(a.checkpoint_after(a.head()));
    a.produce_to(a.checkpoint_after(a.head()) - 2);
    let before = send(&a, &b.id, b"before the checkpoint");
    let within = send(&a, &b.id, b"in the checkpoint block");
    let checkpoint = block_of(&a, &b.id, within);
    assert_eq!(
        (checkpoint % RANGE, block_of(&a, &b.id, before)),
        (0, checkpoint - 1)
    );

    let by_block = receivable_by_block(&a, &b, a_on_b, within, 0).unwrap();
    let (RelayClaim::Block(claim), RelayProof::Block(proof)) = by_block.proofs[0].clone() else {
        panic!("a block claim first")
    };
    let events = by_block.proofs[1].clone();
    let act = || vec![receiving(&a, a_on_b, &by_block)];
    // The block claim carried as a checkpoint claim: no proof fits it.
    let (_, checkpoint_proof) = a.checkpoint(checkpoint, &b.consensus_held(&a_on_b));
    refused(
        b.post(
            &[
                (
                    RelayClaim::Checkpoint(claim.clone()),
                    RelayProof::Checkpoint(checkpoint_proof),
                ),
                events.clone(),
            ],
            act(),
        ),
        "the range-root leaf is not under",
    );
    refused(
        b.post(
            &[
                (
                    RelayClaim::Checkpoint(claim.clone()),
                    RelayProof::Block(proof.clone()),
                ),
                events.clone(),
            ],
            act(),
        ),
        "the claim proof is not of the claim's kind",
    );
    // A block claim that names another root than its header's.
    let mut wrong = claim.clone();
    wrong.rangeRoot = [7u8; 32].into();
    refused(
        b.post(
            &[
                (RelayClaim::Block(wrong), RelayProof::Block(proof.clone())),
                events.clone(),
            ],
            act(),
        ),
        "the block's header does not carry the event root the claim names",
    );
    // The events of the block, with no root of the block held.
    refused(
        b.post(
            &[events.clone()],
            vec![crate::Wrapper::pack_from(ALICE).receive(
                a_on_b,
                None,
                by_block.events.clone(),
                by_block.record.clone(),
                b"in the checkpoint block".to_vec(),
            )],
        ),
        "that block's event root is not held on the channel",
    );

    // The message before, by the checkpoint: relay now holds the RANGE
    // root under the checkpoint's number.
    assert!(receive(&a, &b, a_on_b, before)?);
    assert!(has_checkpoint(&b, &a.id, checkpoint) && !has_block_root(&b, &a.id, checkpoint));
    // The block's events are still not provable from it: another root.
    refused(
        b.post(
            &[events.clone()],
            vec![crate::Wrapper::pack_from(ALICE).receive(
                a_on_b,
                None,
                by_block.events.clone(),
                by_block.record.clone(),
                b"in the checkpoint block".to_vec(),
            )],
        ),
        "that block's event root is not held on the channel",
    );
    // By its own block: both roots are held under the one number.
    b.post(&by_block.proofs, act()).ok()?;
    assert!(has_checkpoint(&b, &a.id, checkpoint) && has_block_root(&b, &a.id, checkpoint));
    assert_eq!(
        (held(&b, a_on_b, before), held(&b, a_on_b, within)),
        ((true, false), (true, false))
    );
    Ok(())
}

// A BLOCK WITH NO MERKLE EVENT has nothing to prove: its event root is
// zero, and a claim of it is refused.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_block_with_no_event_is_not_proven(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    a.produce_to(a.checkpoint_after(a.head()) + 1);
    let quiet = a.head();
    assert_eq!(a.header(quiet).eventMerkleRoot, [0u8; 32]);
    let (claim, proof) = a.block(quiet, quiet, &b.consensus_held(&a_on_b));
    refused(
        b.post(
            &[(RelayClaim::Block(claim.clone()), RelayProof::Block(proof))],
            vec![relay::Wrapper::pack_from(ALICE).checkpoint(a_on_b, claim)],
        ),
        "the block's header does not carry the event root the claim names",
    );
    Ok(())
}

// A CHANGE OF PRODUCERS PENDING AT THE MESSAGE'S BLOCK, which is where a
// recent block is likeliest to be: the block is committed by the set in
// office and by the incoming set, the proof carries both, and the
// channel's held consensus stays the one before the change. A proof
// with the commits of one set only is refused. After the change has
// ended, a message's block is proven with the change followed.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_block_is_proven_while_a_change_of_producers_is_pending(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = heard(&b, &a);
    let held_before = b.consensus_held(&a_on_b);
    a.produce_to(a.checkpoint_after(a.head()));
    a.begin_change(11);
    let seq = send(&a, &b.id, b"during the change");
    let block = block_of(&a, &b.id, seq);
    let joint = a.consensus_at(block);
    assert!(
        joint.next.is_some(),
        "the message's block {block} is not in the change"
    );

    let got = receivable_by_block(&a, &b, a_on_b, seq, 0).unwrap();
    let (RelayClaim::Block(claim), RelayProof::Block(proof)) = got.proofs[0].clone() else {
        panic!("a block claim first")
    };
    assert_eq!(
        (claim.changes, claim.fromConsensus, claim.toConsensus),
        (0, held_before, held_before)
    );
    assert!(proof.confirm.nextCommits.is_some());
    // Without the incoming set's commits.
    let mut one_set = proof.clone();
    one_set.confirm.nextCommits = None;
    assert!(b
        .post(
            &[
                (RelayClaim::Block(claim.clone()), RelayProof::Block(one_set)),
                got.proofs[1].clone()
            ],
            vec![receiving(&a, a_on_b, &got)]
        )
        .ok()
        .is_err());
    b.post(&got.proofs, vec![receiving(&a, a_on_b, &got)])
        .ok()?;
    assert_eq!(held(&b, a_on_b, seq), (true, false));
    assert_eq!(
        b.consensus_held(&a_on_b),
        held_before,
        "a block inside a change does not move the consensus held"
    );

    // The change ends; the next message's block is under the new set, and
    // its proof follows the change.
    a.settle();
    let seq = send(&a, &b.id, b"after the change");
    let block = block_of(&a, &b.id, seq);
    assert!(a.consensus_at(block).next.is_none());
    let got = receivable_by_block(&a, &b, a_on_b, seq, 0).unwrap();
    let RelayClaim::Block(claim) = got.proofs[0].0.clone() else {
        panic!("a block claim first")
    };
    assert_eq!(claim.changes, 1);
    b.post(&got.proofs, vec![receiving(&a, a_on_b, &got)])
        .ok()?;
    assert_ne!(b.consensus_held(&a_on_b), held_before);
    assert_eq!(b.consensus_held(&a_on_b), claim.toConsensus);
    assert_eq!(received(&b).len(), 2);
    Ok(())
}

// A MESSAGE'S WHOLE PROOF IS ASKED OF THIS CHAIN'S OWN RELAY, which asks
// this chain's merkle service ON CHAIN: a page of the sending chain needs
// no provider and no outside host for it. (A tester chain keeps none of a
// node's records of commits, so what is shown here is that the question
// reaches the merkle service and its answer comes back: the message is
// found, its block is named, and it is not proven final. A node's answer
// with the proof is shown on a live pair.)
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn relays_own_query_answers_a_messages_proof_from_the_merkle_service(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    heard(&b, &a);
    let seq = send(&a, &b.id, b"to be handed over");
    let block = block_of(&a, &b.id, seq);
    let ask = |seq: u64| -> String {
        let reply: serde_json::Value = a.chain.graphql(relay::SERVICE, &format!("query {{ exportProof(toChain: \"{}\", seq: \"{seq}\", changesKnown: 0) {{ proof by number }} }}", relay_core::hex(&b.id[..]))).unwrap();
        reply["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| reply["data"].to_string())
    };
    assert_eq!(ask(seq + 1), "not-ready: that message has not been sent");
    let said = ask(seq);
    assert!(
        said.starts_with(&format!(
            "not-ready: that message's block {block} is not proven final yet: "
        )),
        "{said}"
    );
    assert!(
        said.contains("this node holds no proof yet that the block is irreversible"),
        "{said}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// What a portal page needs: a chain registered and named in one
// transaction, the newest checkpoint held, and who registered
// ---------------------------------------------------------------------------

/// ONE TRANSACTION REGISTERS A CHAIN AND NAMES ITS CHANNEL: the descent
/// claim with `register`, and the name's two claims with `setName` on the
/// channel the same transaction makes. (What relay's plugin puts in a
/// page's transaction from the bytes the other chain's page exported.)
/// Then what a page reads back: the name, the newest checkpoint held with
/// the time this chain took it, and the history events of the
/// registration and of the producers' endorsement.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest", "Branding"))]
fn a_chain_is_registered_and_named_in_one_transaction(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (a, b, c) = (named_chain(1), named_chain(2), named_chain(3));
    let hex = relay_core::hex;
    // WHAT A'S OWN RELAY SAYS OF ITS NAME, asked on chain of its merkle
    // service. (A tester chain keeps none of a node's records of commits:
    // what is shown here is that the question is asked and answered. The
    // proof itself is shown on a live pair.)
    let ask = || -> String {
        let reply: serde_json::Value = a
            .chain
            .graphql(
                relay::SERVICE,
                "query { exportName(changesKnown: 0) { proof by number } }",
            )
            .unwrap();
        reply["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| reply["data"].to_string())
    };
    assert!(
        ask().starts_with("not-ready: no name of this chain can be proven yet"),
        "{}",
        ask()
    );
    call_it(&a, "alphanet");
    // WHAT IT SAYS OF ITSELF IS ONE DOCUMENT in its content store; its
    // content id goes out with the name, in a later event. The document
    // names its icon by content id.
    let image = b"\x89PNG the first network's picture".to_vec();
    let icon = ipfs_core::Cid::of_chunk(&image).to_string();
    a.as_producers(vec![Action {
        sender: BRANDING,
        service: BRANDING,
        method: MethodNumber::from("setLogo"),
        rawData: psio::to_pssz(&(image.clone(),)).into(),
    }])
    .ok()?;
    let json = format!(
        r#"{{"name":"Alpha Net","description":"The first of the test networks","icon":"{icon}"}}"#
    );
    let document = psio::pjson_json::from_json(&json).unwrap();
    a.as_producers(vec![Action {
        sender: BRANDING,
        service: BRANDING,
        method: MethodNumber::from("setProfileJson"),
        rawData: psio::to_pssz(&(json.clone(),)).into(),
    }])
    .ok()?;
    assert!(
        ask().starts_with("not-ready: the name's block "),
        "{}",
        ask()
    );
    a.produce_to(a.checkpoint_after(a.head()));

    // The name's proof for a channel that holds a's producers as its
    // descent names them: made here for chain c, where a is registered,
    // and posted on b, where it is not yet.
    let on_c = register(&c, &a, ALICE)?;
    let name = relay_testing::name_proof(&a, &c, on_c).expect("the name event, proven");
    let (descent, descent_proof) = a.descent();
    let channel = relay_core::channel_id(&a.id, &descent.consensus);
    assert_eq!(channel, on_c);
    assert!(b.channel_of(&a.id).is_none());
    let nothing: serde_json::Value = b
        .chain
        .graphql(
            relay::SERVICE,
            &format!(
                "query {{ latestCheckpoint(chain: \"{}\") {{ number }} }}",
                hex(&a.id[..])
            ),
        )
        .unwrap();
    assert_eq!(
        nothing["errors"][0]["message"],
        "that chain is not registered"
    );

    // The name alone, on a channel that is not there: refused.
    refused(
        b.post(&name.proofs, vec![naming(channel, &name)]),
        "there is no such channel",
    );
    let before = b.now();
    let mut proofs = vec![(
        RelayClaim::Descent(descent.clone()),
        RelayProof::Descent(descent_proof),
    )];
    proofs.extend(name.proofs.clone());
    b.post(
        &proofs,
        vec![
            relay::Wrapper::pack_from(ALICE).register(a.id, descent),
            naming(channel, &name),
        ],
    )
    .ok()?;
    assert_eq!(b.channel_of(&a.id), Some(channel));
    assert_eq!(named(&b, channel).0.as_deref(), Some("alphanet"));
    assert_eq!(
        (name.event.serial, name.event.profile.clone()),
        (2, relay_core::content_id(&document))
    );
    let text = ipfs_core::Cid::from_bytes(&name.event.profile)
        .unwrap()
        .to_string();
    let row = |on: &TestChain, channel: &ChannelId| {
        on.query(
            relay::SERVICE,
            "chains { channel profile profileHeld displayName description icon }",
        )["chains"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["channel"] == hex(&channel[..]))
            .unwrap()
            .clone()
    };
    // THE ID IS KEPT WITH THE NAME. The document is not on this chain: its
    // members are not known here until somebody keeps it here.
    let held = row(&b, &channel);
    assert_eq!(
        (
            held["profile"].as_str(),
            held["profileHeld"].as_bool(),
            held["description"].as_str()
        ),
        (Some(text.as_str()), Some(false), None),
        "{held}"
    );
    // ANOTHER PROFILE THAN THE ONE PROVEN, and bytes that are no content
    // id of one chunk, are refused (on c, which holds no name yet).
    let with = |profile: Vec<u8>| {
        relay::Wrapper::pack_from(ALICE).setName(
            on_c,
            name.checkpoint.clone(),
            name.events.clone(),
            name.event.serial,
            name.event.time,
            name.event.name.clone(),
            profile,
        )
    };
    refused(
        c.post(
            &name.proofs,
            vec![with(relay_core::content_id(b"another document"))],
        ),
        "that name is not among the leaves proven",
    );
    refused(
        c.post(&name.proofs, vec![with(Vec::new())]),
        "that name is not among the leaves proven",
    );
    refused(
        c.post(&name.proofs, vec![with(vec![1, 0x70, 0x12, 0x20, 9])]),
        "named by the content id of one raw chunk",
    );
    assert!(row(&c, &on_c)["profile"].is_null());

    // KEPT HERE: anyone hands in the document and the icon it names;
    // relay stores each in this chain's content store only if it is the
    // content proven. Then every row says what the document says.
    let keep = |document: &[u8], icon: Option<&[u8]>| {
        relay::Wrapper::pack_from(ALICE).keep(channel, document.to_vec(), icon.map(<[u8]>::to_vec))
    };
    refused(
        b.post(
            &[],
            vec![keep(
                &psio::pjson_json::from_json(r#"{"name":"Forged"}"#).unwrap(),
                None,
            )],
        ),
        "that is not the profile document proven for the channel",
    );
    refused(
        b.post(&[], vec![keep(&document, Some(b"\x89PNG another picture"))]),
        "that is not the icon the profile document names",
    );
    refused(
        b.post(
            &[],
            vec![relay::Wrapper::pack_from(ALICE).keep([9u8; 32].into(), document.clone(), None)],
        ),
        "there is no such channel",
    );
    b.post(&[], vec![keep(&document, Some(&image))]).ok()?;
    let held = row(&b, &channel);
    assert_eq!(
        (
            held["profileHeld"].as_bool(),
            held["displayName"].as_str(),
            held["description"].as_str(),
            held["icon"].as_str()
        ),
        (
            Some(true),
            Some("Alpha Net"),
            Some("The first of the test networks"),
            Some(icon.as_str())
        ),
        "{held}"
    );
    // Both are in this chain's content store, by their ids, as they were given.
    let served = |id: &str| {
        b.chain
            .get(account!("ipfs"), &format!("/ipfs/{id}"))
            .ok()
            .filter(|reply| reply.status == 200)
            .map(|reply| reply.body.clone())
    };
    assert_eq!(
        (served(&text), served(&icon)),
        (Some(document.clone()), Some(image.clone()))
    );
    // Again: nothing changes, and it is not a failure.
    b.post(&[], vec![keep(&document, Some(&image))]).ok()?;

    // THE NEWEST CHECKPOINT HELD: the one the name came under, taken now.
    let latest = b.query(
        relay::SERVICE,
        &format!(
            "latestCheckpoint(chain: \"{}\") {{ channel number time }}",
            hex(&a.id[..])
        ),
    )["latestCheckpoint"]
        .clone();
    assert_eq!(
        (
            latest["channel"].as_str().unwrap(),
            latest["number"].as_u64().unwrap() as u32
        ),
        (hex(&channel[..]).as_str(), name.events.checkpoint)
    );
    let taken: i64 = latest["time"].as_str().unwrap().parse().unwrap();
    assert!(
        taken >= before && taken <= b.now(),
        "{taken} is when b took it ({before}..{})",
        b.now()
    );

    // THE NETWORKS THIS CHAIN KNOWS, A PAGE AT A TIME: c is registered
    // here as well, so there are two channels.
    let other = register(&b, &c, ALICE)?;
    let page = |after: Option<&ChannelId>| {
        let after = after
            .map(|after| format!(", after: \"{}\"", hex(&after[..])))
            .unwrap_or_default();
        b.query(relay::SERVICE, &format!("networks(first: 1{after}) {{ rows {{ channel chain name displayName latestCheckpoint {{ number time }} }} more }}"))["networks"].clone()
    };
    let (low, high) = if channel < other {
        (channel, other)
    } else {
        (other, channel)
    };
    let first = page(None);
    assert_eq!(
        (
            first["rows"].as_array().unwrap().len(),
            first["rows"][0]["channel"].as_str().unwrap(),
            first["more"].as_bool().unwrap()
        ),
        (1, hex(&low[..]).as_str(), true)
    );
    let second = page(Some(&low));
    assert_eq!(
        (
            second["rows"][0]["channel"].as_str().unwrap(),
            second["more"].as_bool().unwrap()
        ),
        (hex(&high[..]).as_str(), false)
    );
    assert!(page(Some(&high))["rows"].as_array().unwrap().is_empty());
    let ours = if low == channel {
        &first["rows"][0]
    } else {
        &second["rows"][0]
    };
    assert_eq!(
        (
            ours["name"].as_str(),
            ours["displayName"].as_str(),
            ours["latestCheckpoint"]["number"]
                .as_u64()
                .map(|n| n as u32)
        ),
        (
            Some("alphanet"),
            Some("Alpha Net"),
            Some(name.events.checkpoint)
        )
    );
    let theirs = if low == channel {
        &second["rows"][0]
    } else {
        &first["rows"][0]
    };
    assert!(
        theirs["name"].is_null() && theirs["latestCheckpoint"].is_null(),
        "{theirs}"
    );

    // ONE CHAIN'S CHANNELS, AND ONE CHANNEL.
    let of_a = b.query(
        relay::SERVICE,
        &format!(
            "networksOf(chain: \"{}\") {{ channel name }}",
            hex(&a.id[..])
        ),
    )["networksOf"]
        .clone();
    assert_eq!(
        (
            of_a.as_array().unwrap().len(),
            of_a[0]["channel"].as_str().unwrap(),
            of_a[0]["name"].as_str()
        ),
        (1, hex(&channel[..]).as_str(), Some("alphanet"))
    );
    assert!(b.query(
        relay::SERVICE,
        &format!("networksOf(chain: \"{}\") {{ channel }}", hex(&[9u8; 32]))
    )["networksOf"]
        .as_array()
        .unwrap()
        .is_empty());
    let one = |channel: &ChannelId| {
        b.query(
            relay::SERVICE,
            &format!(
                "network(channel: \"{}\") {{ chain description }}",
                hex(&channel[..])
            ),
        )["network"]
            .clone()
    };
    assert_eq!(
        (
            one(&channel)["chain"].as_str().unwrap(),
            one(&channel)["description"].as_str().unwrap()
        ),
        (hex(&a.id[..]).as_str(), "The first of the test networks")
    );
    assert!(one(&[9u8; 32].into()).is_null());

    // WHO REGISTERED, AND THE ENDORSEMENT: history events, each with its block.
    b.chain.finish_block();
    let events = b.query(relay::SERVICE, "registrations(first: 10) { edges { node { chain channel by block { blockNum } } } } endorsements(first: 10) { edges { node { chain channel block { blockNum } } } }");
    let registered = events["registrations"]["edges"].as_array().unwrap();
    assert_eq!(registered.len(), 2, "{events}");
    let row = &registered[0]["node"];
    assert_eq!(
        (
            row["chain"].as_str().unwrap(),
            row["channel"].as_str().unwrap(),
            row["by"].as_str().unwrap()
        ),
        (hex(&a.id[..]).as_str(), hex(&channel[..]).as_str(), "alice")
    );
    let endorsed = events["endorsements"]["edges"].as_array().unwrap();
    // (Interim: each was the first connection to its network, so each is
    // the one used from the block of its registration.)
    assert_eq!(endorsed.len(), 2, "{events}");
    assert_eq!(
        endorsed[0]["node"]["channel"].as_str().unwrap(),
        hex(&channel[..])
    );
    assert_eq!(
        endorsed[0]["node"]["block"]["blockNum"],
        row["block"]["blockNum"]
    );
    // ONE CHANNEL'S OWN: who registered it and when, and when it was endorsed.
    let of = |channel: &ChannelId| {
        b.query(relay::SERVICE, &format!("connected(channel: \"{}\") {{ registeredBy registeredBlock registeredTime endorsedBlock endorsedTime }}", hex(&channel[..])))["connected"].clone()
    };
    let ours = of(&channel);
    assert_eq!(
        (
            ours["registeredBy"].as_str(),
            ours["registeredBlock"].as_u64(),
            ours["endorsedBlock"].as_u64()
        ),
        (
            Some("alice"),
            row["block"]["blockNum"].as_u64(),
            endorsed[0]["node"]["block"]["blockNum"].as_u64()
        ),
        "{ours}"
    );
    let (at, endorsed_at): (i64, i64) = (
        ours["registeredTime"].as_str().unwrap().parse().unwrap(),
        ours["endorsedTime"].as_str().unwrap().parse().unwrap(),
    );
    assert!(
        at >= before && at <= endorsed_at && endorsed_at <= b.now(),
        "{ours}"
    );
    let theirs = of(&other);
    assert!(
        theirs["registeredBy"] == "alice"
            && theirs["endorsedBlock"] == theirs["registeredBlock"]
            && !theirs["endorsedTime"].is_null(),
        "{theirs}"
    );
    assert!(of(&[7u8; 32].into())["registeredBy"].is_null());
    Ok(())
}

/// THE PRODUCERS' AUTHORITY IS THEIR ACCOUNTS', ON A CHAIN BOOTED AS A
/// PRODUCTION CHAIN IS (gofractally/psibase#2536): `psibase`'s own boot
/// with `ProducerAccount::HeldByNode`, so the producer's account is on
/// auth-delegate, owned by `fndrkey`, which is on auth-sig with the key a
/// node would hold; the producer also has a block key. An act of the
/// chain's own (making an account, which `accounts` sends and `root`
/// owns) is taken with that key's signature alone, and not with the block
/// key's or with none. Then the hand-over: the producer's account takes a
/// key of its own in ONE transaction sent as the account and signed with
/// the held key (auth-sig `setKeys`, accounts `setAuthServ`), after which
/// the held key authorizes nothing as the producers and the new key does.
/// (The fault this catches in `producers`: an auth service of the
/// producer's account that is remembered or resolved wrongly, and a block
/// key that still counts.)
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_producers_authority_follows_the_producers_account(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::{accounts, auth_delegate, auth_sig};
    use relay_testing::{Key, PRODUCER};
    let chain = TestChain::boot(3, &["RelayTest"]);
    let held = &chain.account_key;
    let block = &chain.key;
    let own = Key::account(77);
    assert_ne!(held.public(), block.public());
    chain.new_account(ALICE).unwrap();
    let auth_of = |account: AccountNumber| {
        accounts::Wrapper::push_from(&chain.chain, ALICE)
            .getAuthOf(account)
            .get()
            .unwrap()
    };
    assert_eq!(auth_of(PRODUCER), auth_delegate::SERVICE);
    assert_eq!(auth_of(psibase::FOUNDER_KEY_ACCOUNT), auth_sig::SERVICE);
    assert_eq!(
        chain.status().consensus.current.data.producers()[0].auth,
        block.claim(&chain.chain)
    );

    // An act of the chain's own, a new one each time.
    let count = std::cell::Cell::new(0u8);
    let act = |keys: &[&Key]| {
        count.set(count.get() + 1);
        let name: AccountNumber = format!("made{}", (b'a' + count.get()) as char)
            .parse()
            .unwrap();
        let trace = chain.push_signed(
            vec![accounts::Wrapper::pack().newAccount(
                name,
                account!("auth-any"),
                accounts::NewAccountMode::RequireNew,
            )],
            keys,
        );
        chain.chain.start_block();
        trace
    };
    let unauthorized = "Authorization for accounts -> accounts::";

    act(&[held]).ok()?;
    refused(act(&[block]), unauthorized);
    refused(act(&[]), unauthorized);
    refused(act(&[&own]), unauthorized);

    // The hand-over, in one transaction
    let own_key = psibase::AnyPublicKey { key: own.at_rest() };
    chain
        .push_signed(
            vec![
                psibase::set_key_action(PRODUCER, &own_key),
                psibase::set_auth_service_action(PRODUCER, auth_sig::SERVICE),
            ],
            &[held],
        )
        .ok()?;
    chain.chain.start_block();
    assert_eq!(auth_of(PRODUCER), auth_sig::SERVICE);

    refused(act(&[held]), unauthorized);
    act(&[&own]).ok()?;
    refused(act(&[block]), unauthorized);
    refused(act(&[]), unauthorized);
    refused(act(&[held, block]), unauthorized);
    Ok(())
}

/// THE PRODUCER'S ACCOUNT KEY REACHES EVERY ACCOUNT `root` OWNS, on a
/// chain booted as a production chain is (`ProducerAccount::HeldByNode`).
/// A transaction whose action is sent AS a package's account (`tokens`,
/// `nft`) or as `root` itself, and whose ONE claim is the key
/// the node holds for the producer's account, is taken: the account is on
/// auth-delegate and owned by `root`; `root` is owned by the producers'
/// strong authority; `producers` asks each producer's account's own auth
/// service; the producer's account is owned by `fndrkey`, whose auth-sig
/// key is the claim. The same transaction with the block key, with a key
/// of nobody's, or with no key is refused.
/// (The faults: the chain of owners cut anywhere along that path, so that
/// an operator's page, which signs as the producer's account, could not
/// act for a service's account; or a path that takes less than the key.)
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_producers_account_key_acts_for_root_and_for_every_account_root_owns(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::http_server;
    use relay_testing::Key;
    let chain = TestChain::boot(4, &["RelayTest"]);
    let held = &chain.account_key;
    let block = &chain.key;
    let nobodys = Key::account(78);
    for sender in ["tokens", "nft", "root"] {
        let sender: AccountNumber = sender.parse().unwrap();
        let act = |keys: &[&Key]| {
            let trace = chain.push_signed(
                vec![http_server::Wrapper::pack_from(sender).setPublic(true)],
                keys,
            );
            chain.chain.start_block();
            trace
        };
        let unauthorized = format!("Authorization for {sender} -> ");
        refused(act(&[]), &unauthorized);
        refused(act(&[block]), &unauthorized);
        refused(act(&[&nobodys]), &unauthorized);
        if let Err(error) = act(&[held]).ok() {
            panic!("as {sender}, with the producer's account key: {error}");
        }
    }

    // AFTER THE HAND-OVER the same authority is the producer's OWN key's,
    // and the bootstrap key's no longer: the producer's account takes a
    // key of its own (auth-sig `setKeys`, accounts `setAuthServ`) in one
    // transaction signed with the bootstrap key; `root`'s accounts then
    // answer to the new key alone.
    use psibase::services::auth_sig;
    use relay_testing::PRODUCER;
    let own = Key::account(79);
    let own_key = psibase::AnyPublicKey { key: own.at_rest() };
    // THE SAME TRANSACTION RETIRES THE ACCOUNT THAT HELD THE BOOTSTRAP KEY
    // (`fndrkey`): put on auth-none, which authorizes nothing, as its own
    // last act. It owned the producer's account and nothing else that is
    // read once that account is on auth-sig.
    let founder = psibase::FOUNDER_KEY_ACCOUNT;
    let as_founder = |keys: &[&Key]| {
        let trace = chain.push_signed(
            vec![http_server::Wrapper::pack_from(founder).setPublic(false)],
            keys,
        );
        chain.chain.start_block();
        trace
    };
    // (Before: the bootstrap key acts as that account, as any account's key does.)
    as_founder(&[held]).ok()?;
    chain
        .push_signed(
            vec![
                psibase::set_key_action(PRODUCER, &own_key),
                psibase::set_auth_service_action(PRODUCER, auth_sig::SERVICE),
                psibase::set_auth_service_action(founder, account!("auth-none")),
            ],
            &[held],
        )
        .ok()?;
    chain.chain.start_block();
    // THE BOOTSTRAP KEY NOW ACTS AS NOTHING AT ALL: not as the account
    // that held it, and (below) not as the producer's account or `root`'s.
    // (The fault: a key left on the node that still names an account.)
    refused(
        as_founder(&[held]),
        &format!("Authorization for {founder} -> "),
    );
    refused(
        as_founder(&[&own]),
        &format!("Authorization for {founder} -> "),
    );
    for sender in ["nft", "root"] {
        let sender: AccountNumber = sender.parse().unwrap();
        let act = |keys: &[&Key]| {
            let trace = chain.push_signed(
                vec![http_server::Wrapper::pack_from(sender).setPublic(false)],
                keys,
            );
            chain.chain.start_block();
            trace
        };
        let unauthorized = format!("Authorization for {sender} -> ");
        refused(act(&[held]), &unauthorized);
        refused(act(&[block]), &unauthorized);
        refused(act(&[]), &unauthorized);
        if let Err(error) = act(&[&own]).ok() {
            panic!("after the hand-over, as {sender}, with the producer's own key: {error}");
        }
    }
    Ok(())
}
