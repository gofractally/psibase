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
    chain.start_block_at(
        TimePointSec::from_ticks(NOW)
            .to_unit::<psibase::psio::time::Micros>()
            .unwrap(),
    );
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
    chain.start_block_at(
        TimePointSec::from_ticks(NOW)
            .to_unit::<psibase::psio::time::Micros>()
            .unwrap(),
    );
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
