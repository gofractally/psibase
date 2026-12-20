//! TESTS, on a simulated chain (`cargo psibase test -p btcrelay`).
//!
//! The Bitcoin network is regtest, whose proof of work is light enough to
//! do here: each test MINES its own headers with the library the service
//! checks them with. (Mainnet's difficulty rules and signet's block
//! signatures are tested natively, in core/tests, on saved blocks.)
//!
//! What is tested is what the relay PROMISES an app that reads it: only its
//! own account sets the checkpoint; anyone adds a header, but only one that
//! links to a known block and carries its proof of work; a block counts as
//! confirmed only when it is buried deep enough on the chain with the most
//! work; and a fork with more work takes over.

use crate::{Relay, RelayTable, Wrapper};
use bitcoin::block::{Header, Version};
use bitcoin::hashes::Hash;
use bitcoin::{BlockHash, CompactTarget, TxMerkleNode};
use psibase::*;

const APP: AccountNumber = Wrapper::SERVICE;
/// The chain's clock in every test, and the time of the first header.
const NOW: i64 = 1_700_000_000;
const FIRST: u32 = 1_699_990_000;

/// A regtest header on `parent` at `time`, mined: the nonce is turned
/// until the hash meets regtest's target. `salt` makes two headers on one
/// parent differ (a fork).
fn mine(parent: BlockHash, time: u32, salt: u8) -> Header {
    let mut header = Header {
        version: Version::from_consensus(0x2000_0000),
        prev_blockhash: parent,
        merkle_root: TxMerkleNode::from_byte_array([salt; 32]),
        time,
        bits: CompactTarget::from_consensus(0x207f_ffff),
        nonce: 0,
    };
    while header.validate_pow(header.target()).is_err() {
        header.nonce += 1;
    }
    header
}
fn raw(header: &Header) -> String {
    bitcoin::consensus::encode::serialize_hex(header)
}
/// `count` headers, each on the one before, ten minutes apart.
fn chain_of(mut parent: BlockHash, mut time: u32, count: usize, salt: u8) -> Vec<Header> {
    let mut headers = Vec::new();
    for _ in 0..count {
        let header = mine(parent, time, salt);
        parent = header.block_hash();
        time += 600;
        headers.push(header);
    }
    headers
}
fn refused<T: std::fmt::Debug>(result: Result<T, psibase::Error>) -> String {
    format!("{:#}", result.expect_err("the call was not refused"))
}
fn state(chain: &Chain) -> Relay {
    chain
        .open::<_, RelayTable>()
        .get_index_pk()
        .get(&())
        .unwrap()
}
/// A relay whose checkpoint is block 11 of a regtest chain mined here
/// (blocks 0 to 11 are given as its context), needing `required`
/// confirmations. Answers the twelve headers.
fn relay(chain: &Chain, required: u32) -> Result<Vec<Header>, psibase::Error> {
    chain.start_block_at(psibase::BlockTime::from_ticks(NOW as u32));
    let context = chain_of(BlockHash::all_zeros(), FIRST, 12, 0);
    Wrapper::push_from(chain, APP)
        .init(
            "regtest".to_string(),
            11,
            context.iter().map(raw).collect(),
            required,
        )
        .get()?;
    Ok(context)
}
/// Where the next header after `headers` goes.
fn after(headers: &[Header]) -> (BlockHash, u32) {
    let last = headers.last().unwrap();
    (last.block_hash(), last.time + 600)
}

