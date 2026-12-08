//! Relay between two simulated chains (gofractally/psibase#2448): a
//! message sent on one is delivered to the inbox on the other once and
//! only once, the service it is for takes it once, and everything that is
//! not exactly a proven message is refused.
//!
//! Each chain here has a producer with a real key and runs BFT with it.
//! The chains do not sign; the test makes the producer's signatures with
//! its key over the chains' real headers (`relay_testing`). Every proof
//! is carried as a claim of the transaction with its claim proof, and is
//! checked by `verify-rly` before `relay` runs.

use psibase::*;
use relay_core::{message_key, message_leaf, ChainId, ChannelId, Message, RelayClaim, RelayProof};
use relay_testing::{actions_for, carry, outcomes, register, Proven, TestChain, RANGE};

const ALICE: AccountNumber = account!("alice");
const ECHO: AccountNumber = account!("rly-echo");
/// What `deliver` answers for a message.
const NOW: u8 = relay::outcome::DELIVERED;
const ALREADY: u8 = relay::outcome::ALREADY;
const FULL: u8 = relay::outcome::INBOX_FULL;

fn two_chains() -> (TestChain, TestChain) {
    let a = TestChain::boot(1, &["RelayTest"]);
    let b = TestChain::boot(2, &["RelayTest"]);
    assert_ne!(a.id, b.id);
    a.new_account(ALICE).unwrap();
    b.new_account(ALICE).unwrap();
    (a, b)
}

fn send_to(on: &TestChain, to: &ChainId, service: AccountNumber, payload: &[u8]) -> u64 {
    // (The pusher finishes the block: the message's block is then the head.)
    crate::Wrapper::push_from(&on.chain, ALICE).send(*to, service, payload.to_vec()).get().unwrap()
}

fn send(on: &TestChain, to: &ChainId, payload: &[u8]) -> u64 {
    send_to(on, to, ECHO, payload)
}

/// What rly-echo has taken and kept, in the order it took them.
fn received(on: &TestChain) -> Vec<crate::tables::Received> {
    let count = crate::Wrapper::push_from(&on.chain, ALICE).count().get().unwrap();
    (0..count).map(|number| crate::Wrapper::push_from(&on.chain, ALICE).received(number).get().unwrap().unwrap()).collect()
}

/// rly-echo's own action, called by anyone: it takes message `seq` of the
/// channel out of relay's inbox. False: there was nothing for it to take.
fn receive(on: &TestChain, channel: ChannelId, seq: u64) -> Result<bool, psibase::Error> {
    crate::Wrapper::push_from(&on.chain, ALICE).receive(channel, seq).get()
}

/// Whether the message is marked delivered on the channel.
fn delivered(on: &TestChain, channel: ChannelId, seq: u64) -> bool {
    on.query(relay::SERVICE, &format!("delivered(channel: \"{}\", seq: \"{seq}\")", relay_core::hex(&channel)))["delivered"].as_bool().unwrap()
}

/// "not-delivered", "waiting" or "taken": the message, for `service`.
fn state(on: &TestChain, channel: ChannelId, service: AccountNumber, seq: u64) -> String {
    on.query(relay::SERVICE, &format!("message(channel: \"{}\", service: \"{service}\", seq: \"{seq}\") {{ state }}", relay_core::hex(&channel)))["message"]["state"].as_str().unwrap().to_string()
}

/// A service's inbox on a channel: how many wait, the limit, and the
/// numbers waiting.
fn inbox(on: &TestChain, channel: ChannelId, service: AccountNumber) -> (u64, u64, Vec<u64>) {
    let reply = on.query(relay::SERVICE, &format!("inbox(channel: \"{}\", service: \"{service}\") {{ waiting limit full messages {{ seq }} }}", relay_core::hex(&channel)));
    let inbox = &reply["inbox"];
    let (waiting, limit) = (inbox["waiting"].as_u64().unwrap(), inbox["limit"].as_u64().unwrap());
    assert_eq!(inbox["full"].as_bool().unwrap(), waiting >= limit);
    (waiting, limit, inbox["messages"].as_array().unwrap().iter().map(|message| message["seq"].as_str().unwrap().parse().unwrap()).collect())
}

/// An events claim of the same block with only its first `count` leaves:
/// the size a claim has for that many messages.
#[allow(non_snake_case)]
fn EventsClaimOf(claim: &relay_core::EventsClaim, count: usize) -> relay_core::EventsClaim {
    relay_core::EventsClaim { leaves: claim.leaves[..count].to_vec(), ..claim.clone() }
}

fn seq_of(carried: &relay::Carried) -> u64 {
    psio::from_pssz::<Message>(&carried.message).unwrap().seq
}

/// Sends one message from `a` and gets `a` past its checkpoint.
fn sent_and_provable(a: &TestChain, b: &TestChain, payload: &[u8]) -> (u64, Proven) {
    let seq = send(a, &b.id, payload);
    let block = a.head();
    a.produce_to(a.checkpoint_after(block));
    let proven = a.messages(&b.id, seq..seq + 1).pop().expect("the message is proven to its checkpoint");
    (seq, proven)
}

fn refused(trace: TransactionTrace, why: &str) {
    let Err(error) = trace.ok() else { panic!("accepted; expected: {why}") };
    let error = error.to_string();
    assert!(error.contains(why), "refused with: {error}\nexpected: {why}");
}

/// What a carrier posts for one block's messages: the checkpoint and the
/// events, each a claim with its proof, and the two actions, each with
/// its claim as an argument.
fn posting(a: &TestChain, b: &TestChain, channel: ChannelId, proven: &Proven) -> (Vec<(RelayClaim, RelayProof)>, Vec<Action>) {
    let (held, _) = b.channel_state(&channel);
    let (claim, proof) = a.checkpoint(proven.checkpoint, &held);
    let proofs = vec![(RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)), (RelayClaim::Events(proven.claim.clone()), RelayProof::Events(proven.proof.clone()))];
    let actions = actions_for(channel, ALICE, &proofs, &proven.messages);
    (proofs, actions)
}

