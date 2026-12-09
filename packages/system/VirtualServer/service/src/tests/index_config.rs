//! THE INDEX CONFIGURATION ROW (gofractally/psibase#2405, #2447):
//! `psibase::IndexConfigRow`, native table 24, and the two actions of
//! `transact` that write it. Here, beside `call_limits`, because the
//! producers' staged path is tested here.

use psibase::services::transact;
use psibase::{account, tester::PRODUCER_ACCOUNT, AccountNumber, ConfigRow, DbId, IndexConfigRow, Push};

const KEY: [u8; 3] = [0x00, 0x18, 0x00];

fn row_bytes(chain: &psibase::Chain) -> Option<Vec<u8>> {
    chain.kv_get_bytes(DbId::Native, &KEY)
}

fn row(chain: &psibase::Chain) -> IndexConfigRow {
    chain.kv_get::<IndexConfigRow, _>(DbId::Native, &psibase::index_config_key()).unwrap().unwrap_or_default()
}

fn config(chain: &psibase::Chain) -> ConfigRow {
    chain.kv_get::<ConfigRow, _>(DbId::Native, &ConfigRow::default().key()).unwrap().unwrap_or_default()
}

fn bytes_of(per_transaction: u32, per_block: u32, root: u64) -> Vec<u8> {
    [&per_transaction.to_le_bytes()[..], &per_block.to_le_bytes(), &root.to_le_bytes()].concat()
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_index_configuration_is_set_by_the_producers_through_transact(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, merkle) = (account!("alice"), account!("merkle"));
    chain.new_account(alice).unwrap();
    chain.finish_block();

    // NO ROW: 7 a transaction, 1,000 a block, no root service. The key is
    // table 24, index 0; the default's bytes are these 16.
    assert_eq!(psio::to_key(&psibase::index_config_key()), KEY);
    assert_eq!(row_bytes(&chain), None);
    let default = row(&chain);
    assert_eq!((default.maxCannotFailEventsPerTransaction, default.maxCannotFailEventsPerBlock, default.root_service()), (7, 1000, None));
    assert_eq!(psio::to_pssz(&default), bytes_of(7, 1000, 0));
    let config_before = config(&chain);

    // Anybody else, the producer's own account too: refused, by each action.
    for sender in [alice, PRODUCER_ACCOUNT] {
        let refused = transact::Wrapper::push_from(&chain, sender).setEventRootService(Some(merkle));
        assert!(refused.trace.error_text().unwrap_or_default().contains("Wrong sender"), "{sender}: {:?}", refused.trace.error_text());
        let refused = transact::Wrapper::push_from(&chain, sender).setCannotFailEventLimits(1, 1);
        assert!(refused.trace.error_text().unwrap_or_default().contains("Wrong sender"), "{sender}: {:?}", refused.trace.error_text());
    }
    assert_eq!(row_bytes(&chain), None);

    // THE PRODUCERS' STAGED PATH: the action runs as transact itself.
    let staged = || chain.propose::<transact::Wrapper>(PRODUCER_ACCOUNT, transact::SERVICE);
    let first = staged().setEventRootService(Some(merkle));
    // A NODE THAT DOES NOT KNOW THE ROW refuses a write to a native key
    // it has no table for (the C++ node and its tester, until they have
    // it). There is nothing more to check there.
    if first.trace.error_text().unwrap_or_default().contains("Unrecognized key in nativeConstrained") {
        println!("INDEX-CONFIG NOT RUN: this tester's node does not know native table 24 and refused the write");
        assert_eq!(row_bytes(&chain), None);
        return Ok(());
    }
    first.trace.ok()?;
    // 16 bytes: the default limits, written out, and the account.
    assert_eq!(row_bytes(&chain), Some(bytes_of(7, 1000, merkle.value)));
    assert_eq!(row(&chain).root_service(), Some(merkle));

    // The limits, which leave the root service; and the root service
    // again, which leaves the limits.
    staged().setCannotFailEventLimits(5, 800).trace.ok()?;
    assert_eq!(row_bytes(&chain), Some(bytes_of(5, 800, merkle.value)));
    staged().setEventRootService(None).trace.ok()?;
    assert_eq!(row_bytes(&chain), Some(bytes_of(5, 800, 0)));
    assert_eq!(row(&chain).root_service(), None);
    staged().setEventRootService(Some(merkle)).trace.ok()?;
    let set = bytes_of(5, 800, merkle.value);
    assert_eq!(row_bytes(&chain), Some(set.clone()));
    // Neither touched the other configuration row.
    assert_eq!(config(&chain), config_before);

    // EVERY OTHER SETTING OF TRANSACT leaves this row as it is.
    staged().setSnapTime(3600).trace.ok()?;
    staged().setMaxBlockSize(config_before.maxBlockSize).trace.ok()?;
    staged().setMaxUiEvents(config_before.maxUiEvents + 1).trace.ok()?;
    staged().setMaxHistoryEvents(config_before.maxHistoryEvents).trace.ok()?;
    staged().setMaxCallDepth(ConfigRow::CALL_DEPTH_CEILING).trace.ok()?;
    staged().setMaxServicesPerTransaction(ConfigRow::SERVICES_PER_TRANSACTION_CEILING).trace.ok()?;
    staged().setStorageRowOverhead(128).trace.ok()?;
    staged().setStorageMinObject(128).trace.ok()?;
    assert_eq!(config(&chain).maxUiEvents, config_before.maxUiEvents + 1);
    assert_eq!(row_bytes(&chain), Some(set.clone()));

    // THE NODE CHECKS THE ROW: a block's limit is at most 65,535.
    staged().setCannotFailEventLimits(5, 65_535).trace.ok()?;
    assert_eq!(row_bytes(&chain), Some(bytes_of(5, 65_535, merkle.value)));
    let over = staged().setCannotFailEventLimits(5, 65_536);
    let why = over.trace.error_text().unwrap_or_default();
    assert!(why.contains("maxCannotFailEventsPerBlock is more than the index requests a block may hold"), "{why}");
    assert_eq!(row_bytes(&chain), Some(bytes_of(5, 65_535, merkle.value)));
    Ok(())
}