#[psibase::test_case(packages("BtcRelay"))]
fn only_the_relays_own_account_sets_the_checkpoint_and_only_once(
    chain: Chain,
) -> Result<(), Error> {
    chain.start_block_at(psibase::BlockTime::from_ticks(NOW as u32));
    chain.new_account(account!("alice"))?;
    let context: Vec<String> = chain_of(BlockHash::all_zeros(), FIRST, 12, 0)
        .iter()
        .map(raw)
        .collect();

    assert!(refused(
        Wrapper::push_from(&chain, account!("alice"))
            .init("regtest".to_string(), 11, context.clone(), 3)
            .get()
    )
    .contains("Relay initialization authority"));
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("regtest".to_string(), 11, context.clone(), 0)
            .get()
    )
    .contains("Confirmation policy range"));
    // A context that is not one chain is not a checkpoint.
    let mut broken = context.clone();
    broken.swap(3, 4);
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("regtest".to_string(), 11, broken, 3)
            .get()
    )
    .contains("not linked"));
    assert!(Wrapper::push_from(&chain, account!("alice"))
        .findState()
        .get()?
        .is_none());

    Wrapper::push_from(&chain, APP)
        .init("regtest".to_string(), 11, context.clone(), 3)
        .get()?;
    let relay = state(&chain);
    assert_eq!(
        (
            relay.network.as_str(),
            relay.checkpoint_height,
            relay.height,
            relay.required,
            relay.paused
        ),
        ("regtest", 11, 11, 3, false)
    );
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("regtest".to_string(), 11, context, 3)
            .get()
    )
    .contains("already initialized"));
    Ok(())
}

#[psibase::test_case(packages("BtcRelay"))]
fn anyone_adds_a_header_that_links_and_carries_its_proof_of_work(
    chain: Chain,
) -> Result<(), Error> {
    let context = relay(&chain, 3)?;
    chain.new_account(account!("alice"))?;
    let alice = || Wrapper::push_from(&chain, account!("alice"));
    let (tip, time) = after(&context);

    // A header on a block the relay has never seen.
    let stray = mine(BlockHash::from_byte_array([7; 32]), time, 0);
    assert!(refused(alice().headers(vec![raw(&stray)]).get()).contains("Unknown Bitcoin header"));
    // A header that links but whose hash does not meet its target: the
    // nonce of a mined header, changed until the work is gone.
    let mut no_work = mine(tip, time, 0);
    while no_work.validate_pow(no_work.target()).is_ok() {
        no_work.nonce += 1;
    }
    assert!(alice().headers(vec![raw(&no_work)]).get().is_err());
    assert_eq!(state(&chain).height, 11);

    // Three that link, from anyone, in one call.
    let more = chain_of(tip, time, 3, 0);
    alice().headers(more.iter().map(raw).collect()).get()?;
    let relay = state(&chain);
    assert_eq!(
        (relay.height, relay.tip),
        (14, more[2].block_hash().to_string())
    );
    // Sent again, they change nothing.
    alice().headers(more.iter().map(raw).collect()).get()?;
    assert_eq!(state(&chain).height, 14);
    // What a query service asks: a header by its hash, or none.
    let found = alice()
        .findHeader(more[0].block_hash().to_string())
        .get()?
        .unwrap();
    assert_eq!(found.height, 12);
    assert!(alice().findHeader("00".repeat(32)).get()?.is_none());
    Ok(())
}

#[psibase::test_case(packages("BtcRelay"))]
fn a_block_is_confirmed_only_when_it_is_buried_deep_enough(chain: Chain) -> Result<(), Error> {
    let context = relay(&chain, 3)?;
    chain.new_account(account!("alice"))?;
    let alice = || Wrapper::push_from(&chain, account!("alice"));
    let (tip, time) = after(&context);
    let more = chain_of(tip, time, 3, 0);
    let block = more[0].block_hash().to_string();

    // Block 12 alone: one confirmation of the three required. With 13: two.
    alice().headers(vec![raw(&more[0])]).get()?;
    assert!(
        refused(alice().check(block.clone()).get()).contains("Insufficient Bitcoin confirmations")
    );
    alice().headers(vec![raw(&more[1])]).get()?;
    assert!(
        refused(alice().check(block.clone()).get()).contains("Insufficient Bitcoin confirmations")
    );
    // With 14 it counts: the block itself and two on top.
    alice().headers(vec![raw(&more[2])]).get()?;
    assert_eq!(alice().check(block.clone()).get()?.height, 12);

    // Only the relay's own account changes the depth; on regtest it may lower it.
    assert!(refused(alice().setRequired(1).get()).contains("Relay confirmation policy authority"));
    Wrapper::push_from(&chain, APP).setRequired(1).get()?;
    assert_eq!(
        alice()
            .check(more[2].block_hash().to_string())
            .get()?
            .height,
        14
    );
    Ok(())
}