/// A MESSAGE SENT ON ONE CHAIN IS DELIVERED ON THE OTHER, ONCE, in both
/// directions: it waits in the inbox of the service it is for, that
/// service takes it once, with the sending chain and the sending service
/// as relay gives them; a second carrying delivers nothing and is not an
/// error.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_delivered_once(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let a_on_b = register(&b, &a, ALICE)?;
    let b_on_a = register(&a, &b, ALICE)?;

    let seq = send(&a, &b.id, b"hello from a");
    assert_eq!(seq, 0);
    // Not provable until the checkpoint after its block: nothing to carry.
    assert_eq!(carry(&a, &b, a_on_b, ALICE)?, Vec::<u64>::new());
    assert_eq!(state(&b, a_on_b, ECHO, 0), "not-delivered");
    assert!(!receive(&b, a_on_b, 0)?, "nothing to take yet");
    a.produce_to(a.checkpoint_after(a.head()));
    assert_eq!(carry(&a, &b, a_on_b, ALICE)?, vec![0]);

    // DELIVERED: marked, and waiting in the inbox. No service was called.
    assert_eq!(received(&b), vec![]);
    assert!(delivered(&b, a_on_b, 0));
    assert_eq!(inbox(&b, a_on_b, ECHO), (1, relay::INBOX_LIMIT as u64, vec![0]));
    let waiting = b.query(relay::SERVICE, &format!("message(channel: \"{}\", service: \"rly-echo\", seq: \"0\") {{ state fromService payload }}", relay_core::hex(&a_on_b)));
    assert_eq!(waiting["message"], serde_json::json!({ "state": "waiting", "fromService": "rly-echo", "payload": relay_core::hex(b"hello from a") }));

    // The same for an asker that does not know which service it is for.
    let at = |seq: u64| b.query(relay::SERVICE, &format!("messageAt(channel: \"{}\", seq: \"{seq}\") {{ state toService fromService payload }}", relay_core::hex(&a_on_b)))["messageAt"].clone();
    assert_eq!(at(0), serde_json::json!({ "state": "waiting", "toService": "rly-echo", "fromService": "rly-echo", "payload": relay_core::hex(b"hello from a") }));
    assert_eq!(at(1)["state"], "not-delivered");

    // TAKEN, by the service it is for, in an action of its own.
    assert!(receive(&b, a_on_b, 0)?);
    assert_eq!(at(0), serde_json::json!({ "state": "taken", "toService": null, "fromService": null, "payload": null }));
    let got = received(&b);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].channel, got[0].fromChain, got[0].fromService, got[0].payload.as_slice()), (a_on_b, a.id, ECHO, b"hello from a".as_slice()));
    assert_eq!(state(&b, a_on_b, ECHO, 0), "taken");
    assert_eq!(inbox(&b, a_on_b, ECHO), (0, relay::INBOX_LIMIT as u64, vec![]));
    assert!(delivered(&b, a_on_b, 0), "a taken message stays marked");
    // Once.
    assert!(!receive(&b, a_on_b, 0)?);
    assert_eq!(received(&b).len(), 1);
    // A second carrier finds nothing left.
    assert_eq!(carry(&a, &b, a_on_b, ALICE)?, Vec::<u64>::new());
    assert_eq!(inbox(&b, a_on_b, ECHO).0, 0);

    // The other way, and several messages, in one block and in two.
    for payload in [b"one".as_slice(), b"two", b"three"] {
        send(&b, &a.id, payload);
    }
    b.produce_to(b.checkpoint_after(b.head()));
    send(&b, &a.id, b"four");
    b.produce_to(b.checkpoint_after(b.head()));
    assert_eq!(carry(&b, &a, b_on_a, ALICE)?, vec![0, 1, 2, 3]);
    assert_eq!(inbox(&a, b_on_a, ECHO), (4, relay::INBOX_LIMIT as u64, vec![0, 1, 2, 3]));
    for seq in 0..4 {
        assert!(receive(&a, b_on_a, seq)?);
    }
    let got: Vec<Vec<u8>> = received(&a).into_iter().map(|message| message.payload).collect();
    assert_eq!(got, vec![b"one".to_vec(), b"two".to_vec(), b"three".to_vec(), b"four".to_vec()]);

    // What the queries say.
    assert!(!delivered(&b, a_on_b, 1));
    assert_eq!(b.query(relay::SERVICE, "chainId")["chainId"], relay_core::hex(&b.id));
    Ok(())
}

/// THE SAME PROOF POSTED AGAIN is skipped, not an error: a checkpoint
/// already held and a message already delivered. Not while the message
/// waits, and NOT AFTER IT WAS TAKEN: a taken message is never put back
/// in the inbox and is never taken again.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_replay_is_skipped(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let (seq, proven) = sent_and_provable(&a, &b, b"once");
    let (proofs, actions) = posting(&a, &b, channel, &proven);
    let trace = b.post(&proofs, actions.clone());
    assert_eq!(outcomes(&trace), vec![NOW]);
    trace.ok()?;
    assert_eq!(inbox(&b, channel, ECHO).0, 1);
    // Again, while it waits: one row, not two.
    let trace = b.post(&proofs, actions.clone());
    assert_eq!(outcomes(&trace), vec![ALREADY]);
    trace.ok()?;
    assert_eq!(inbox(&b, channel, ECHO), (1, relay::INBOX_LIMIT as u64, vec![seq]));

    assert!(receive(&b, channel, seq)?);
    // Again, after it was taken: nothing is in the inbox, nothing to take.
    let trace = b.post(&proofs, actions);
    assert_eq!(outcomes(&trace), vec![ALREADY]);
    trace.ok()?;
    assert_eq!(inbox(&b, channel, ECHO).0, 0);
    assert_eq!(state(&b, channel, ECHO, seq), "taken");
    assert!(!receive(&b, channel, seq)?);
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// EVERYTHING THAT IS NOT EXACTLY THE PROVEN MESSAGE IS REFUSED, and
/// nothing is delivered by any of it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn what_is_not_proven_is_refused(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let (seq, proven) = sent_and_provable(&a, &b, b"proven");
    let (proofs, actions) = posting(&a, &b, channel, &proven);
    let deliver = |messages: Vec<relay::Carried>| actions_for(channel, ALICE, &proofs, &messages);
    // A transaction of altered claims and proofs, with the actions that
    // go with those claims.
    let tried = |bad: &Vec<(RelayClaim, RelayProof)>| b.post(bad, actions_for(channel, ALICE, bad, &proven.messages));
    let message: Message = psio::from_pssz(&proven.messages[0].message).unwrap();
    let carried = |message: &Message| relay::Carried { key: message_key(&message.toChain, message.seq), message: psio::to_pssz(message) };

    // NO PROOF AT ALL: the actions alone.
    refused(b.post(&[], actions.clone()), "carries no checkpoint claim");
    refused(b.post(&proofs[..1], actions.clone()), "carries no events claim");

    // AN ALTERED PAYLOAD.
    refused(b.post(&proofs, deliver(vec![carried(&Message { payload: b"forged".to_vec(), ..message.clone() })])), "not among the leaves proven");
    // AN ALTERED SENDER, RECEIVER, NUMBER.
    refused(b.post(&proofs, deliver(vec![carried(&Message { fromService: ALICE, ..message.clone() })])), "not among the leaves proven");
    refused(b.post(&proofs, deliver(vec![carried(&Message { toService: ALICE, ..message.clone() })])), "not among the leaves proven");
    refused(b.post(&proofs, deliver(vec![carried(&Message { seq: seq + 1, ..message.clone() })])), "not among the leaves proven");
    // AN ALTERED KEY: the key is not the one of the message's chain and number.
    refused(b.post(&proofs, deliver(vec![relay::Carried { key: message_key(&message.toChain, seq + 1), message: proven.messages[0].message.clone() }])), "key is not the key of its chain and number");
    // BYTES THAT ARE NOT A MESSAGE.
    refused(b.post(&proofs, deliver(vec![relay::Carried { key: proven.messages[0].key.clone(), message: vec![1, 2, 3] }])), "not a message");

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
        claim.leaves[0] = message_leaf(&message.toChain, seq, b"forged");
    }
    refused(tried(&bad), "not under its partition's root");
    // A RANGE ROOT THE CHECKPOINT DOES NOT HAVE, claimed.
    let mut bad = proofs.clone();
    if let RelayClaim::Checkpoint(claim) = &mut bad[0].0 {
        claim.rangeRoot[0] ^= 1;
    }
    refused(tried(&bad), "range-root leaf is not under");
    // A PROOF OF THE OTHER KIND beside a claim.
    let bad = vec![(proofs[0].0.clone(), proofs[1].1.clone()), proofs[1].clone()];
    refused(tried(&bad), "not of the claim's kind");

    // A HEADER NOT SIGNED BY THE CONSENSUS HELD: the commit made with
    // another key.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.confirm.commits[0].signature = relay_testing::Key::new(9).sign(&[7u8; 32]);
    }
    assert!(tried(&bad).ok().is_err(), "a commit not signed by the producer's key");
    // The right key over another block.
    let mut bad = proofs.clone();
    if let RelayProof::Checkpoint(proof) = &mut bad[0].1 {
        proof.confirm.commits[0].signature = a.confirm(proven.checkpoint - 1).commits[0].signature.clone();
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
    // claim: one more leaf, another range root, another checkpoint.
    let RelayClaim::Checkpoint(true_checkpoint) = proofs[0].0.clone() else { panic!() };
    let RelayClaim::Events(true_events) = proofs[1].0.clone() else { panic!() };
    let mut more = true_events.clone();
    more.leaves.push(message_leaf(&message.toChain, seq, b"forged"));
    let forged = carried(&Message { payload: b"forged".to_vec(), ..message.clone() });
    refused(
        b.post(&proofs, vec![actions[0].clone(), relay::Wrapper::pack_from(ALICE).deliver(channel, more, vec![proven.messages[0].clone(), forged])]),
        "carries no events claim that is the one given",
    );
    let mut other_root = true_checkpoint.clone();
    other_root.rangeRoot[0] ^= 1;
    refused(b.post(&proofs, vec![relay::Wrapper::pack_from(ALICE).checkpoint(channel, other_root)]), "carries no checkpoint claim that is the one given");
    let mut other_block = true_checkpoint.clone();
    other_block.checkpoint += RANGE;
    refused(b.post(&proofs, vec![relay::Wrapper::pack_from(ALICE).checkpoint(channel, other_block)]), "carries no checkpoint claim that is the one given");

    // THE RIGHT DIGEST, AND A PROOF FOR ANOTHER CLAIM. The transaction's
    // claim is the digest of the true claim; the claim proof holds an
    // altered claim (which the path beside it may well prove) and its
    // proof. The verify service hashes the claim it is given.
    let mut altered = true_events.clone();
    altered.leaves[0] = message_leaf(&message.toChain, seq, b"forged");
    let digests = || vec![proofs[0].0.to_claim(), proofs[1].0.to_claim()];
    let honest = |at: usize| relay_core::ClaimProof::pack(&proofs[at].0, &proofs[at].1);
    refused(
        b.post_raw(digests(), vec![honest(0), relay_core::ClaimProof::pack(&RelayClaim::Events(altered), &proofs[1].1)], actions.clone()),
        "the claim proof is for another claim than the transaction's",
    );
    // THE DIGEST IS OF THE VARIANT, not of the bare claim: a transaction
    // whose claim is the hash of the claim's own bytes proves nothing.
    let bare = Claim { service: relay_core::VERIFY_RELAY, rawData: psibase::sha256(&psio::to_pssz(&true_checkpoint)).to_vec().into() };
    refused(b.post_raw(vec![bare, proofs[1].0.to_claim()], vec![honest(0), honest(1)], actions.clone()), "the claim proof is for another claim than the transaction's");
    // The claim's bytes themselves, as they were before: not a digest.
    let whole = Claim { service: relay_core::VERIFY_RELAY, rawData: psio::to_pssz(&proofs[0].0).into() };
    refused(b.post_raw(vec![whole, proofs[1].0.to_claim()], vec![honest(0), honest(1)], actions.clone()), "the claim proof is for another claim than the transaction's");

    // Nothing was delivered or saved by any of that.
    assert!(!delivered(&b, channel, seq));
    assert_eq!(inbox(&b, channel, ECHO).0, 0);
    assert_eq!(inbox(&b, channel, ALICE).0, 0);
    let held = b.query(relay::SERVICE, &format!("hasCheckpoint(chain: \"{}\", number: {})", relay_core::hex(&a.id), proven.checkpoint));
    assert_eq!(held["hasCheckpoint"], false);
    // And the proof as it is, is accepted.
    b.post(&proofs, actions).ok()?;
    assert_eq!(inbox(&b, channel, ECHO).2, vec![seq]);
    Ok(())
}

