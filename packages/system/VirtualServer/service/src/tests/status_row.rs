//! THE BLOCK AND ITS TIME ARE READ FROM THE NODE'S STATUS ROW, OR THE RUN
//! FAILS IN WORDS (`db.rs`; gofractally/psibase#2599).
//!
//! This service reads the block it runs in, and that block's time, from
//! the row the node keeps of them, with no call. The three price
//! adjusters are moved by that time, so a time that is not the node's
//! would be a wrong price: there is no figure to go on with where the
//! row is not there or cannot be read, and the run fails, in words that
//! tell the two apart.
//!
//! The node writes the row when it begins a block, before any service
//! runs in it, so neither happens on a chain. The test therefore makes
//! them WITH ITS OWN HAND: between two blocks it writes the row in the
//! chain's state directly, cut short, and then removes it. What reads
//! the row is a quote of the price of bandwidth, asked by a trial run on
//! the head for which the node begins no block (`Chain::run_action`),
//! so that this service is the first to read the row: where the node
//! begins a block it reads the row itself, and writes it again.

use super::disk::{ask, setup, ALICE};
use crate::Wrapper;
use psibase::services::token_types::Quantity;
use psibase::{status_key, Chain, DbId, KvHandle, KvMode, RunMode, ServiceWrapper};

/// The words a quote of the price of bandwidth fails with; nothing: it
/// was answered.
fn quote_fails(chain: &Chain) -> Option<String> {
    chain
        .run_action(
            RunMode::RPC,
            false,
            Wrapper::pack_from(ALICE).get_net_cost(1000),
        )
        .error_text()
}

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn without_a_status_row_it_can_read_a_run_fails_in_words(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    chain.finish_block();
    let key = psio::to_key(&status_key());
    let row = chain
        .kv_get_bytes(DbId::Native, &key)
        .expect("the status row of a chain that has made blocks");

    // The row as the node wrote it: a quote, and it is a price.
    assert!(ask::<Quantity>(&chain, Wrapper::pack_from(ALICE).get_net_cost(1000)).value > 0);

    // A ROW THAT CANNOT BE READ (the node's own, cut short) is said to be
    // that, and not said to be missing.
    chain.kv_put_bytes(DbId::Native, &key, &row[..row.len() / 2]);
    let words = quote_fails(&chain).expect("a quote, with a status row cut short");
    println!("STATUS ROW cut short: {words}");
    assert!(
        words.contains("the status record cannot be read"),
        "{words}"
    );
    assert!(!words.contains("missing"), "{words}");

    // NO ROW.
    chain.select_chain();
    let native = KvHandle::open_direct(DbId::Native, &[], KvMode::ReadWrite);
    psibase::kv_remove_bytes(&native, &key);
    assert!(chain.kv_get_bytes(DbId::Native, &key).is_none());
    let words = quote_fails(&chain).expect("a quote, with no status row");
    println!("STATUS ROW removed: {words}");
    assert!(words.contains("missing status record"), "{words}");

    // The row as it was: the quote again. (So it was the row, and
    // nothing else the test did, that failed the two before.)
    chain.kv_put_bytes(DbId::Native, &key, &row);
    assert_eq!(quote_fails(&chain), None);
    Ok(())
}