#[psibase::test_case(packages("BtcRelay"))]
fn the_chain_with_the_most_work_is_the_one_that_counts(chain: Chain) -> Result<(), Error> {
    let context = relay(&chain, 1)?;
    chain.new_account(account!("alice"))?;
    let alice = || Wrapper::push_from(&chain, account!("alice"));
    let (tip, time) = after(&context);

    // Two blocks on the checkpoint, then a fork of three from the same place.
    let first = chain_of(tip, time, 2, 0);
    alice().headers(first.iter().map(raw).collect()).get()?;
    assert_eq!(
        alice()
            .check(first[0].block_hash().to_string())
            .get()?
            .height,
        12
    );
    let fork = chain_of(tip, time, 3, 1);
    // The fork's first two blocks have no more work than the chain: nothing moves.
    alice().headers(fork[..2].iter().map(raw).collect()).get()?;
    assert_eq!(state(&chain).tip, first[1].block_hash().to_string());
    // Its third gives it more: it is the chain now, and the old block 12 no longer counts.
    alice().headers(vec![raw(&fork[2])]).get()?;
    let relay = state(&chain);
    assert_eq!(
        (relay.height, relay.tip, relay.paused),
        (14, fork[2].block_hash().to_string(), false)
    );
    assert_eq!(
        alice()
            .check(fork[0].block_hash().to_string())
            .get()?
            .height,
        12
    );
    assert!(
        refused(alice().check(first[0].block_hash().to_string()).get())
            .contains("Proof is not on selected chain")
    );
    Ok(())
}

use crate::ui::RelayUi;

/// What the relay's client plugin asks the query service, in the plugin's
/// own words. The plugin's tests play the node; HERE a real query service
/// is asked that text, so a field it no longer answers fails here.
#[path = "../../client-plugin/src/queries.rs"]
mod plugin;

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