/// A MESSAGE NAMES ITS CHAIN and is refused on any other: a message for
/// chain B, fully proven, posted on a third chain that has registered A.
/// And a header of ANOTHER CHAIN is not a proof for this channel.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_refused_on_another_chain(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let c = TestChain::boot(3, &["RelayTest"]);
    c.new_account(ALICE).unwrap();
    let a_on_c = register(&c, &a, ALICE)?;
    let a_on_b = register(&b, &a, ALICE)?;
    let (_, proven) = sent_and_provable(&a, &b, b"for b only");

    // On C, which holds a channel for A: proven, and not for C.
    let (proofs, actions) = posting(&a, &c, a_on_c, &proven);
    refused(c.post(&proofs, actions), "for another chain");
    assert!(!delivered(&c, a_on_c, 0));
    assert_eq!(inbox(&c, a_on_c, ECHO).0, 0);

    // On B, a checkpoint of chain C offered on the channel for A: C's
    // producers are not A's.
    let (_, from_c) = sent_and_provable(&c, &b, b"from c");
    let c_consensus = relay_core::settled(&c.consensus_at(from_c.checkpoint).current);
    let (mut claim, proof) = c.checkpoint(from_c.checkpoint, &c_consensus);
    let post = |claim: relay_core::CheckpointClaim| b.post(&[(RelayClaim::Checkpoint(claim.clone()), RelayProof::Checkpoint(proof.clone()))], vec![relay::Wrapper::pack_from(ALICE).checkpoint(a_on_b, claim)]);
    // As it is: a claim for chain C.
    refused(post(claim.clone()), "the checkpoint claim is of another chain than the channel's");
    // Renamed to chain A: it does not start from the consensus held for A.
    claim.chain = a.id;
    refused(post(claim.clone()), "does not start from the consensus held");
    // Renamed to A's consensus as well: the proof no longer fits the claim.
    let (held, _) = b.channel_state(&a_on_b);
    claim.fromConsensus = held;
    claim.toConsensus = held;
    refused(post(claim), "not the one the claim names");
    assert!(!delivered(&b, a_on_b, 0));
    assert_eq!(inbox(&b, a_on_b, ECHO).0, 0);
    Ok(())
}

/// AN EVENT WHOSE EMITTER IS NOT RELAY is not a message: another service
/// emits, through the merkle service, the very key and bytes relay would
/// have, and it is proven to the checkpoint like any event; relay does
/// not find its own leaf among the leaves proven.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn an_event_not_emitted_by_relay_is_refused(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let forged = Message { fromChain: a.id, toChain: b.id, seq: 0, fromService: ECHO, toService: ECHO, payload: b"forged".to_vec() };
    let (key, bytes) = (message_key(&b.id, 0), psio::to_pssz(&forged));
    crate::Wrapper::push_from(&a.chain, ALICE).emitRaw(key.clone(), bytes.clone()).get().unwrap();
    let block = a.head();
    let checkpoint = a.checkpoint_after(block);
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
    let (held, _) = b.channel_state(&channel);
    let (claim, proof) = a.checkpoint(checkpoint, &held);
    let proofs = vec![(RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)), (events_claim, events_proof)];
    let actions = actions_for(channel, ALICE, &proofs, &[relay::Carried { key, message: bytes }]);
    // The proofs are true, and verify. Relay computes the leaf a message
    // of its own would have, and it is not there.
    refused(b.post(&proofs, actions), "not among the leaves proven");
    assert!(!delivered(&b, channel, 0));
    assert_eq!(inbox(&b, channel, ECHO).0, 0);
    Ok(())
}

