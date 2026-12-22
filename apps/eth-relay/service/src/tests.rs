//! TESTS, on a simulated chain (`cargo psibase test -p ethrelay`).
//!
//! The evidence is `core/fixtures/relay-fixture.json`: real BLS signatures
//! of a TEST committee (`core/examples/make_fixture.rs`) around real
//! receipts and account proofs of the bridge's test chain (the checked-in
//! vault run in an EVM, `apps/ethereum/offchain/fixtures`). The package
//! the tests install gives the validator its `isVerify` flag, as a
//! network's producers would. The file holds two test networks: one whose
//! schedule is a single fork of Electra's layout, and (`gloas`) one with a
//! Gloas fork at slot 9024, which the last two chain tests here cross.
//!
//! What is tested is what the relay PROMISES an app that reads it: nothing
//! is believed without a proof the validator checked; the proof must be of
//! the very fact the action states; only a committee the relay already
//! knows moves it forward.

use crate::{validator, Fork, ForkLayout, RelayTable, Wrapper};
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
/// The chain's clock at the first second of a slot of the fixture's test
/// beacon chain.
fn at(chain: &Chain, slot: u64) {
    at_second(chain, slot * 12);
}
/// The chain's clock `seconds` after that chain began: slot `seconds / 12`.
/// It opens a block at that time, and every push that follows goes into
/// that block (`psibase::Chain::push` starts a block only when none is
/// open), so each runs at exactly this second until the clock is set again
/// or `ui_events` is asked (which ends the block and opens the next, a
/// second later). Reading the relay's row moves nothing.
fn at_second(chain: &Chain, seconds: u64) {
    chain.start_block_at(
        psibase::block_time_from_seconds((1_700_000_000 + seconds) as i64).unwrap(),
    );
}
fn init(f: &Value, sender: AccountNumber) -> Action {
    init_at(f, sender, "bootstrap")
}
/// `init` with the checkpoint `name` of `f`: the fixture, or its `gloas`
/// (the second test network, which has the same members).
fn init_at(f: &Value, sender: AccountNumber, name: &str) -> Action {
    Wrapper::pack_from(sender).init(
        serde_json::to_string(&f["network"]).unwrap(),
        f["proofs"][name]["fact"]["fact"]["beacon"]
            .as_str()
            .unwrap()
            .into(),
        fact(f, name),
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
    chain.new_account(account!("alicesmith"))?;
    assert!(push(
        &chain,
        vec![init(&f, account!("alicesmith"))],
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
    chain.new_account(account!("alicesmith"))?;

    // A later period's committee, which the relay has not been shown, is refused.
    let far = chain.fork();
    at(&far, 16394);
    let rotation = Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "rotation"));
    assert!(
        push(&far, vec![rotation], &[f["proofs"]["rotation"].clone()])
            .error_text()
            .unwrap()
            .contains("Unauthenticated signing committee")
    );
    assert_eq!(state(&far).unwrap().finalized_slot, before.finalized_slot);

    // An update signed by the committee it knows is applied, sent by anyone.
    at(&chain, 9014);
    let update = || Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "deposit_update"));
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

use crate::ui::RelayUi;

/// What the relay's client plugin asks the query service and how it reads
/// the answer, in the plugin's own words. The plugin's tests play the
/// node; HERE a real query service is asked that text and its answer is
/// read with that code, so a field it no longer answers, or a number it
/// writes another way, fails here.
#[allow(dead_code)]
#[path = "../../client-plugin/src/queries.rs"]
mod plugin;

/// The generator of the test evidence: for the one proof the fixture does
/// not hold (see `conflicting`).
#[allow(dead_code)]
#[path = "../../core/examples/make_fixture.rs"]
mod make_fixture;