/// What the client plugin reads of the relay (its own words), as the
/// query service answers it now: asked at the relay's own host, as the
/// plugin asks. The relay's state, and the blocks of its chain.
fn read_all(chain: &Chain) -> (serde_json::Value, serde_json::Value) {
    let reply: serde_json::Value = chain
        .graphql(APP, plugin::RELAY_QUERY)
        .unwrap_or_else(|error| panic!("{}: {error}", plugin::RELAY_QUERY));
    assert!(reply["errors"].is_null(), "{reply}");
    (
        reply["data"]["relay"].clone(),
        reply["data"]["headers"].clone(),
    )
}
fn read(chain: &Chain) -> serde_json::Value {
    read_all(chain).0
}
/// The blocks the plugin reads, newest first: each one's height and hash.
fn read_blocks(chain: &Chain) -> Vec<(u64, String)> {
    read_all(chain)
        .1
        .as_array()
        .expect("a list of blocks")
        .iter()
        .map(|h| {
            (
                h["height"].as_u64().unwrap(),
                h["id"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// THE RELAY SAYS ITS STATE, WHOLE AND TO EVERYBODY, EACH TIME WHAT A PAGE
/// SHOWS OF IT CHANGES (gofractally/psibase#2583), AND EACH BLOCK AS IT
/// TAKES IT ONTO ITS CHAIN; WHAT A CLIENT READS OF IT IS WHAT WAS SAID: a
/// page that shows the relay's newest blocks follows them with no read,
/// and one that starts now shows the same.
///
/// The faults this catches: an emit left out (the page's newest block
/// stands still while Bitcoin goes on, or a block is missing from its
/// list); an event for headers that changed nothing shown (a fork with
/// less work); a fork that took over saying only its newest block (the
/// list keeps the blocks it replaced); a refused action saying something;
/// the query service answering another figure than the event (the page
/// jumps when it is opened again).
#[psibase::test_case(packages("BtcRelay"))]
fn the_relay_says_its_state_as_it_changes_and_a_read_says_the_same(
    chain: Chain,
) -> Result<(), Error> {
    ui_events(&chain);
    // Before it is set up: no state, and no blocks.
    assert!(read(&chain).is_null());
    assert_eq!(read_blocks(&chain), []);

    let context = relay(&chain, 2)?;
    let said = |height: u32, time: u32, required: u32| RelayUi::State {
        network: psio::pssz::BoundedString::try_from_string("regtest".to_string()).unwrap(),
        height,
        time,
        required,
        first: 11,
        paused: false,
        reason: psio::pssz::BoundedString::new(),
    };
    let block = |height: u32, header: &Header| RelayUi::Header {
        height,
        id: psio::pssz::BoundedString::try_from_string(header.block_hash().to_string()).unwrap(),
        time: header.time,
    };
    let reads = |chain: &Chain, height: u32, time: u32, required: u32| {
        assert_eq!(
            read(chain),
            serde_json::json!({"network": "regtest", "height": height, "time": time, "required": required, "first": 11, "paused": false, "reason": ""})
        );
    };
    // Set up: block 11, the last of the context. (The blocks it was given
    // are not said one by one: they are read.)
    let tip_time = context.last().unwrap().time;
    assert_eq!(ui_events(&chain), [(None, said(11, tip_time, 2))]);
    reads(&chain, 11, tip_time, 2);
    // The trusted block alone: the blocks before it were given for the
    // next block's rules, and no proof may name one.
    let trusted = (11, context[11].block_hash().to_string());
    assert_eq!(read_blocks(&chain), [trusted.clone()]);

    chain.new_account(account!("alice"))?;
    let alice = || Wrapper::push_from(&chain, account!("alice"));
    let (tip, time) = after(&context);
    // Two headers in one transaction: each block is said, and the state
    // once, of the newest.
    let first = chain_of(tip, time, 2, 0);
    alice().headers(first.iter().map(raw).collect()).get()?;
    assert_eq!(
        ui_events(&chain),
        [
            (None, block(12, &first[0])),
            (None, block(13, &first[1])),
            (None, said(13, first[1].time, 2))
        ]
    );
    reads(&chain, 13, first[1].time, 2);
    assert_eq!(
        read_blocks(&chain),
        [
            (13, first[1].block_hash().to_string()),
            (12, first[0].block_hash().to_string()),
            trusted.clone()
        ]
    );

    // A fork with no more work changes nothing shown: nothing is said.
    let fork = chain_of(tip, time, 3, 1);
    alice().headers(fork[..2].iter().map(raw).collect()).get()?;
    assert_eq!(
        ui_events(&chain),
        [],
        "a fork with no more work says nothing"
    );
    // With more work it is the chain: EVERY block it put in place of
    // another is said, and its newest.
    alice().headers(vec![raw(&fork[2])]).get()?;
    assert_eq!(
        ui_events(&chain),
        [
            (None, block(14, &fork[2])),
            (None, block(13, &fork[1])),
            (None, block(12, &fork[0])),
            (None, said(14, fork[2].time, 2))
        ]
    );
    reads(&chain, 14, fork[2].time, 2);
    assert_eq!(
        read_blocks(&chain),
        [
            (14, fork[2].block_hash().to_string()),
            (13, fork[1].block_hash().to_string()),
            (12, fork[0].block_hash().to_string()),
            trusted
        ]
    );

    // A header the relay already has changes nothing, whether it is
    // taken again or refused: nothing is said. Nor by a refused change.
    let _ = alice().headers(vec![raw(&fork[2])]).get();
    assert_eq!(
        ui_events(&chain),
        [],
        "a header it already has says nothing"
    );
    assert!(alice().setRequired(3).get().is_err());
    assert_eq!(ui_events(&chain), [], "a refused change says nothing");
    // The confirmations, changed by the relay's own account.
    Wrapper::push_from(&chain, APP).setRequired(3).get()?;
    assert_eq!(ui_events(&chain), [(None, said(14, fork[2].time, 3))]);
    reads(&chain, 14, fork[2].time, 3);
    Ok(())
}