/// A RECEIVER THAT ALWAYS FAILS STOPS NO OTHER MESSAGE. Its message is
/// delivered like any other, since delivery calls no service; its own
/// action fails each time and the message stays in the inbox; every
/// other message on the channel, before and after it, to the same
/// service and to another, is delivered and taken. A message to an
/// account that has no service waits the same way.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_receiver_that_always_fails_stops_no_other_message(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let nobody = account!("nobody");
    let before = send(&a, &b.id, b"before");
    let bad = send(&a, &b.id, b"fail: refused by the receiver");
    let after = send(&a, &b.id, b"after");
    let other = send_to(&a, &b.id, ALICE, b"for alice");
    let lost = send_to(&a, &b.id, nobody, b"for nobody");
    a.produce_to(a.checkpoint_after(a.head()));
    // All five are delivered: the delivery cannot be made to fail by the
    // service a message is for.
    assert_eq!(carry(&a, &b, channel, ALICE)?, vec![before, bad, after, other, lost]);

    // The failing receiver: its action fails, and the message is in the
    // inbox as before. Every time.
    for _ in 0..3 {
        let error = receive(&b, channel, bad).unwrap_err().to_string();
        assert!(error.contains("refused by its receiver"), "{error}");
        assert_eq!(state(&b, channel, ECHO, bad), "waiting");
    }
    // The others are taken, after it and around it.
    assert!(receive(&b, channel, after)?);
    assert!(receive(&b, channel, before)?);
    let taken = relay::Wrapper::push_from(&b.chain, ALICE).take(channel, other).get()?.expect("alice's message");
    assert_eq!((taken.fromChain, taken.fromService, taken.payload.as_slice()), (a.id, ECHO, b"for alice".as_slice()));
    let got: Vec<Vec<u8>> = received(&b).into_iter().map(|message| message.payload).collect();
    assert_eq!(got, vec![b"after".to_vec(), b"before".to_vec()]);
    assert_eq!(inbox(&b, channel, ECHO), (1, relay::INBOX_LIMIT as u64, vec![bad]));
    assert_eq!(inbox(&b, channel, nobody).2, vec![lost]);

    // A later message is not held up either (RL-R7).
    let (later, _) = sent_and_provable(&a, &b, b"later");
    assert_eq!(carry(&a, &b, channel, ALICE)?, vec![later]);
    assert!(receive(&b, channel, later)?);
    // And nothing is left for a carrier to do: the failing message is
    // delivered, as far as relay goes.
    assert!(delivered(&b, channel, bad));
    assert_eq!(carry(&a, &b, channel, ALICE)?, Vec::<u64>::new());
    Ok(())
}

/// ANY ORDER. Messages are delivered in an order that is not the order
/// sent, with one left out, and taken in yet another order; the one left
/// out is delivered later. No number waits for a lower one.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn messages_are_delivered_and_taken_in_any_order(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    // Four messages, each under a checkpoint of its own.
    let proven: Vec<Proven> = [b"zero".as_slice(), b"one", b"two", b"three"].iter().map(|payload| sent_and_provable(&a, &b, payload).1).collect();
    let lacking = |below: u64| -> Vec<u64> {
        let reply = b.query(relay::SERVICE, &format!("notDelivered(channel: \"{}\", below: \"{below}\")", relay_core::hex(&channel)));
        reply["notDelivered"].as_array().unwrap().iter().map(|seq| seq.as_str().unwrap().parse().unwrap()).collect()
    };
    assert_eq!(lacking(4), vec![0, 1, 2, 3]);

    // Delivered: 2, then 0, then 3. Never 1.
    for at in [2usize, 0, 3] {
        let (proofs, actions) = posting(&a, &b, channel, &proven[at]);
        let trace = b.post(&proofs, actions);
        assert_eq!(outcomes(&trace), vec![NOW], "message {at}");
        trace.ok()?;
    }
    assert_eq!(lacking(4), vec![1]);
    assert_eq!(b.channel_state(&channel).1, 1, "the lowest number not delivered");
    assert_eq!(inbox(&b, channel, ECHO).2, vec![0, 2, 3]);
    assert!(!receive(&b, channel, 1)?, "not delivered: nothing to take");

    // Taken: 3, then 0.
    assert!(receive(&b, channel, 3)?);
    assert!(receive(&b, channel, 0)?);
    assert_eq!(inbox(&b, channel, ECHO).2, vec![2]);
    // The one left out, delivered after higher ones were taken.
    let (proofs, actions) = posting(&a, &b, channel, &proven[1]);
    b.post(&proofs, actions).ok()?;
    assert_eq!(lacking(4), Vec::<u64>::new());
    assert!(receive(&b, channel, 1)?);
    assert!(receive(&b, channel, 2)?);
    let got: Vec<Vec<u8>> = received(&b).into_iter().map(|message| message.payload).collect();
    assert_eq!(got, vec![b"three".to_vec(), b"zero".to_vec(), b"one".to_vec(), b"two".to_vec()]);
    Ok(())
}

/// ONLY THE SERVICE A MESSAGE IS FOR TAKES IT. Another caller of `take`
/// gets nothing and removes nothing, whoever it is: a user, another
/// service, the service that sent the message.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn only_the_service_a_message_is_for_takes_it(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let bob = account!("bob");
    b.new_account(bob).unwrap();
    let for_echo = send(&a, &b.id, b"for rly-echo");
    let for_alice = send_to(&a, &b.id, ALICE, b"for alice");
    a.produce_to(a.checkpoint_after(a.head()));
    assert_eq!(carry(&a, &b, channel, ALICE)?, vec![for_echo, for_alice]);

    // rly-echo's message: alice and bob call take, and get nothing.
    for caller in [ALICE, bob] {
        assert_eq!(relay::Wrapper::push_from(&b.chain, caller).take(channel, for_echo).get()?, None);
    }
    assert_eq!(state(&b, channel, ECHO, for_echo), "waiting");
    // alice's message: rly-echo (which sent it, on the other chain) calls
    // take, and gets nothing; so does bob.
    assert!(!receive(&b, channel, for_alice)?);
    assert_eq!(relay::Wrapper::push_from(&b.chain, bob).take(channel, for_alice).get()?, None);
    assert_eq!(state(&b, channel, ALICE, for_alice), "waiting");
    assert_eq!(received(&b), vec![]);

    // Each by its own.
    let taken = relay::Wrapper::push_from(&b.chain, ALICE).take(channel, for_alice).get()?.expect("alice's message");
    assert_eq!((taken.fromChain, taken.fromService, taken.payload.as_slice()), (a.id, ECHO, b"for alice".as_slice()));
    assert_eq!(relay::Wrapper::push_from(&b.chain, ALICE).take(channel, for_alice).get()?, None, "once");
    assert!(receive(&b, channel, for_echo)?);
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// DELIVERED AND TAKEN IN ONE TRANSACTION: the checkpoint, the delivery
/// and the receiving service's own action together. And ITS ROLLBACK: if
/// the receiving service's action fails there, the whole transaction
/// fails, and the message is neither marked nor in the inbox; delivered
/// alone it is in the inbox, where a failed take leaves it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_delivered_and_taken_in_one_transaction(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let (seq, proven) = sent_and_provable(&a, &b, b"all at once");
    let (proofs, mut actions) = posting(&a, &b, channel, &proven);
    actions.push(crate::Wrapper::pack_from(ALICE).receive(channel, seq));
    b.post(&proofs, actions).ok()?;
    assert_eq!(state(&b, channel, ECHO, seq), "taken");
    assert_eq!(inbox(&b, channel, ECHO).0, 0);
    assert_eq!(received(&b).len(), 1);

    // The rollback.
    let (seq, proven) = sent_and_provable(&a, &b, b"fail: refused by the receiver");
    let (proofs, deliver) = posting(&a, &b, channel, &proven);
    let mut actions = deliver.clone();
    actions.push(crate::Wrapper::pack_from(ALICE).receive(channel, seq));
    refused(b.post(&proofs, actions), "refused by its receiver");
    assert!(!delivered(&b, channel, seq));
    assert_eq!(state(&b, channel, ECHO, seq), "not-delivered");
    assert_eq!(inbox(&b, channel, ECHO).0, 0);
    // The checkpoint went with the failed transaction too.
    assert_eq!(b.query(relay::SERVICE, &format!("hasCheckpoint(chain: \"{}\", number: {})", relay_core::hex(&a.id), proven.checkpoint))["hasCheckpoint"], false);
    // Nothing was spent: the same proof, without the receiver, delivers.
    let trace = b.post(&proofs, deliver);
    assert_eq!(outcomes(&trace), vec![NOW]);
    trace.ok()?;
    assert_eq!(state(&b, channel, ECHO, seq), "waiting");
    // A failed take leaves it where it was.
    assert!(receive(&b, channel, seq).is_err());
    assert_eq!(inbox(&b, channel, ECHO), (1, relay::INBOX_LIMIT as u64, vec![seq]));
    assert_eq!(received(&b).len(), 1);
    Ok(())
}