/// The relay's UI events of the blocks finished since last asked (the
/// block being built is finished first): each with who it was sent to
/// (`None`: everybody).
fn ui_events(chain: &Chain) -> Vec<(Option<Vec<AccountNumber>>, RelayUi)> {
    chain.finish_block();
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == APP && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("a UI event");
            (
                event.readers,
                RelayUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

/// What the client plugin reads of the relay, as the query service
/// answers it now: asked at the relay's own host, as the plugin asks.
fn read(chain: &Chain) -> plugin::Data {
    let reply: Value = chain
        .graphql(APP, plugin::RELAY_QUERY)
        .unwrap_or_else(|error| panic!("{}: {error}", plugin::RELAY_QUERY));
    plugin::data_of(&reply.to_string()).unwrap_or_else(|why| panic!("{why}: {reply}"))
}

fn text<const N: usize>(value: &Value) -> psio::pssz::BoundedString<N> {
    psio::pssz::BoundedString::try_from_string(value.as_str().unwrap().to_string()).unwrap()
}

/// The fixture's test network began at this time, twelve seconds a slot;
/// `init` (above) sets the relay up to hold 32 headers, to be stale 256
/// slots after the finalized one and to take no update 57344 slots after.
const GENESIS: u64 = 1_700_000_000;

/// The relay's state as it says it: the beacon block `root` of `slot` is
/// final, `kept` headers are held; `reason`: why it stopped, or empty.
fn said(f: &Value, slot: u64, root: &Value, kept: u32, reason: &str) -> RelayUi {
    RelayUi::State {
        network: text(&f["network"]["genesis_root"]),
        slot,
        root: text(root),
        time: GENESIS + 12 * slot,
        period: slot / 8192,
        kept,
        capacity: 32,
        stale_at: GENESIS + 12 * (slot + 256 + 1),
        expires_at: GENESIS + 12 * (slot + 57344 + 1),
        paused: !reason.is_empty(),
        reason: psio::pssz::BoundedString::try_from_string(reason.to_string()).unwrap(),
    }
}

/// The header of a block of the fixture's test chain as the relay says it.
fn said_header(f: &Value, name: &str) -> RelayUi {
    said_block(&f["evm"][name]["block"])
}
fn said_block(block: &Value) -> RelayUi {
    RelayUi::Header {
        number: block["number"].as_u64().unwrap(),
        hash: text(&block["hash"]),
    }
}

/// Holds what the query service answers now to what the service said: its
/// state, and the headers it said, the newest taken first.
fn reads(chain: &Chain, state: &RelayUi, headers: &[RelayUi]) {
    let RelayUi::State {
        network,
        slot,
        root,
        time,
        period,
        kept,
        capacity,
        stale_at,
        expires_at,
        paused,
        reason,
    } = state.clone()
    else {
        panic!("not the relay's state: {state:?}")
    };
    let expected = plugin::Data {
        relay: Some(plugin::RawRelay {
            network: network.into_inner(),
            slot,
            root: root.into_inner(),
            time,
            period,
            kept,
            capacity,
            stale_at,
            expires_at,
            paused,
            reason: reason.into_inner(),
        }),
        headers: headers
            .iter()
            .map(|header| match header.clone() {
                RelayUi::Header { number, hash } => plugin::RawHeader {
                    number,
                    hash: hash.into_inner(),
                },
                other => panic!("not a header: {other:?}"),
            })
            .collect(),
    };
    assert_eq!(read(chain), expected);
}

/// A SECOND FINALITY FOR SLOT 9020, which the fixture does not hold: the
/// test committee's proof that the beacon block of that slot is the one
/// around block 2 of the test chain (the fixture's `completed_update` says
/// it is the one around block 3). Made as the fixture's proofs are made
/// (`make_fixture::update`), with the same known key; the validator checks
/// its signature as it checks theirs.
fn conflicting(f: &Value) -> Value {
    let network: eth::Network = serde_json::from_value(f["network"].clone()).unwrap();
    let (key, committee) = make_fixture::committee(41);
    let (_, next) = make_fixture::committee(42);
    let witness = eth::Witness::Update(make_fixture::update(
        &network,
        &committee,
        &key,
        &next,
        9020,
        &f["evm"]["deposit"]["block"],
    ));
    let fact = witness.check().unwrap();
    json!({"witness": witness, "fact": fact, "claim": eth::hex(fact.commitment())})
}

/// THE RELAY SAYS ITS STATE, WHOLE AND TO EVERYBODY, EACH TIME WHAT A PAGE
/// SHOWS OF IT CHANGES (gofractally/psibase#2583), AND EACH EXECUTION
/// HEADER AS IT TAKES IT; WHAT A CLIENT READS OF IT IS WHAT WAS SAID: a
/// page that shows the relay follows it with no read, and one that starts
/// now shows the same.
///
/// The faults this catches: an emit left out (a page's finality stands
/// still while Ethereum's goes on, or a header is missing from its list);
/// the state said before the header of the same action; an event for a
/// proof sent again, which changes nothing; a refused action saying
/// something; a relay that stopped and did not say so; the query service
/// answering another figure than the event (the page jumps when it is
/// opened again), or the headers in another order than they were taken.
#[psibase::test_case(packages("EthRelay"))]
fn the_relay_says_what_it_takes_and_a_read_says_the_same(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    ui_events(&chain);
    // Before it is set up: no state, and no headers.
    assert_eq!(
        read(&chain),
        plugin::Data {
            relay: None,
            headers: vec![]
        }
    );

    // SET UP: the checkpoint is the beacon block of slot 9000, around
    // block 1 of the test chain. Its header, then the state.
    at(&chain, 9001);
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    let bootstrap = &f["proofs"]["bootstrap"]["fact"]["fact"];
    let set_up = said(&f, 9000, &bootstrap["beacon"], 1, "");
    let block_1 = said_header(&f, "config");
    assert_eq!(
        ui_events(&chain),
        [(None, block_1.clone()), (None, set_up.clone())]
    );
    reads(&chain, &set_up, &[block_1.clone()]);

    // FINALITY MOVES ON, to slot 9020, around block 3: from anyone.
    chain.new_account(account!("alicesmith"))?;
    at(&chain, 9024);
    let update = || Wrapper::pack_from(account!("alicesmith")).update(fact(&f, "completed_update"));
    let proven = f["proofs"]["completed_update"].clone();
    push(&chain, vec![update()], &[proven.clone()]).ok()?;
    let finalized_root = &proven["fact"]["fact"]["finalized_root"];
    let moved = said(&f, 9020, finalized_root, 2, "");
    let block_3 = said_header(&f, "completed");
    assert_eq!(
        ui_events(&chain),
        [(None, block_3.clone()), (None, moved.clone())]
    );
    reads(&chain, &moved, &[block_3.clone(), block_1.clone()]);

    // THE PARENT OF A HELD HEADER IS BROUGHT (`backfill`): block 2, which
    // block 3 names. The relay holds one header more: that is its state.
    let raw = f["evm"]["deposit"]["block"]["header"].clone();
    let parent = eth::Fact::Header(eth::execution_header(raw.as_str().unwrap()).unwrap());
    let parent_proof = json!({
        "claim": eth::hex(parent.commitment()),
        "witness": {"kind": "Header", "witness": raw},
    });
    let backfill = || {
        Wrapper::pack_from(account!("alicesmith")).backfill(
            f["evm"]["completed"]["block"]["hash"]
                .as_str()
                .unwrap()
                .into(),
            serde_json::to_string(&parent).unwrap(),
        )
    };
    push(&chain, vec![backfill()], &[parent_proof.clone()]).ok()?;
    let brought = said(&f, 9020, finalized_root, 3, "");
    let block_2 = said_header(&f, "deposit");
    assert_eq!(
        ui_events(&chain),
        [(None, block_2.clone()), (None, brought.clone())]
    );
    // (Listed as taken, the newest taken first: not by number.)
    let held = [block_2, block_3, block_1];
    reads(&chain, &brought, &held);

    // A PROOF SENT AGAIN is taken and changes nothing: nothing is said.
    push(&chain, vec![update()], &[proven.clone()]).ok()?;
    assert_eq!(ui_events(&chain), [], "finality sent again says nothing");
    push(&chain, vec![backfill()], &[parent_proof]).ok()?;
    assert_eq!(ui_events(&chain), [], "a header sent again says nothing");
    // Nor does a refused action say anything.
    assert!(push(&chain, vec![update()], &[]).error.is_some());
    assert_eq!(ui_events(&chain), [], "a refused action says nothing");
    reads(&chain, &brought, &held);

    // IT STOPS: the committee it knows signed ANOTHER beacon block for
    // slot 9020. The action is taken, nothing moves, and the relay says
    // that it stopped and why.
    let other = conflicting(&f);
    assert_ne!(&other["fact"]["fact"]["finalized_root"], finalized_root);
    let conflict = Wrapper::pack_from(account!("alicesmith"))
        .update(serde_json::to_string(&other["fact"]).unwrap());
    push(&chain, vec![conflict], &[other]).ok()?;
    let stopped = said(
        &f,
        9020,
        finalized_root,
        3,
        "Conflicting signed Ethereum finality",
    );
    assert_eq!(ui_events(&chain), [(None, stopped.clone())]);
    reads(&chain, &stopped, &held);
    // Stopped, it takes nothing and says nothing.
    assert!(push(&chain, vec![update()], &[proven])
        .error_text()
        .unwrap()
        .contains("Ethereum relay paused"));
    assert_eq!(ui_events(&chain), [], "a stopped relay says nothing more");
    reads(&chain, &stopped, &held);
    Ok(())
}

/// `update` with the proof `name` of `g`, from alicesmith, and the proof.
fn update_with(g: &Value, name: &str) -> (Action, Value) {
    (
        Wrapper::pack_from(account!("alicesmith")).update(fact(g, name)),
        g["proofs"][name].clone(),
    )
}
/// What the validator on the chain says of each form of the execution
/// proof on the wrong side of the fork, and of a header that does not hash
/// to the proven hash: the fixture's `after` (final at slot 9040, in
/// Gloas's form), sent with its claim and with a witness changed in that
/// one part, is refused before any action runs, and the relay says
/// nothing.
fn the_validator_refuses_what_is_not_gloas_at_a_gloas_slot(chain: &Chain, f: &Value) {
    let g = &f["gloas"];
    let (update, proven) = update_with(g, "after");
    for (change, why) in [
        // The payload header (of the same network, as `finalized_before`
        // has it for a block before the fork) at a slot after the fork.
        (
            g["proofs"]["finalized_before"]["witness"]["witness"]["execution"].clone(),
            "A Gloas slot has no execution payload header",
        ),
        // Another block's header (block 4's) under block 5's branch.
        (
            json!({
                "header": g["blocks"]["four"]["header"],
                "branch": proven["witness"]["witness"]["execution"]["branch"],
            }),
            "Merkle branch mismatch",
        ),
        // The header with its last member, the slot number, cut off: 22.
        (
            json!({
                "header": without_last_member(g["blocks"]["five"]["header"].as_str().unwrap()),
                "branch": proven["witness"]["witness"]["execution"]["branch"],
            }),
            "Unsupported execution header layout",
        ),
    ] {
        let mut bad = proven.clone();
        bad["witness"]["witness"]["execution"] = change;
        let refusal = push(chain, vec![update.clone()], &[bad])
            .error_text()
            .unwrap();
        assert!(refusal.contains(why), "{why}: {refusal}");
    }
    assert_eq!(ui_events(chain), [], "a refused proof says nothing");
}
/// A made-up header of 23 members (`gloas.blocks`) without its last one,
/// the slot number: a well-formed list of 22. (The header is longer than
/// 255 bytes, so its length is the two bytes after `f9`; the slot number
/// 9039 or 9038 is three bytes, `82` and two more.)
fn without_last_member(header: &str) -> String {
    let mut bytes = eth::bytes::<642>(header).unwrap().to_vec();
    assert_eq!((bytes[0], bytes[639]), (0xf9, 0x82));
    bytes.truncate(639);
    let length = (bytes.len() - 3) as u16;
    bytes[1..3].copy_from_slice(&length.to_be_bytes());
    eth::hex(bytes)
}

/// THE RELAY CROSSES A GLOAS FORK. On the second test network, whose
/// schedule has a Gloas fork at slot 9024, it is set up before the fork
/// and is brought, by anyone, a proof signed across the fork, one whose
/// finalized block is before the fork and whose attested block is after
/// it, and one wholly after it; then the parent of the block that one
/// names. Each is in the form of the forks of its slots
/// (`core/examples/make_fixture.rs`, `gloas`), is checked by the validator
/// on the chain, and moves the relay as a proof always did: the facts, the
/// actions and what the relay says are what they were before Gloas.
///
/// The faults this catches: the validator on the chain refusing Gloas's
/// form, or taking the form of the other side of the fork; a header of 23
/// members not read, by `update` or by `backfill`; the relay not taking
/// the block a Gloas beacon block BUILDS ON as the final one.
#[psibase::test_case(packages("EthRelay"))]
fn the_relay_crosses_a_gloas_fork_and_takes_each_proof_in_the_form_of_its_slots(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let g = &f["gloas"];
    let proof = |name: &str| &g["proofs"][name]["fact"]["fact"];
    chain.new_account(account!("alicesmith"))?;
    ui_events(&chain);

    // SET UP BEFORE THE FORK: the checkpoint of slot 9000, around block 1.
    at(&chain, 9001);
    push(
        &chain,
        vec![init(g, APP)],
        &[g["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    let block_1 = said_header(&f, "config");
    let set_up = said(g, 9000, &proof("bootstrap")["beacon"], 1, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_1.clone()), (None, set_up.clone())]
    );

    // A proof of the FIRST test network is of another schedule: it is a
    // true proof, and it is not this relay's.
    at(&chain, 9014);
    let (other, proven) = update_with(&f, "deposit_update");
    assert!(push(&chain, vec![other], &[proven])
        .error_text()
        .unwrap()
        .contains("Ethereum update network mismatch"));

    // SIGNED ACROSS THE FORK: slot 9010, around block 2, is final;
    // attested at 9023, signed at 9025.
    at(&chain, 9026);
    let (update, proven) = update_with(g, "signed_across");
    push(&chain, vec![update], &[proven]).ok()?;
    let block_2 = said_header(&f, "deposit");
    let moved = said(g, 9010, &proof("signed_across")["finalized_root"], 2, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_2.clone()), (None, moved.clone())]
    );

    // FINALIZED BEFORE THE FORK, ATTESTED AFTER IT: slot 9020, around
    // block 3; and the next committee, under a Gloas state.
    at(&chain, 9032);
    let (update, proven) = update_with(g, "finalized_before");
    push(&chain, vec![update], &[proven]).ok()?;
    let block_3 = said_header(&f, "completed");
    let moved = said(g, 9020, &proof("finalized_before")["finalized_root"], 3, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_3.clone()), (None, moved.clone())]
    );
    assert_eq!(
        state(&chain).unwrap().next.as_deref(),
        proof("finalized_before")["next_committee"].as_str()
    );

    // AFTER THE FORK: slot 9040 is final. What is not Gloas's form is
    // refused for it; in Gloas's form the relay takes the block that slot
    // BUILDS ON, block 5, read from its header of 23 members.
    at(&chain, 9044);
    the_validator_refuses_what_is_not_gloas_at_a_gloas_slot(&chain, &f);
    let (update, proven) = update_with(g, "after");
    push(&chain, vec![update], &[proven]).ok()?;
    let block_5 = said_block(&g["blocks"]["five"]);
    let moved = said(g, 9040, &proof("after")["finalized_root"], 4, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_5.clone()), (None, moved.clone())]
    );

    // ITS PARENT IS BROUGHT (`backfill`): block 4, a header of 23 members.
    let backfill = Wrapper::pack_from(account!("alicesmith")).backfill(
        g["blocks"]["five"]["hash"].as_str().unwrap().into(),
        fact(g, "four"),
    );
    push(&chain, vec![backfill], &[g["proofs"]["four"].clone()]).ok()?;
    let block_4 = said_block(&g["blocks"]["four"]);
    let brought = said(g, 9040, &proof("after")["finalized_root"], 5, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_4.clone()), (None, brought.clone())]
    );
    // What a client reads is what was said, the newest taken first.
    reads(
        &chain,
        &brought,
        &[block_4, block_5, block_3, block_2, block_1],
    );
    let relay = state(&chain).unwrap();
    assert_eq!((relay.period, relay.paused), (1, false));
    // The schedule the relay keeps is the one it was given, Gloas fork
    // and all.
    let kept: eth::Network = serde_json::from_str(&relay.network).unwrap();
    assert_eq!(
        kept,
        serde_json::from_value::<eth::Network>(g["network"].clone()).unwrap()
    );
    assert_eq!(kept.forks[1].layout, eth::Layout::Gloas);
    assert_eq!(relay.network_hash, kept.root());
    Ok(())
}

