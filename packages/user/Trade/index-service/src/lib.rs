//! Trade's index service (`trade+2`; Amendment 6 of trade-spec-stage1).
//!
//! The node calls `index` for every index request `trade` makes, on an
//! index thread, off the chain's thread. It keeps the two tables `trades`
//! and `history` are answered from (`trade::index`): one row for an
//! action's entry in its account's history, one more for a take that
//! traded. Each is one write under a key made of the request's own block
//! and number: nothing is read.
//!
//! An ordinary service with no flag. On an index thread its standard
//! database is that thread's `events` database.

#[psibase::service(name = "trade+2")]
#[allow(non_snake_case)]
mod service {
    use psibase::*;
    use trade::index::*;

    const OPEN_WRITE: [u8; trade::store::OPEN_ACTION] = trade::store::open_action(SERVICE.value, KvMode::Write);

    /// An index request made to this service.
    #[action]
    #[allow(clippy::too_many_arguments, unused_variables)]
    fn index(emitter: AccountNumber, key: Vec<u8>, value: Option<Vec<u8>>, eventNum: u32, gas: u64, blockNum: u32, blockTime: BlockTime) {
        // Anybody can make a request to this service: only trade's count.
        if emitter != trade::SERVICE {
            abort_message("not trade");
        }
        let Some(v) = value else { abort_message("no value") };
        if v.len() != ACTIVITY_SIZE && v.len() != ACTIVITY_SIZE + TRADED_EXTRA {
            abort_message("not a record");
        }
        let seq = inverted(blockNum, eventNum);
        let account = u64::from_le_bytes(v[0..8].try_into().unwrap());
        let market = u32::from_le_bytes(v[8..12].try_into().unwrap());
        let db = trade::store::Db::open_own(&OPEN_WRITE);
        // HIST: kind, token, amount, base, quote, fee, order as they lie.
        let (k, len) = hist_key(account, market, Some(seq));
        db.put_raw(&k[..len], &v[12..12 + HIST_VALUE]);
        if v.len() > ACTIVITY_SIZE {
            // TRADES: side, base, quote, fee, poolBase, legs.
            let mut t = [0u8; TRADES_VALUE];
            t[0] = v[57];
            t[1..25].copy_from_slice(&v[25..49]);
            t[25..37].copy_from_slice(&v[58..70]);
            let (k, len) = trades_key(market, Some(seq));
            db.put_raw(&k[..len], &t);
        }
    }
}