/// A MESSAGE DELIVERED ON ONE CHANNEL IS NEVER TAKEN THROUGH ANOTHER.
/// Two channels on one chain, each with a message numbered 0 for the
/// same service: what is delivered on the first is not there to take on
/// the second, its proof is not accepted on the second, and each is
/// taken on its own channel with its own chain's name.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_message_is_taken_only_on_the_channel_it_was_delivered_on(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let c = TestChain::boot(3, &["RelayTest"]);
    c.new_account(ALICE).unwrap();
    let x = register(&b, &a, ALICE)?;
    let y = register(&b, &c, ALICE)?;
    assert_ne!(x, y);
    let (seq, from_a) = sent_and_provable(&a, &b, b"from a");
    let (_, from_c) = sent_and_provable(&c, &b, b"from c");
    assert_eq!(seq, 0);

    let (proofs, actions) = posting(&a, &b, x, &from_a);
    b.post(&proofs, actions).ok()?;
    // Delivered on X. On Y there is nothing: not marked, not to take.
    assert_eq!((state(&b, x, ECHO, 0), state(&b, y, ECHO, 0)), ("waiting".to_string(), "not-delivered".to_string()));
    assert!(!receive(&b, y, 0)?);
    assert_eq!(received(&b), vec![]);
    assert_eq!(state(&b, x, ECHO, 0), "waiting");
    // The proof from A, offered on Y: Y's chain is not A.
    refused(
        b.post(&proofs, actions_for(y, ALICE, &proofs, &from_a.messages)),
        "the checkpoint claim is of another chain than the channel's",
    );
    refused(b.post(&proofs[1..], actions_for(y, ALICE, &proofs[1..], &from_a.messages)), "the events claim is of another chain than the channel's");
    assert_eq!(state(&b, y, ECHO, 0), "not-delivered");

    // Y's own message 0.
    let (proofs, actions) = posting(&c, &b, y, &from_c);
    b.post(&proofs, actions).ok()?;
    assert_eq!((inbox(&b, x, ECHO).2, inbox(&b, y, ECHO).2), (vec![0], vec![0]));
    // Taken on Y: X's is still there. Then X's.
    assert!(receive(&b, y, 0)?);
    assert_eq!((state(&b, x, ECHO, 0), state(&b, y, ECHO, 0)), ("waiting".to_string(), "taken".to_string()));
    assert!(!receive(&b, y, 0)?);
    assert!(receive(&b, x, 0)?);
    let got: Vec<(ChannelId, ChainId, Vec<u8>)> = received(&b).into_iter().map(|message| (message.channel, message.fromChain, message.payload)).collect();
    assert_eq!(got, vec![(y, c.id, b"from c".to_vec()), (x, a.id, b"from a".to_vec())]);
    Ok(())
}

/// TWO CHANNELS OF ONE CHAIN. A chain registered, then registered again
/// after its producers changed, has two channels here. A message
/// delivered on the first is not there to take on the second; a proof
/// that starts from the first channel's consensus is not accepted on the
/// second. And THE SAME MESSAGE CAN BE PROVEN ON EACH: each channel keeps
/// its own record, so a message delivered on both is in the inbox twice,
/// once under each channel. `take` names the channel: a receiving
/// service accepts one channel of a chain and takes on that one only.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn two_channels_of_one_chain_keep_their_messages_apart(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let x = register(&b, &a, ALICE)?;
    let (zero, before) = sent_and_provable(&a, &b, b"before the change");
    a.change_producers(11);
    let y = register(&b, &a, ALICE)?;
    assert_ne!(x, y, "the same chain, registered with other producers: another channel");
    let (one, after) = sent_and_provable(&a, &b, b"after the change");
    assert_eq!((zero, one), (0, 1), "one count of messages for the chain, whatever the channel");

    // Message 0 on X, where it was sent under X's consensus.
    let (proofs, actions) = posting(&a, &b, x, &before);
    b.post(&proofs, actions).ok()?;
    assert_eq!((state(&b, x, ECHO, 0), state(&b, y, ECHO, 0)), ("waiting".to_string(), "not-delivered".to_string()));
    // Not to be taken through Y.
    assert!(!receive(&b, y, 0)?);
    assert_eq!(state(&b, x, ECHO, 0), "waiting");
    assert_eq!(received(&b), vec![]);
    // Its proof starts from X's consensus: Y does not hold that one.
    refused(
        b.post(&proofs, actions_for(y, ALICE, &proofs, &before.messages)),
        "does not start from the consensus held",
    );
    // The checkpoint X holds is X's: a delivery on Y cannot stand on it.
    refused(b.post(&proofs[1..], actions_for(y, ALICE, &proofs[1..], &before.messages)), "that checkpoint is not held on the channel");
    assert!(!delivered(&b, y, 0));

    // Message 1 on X: X follows the change of producers with the
    // checkpoint's proof. And on Y, which was registered after it.
    let (x_proofs, x_actions) = posting(&a, &b, x, &after);
    let trace = b.post(&x_proofs, x_actions);
    assert_eq!(outcomes(&trace), vec![NOW]);
    trace.ok()?;
    let (y_proofs, y_actions) = posting(&a, &b, y, &after);
    let trace = b.post(&y_proofs, y_actions);
    assert_eq!(outcomes(&trace), vec![NOW], "Y has its own record: the message is not 'already delivered' there");
    trace.ok()?;
    assert_eq!((inbox(&b, x, ECHO).2, inbox(&b, y, ECHO).2), (vec![0, 1], vec![1]));

    // Each is taken on its own channel, once, and the receiver is told
    // which.
    assert!(receive(&b, y, 1)?);
    assert!(!receive(&b, y, 1)?);
    assert_eq!((state(&b, x, ECHO, 1), state(&b, y, ECHO, 1)), ("waiting".to_string(), "taken".to_string()));
    assert!(receive(&b, x, 1)?);
    assert!(receive(&b, x, 0)?);
    let got: Vec<(ChannelId, Vec<u8>)> = received(&b).into_iter().map(|message| (message.channel, message.payload)).collect();
    assert_eq!(got, vec![(y, b"after the change".to_vec()), (x, b"after the change".to_vec()), (x, b"before the change".to_vec())]);
    Ok(())
}