/// A RELAY SET UP AFTER THE FORK: the checkpoint of slot 9034, all of it
/// in Gloas's form (the committee under the state at Gloas's place, the
/// block the one the checkpoint builds on: block 3, a header of 17
/// members, as the first Gloas block builds on the last block before the
/// execution fork); then finality of slot 9040 and the parent of its
/// block.
#[psibase::test_case(packages("EthRelay"))]
fn a_relay_is_set_up_and_moved_with_gloas_proofs_alone(chain: Chain) -> Result<(), Error> {
    let f = fixture();
    let g = &f["gloas"];
    let proof = |name: &str| &g["proofs"][name]["fact"]["fact"];
    chain.new_account(account!("alicesmith"))?;
    ui_events(&chain);

    at(&chain, 9035);
    // The checkpoint with its committee branch cut by one: refused.
    let mut bad = g["proofs"]["bootstrap_after"].clone();
    let branch = bad["witness"]["witness"]["committee_branch"]
        .as_array_mut()
        .unwrap();
    assert_eq!(branch.len(), 11);
    branch.pop();
    let refusal = push(&chain, vec![init_at(g, APP, "bootstrap_after")], &[bad])
        .error_text()
        .unwrap();
    assert!(refusal.contains("Merkle branch length"), "{refusal}");
    assert!(state(&chain).is_none());

    push(
        &chain,
        vec![init_at(g, APP, "bootstrap_after")],
        &[g["proofs"]["bootstrap_after"].clone()],
    )
    .ok()?;
    let block_3 = said_header(&f, "completed");
    let set_up = said(g, 9034, &proof("bootstrap_after")["beacon"], 1, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_3.clone()), (None, set_up.clone())]
    );

    at(&chain, 9044);
    the_validator_refuses_what_is_not_gloas_at_a_gloas_slot(&chain, &f);
    let (update, proven) = update_with(g, "after");
    push(&chain, vec![update], &[proven]).ok()?;
    let block_5 = said_block(&g["blocks"]["five"]);
    let moved = said(g, 9040, &proof("after")["finalized_root"], 2, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_5.clone()), (None, moved.clone())]
    );

    let backfill = Wrapper::pack_from(account!("alicesmith")).backfill(
        g["blocks"]["five"]["hash"].as_str().unwrap().into(),
        fact(g, "four"),
    );
    push(&chain, vec![backfill], &[g["proofs"]["four"].clone()]).ok()?;
    let block_4 = said_block(&g["blocks"]["four"]);
    let brought = said(g, 9040, &proof("after")["finalized_root"], 3, "");
    assert_eq!(
        ui_events(&chain),
        [(None, block_4.clone()), (None, brought.clone())]
    );
    reads(&chain, &brought, &[block_4, block_5, block_3]);
    Ok(())
}

