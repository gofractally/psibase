//! The merkle service on a simulated chain: how it is installed, and what
//! its own actions refuse. What it does with events (the header's root,
//! proofs by emitter and key, the range tree) is tested where there is a
//! service that emits: `packages/user/Relay/test-service/echo`.

use crate::Wrapper;
use psibase::*;

const ALICE: AccountNumber = account!("alice");

fn query(chain: &Chain, query: &str) -> serde_json::Value {
    chain.graphql(Wrapper::SERVICE, &format!("query {{ {query} }}")).unwrap()
}

/// INSTALLED AS THE CHAIN'S INDEX SERVICE THAT CANNOT FAIL AND ITS EVENT
/// ROOT SERVICE (gofractally/psibase#2405): the flag is on its code row
/// and the index configuration row names it.
#[psibase::test_case(packages("Merkle"))]
fn it_is_installed_as_the_event_root_service(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let code = chain.kv_get::<CodeRow, _>(DbId::Native, &code_key(Wrapper::SERVICE)).unwrap().expect("the merkle service has code");
    assert_ne!(code.flags & CodeRow::INDEX_CANNOT_FAIL, 0, "the flag of an index service that cannot fail");
    let config = chain.kv_get::<IndexConfigRow, _>(DbId::Native, &index_config_key()).unwrap().expect("the index configuration row");
    assert_eq!(config.root_service(), Some(Wrapper::SERVICE));
    assert_eq!((config.maxCannotFailEventsPerTransaction, config.maxCannotFailEventsPerBlock), (7, 1000));
    Ok(())
}

/// THE NODE ALONE GIVES IT WORK: `index` and `endBlock` refuse any sender
/// but 0, which no transaction can be.
#[psibase::test_case(packages("Merkle"))]
fn index_and_end_block_are_the_nodes_to_call(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    let time = BlockTime::from_ticks(0);
    for sender in [ALICE, Wrapper::SERVICE] {
        let error = Wrapper::push_from(&chain, sender).index(ALICE, b"k".to_vec(), Some(b"v".to_vec()), 0, 0, 1, time).get().unwrap_err().to_string();
        assert!(error.contains("only the node gives this service an index request"), "{error}");
        let error = Wrapper::push_from(&chain, sender).endBlock(1, time).get().unwrap_err().to_string();
        assert!(error.contains("only the node ends a block for this service"), "{error}");
    }
    Ok(())
}

/// THE RANGE LENGTH is set by the merkle account alone, is a power of two
/// from 2 to 65,536, and reaches the index: the query service, which
/// reads the index's rows, says the new length once the block is ended.
#[psibase::test_case(packages("Merkle"))]
fn the_range_length_is_set_by_the_merkle_account_and_reaches_the_index(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    chain.finish_block();
    assert_eq!(query(&chain, "identity { range }")["data"]["identity"]["range"], 128);
    let error = Wrapper::push_from(&chain, ALICE).setRange(8).get().unwrap_err().to_string();
    assert!(error.contains("only the merkle account sets the range length"), "{error}");
    for bad in [0u32, 1, 3, 100, 131_072] {
        let error = Wrapper::push_from(&chain, Wrapper::SERVICE).setRange(bad).get().unwrap_err().to_string();
        assert!(error.contains("a range length is a power of two from 2 to 65536"), "{bad}: {error}");
    }
    Wrapper::push_from(&chain, Wrapper::SERVICE).setRange(8).get()?;
    chain.finish_block();
    assert_eq!(query(&chain, "identity { range }")["data"]["identity"]["range"], 8);
    // It made no leaf: the block has no merkle event and its root is zero.
    let head = chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap().head.unwrap().header;
    assert_eq!(head.eventMerkleRoot, [0u8; 32]);
    assert_eq!(query(&chain, &format!("block(number: {}) {{ count }}", head.blockNum))["data"]["block"]["count"], 0);
    Ok(())
}