/// A FULL INBOX. A service's inbox on a channel holds a limited number
/// of messages. A delivery for it there, once full, is LEFT OUT: not
/// marked, not kept, and `deliver` says so for that message; the other
/// services' messages in the same delivery go in. After the service
/// takes one, THE SAME PROOF delivers what was left out. The same
/// service's inbox on another channel is not touched by any of it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_full_inbox_leaves_out_only_its_own_services_messages(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (mut a, b) = two_chains();
    let c = TestChain::boot(3, &["RelayTest"]);
    c.new_account(ALICE).unwrap();
    let channel = register(&b, &a, ALICE)?;
    let other = register(&b, &c, ALICE)?;
    // rly-echo sets its own limit: two on each channel.
    crate::Wrapper::push_from(&b.chain, ALICE).setLimit(2).get()?;
    assert_eq!(inbox(&b, channel, ECHO), (0, 2, vec![]));
    assert_eq!(inbox(&b, channel, ALICE).1, relay::INBOX_LIMIT as u64, "the limit is the service's own");

    // One block: three for rly-echo, and one for alice after them.
    a.chain.set_auto_block_start(false);
    a.chain.start_block();
    b"012".iter().for_each(|payload| {
        send(&a, &b.id, &[*payload]);
    });
    send_to(&a, &b.id, ALICE, b"for alice");
    a.chain.start_block();
    a.chain.set_auto_block_start(true);
    a.produce_to(a.checkpoint_after(a.head()));
    let proven = a.messages(&b.id, 0..4);
    assert_eq!(proven.len(), 1, "one block, one proof");
    let seqs: Vec<u64> = proven[0].messages.iter().map(seq_of).collect();
    // What deliver answers for the numbers 0..4, whatever order the proof
    // lists them in.
    let by_seq = |trace: &TransactionTrace| -> Vec<u8> {
        let results = outcomes(trace);
        (0..4u64).map(|seq| results[seqs.iter().position(|at| *at == seq).unwrap()]).collect()
    };
    let (proofs, actions) = posting(&a, &b, channel, &proven[0]);

    // The first two fill the inbox; the third is left out; alice's goes in.
    let trace = b.post(&proofs, actions.clone());
    let first = by_seq(&trace);
    trace.ok()?;
    let left_out = (0..3u64).find(|seq| first[*seq as usize] == FULL).expect("one of rly-echo's three is left out");
    assert_eq!(first.iter().filter(|result| **result == NOW).count(), 3);
    assert_eq!(first[3], NOW, "alice's message is not held up by rly-echo's full inbox");
    assert!(!delivered(&b, channel, left_out), "left out: not marked");
    assert_eq!(state(&b, channel, ECHO, left_out), "not-delivered");
    let (waiting, limit, held) = inbox(&b, channel, ECHO);
    assert_eq!((waiting, limit), (2, 2));
    assert!(!held.contains(&left_out));
    assert_eq!(inbox(&b, channel, ALICE).2, vec![3]);
    // Nothing to take for it.
    assert!(!receive(&b, channel, left_out)?);

    // The same proof again, the inbox still full: left out again.
    let trace = b.post(&proofs, actions.clone());
    let again = by_seq(&trace);
    trace.ok()?;
    assert_eq!(again.iter().filter(|result| **result == ALREADY).count(), 3);
    assert_eq!(again[left_out as usize], FULL);
    // And a carrier is not done with it.
    assert_eq!(carry(&a, &b, channel, ALICE)?, Vec::<u64>::new());
    assert!(!delivered(&b, channel, left_out));

    // ANOTHER CHANNEL'S INBOX for the same service is its own: a message
    // for rly-echo from chain C goes in while the one from A is full.
    let (_, from_c) = sent_and_provable(&c, &b, b"from c");
    let (c_proofs, c_actions) = posting(&c, &b, other, &from_c);
    let trace = b.post(&c_proofs, c_actions);
    assert_eq!(outcomes(&trace), vec![NOW]);
    trace.ok()?;
    assert_eq!((inbox(&b, other, ECHO).0, inbox(&b, channel, ECHO).0), (1, 2));
    // Taking there makes no room here.
    assert!(receive(&b, other, 0)?);
    let trace = b.post(&proofs, actions.clone());
    assert_eq!(by_seq(&trace)[left_out as usize], FULL);
    trace.ok()?;

    // rly-echo takes one. THE SAME PROOF now delivers what was left out.
    assert!(receive(&b, channel, held[0])?);
    let trace = b.post(&proofs, actions.clone());
    let after = by_seq(&trace);
    trace.ok()?;
    assert_eq!(after[left_out as usize], NOW);
    assert_eq!(after.iter().filter(|result| **result == ALREADY).count(), 3);
    assert!(delivered(&b, channel, left_out));
    assert_eq!(inbox(&b, channel, ECHO), (2, 2, vec![held[1].min(left_out), held[1].max(left_out)]));
    assert!(receive(&b, channel, left_out)?);
    assert!(receive(&b, channel, held[1])?);
    assert_eq!(received(&b).len(), 4);
    Ok(())
}

/// THE LIMIT IS THE SERVICE'S OWN. `setInboxLimit` sets the limit of its
/// caller and of nobody else: an account cannot set a service's limit.
/// Zero: nothing is delivered for it. A lower limit removes nothing that
/// waits; it only stops more from arriving.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn an_inbox_limit_is_set_by_its_service_for_itself(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let limit = |service: AccountNumber| inbox(&b, channel, service).1;
    assert_eq!((limit(ECHO), limit(ALICE)), (relay::INBOX_LIMIT as u64, relay::INBOX_LIMIT as u64));

    // alice calls relay: it is alice's limit that changes. There is no
    // argument that names another service.
    relay::Wrapper::push_from(&b.chain, ALICE).setInboxLimit(0).get()?;
    assert_eq!((limit(ECHO), limit(ALICE)), (relay::INBOX_LIMIT as u64, 0));
    // rly-echo sets its own, in an action of its own.
    crate::Wrapper::push_from(&b.chain, ALICE).setLimit(3).get()?;
    assert_eq!((limit(ECHO), limit(ALICE)), (3, 0));

    // Zero: alice's message is left out; rly-echo's are delivered.
    let for_alice = send_to(&a, &b.id, ALICE, b"for alice");
    let one = send(&a, &b.id, b"one");
    let two = send(&a, &b.id, b"two");
    a.produce_to(a.checkpoint_after(a.head()));
    assert_eq!(carry(&a, &b, channel, ALICE)?, vec![one, two]);
    assert!(!delivered(&b, channel, for_alice));

    // A lower limit: the two that wait stay, and can be taken; no more
    // arrive until the inbox is below the limit.
    crate::Wrapper::push_from(&b.chain, ALICE).setLimit(1).get()?;
    assert_eq!(inbox(&b, channel, ECHO), (2, 1, vec![one, two]));
    let (three, _) = sent_and_provable(&a, &b, b"three");
    assert_eq!(carry(&a, &b, channel, ALICE)?, Vec::<u64>::new());
    assert!(receive(&b, channel, one)?);
    assert_eq!(carry(&a, &b, channel, ALICE)?, Vec::<u64>::new(), "one waits, of a limit of one");
    assert!(receive(&b, channel, two)?);
    // alice raises hers: both that were left out are delivered, by the
    // proofs as they were.
    relay::Wrapper::push_from(&b.chain, ALICE).setInboxLimit(5).get()?;
    assert_eq!(carry(&a, &b, channel, ALICE)?, vec![for_alice, three]);
    assert_eq!(inbox(&b, channel, ALICE), (1, 5, vec![for_alice]));
    assert_eq!(inbox(&b, channel, ECHO), (1, 1, vec![three]));
    Ok(())
}