/// A fork as `setForks` takes it.
fn ahead(epoch: u64, version: [u8; 4], layout: ForkLayout) -> Fork {
    Fork {
        epoch,
        version,
        layout,
    }
}
/// `setForks` from `sender`: `begun` forks have begun, and `forks` are
/// the ones ahead.
fn set_forks(sender: AccountNumber, begun: u32, forks: &[Fork]) -> Action {
    Wrapper::pack_from(sender).setForks(begun, psio::pssz::BoundedList(forks.to_vec()))
}
/// `setForks` from the relay's own account with its arguments PACKED BY
/// HAND, each fork as (epoch, version, the layout's number): what the
/// action reads, written without the typed packer, which refuses to write
/// a seventeenth fork and has no layout but the three. (pSSZ, psio's
/// `docs/pssz-spec.md` 5.1.1 and 5.3.2. A record begins with the size of
/// its fixed part; a list of records begins with where each one starts;
/// every size and place here fits one byte. The test holds this to the
/// typed packer's own bytes wherever that one writes.)
fn set_forks_by_hand(begun: u32, forks: &[(u64, [u8; 4], u8)]) -> Action {
    // The arguments: a fixed part of five bytes (`begun`, and where the
    // list starts: right after the fixed part).
    let mut data = vec![5];
    data.extend(begun.to_le_bytes());
    data.push(5);
    // The list: where each fork starts, counted from the list's own
    // start; then the forks, each a fixed part of thirteen bytes.
    data.extend((0..forks.len()).map(|i| (forks.len() + 14 * i) as u8));
    for (epoch, version, layout) in forks {
        data.push(13);
        data.extend(epoch.to_le_bytes());
        data.extend(version);
        data.push(*layout);
    }
    Action {
        sender: APP,
        service: APP,
        method: MethodNumber::from("setForks"),
        rawData: data,
    }
}
/// What `setForks` refuses `forks` with, from the relay's own account.
fn refused_forks(chain: &Chain, begun: u32, forks: &[Fork]) -> String {
    push(chain, vec![set_forks(APP, begun, forks)], &[])
        .error_text()
        .unwrap_or_else(|| panic!("{begun} {forks:?} was taken"))
}
/// The forks of a schedule as the relay writes them (`getState`): what a
/// list of `setForks` becomes.
fn written(forks: &[Fork]) -> Value {
    serde_json::to_value(forks.iter().map(eth::Fork::from).collect::<Vec<_>>()).unwrap()
}
/// A fork of a test network's schedule as its file writes it, typed.
fn typed(fork: &Value) -> Fork {
    let flag = |name: &str| fork.get(name).is_some_and(|v| v == &json!(true));
    let version = u32::from_str_radix(fork["version"].as_str().unwrap(), 16).unwrap();
    ahead(
        fork["epoch"].as_u64().unwrap(),
        version.to_be_bytes(),
        match (flag("electra"), flag("gloas")) {
            (false, false) => ForkLayout::Deneb,
            (true, false) => ForkLayout::Electra,
            (true, true) => ForkLayout::Gloas,
            (false, true) => panic!("{fork}"),
        },
    )
}
/// The one fork of the first test network: Electra's, from epoch 0. It
/// has begun at every slot.
fn first_fork(f: &Value) -> Fork {
    let fork = typed(&f["network"]["forks"][0]);
    assert_eq!(
        (
            fork.epoch,
            fork.layout,
            f["network"]["forks"].as_array().unwrap().len()
        ),
        (0, ForkLayout::Electra, 1)
    );
    fork
}
/// The Gloas fork of the second test network (epoch 282: it begins at
/// slot 9024). It is all that network's schedule has more than the
/// first's; the two have the same genesis and the same blocks before it.
fn gloas_fork(f: &Value) -> Fork {
    let fork = typed(&f["gloas"]["network"]["forks"][1]);
    assert_eq!(fork.layout, ForkLayout::Gloas);
    fork
}
/// What the relay says when its schedule becomes the first test network's
/// one fork and then `ahead`: the whole schedule, and the hash of that
/// network (worked out here from the test network's file, not read from
/// the relay).
fn said_forks(f: &Value, ahead: &[Fork]) -> RelayUi {
    let mut forks = vec![first_fork(f)];
    forks.extend_from_slice(ahead);
    let mut network: eth::Network = serde_json::from_value(f["network"].clone()).unwrap();
    network.forks = forks.iter().map(eth::Fork::from).collect();
    RelayUi::Forks {
        network_hash: eth::json_hash(&network),
        forks: psio::pssz::BoundedList(forks),
    }
}
/// A relay's row without its schedule: what `setForks` must leave alone.
fn but_the_schedule(mut relay: crate::Relay) -> String {
    relay.network.clear();
    relay.network_hash.clear();
    serde_json::to_string(&relay).unwrap()
}
/// The schedule a relay keeps.
fn schedule(chain: &Chain) -> eth::Network {
    serde_json::from_str(&state(chain).unwrap().network).unwrap()
}

