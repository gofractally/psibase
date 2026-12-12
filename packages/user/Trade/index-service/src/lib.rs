//! Trade's index service (`trade+2`; Amendment 6 of trade-spec-stage1).
//!
//! The node calls `index` for every index request `trade` makes, on an
//! index thread, off the chain's thread. It keeps the two tables `trades`
//! and `history` are answered from (`trade::index`): one row for an
//! action's entry in its account's history, one more for a take that
//! traded. Each is one write under a key made of the request's own block
//! and number, and ends with the block's time in whole seconds (Amendment
//! 12), which the node gives with the request. A take that traded is also folded into its market's six
//! candles (Amendments 11 and 13): one read (the market's newest candles) and
//! seven writes, with the block's time the node gives with the request.
//!
//! An ordinary service with no flag. On an index thread its standard
//! database is that thread's `events` database.

#[psibase::service(name = "trade+2")]
#[allow(non_snake_case)]
mod service {
    use psibase::*;
    use trade::index::*;
    use trade::store::Key;

    const OPEN_READ_WRITE: [u8; trade::store::OPEN_ACTION] = trade::store::open_action(SERVICE.value, KvMode::ReadWrite);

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
        let db = trade::store::Db::open_own(&OPEN_READ_WRITE);
        // The block's time in whole seconds: the last four bytes of both rows.
        let now = seconds(blockTime.ticks());
        // HIST: kind, token, amount, base, quote, fee, order as they lie; time.
        let mut h = [0u8; HIST_VALUE];
        h[..HIST_TIME].copy_from_slice(&v[12..12 + HIST_TIME]);
        h[HIST_TIME..HIST_TIME + 4].copy_from_slice(&now.to_le_bytes());
        h[HIST_TIME + 4..].copy_from_slice(&blockNum.to_le_bytes());
        let (k, len) = hist_key(account, market, Some(seq));
        db.put_raw(&k[..len], &h);
        // ALL: the same entry with its market, under the account alone.
        let mut a = [0u8; ALL_VALUE];
        a[..4].copy_from_slice(&v[8..12]);
        a[4..].copy_from_slice(&h);
        let (k, len) = all_key(account, Some(seq));
        db.put_raw(&k[..len], &a);
        if v.len() > ACTIVITY_SIZE {
            // TRADES: side, base, quote, fee, poolBase, legs; time.
            let mut t = [0u8; TRADES_VALUE];
            t[0] = v[57];
            t[1..25].copy_from_slice(&v[25..49]);
            t[25..37].copy_from_slice(&v[58..70]);
            t[TRADES_TIME..TRADES_TIME + 4].copy_from_slice(&now.to_le_bytes());
            t[TRADES_TIME + 4..].copy_from_slice(&blockNum.to_le_bytes());
            let (k, len) = trades_key(market, Some(seq));
            db.put_raw(&k[..len], &t);
            // CANDLES: the trade's (quote, base) into each interval's
            // candle of this block's time.
            let (base, quote) = (u64::from_le_bytes(v[25..33].try_into().unwrap()), u64::from_le_bytes(v[33..41].try_into().unwrap()));
            let mut key = Key { bytes: [0u8; 32], len: 5 };
            key.bytes[..5].copy_from_slice(&newest_key(market));
            let mut newest = [0u8; NEWEST_VALUE];
            let known = db.get(&key, &mut newest);
            for (i, interval) in INTERVALS.iter().enumerate() {
                let part = &mut newest[i * NEWEST_PART..(i + 1) * NEWEST_PART];
                let start = now - now % interval;
                if known && part[0..4] == start.to_le_bytes() {
                    candle_fold(&mut part[4..], quote, base);
                } else {
                    part[0..4].copy_from_slice(&start.to_le_bytes());
                    candle_of(&mut part[4..], quote, base);
                }
                let (k, len) = candle_key(market, i as u8, Some(start));
                db.put_raw(&k[..len], &part[4..]);
            }
            db.put_raw(key.as_slice(), &newest);
        }
    }
}