/// WHAT A DELIVERY COSTS, printed (it asserts only that the deliveries
/// are accepted): the time of the `deliver` action for one message, and
/// what the transaction stored, for the first message of a delivered-row
/// and for the ones after it. A delivery reads and rewrites the row of
/// `relay::DELIVERED_ROW` bits its number falls in; the first one in a
/// row creates it.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn the_cost_of_a_delivery(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (mut a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let count = 48u64;
    a.chain.set_auto_block_start(false);
    a.chain.start_block();
    for seq in 0..count {
        // Each to a service of its own, so that every delivery writes the
        // same rows: an inbox row and a count row, both new.
        let to = AccountNumber::from_exact(&format!("to{seq}")).unwrap();
        send_to(&a, &b.id, to, &[7u8; 64]);
    }
    a.chain.start_block();
    a.chain.set_auto_block_start(true);
    a.produce_to(a.checkpoint_after(a.head()));
    let proven = a.messages(&b.id, 0..count).pop().unwrap();
    assert_eq!(proven.messages.len() as u64, count);
    let (held, _) = b.channel_state(&channel);
    let (claim, proof) = a.checkpoint(proven.checkpoint, &held);
    let checkpoint = [(RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof))];
    b.post(&checkpoint, actions_for(channel, ALICE, &checkpoint, &[])).ok()?;

    let events = [(RelayClaim::Events(proven.claim.clone()), RelayProof::Events(proven.proof.clone()))];
    let mut times = Vec::new();
    let mut stored = Vec::new();
    for message in &proven.messages {
        let trace = b.post(&events, actions_for(channel, ALICE, &events, &[message.clone()]));
        assert_eq!(outcomes(&trace), vec![NOW]);
        fn deliver_in(action: &ActionTrace) -> Option<&ActionTrace> {
            if action.action.service == relay::SERVICE && action.action.method == MethodNumber::from("deliver") {
                return Some(action);
            }
            action.inner_traces.iter().find_map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(inner) => deliver_in(inner),
                _ => None,
            })
        }
        let action = trace.action_traces.iter().find_map(deliver_in).expect("the deliver action");
        times.push(action.total_time.ticks() as f64 / 1000.0);
        stored.push(trace.storage_settled().map(|settled| (settled.user.objectiveAdded, settled.user.objectiveRemoved)));
        trace.ok()?;
    }
    // WHAT A DIGEST CLAIM ADDS to a transaction: the claim was once in
    // the transaction's claims; now its 32-byte digest is there, the
    // claim is an argument of its action, and it is in the claim proof
    // (until the proof is pruned).
    let added = |claim: &RelayClaim, as_argument: usize, dropped: usize| {
        let whole = psio::to_pssz(claim).len();
        format!("claim {whole} bytes: was {whole}; now {} with its proof ({:+}), {} once the proof is pruned ({:+})", 32 + as_argument + whole - dropped, (32 + as_argument - dropped) as i64, 32 + as_argument - dropped, (32 + as_argument - dropped) as i64 - whole as i64)
    };
    let one_message = EventsClaimOf(&proven.claim, 1);
    println!(
        "CLAIMS AS DIGESTS, bytes in a transaction. Checkpoint {}. Events of one message {} (the checkpoint number is no longer an argument of its own).",
        added(&checkpoint[0].0, psio::to_pssz(&match &checkpoint[0].0 { RelayClaim::Checkpoint(claim) => claim.clone(), _ => panic!() }).len(), 0),
        added(&RelayClaim::Events(one_message.clone()), psio::to_pssz(&one_message).len(), 4),
    );
    let first = times[0];
    let mut later = times[1..].to_vec();
    later.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "A DELIVERY, row of {} bits ({} bytes): deliver action, microseconds: the first in a row {first:.1}; later ones least {:.1} middle {:.1}. Stored (added, removed) by the first {:?}, by a later one {:?}",
        relay::DELIVERED_ROW,
        relay::DELIVERED_ROW / 8,
        later[0],
        later[later.len() / 2],
        stored[0],
        stored[1],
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
    assert!(claim.changes >= 1, "the chain moved from its first producers to BFT");
    assert!(!claim.anyOneProducer);
    let action = |chain: ChainId, claim: &relay_core::DescentClaim| relay::Wrapper::pack_from(ALICE).register(chain, "a".into(), claim.clone());

    refused(b.post(&[], vec![action(a.id, &claim)]), "carries no claim that these producers descend");
    // A's proof under B's own id, and under another chain's id.
    let mut other = claim.clone();
    other.chain = [7u8; 32];
    refused(b.post(&[(RelayClaim::Descent(other.clone()), RelayProof::Descent(proof.clone()))], vec![action(other.chain, &other)]), "its id is not the chain id");
    // A change left out.
    let mut short = proof.clone();
    short.changes.pop();
    let mut fewer = claim.clone();
    fewer.changes -= 1;
    refused(b.post(&[(RelayClaim::Descent(fewer.clone()), RelayProof::Descent(short))], vec![action(a.id, &fewer)]), "do not lead to the consensus");
    // A change signed with another key.
    let mut forged = proof.clone();
    for change in &mut forged.changes {
        if let Some(signature) = &mut change.signature {
            *signature = relay_testing::Key::new(9).sign(&[7u8; 32]);
        }
    }
    assert!(b.post(&[(RelayClaim::Descent(claim.clone()), RelayProof::Descent(forged))], vec![action(a.id, &claim)]).ok().is_err());
    // The true claim and proof, and an action that says something else:
    // another chain id beside the claim, or a claim that is not the one
    // the transaction carries.
    let truly = [(RelayClaim::Descent(claim.clone()), RelayProof::Descent(proof.clone()))];
    refused(b.post(&truly, vec![action([7u8; 32], &claim)]), "the claim is of another chain than the one to register");
    let mut more = claim.clone();
    more.changes += 1;
    refused(b.post(&truly, vec![action(a.id, &more)]), "carries no claim that these producers descend");
    let mut any_one = claim.clone();
    any_one.verifiers.clear();
    refused(b.post(&truly, vec![action(a.id, &any_one)]), "carries no claim that these producers descend");
    // A chain does not register itself.
    let (own, own_proof) = b.descent();
    refused(b.post(&[(RelayClaim::Descent(own.clone()), RelayProof::Descent(own_proof))], vec![action(b.id, &own)]), "does not register itself");

    let channel = register(&b, &a, ALICE)?;
    assert_eq!(channel, relay_core::channel_id(&a.id, &claim.consensus));
    assert_eq!(b.channel_of(&a.id), Some(channel));
    let row = relay::Wrapper::push_from(&b.chain, ALICE).channel(channel).get().unwrap().unwrap();
    assert!(row.descentProven && !row.endorsed && !row.anyOneProducer);
    assert_eq!((row.chain, row.consensus, row.changes), (a.id, claim.consensus, claim.changes));
    // The same registration again.
    assert!(register(&b, &a, ALICE).unwrap_err().to_string().contains("already registered"));

    // ENDORSING: this chain's producers, once.
    assert!(relay::Wrapper::push_from(&b.chain, ALICE).endorse(channel).get().unwrap_err().to_string().contains("only this chain's producers"));
    assert_eq!(relay::Wrapper::push_from(&b.chain, ALICE).endorsed(a.id).get().unwrap(), None);
    b.as_producers(vec![relay::Wrapper::pack_from(services::producers::PRODUCER_ACCOUNT_STRONG).endorse(channel)]).ok().unwrap();
    assert_eq!(relay::Wrapper::push_from(&b.chain, ALICE).endorsed(a.id).get().unwrap(), Some(channel));
    assert!(b.as_producers(vec![relay::Wrapper::pack_from(services::producers::PRODUCER_ACCOUNT_STRONG).endorse(channel)]).ok().unwrap_err().to_string().contains("already endorsed"));
    assert_eq!(b.query(relay::SERVICE, &format!("endorsed(chain: \"{}\")", relay_core::hex(&a.id)))["endorsed"], relay_core::hex(&channel));
    Ok(())
}