/// A RELAY THAT WAS NOT TOLD OF A FORK IS TOLD, AND CROSSES IT. It is set
/// up on the first test network, whose schedule has no Gloas fork, and
/// moved under it. Left so, it stops at the fork: the proofs of the
/// network as it goes on are of a schedule the relay does not have. The
/// relay's own account names the fork while it is still ahead
/// (`setForks`), and from then on the relay takes those proofs, each in
/// the form of the forks of its slots, and refuses one made under the
/// schedule as it was.
///
/// The faults this catches: the action not keeping the new schedule, or
/// keeping it without its hash (every later proof refused); the forks
/// that have begun rewritten; anything else of the relay's row touched;
/// the change not said, said with another hash or schedule, or said to
/// somebody only; the same schedule said again saying something.
#[psibase::test_case(packages("EthRelay"))]
fn the_relays_own_account_names_a_fork_ahead_and_the_relay_crosses_it(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    let g = &f["gloas"];
    let proof = |name: &str| &g["proofs"][name]["fact"]["fact"];
    chain.new_account(account!("alicesmith"))?;

    // SET UP WITHOUT THE FORK, and moved once: slot 9010 is final.
    at(&chain, 9001);
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    at(&chain, 9014);
    let (update, proven) = update_with(&f, "deposit_update");
    push(&chain, vec![update], &[proven]).ok()?;
    let before = state(&chain).unwrap();
    assert_eq!(
        schedule(&chain),
        serde_json::from_value::<eth::Network>(f["network"].clone()).unwrap()
    );

    // LEFT SO (another future of this chain), the relay goes on under its
    // schedule up to the fork, and the first proof signed across the fork,
    // a true proof of the network as it goes on, is not this relay's.
    let left = chain.fork();
    at(&left, 9024);
    let (update, proven) = update_with(&f, "completed_update");
    push(&left, vec![update], &[proven]).ok()?;
    at(&left, 9026);
    let (update, proven) = update_with(g, "signed_across");
    assert!(push(&left, vec![update], &[proven])
        .error_text()
        .unwrap()
        .contains("Ethereum update network mismatch"));

    // THE FORK IS NAMED ten slots before it begins. The schedule is now
    // the second test network's, and its hash is the one that network's
    // proofs name; nothing else of the relay is changed.
    ui_events(&chain);
    push(&chain, vec![set_forks(APP, 1, &[gloas_fork(&f)])], &[]).ok()?;
    let named = state(&chain).unwrap();
    let kept = schedule(&chain);
    assert_eq!(
        kept,
        serde_json::from_value::<eth::Network>(g["network"].clone()).unwrap()
    );
    assert_eq!(named.network_hash, kept.root());
    assert_eq!(
        named.network_hash,
        proof("signed_across")["network"].as_str().unwrap()
    );
    assert_ne!(named.network_hash, before.network_hash);
    assert_eq!(
        but_the_schedule(named.clone()),
        but_the_schedule(before.clone())
    );
    // The relay says its schedule, whole, to everybody: the two forks,
    // and the hash the second test network's proofs name.
    let told = said_forks(&f, &[gloas_fork(&f)]);
    assert_eq!(
        told,
        RelayUi::Forks {
            network_hash: eth::plain(proof("signed_across")["network"].as_str().unwrap()).unwrap(),
            forks: psio::pssz::BoundedList(vec![first_fork(&f), gloas_fork(&f)]),
        }
    );
    assert_eq!(ui_events(&chain), [(None, told)]);
    // Named again as it is, nothing changes and nothing is said.
    push(&chain, vec![set_forks(APP, 1, &[gloas_fork(&f)])], &[]).ok()?;
    assert_eq!(
        serde_json::to_string(&state(&chain).unwrap()).unwrap(),
        serde_json::to_string(&named).unwrap()
    );
    assert_eq!(ui_events(&chain), [], "the same schedule says nothing");

    // A proof made under the schedule as it was (the one the relay left so
    // took, above) is refused from here on.
    at(&chain, 9024);
    let (update, proven) = update_with(&f, "completed_update");
    assert!(push(&chain, vec![update], &[proven])
        .error_text()
        .unwrap()
        .contains("Ethereum update network mismatch"));

    // SIGNED ACROSS THE FORK: slot 9010 is final, as the relay has it.
    at(&chain, 9026);
    let (update, proven) = update_with(g, "signed_across");
    push(&chain, vec![update], &[proven]).ok()?;
    assert_eq!(ui_events(&chain), [], "the same finality says nothing");

    // FINALIZED BEFORE THE FORK, ATTESTED AFTER IT: slot 9020, block 3.
    at(&chain, 9032);
    let (update, proven) = update_with(g, "finalized_before");
    push(&chain, vec![update], &[proven]).ok()?;
    assert_eq!(
        ui_events(&chain),
        [
            (None, said_header(&f, "completed")),
            (
                None,
                said(g, 9020, &proof("finalized_before")["finalized_root"], 3, "")
            )
        ]
    );

    // AFTER THE FORK: slot 9040, in Gloas's form; the relay takes the
    // block that slot builds on, block 5.
    at(&chain, 9044);
    let (update, proven) = update_with(g, "after");
    push(&chain, vec![update], &[proven]).ok()?;
    assert_eq!(
        ui_events(&chain),
        [
            (None, said_block(&g["blocks"]["five"])),
            (
                None,
                said(g, 9040, &proof("after")["finalized_root"], 4, "")
            )
        ]
    );
    // The fork has begun: the schedule is the one that was set, and it
    // can be set no more.
    assert_eq!(schedule(&chain), kept);
    assert!(
        refused_forks(&chain, 2, &[gloas_fork(&f)]).contains("begun cannot be set"),
        "the fork that has begun, said again"
    );
    assert_eq!(ui_events(&chain), [], "a refusal says nothing");
    Ok(())
}

