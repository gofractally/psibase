//! TESTS, on a simulated chain (`cargo psibase test -p ethrelay`).
//!
//! The evidence is `core/fixtures/relay-fixture.json`: real BLS signatures
//! of a TEST committee (`core/examples/make_fixture.rs`) around real
//! receipts and account proofs of the bridge's test chain (the checked-in
//! vault run in an EVM, `apps/eth-bridge/offchain/fixtures`). The package
//! the tests install gives the validator its `isVerify` flag, as a
//! network's producers would.
//!
//! What is tested is what the relay PROMISES an app that reads it: nothing
//! is believed without a proof the validator checked; the proof must be of
//! the very fact the action states; only a committee the relay already
//! knows moves it forward.

use crate::{validator, RelayTable, Wrapper};
use ethrelay_core as eth;
use psibase::*;
use serde_json::{json, Value};

const APP: AccountNumber = Wrapper::SERVICE;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../core/fixtures/relay-fixture.json")).unwrap()
}
fn fact(f: &Value, name: &str) -> String {
    serde_json::to_string(&f["proofs"][name]["fact"]).unwrap()
}
/// Pushes `actions` in one transaction that claims each of `proofs` and
/// carries its witness: the validator checks them before any action runs.
fn push(chain: &Chain, actions: Vec<Action>, proofs: &[Value]) -> TransactionTrace {
    let mut trx = Transaction {
        actions,
        ..Default::default()
    };
    let mut witnesses = vec![];
    for p in proofs {
        trx.claims.push(Claim {
            service: validator(),
            rawData: eth::bytes::<32>(p["claim"].as_str().unwrap())
                .unwrap()
                .to_vec()
                .into(),
        });
        witnesses.push(serde_json::to_vec(&p["witness"]).unwrap().into());
    }
    // Each transaction is a different one, so that a refusal is the relay's
    // and not the duplicate check's.
    // SEQUENCED (gofractally/psibase#2512): each has the next sequence of
    // its first action's sender, so no two are the same bytes. (An
    // expiration of its own for each, as before, does not fit the ten
    // seconds a transaction that is not sequenced may have.)
    let sequence = chain.next_sequence(trx.actions[0].sender);
    chain.fill_tapos_sequenced(&mut trx, sequence);
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: witnesses,
        subjectiveData: None,
    })
}
/// The chain's clock at a slot of the fixture's test beacon chain.
fn at(chain: &Chain, slot: u64) {
    chain.start_block_at(
        psibase::block_time_from_seconds((1_700_000_000 + slot * 12) as i64).unwrap(),
    );
}
fn init(f: &Value, sender: AccountNumber) -> Action {
    Wrapper::pack_from(sender).init(
        serde_json::to_string(&f["network"]).unwrap(),
        f["proofs"]["bootstrap"]["fact"]["fact"]["beacon"]
            .as_str()
            .unwrap()
            .into(),
        fact(f, "bootstrap"),
        32,
        57344,
        256,
    )
}
fn state(chain: &Chain) -> Option<crate::Relay> {
    chain.open::<_, RelayTable>().get_index_pk().get(&())
}

#[psibase::test_case(packages("EthRelay"))]
fn the_checkpoint_is_believed_only_with_a_proof_the_validator_checked(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    at(&chain, 9001);

    // No claim: the action states a fact nobody proved.
    assert!(push(&chain, vec![init(&f, APP)], &[])
        .error_text()
        .unwrap()
        .contains("Missing verified Ethereum evidence claim"));
    assert!(state(&chain).is_none());

    // A witness with one altered node: the validator refuses it, before the action.
    let mut bad = f["proofs"]["bootstrap"].clone();
    bad["witness"]["witness"]["committee_branch"][0] = json!("ff".repeat(32));
    assert!(push(&chain, vec![init(&f, APP)], &[bad]).error.is_some());
    assert!(state(&chain).is_none());

    // A valid proof of ANOTHER fact does not stand in for this one.
    assert!(push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["deposit_update"].clone()]
    )
    .error_text()
    .unwrap()
    .contains("Missing verified Ethereum evidence claim"));
    assert!(state(&chain).is_none());

    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    let relay = state(&chain).unwrap();
    assert_eq!(
        relay.checkpoint,
        f["proofs"]["bootstrap"]["fact"]["fact"]["beacon"]
            .as_str()
            .unwrap()
    );
    assert!(!relay.paused);
    Ok(())
}

#[psibase::test_case(packages("EthRelay"))]
fn only_the_relays_own_account_sets_the_checkpoint_and_only_once(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    at(&chain, 9001);
    chain.new_account(account!("alice"))?;
    assert!(push(
        &chain,
        vec![init(&f, account!("alice"))],
        &[f["proofs"]["bootstrap"].clone()]
    )
    .error_text()
    .unwrap()
    .contains("Ethereum relay initialization authority"));
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    assert!(push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()]
    )
    .error_text()
    .unwrap()
    .contains("already initialized"));
    Ok(())
}

#[psibase::test_case(packages("EthRelay"))]
fn anyone_moves_finality_forward_with_a_proof_by_a_committee_the_relay_knows(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    at(&chain, 9001);
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    let before = state(&chain).unwrap();
    chain.new_account(account!("alice"))?;

    // A later period's committee, which the relay has not been shown, is refused.
    let far = chain.fork();
    at(&far, 16394);
    let rotation = Wrapper::pack_from(account!("alice")).update(fact(&f, "rotation"));
    assert!(
        push(&far, vec![rotation], &[f["proofs"]["rotation"].clone()])
            .error_text()
            .unwrap()
            .contains("Unauthenticated signing committee")
    );
    assert_eq!(state(&far).unwrap().finalized_slot, before.finalized_slot);

    // An update signed by the committee it knows is applied, sent by anyone.
    at(&chain, 9014);
    let update = || Wrapper::pack_from(account!("alice")).update(fact(&f, "deposit_update"));
    assert!(push(&chain, vec![update()], &[])
        .error_text()
        .unwrap()
        .contains("Missing verified Ethereum evidence claim"));
    push(
        &chain,
        vec![update()],
        &[f["proofs"]["deposit_update"].clone()],
    )
    .ok()?;
    let after = state(&chain).unwrap();
    assert!(
        after.finalized_slot > before.finalized_slot,
        "{} > {}",
        after.finalized_slot,
        before.finalized_slot
    );
    assert_ne!(after.finalized_root, before.finalized_root);
    Ok(())
}