/// THE RANGE TREE on a chain: a checkpoint block whose range held a
/// message carries the range-root leaf first in its tree; a range with no
/// merkle event gets none, and the range after a checkpoint that carried
/// a leaf gets none for that alone.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_range_root_is_made_only_for_a_range_with_an_event(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    // Start at a checkpoint, so the ranges below are whole.
    a.produce_to(a.checkpoint_after(a.head()));
    let quiet = a.checkpoint_after(a.head());
    a.produce_to(quiet);
    assert_eq!(a.header(quiet).eventMerkleRoot, [0u8; 32], "a range with no merkle event gets no leaf");

    send(&a, &b.id, b"x");
    let block = a.head();
    let checkpoint = a.checkpoint_after(block);
    a.produce_to(checkpoint);
    let header = a.header(checkpoint);
    assert_ne!(header.eventMerkleRoot, [0u8; 32]);
    // The leaf: emitter merkle, key the checkpoint, value the root of the
    // full tree over the range's event roots.
    let leaves: Vec<Checksum256> = (checkpoint - RANGE..checkpoint).map(|number| a.header(number).eventMerkleRoot).collect();
    let root = merkle_core::range::range_root(&leaves);
    assert_eq!(header.eventMerkleRoot, merkle_core::range::range_root_leaf_hash(checkpoint, &root));
    assert_ne!(a.header(block).eventMerkleRoot, [0u8; 32]);

    // The next range holds that leaf's block and no other event: no leaf.
    let next = checkpoint + RANGE;
    a.produce_to(next);
    assert_eq!(a.header(next).eventMerkleRoot, [0u8; 32], "a range-root leaf alone does not make the next range's leaf");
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
fn a_proof_is_beside_the_transaction_not_in_it(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let (_, proven) = sent_and_provable(&a, &b, b"claims only");
    let (proofs, actions) = posting(&a, &b, channel, &proven);

    // Without its proofs: one claim proof for each claim is required.
    let mut trx = Transaction { tapos: Default::default(), actions: actions.clone(), claims: proofs.iter().map(|(claim, _)| claim.to_claim()).collect() };
    b.chain.fill_tapos(&mut trx, 2);
    let bare = b.chain.push(&SignedTransaction { transaction: psio::pssz::Nested::new(&trx).unwrap(), proofs: Default::default(), subjectiveData: None });
    assert!(bare.ok().is_err(), "claims with no proofs");
    assert_eq!(inbox(&b, channel, ECHO).0, 0);

    let trace = b.post(&proofs, actions);
    // The trace has two parts: the check of each claim proof by the
    // verify service, which is given the proof (that part is not run
    // again on replay, and is no part of the chain's state); and the
    // transaction's own actions. The second is what is looked at.
    let (checks, run): (Vec<&ActionTrace>, Vec<&ActionTrace>) = trace.action_traces.iter().partition(|action| action.action.service == relay_core::VERIFY_RELAY);
    assert_eq!(checks.len(), 2, "one check for each claim");
    assert!(!run.is_empty());
    let ran: Vec<u8> = run.iter().flat_map(|action| psio::to_pssz(*action)).collect();
    trace.clone().ok()?;
    assert_eq!(inbox(&b, channel, ECHO).0, 1);
    let within = |needle: &[u8]| ran.windows(needle.len()).any(|window| window == needle);
    let RelayProof::Checkpoint(checkpoint) = &proofs[0].1 else { panic!() };
    let RelayProof::Events(events) = &proofs[1].1 else { panic!() };
    assert!(!within(&checkpoint.headers[0]), "a header");
    assert!(!within(&checkpoint.confirm.commits[0].signature), "a commit's signature");
    assert!(!within(&checkpoint.consensus), "the consensus");
    // (A sibling that is the leaf of a block with no event is 32 zero
    // bytes, which are everywhere.)
    for sibling in events.siblings.iter().filter(|sibling| **sibling != [0u8; 32]) {
        assert!(!within(sibling), "a hash of a path");
    }
    // What it does hold: the message, which is an action's argument.
    assert!(within(&proven.messages[0].message));
    Ok(())
}

/// WHICH CODE CHECKED A PROOF. A claim proof is checked against the chain
/// as it was at the start of the block. So in the block in which this
/// chain's verify service is given other code, a proof was still checked
/// by the code the sending chain's consensus names, and is accepted; from
/// the next block that service is no longer that code, and relay refuses
/// a checkpoint rather than take a proof checked by something else.
#[psibase::test_case(packages("Merkle", "Relay", "RelayTest"))]
fn a_proof_counts_as_checked_by_the_code_that_checked_it(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (a, mut b) = two_chains();
    let channel = register(&b, &a, ALICE)?;
    let (_, first) = sent_and_provable(&a, &b, b"one");
    let (_, second) = sent_and_provable(&a, &b, b"two");
    let verify_k1 = account!("verify-k1");
    // A service that accepts every call: as a verify service it would
    // pass any signature. (module (func (export "start") (param i64))
    // (func (export "called") (param i64 i64)))
    let other_code: Vec<u8> = vec![
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // header
        0x01, 0x0a, 0x02, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x02, 0x7e, 0x7e, 0x00, // types
        0x03, 0x03, 0x02, 0x00, 0x01, // functions
        0x07, 0x12, 0x02, 0x05, b's', b't', b'a', b'r', b't', 0x00, 0x00, 0x06, b'c', b'a', b'l', b'l', b'e', b'd', 0x00, 0x01, // exports
        0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b, // bodies
    ];

    b.chain.set_auto_block_start(false);
    b.chain.start_block();
    b.as_producers_in_block(vec![services::setcode::Wrapper::pack_from(verify_k1).setCode(verify_k1, 0, 0, other_code.into())]).ok().unwrap();
    // The same block: the proof was checked by the code as it was when
    // the block began.
    let (proofs, actions) = posting(&a, &b, channel, &first);
    b.post_in_block(&proofs, actions).ok()?;
    b.chain.start_block();
    b.chain.set_auto_block_start(true);
    assert_eq!(inbox(&b, channel, ECHO).0, 1);

    // A later block: this chain's verify-k1 is other code.
    let (proofs, actions) = posting(&a, &b, channel, &second);
    // The proof itself would pass: the verify service now says yes to
    // anything. What refuses it is relay: this chain's verify-k1 is not
    // the code the sending chain's consensus names.
    refused(b.post(&proofs, actions), "does not have the verify service verify-k1 with the code that chain's consensus names");
    // And with a signature that is no signature at all.
    let (mut proofs, actions) = posting(&a, &b, channel, &second);
    if let RelayProof::Checkpoint(proof) = &mut proofs[0].1 {
        proof.confirm.commits[0].signature = vec![0; 64];
    }
    refused(b.post(&proofs, actions), "does not have the verify service verify-k1 with the code that chain's consensus names");
    assert_eq!(inbox(&b, channel, ECHO).0, 1);

    // THE SAME 32 BYTES UNDER ANOTHER VERIFY SERVICE PROVE NOTHING. This
    // chain's verify-k1 now accepts anything, so a claim that names it
    // passes the node's check whatever its bytes and its proof are.
    // Relay looks for its claim under verify-rly, and does not find it.
    let (proofs, actions) = posting(&a, &b, channel, &second);
    let under_another = |claim: &RelayClaim| Claim { service: verify_k1, rawData: claim.to_claim().rawData };
    refused(b.post_raw(vec![under_another(&proofs[0].0), under_another(&proofs[1].0)], vec![vec![1], vec![2]], actions), "carries no checkpoint claim that is the one given");
    Ok(())
}