/// WHO SETS THE SCHEDULE, AND WHAT OF IT. Only the relay's own account;
/// only a relay that is set up; only by a caller who says how many forks
/// have begun as the relay counts them; only forks that have not begun by
/// the chain's clock, the last second before a fork's first slot being
/// the last at which it can be set; and only a schedule the relay could
/// have been set up with. A refusal changes nothing and says nothing.
///
/// The faults this catches: another account setting the schedule; a fork
/// set, changed or taken back at or after its first slot; a caller one
/// slot late or early answered as if its list had done what it meant; a
/// fork counted as begun a second early or late; a list that puts an
/// epoch or a layout back, has too many forks, is no list of forks or is
/// larger than its bound being taken; a change not said.
#[psibase::test_case(packages("EthRelay"))]
fn only_the_relays_own_account_sets_forks_and_only_the_ones_ahead(
    chain: Chain,
) -> Result<(), Error> {
    use ForkLayout::{Electra, Gloas};
    let f = fixture();
    let gloas = gloas_fork(&f);
    assert_eq!((gloas.epoch, gloas.version), (282, [7, 0, 0, 0]));
    chain.new_account(account!("alicesmith"))?;
    let by_another = |chain: &Chain, begun: u32, forks: &[Fork]| {
        push(
            chain,
            vec![set_forks(account!("alicesmith"), begun, forks)],
            &[],
        )
        .error_text()
        .unwrap_or_else(|| panic!("{begun} {forks:?} was taken from another account"))
    };

    // BEFORE THE RELAY IS SET UP there is no schedule to set. Another
    // account is told it may not, not that the relay is not set up.
    at(&chain, 9001);
    assert!(refused_forks(&chain, 1, &[gloas.clone()]).contains("Ethereum relay not initialized"));
    let refusal = by_another(&chain, 1, &[gloas.clone()]);
    assert!(
        refusal.contains("Ethereum relay fork schedule authority"),
        "{refusal}"
    );
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    let set_up = state(&chain).unwrap();
    let unchanged = |chain: &Chain| {
        let now = state(chain).unwrap();
        assert_eq!(
            (&now.network, &now.network_hash),
            (&set_up.network, &set_up.network_hash)
        );
    };

    // ANOTHER ACCOUNT is refused, whatever it sends.
    for (begun, forks) in [(1, vec![gloas.clone()]), (1, vec![]), (0, vec![])] {
        assert!(
            by_another(&chain, begun, &forks).contains("Ethereum relay fork schedule authority")
        );
    }
    unchanged(&chain);

    // WHAT IS NO VALUE OF THE ARGUMENT'S TYPE never reaches the relay: a
    // seventeenth fork, and a layout that is none of the three (its
    // number 3). Each is refused as the action's arguments are read, in
    // the reader's words, from the relay's own account too. The typed
    // packer writes neither, so they are packed by hand; packed by hand,
    // what the typed packer does write is the same bytes.
    let seventeen: Vec<Fork> = (0..17)
        .map(|i| ahead(282 + i, [7, 0, 0, i as u8], Gloas))
        .collect();
    let parts = |forks: &[Fork]| -> Vec<(u64, [u8; 4], u8)> {
        forks
            .iter()
            .map(|f| (f.epoch, f.version, f.layout as u8))
            .collect()
    };
    for (begun, forks) in [
        (1, &seventeen[..16]),
        (1, &seventeen[..1]),
        (0x0403_0201, &seventeen[..0]),
    ] {
        assert_eq!(
            set_forks_by_hand(begun, &parts(forks)).rawData,
            set_forks(APP, begun, forks).rawData,
            "{} forks",
            forks.len()
        );
    }
    let unknown_layout = [(gloas.epoch, gloas.version, 3)];
    for (action, why) in [
        (
            set_forks_by_hand(1, &parts(&seventeen)),
            "BoundedList overflow",
        ),
        (
            set_forks_by_hand(1, &unknown_layout),
            "value is not an enumerator",
        ),
    ] {
        let refusal = push(&chain, vec![action], &[]).error_text().unwrap();
        assert!(
            refusal.contains("invalid argument encoding for setforks") && refusal.contains(why),
            "{refusal}"
        );
    }
    unchanged(&chain);
    // (Packed the same way, sixteen forks are read: the refusal is then
    // the relay's own, for with the fork that has begun they are
    // seventeen. And the layout's number 2 is Gloas: taken, as the typed
    // list is.)
    let refusal = push(
        &chain,
        vec![set_forks_by_hand(1, &parts(&seventeen[..16]))],
        &[],
    )
    .error_text()
    .unwrap();
    assert!(refusal.contains("Fork schedule limit"), "{refusal}");
    let gloas_by_number = [(gloas.epoch, gloas.version, 2)];
    push(&chain, vec![set_forks_by_hand(1, &gloas_by_number)], &[]).ok()?;
    let by_number = state(&chain).unwrap();
    push(&chain, vec![set_forks(APP, 1, &[])], &[]).ok()?;
    unchanged(&chain);
    push(&chain, vec![set_forks(APP, 1, &[gloas.clone()])], &[]).ok()?;
    assert_eq!(state(&chain).unwrap().network, by_number.network);
    push(&chain, vec![set_forks(APP, 1, &[])], &[]).ok()?;
    unchanged(&chain);

    // WHAT IS NOT A SCHEDULE is refused by the relay: an epoch said
    // twice, or put back; a layout put back; more than sixteen forks with
    // the one that has begun.
    for (forks, why) in [
        (
            vec![
                ahead(282, [7, 0, 0, 0], Gloas),
                ahead(282, [8, 0, 0, 0], Gloas),
            ],
            "Fork schedule order",
        ),
        (
            vec![
                ahead(290, [7, 0, 0, 0], Gloas),
                ahead(282, [8, 0, 0, 0], Gloas),
            ],
            "Fork schedule order",
        ),
        (
            vec![
                ahead(282, [7, 0, 0, 0], Gloas),
                ahead(290, [8, 0, 0, 0], Electra),
            ],
            "Fork schedule order",
        ),
        (seventeen[..16].to_vec(), "Fork schedule limit"),
    ] {
        let refusal = refused_forks(&chain, 1, &forks);
        assert!(refusal.contains(why), "{forks:?}: {refusal}");
    }
    unchanged(&chain);
    // (Fifteen with the one that has begun are sixteen: taken. Then the
    // list is taken back, and the schedule is the one of the set-up.)
    push(&chain, vec![set_forks(APP, 1, &seventeen[..15])], &[]).ok()?;
    assert_eq!(schedule(&chain).forks.len(), 16);
    push(&chain, vec![set_forks(APP, 1, &[])], &[]).ok()?;
    unchanged(&chain);

    // THE CALLER SAYS HOW MANY FORKS HAVE BEGUN. One has (the set-up's):
    // a caller that holds none or two to have begun is refused, whatever
    // its list, and told the relay's count.
    for forks in [vec![], vec![gloas.clone()]] {
        for (begun, told) in [
            (0, "Forks that have begun: 1, not 0"),
            (2, "Forks that have begun: 1, not 2"),
            (u32::MAX, "Forks that have begun: 1, not 4294967295"),
        ] {
            let refusal = refused_forks(&chain, begun, &forks);
            assert!(refusal.contains(told), "{begun} {forks:?}: {refusal}");
        }
    }
    unchanged(&chain);

    // A FORK AHEAD IS SET, CHANGED AND TAKEN BACK in the slot before its
    // first (9023, of epoch 281), and the fork that has begun stays byte
    // for byte. Each change is said, whole, to everybody.
    at(&chain, 9023);
    assert!(
        refused_forks(&chain, 1, &[ahead(281, [6, 0, 0, 0], Electra)])
            .contains("begun cannot be set"),
        "a fork of the clock's own epoch"
    );
    let first = schedule(&chain).forks[0].clone();
    let changes = [
        vec![gloas.clone()],
        vec![ahead(300, [7, 0, 0, 1], Gloas)],
        vec![
            ahead(282, [6, 0, 0, 0], Electra),
            ahead(300, [7, 0, 0, 0], Gloas),
        ],
        vec![],
        vec![ahead(300, [7, 0, 0, 1], Gloas)],
    ];
    // (Reading the events ends a block: the clock is a second on, in the
    // same slot.)
    ui_events(&chain);
    for forks in &changes {
        push(&chain, vec![set_forks(APP, 1, forks)], &[]).ok()?;
        let kept = schedule(&chain);
        assert_eq!(kept.forks[0], first, "{forks:?}");
        assert_eq!(
            serde_json::to_value(&kept.forks[1..]).unwrap(),
            written(forks),
            "{forks:?}"
        );
        assert_eq!(
            state(&chain).unwrap().network_hash,
            kept.root(),
            "{forks:?}"
        );
    }

    // THE LAST SECOND OF SLOT 9023 is still before the fork: a caller that
    // holds the Gloas fork to have begun is a second early and is refused,
    // and the fork is named. (All three pushes run in the one block opened
    // at this second: see `at_second`. Nothing between them asks for the
    // events.)
    at_second(&chain, 9024 * 12 - 1);
    for forks in [vec![], vec![gloas.clone()]] {
        let refusal = refused_forks(&chain, 2, &forks);
        assert!(
            refusal.contains("Forks that have begun: 1, not 2"),
            "{forks:?}: {refusal}"
        );
    }
    push(&chain, vec![set_forks(APP, 1, &[gloas.clone()])], &[]).ok()?;
    let named = state(&chain).unwrap();
    // (What the relay wrote for the typed fork is the fork as the test
    // evidence's own network has it, member for member.)
    assert_eq!(
        serde_json::to_value(&schedule(&chain).forks[1]).unwrap(),
        f["gloas"]["network"]["forks"][1]
    );

    // AT ITS FIRST SECOND (slot 9024) THE FORK HAS BEGUN. A caller that
    // still holds one fork to have begun is a second late: its list would
    // take the fork back, put it later or say it again, and it is refused
    // whichever, and told the relay's count.
    at_second(&chain, 9024 * 12);
    for forks in [
        vec![],
        vec![ahead(300, [7, 0, 0, 0], Gloas)],
        vec![gloas.clone()],
    ] {
        let refusal = refused_forks(&chain, 1, &forks);
        assert!(
            refusal.contains("Forks that have begun: 2, not 1"),
            "{forks:?}: {refusal}"
        );
    }
    // A caller that counts as the relay does may not name the fork that
    // has begun, as it is or changed.
    for forks in [
        vec![gloas.clone()],
        vec![ahead(282, [7, 0, 0, 1], Gloas)],
        vec![gloas.clone(), ahead(300, [8, 0, 0, 0], Gloas)],
    ] {
        assert!(
            refused_forks(&chain, 2, &forks).contains("begun cannot be set"),
            "{forks:?}"
        );
    }
    assert_eq!(
        serde_json::to_string(&state(&chain).unwrap()).unwrap(),
        serde_json::to_string(&named).unwrap()
    );
    // What was said up to here: the five changes of slot 9023 and the
    // naming at its last second, each once; no refusal said anything.
    let mut told: Vec<_> = changes.iter().map(|forks| said_forks(&f, forks)).collect();
    told.push(said_forks(&f, &[gloas.clone()]));
    assert_eq!(
        ui_events(&chain),
        told.into_iter().map(|e| (None, e)).collect::<Vec<_>>()
    );
    // An empty list leaves the two forks that have begun: nothing changes
    // and nothing is said. A fork after them is still ahead.
    push(&chain, vec![set_forks(APP, 2, &[])], &[]).ok()?;
    assert_eq!(state(&chain).unwrap().network, named.network);
    assert_eq!(state(&chain).unwrap().network_hash, named.network_hash);
    assert_eq!(ui_events(&chain), []);
    let later = ahead(300, [8, 0, 0, 0], Gloas);
    push(&chain, vec![set_forks(APP, 2, &[later.clone()])], &[]).ok()?;
    assert_eq!(
        serde_json::to_value(&schedule(&chain).forks[1..]).unwrap(),
        written(&[gloas.clone(), later.clone()])
    );
    assert_eq!(schedule(&chain).forks[0], first);
    assert_eq!(
        ui_events(&chain),
        [(None, said_forks(&f, &[gloas.clone(), later]))]
    );
    // (Electra's layout does not come back after Gloas has begun.)
    assert!(
        refused_forks(&chain, 2, &[ahead(300, [8, 0, 0, 0], Electra)])
            .contains("Fork schedule order")
    );
    Ok(())
}

/// A RELAY THAT STOPPED, OR IS TOO OLD TO MOVE, IS STILL TOLD OF A FORK.
/// `setForks` reads no proof and moves no finality, so neither holds it
/// back; and it starts nothing again.
///
/// The faults this catches: the schedule of a stopped relay, or of one
/// whose finalized block is past its trust period, refused; such a relay
/// started again, or its reason lost, by being told.
#[psibase::test_case(packages("EthRelay"))]
fn a_relay_that_stopped_or_is_too_old_to_move_is_still_told_of_a_fork(
    chain: Chain,
) -> Result<(), Error> {
    let f = fixture();
    chain.new_account(account!("alicesmith"))?;
    at(&chain, 9001);
    push(
        &chain,
        vec![init(&f, APP)],
        &[f["proofs"]["bootstrap"].clone()],
    )
    .ok()?;
    at(&chain, 9024);
    let (update, proven) = update_with(&f, "completed_update");
    push(&chain, vec![update], &[proven]).ok()?;
    let moved = state(&chain).unwrap();
    assert_eq!((moved.finalized_slot, moved.trust_slots), (9020, 57344));

    // TOO OLD (another future of this chain): 57344 slots after the
    // finalized one are the last at which an update is taken. One slot
    // on, none is, and the schedule is set all the same.
    let old = chain.fork();
    at(&old, 9020 + 57344 + 1);
    let expired = |chain: &Chain| {
        let (update, proven) = update_with(&f, "completed_update");
        push(chain, vec![update], &[proven])
            .error_text()
            .unwrap()
            .contains("Ethereum trust checkpoint expired")
    };
    assert!(expired(&old));
    let epoch = (9020 + 57344 + 1) / 32;
    assert!(
        refused_forks(&old, 1, &[ahead(epoch, [7, 0, 0, 0], ForkLayout::Gloas)])
            .contains("begun cannot be set")
    );
    let fork = ahead(epoch + 1, [7, 0, 0, 0], ForkLayout::Gloas);
    push(&old, vec![set_forks(APP, 1, &[fork.clone()])], &[]).ok()?;
    let told = state(&old).unwrap();
    assert_eq!(
        serde_json::to_value(&schedule(&old).forks[1..]).unwrap(),
        written(&[fork])
    );
    assert_eq!(told.network_hash, schedule(&old).root());
    assert_eq!(but_the_schedule(told), but_the_schedule(moved.clone()));
    assert!(expired(&old), "told of a fork, it is as old as it was");

    // STOPPED: the committee it knows signed another beacon block for
    // slot 9020. Nothing starts the relay again; it is told of a fork.
    let other = conflicting(&f);
    let conflict = Wrapper::pack_from(account!("alicesmith"))
        .update(serde_json::to_string(&other["fact"]).unwrap());
    push(&chain, vec![conflict], &[other]).ok()?;
    let stopped = state(&chain).unwrap();
    assert_eq!(
        (stopped.paused, stopped.reason.as_str()),
        (true, "Conflicting signed Ethereum finality")
    );
    ui_events(&chain);
    let fork = ahead(300, [7, 0, 0, 0], ForkLayout::Gloas);
    push(&chain, vec![set_forks(APP, 1, &[fork.clone()])], &[]).ok()?;
    let told = state(&chain).unwrap();
    assert_eq!(
        serde_json::to_value(&schedule(&chain).forks[1..]).unwrap(),
        written(&[fork.clone()])
    );
    assert_eq!(told.network_hash, schedule(&chain).root());
    assert_ne!(told.network_hash, stopped.network_hash);
    assert_eq!(but_the_schedule(told), but_the_schedule(stopped));
    // The schedule is said, and the relay's state is not: it is as it was.
    assert_eq!(ui_events(&chain), [(None, said_forks(&f, &[fork]))]);
    let (update, proven) = update_with(&f, "completed_update");
    assert!(push(&chain, vec![update], &[proven])
        .error_text()
        .unwrap()
        .contains("Ethereum relay paused"));
    Ok(())
}

/// AN EVENT'S DATA IS BOUNDED BY ITS TYPE: each text member has its most
/// bytes and the list of forks its most forks, so the largest `State`,
/// the largest `Header` and the largest `Forks` are these, and all are
/// far below the 2,048 bytes an event's data may be
/// (`psibase/UiEvent.hpp`).
///
/// The fault this catches: a member added or widened without the bound
/// being looked at again.
#[test]
fn the_largest_event_is_as_large_as_its_declaration_says() {
    use crate::ui::{HASH, MAX_FORKS_DATA, MAX_HEADER_DATA, MAX_REASON, MAX_STATE_DATA};
    fn full<const N: usize>() -> psio::pssz::BoundedString<N> {
        psio::pssz::BoundedString::try_from_string("f".repeat(N)).unwrap()
    }
    // (A text one byte longer than its bound is not a value of its type.)
    assert!(psio::pssz::BoundedString::<HASH>::try_from_string("f".repeat(HASH + 1)).is_err());
    assert!(
        psio::pssz::BoundedString::<MAX_REASON>::try_from_string("f".repeat(MAX_REASON + 1))
            .is_err()
    );
    let state = RelayUi::State {
        network: full(),
        slot: u64::MAX,
        root: full(),
        time: u64::MAX,
        period: u64::MAX,
        kept: u32::MAX,
        capacity: u32::MAX,
        stale_at: u64::MAX,
        expires_at: u64::MAX,
        paused: true,
        reason: full(),
    };
    let header = RelayUi::Header {
        number: u64::MAX,
        hash: full(),
    };
    // (A seventeenth fork is no value of the list's type: packing it is
    // refused.)
    let many = |count: u64| {
        psio::pssz::BoundedList::<Fork, { crate::MAX_FORKS }>(
            (0..count)
                .map(|i| Fork {
                    epoch: u64::MAX - i,
                    version: [0xff; 4],
                    layout: ForkLayout::Gloas,
                })
                .collect(),
        )
    };
    assert!(psio::try_to_pssz(&many(crate::MAX_FORKS as u64)).is_ok());
    assert!(psio::try_to_pssz(&many(crate::MAX_FORKS as u64 + 1)).is_err());
    let forks = RelayUi::Forks {
        network_hash: [0xff; 32],
        forks: many(crate::MAX_FORKS as u64),
    };
    assert_eq!(
        (
            state.into_data().len(),
            header.into_data().len(),
            forks.into_data().len()
        ),
        (MAX_STATE_DATA, MAX_HEADER_DATA, MAX_FORKS_DATA)
    );
    assert!(MAX_STATE_DATA <= 2048 && MAX_HEADER_DATA <= 2048 && MAX_FORKS_DATA <= 2048);
}
