#[psibase::service_tables]
pub mod tables {
    #[table(name = "NumberTable", index = 0)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Number {
        #[primary_key]
        pub n: u32,
    }

    /// Rows that belong to an owner: what a query confines to one owner
    /// with a sub-index (gofractally/psibase#2403).
    #[table(name = "OwnedTable", index = 1)]
    #[derive(
        Default,
        Debug,
        Clone,
        async_graphql::SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Owned {
        pub owner: u32,
        pub item: u32,
    }
    impl Owned {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.owner, self.item)
        }
    }
}

// Recursive, so that an action can call the service it runs in: the handles
// kept for a dispatch are shared with a nested one (gofractally/psibase#2366),
// and so are the two handles the instance starts with
// (gofractally/psibase#3406).
#[psibase::service(tables = "tables", recursive = true)]
#[allow(non_snake_case)]
mod service {
    use crate::tables::{Number, NumberTable, Owned, OwnedTable};
    use psibase::{DbId, KvHandle, KvMode, ServiceWrapper, Table};
    use std::ops::Bound;

    #[action]
    fn foo(value: i32) -> i32 {
        value
    }
    #[action]
    fn init() {}

    #[action]
    fn put(numbers: Vec<u32>) {
        let table = NumberTable::new();
        for n in numbers {
            table.put(&Number { n }).unwrap();
        }
    }

    #[action]
    fn put_owned(rows: Vec<(u32, u32)>) {
        let table = OwnedTable::new();
        for (owner, item) in rows {
            table.put(&Owned { owner, item }).unwrap();
        }
    }

    /// Opens the table once for every row written and once for every row
    /// read. Returns the rows read: `base`, `base + 1`, ...
    #[action]
    fn reopen(count: u32, base: u32) -> Vec<u32> {
        for i in 0..count {
            NumberTable::new().put(&Number { n: base + i }).unwrap();
        }
        (0..count)
            .filter_map(|i| NumberTable::new().get_index_pk().get(&(base + i)))
            .map(|r| r.n)
            .collect()
    }

    fn scratch(i: u32) -> KvHandle {
        let prefix = psibase::psio::to_key(&(psibase::get_service(), 1000u16, i));
        KvHandle::new(DbId::Service, &prefix, KvMode::ReadWrite)
    }

    /// Opens `count` different prefixes, more than are kept, writes one
    /// row under each, then opens each again and reads its row. The first
    /// `held` handles stay open throughout. Returns the sum of what was
    /// read: `count * (count - 1) / 2` when every handle reached its own
    /// prefix.
    #[action]
    fn prefixes(count: u32, held: u32) -> u64 {
        let live: Vec<KvHandle> = (0..held.min(count)).map(scratch).collect();
        for i in 0..count {
            psibase::kv_put(&scratch(i), &0u8, &i);
        }
        for (i, handle) in live.iter().enumerate() {
            psibase::kv_put(handle, &1u8, &(i as u32));
        }
        let mut sum = 0u64;
        for i in 0..count {
            let handle = scratch(i);
            let value: u32 = psibase::kv_get(&handle, &0u8).unwrap().unwrap();
            if i < held {
                let twin: u32 = psibase::kv_get(&handle, &1u8).unwrap().unwrap();
                if twin != value {
                    psibase::abort_message("a held handle wrote to another prefix");
                }
            }
            sum += value as u64;
        }
        sum
    }

    /// Writes a row, has the service call itself to write and read more
    /// through the same table, then reads everything back through handles
    /// opened before and after the nested call.
    #[action]
    fn nested(count: u32, base: u32) -> Vec<u32> {
        let before = NumberTable::new();
        before.put(&Number { n: base }).unwrap();
        let inner = Wrapper::call().reopen(count, base + 1);
        let mut out = Vec::new();
        out.extend(before.get_index_pk().get(&base).map(|r| r.n));
        for n in inner {
            out.extend(NumberTable::new().get_index_pk().get(&n).map(|r| r.n));
        }
        out
    }

    /// Opens this service's own range of the service database in each of
    /// the three modes: a row written in each of the two tables and one
    /// under a prefix that is no table (opened for both), a second row
    /// under that prefix through a handle that only writes, and the
    /// tables' rows read back through tables opened for reading only. Six
    /// opens, of three prefixes. Returns what was read: `n` twice.
    #[action]
    fn several(n: u32) -> Vec<u32> {
        NumberTable::new().put(&Number { n }).unwrap();
        OwnedTable::new().put(&Owned { owner: n, item: n }).unwrap();
        psibase::kv_put(&scratch(n), &0u8, &n);
        let prefix = psibase::psio::to_key(&(psibase::get_service(), 1000u16, n));
        let only_writes = KvHandle::new(DbId::Service, &prefix, KvMode::Write);
        psibase::kv_put(&only_writes, &1u8, &n);
        let mut out = Vec::new();
        out.extend(NumberTable::read().get_index_pk().get(&n).map(|r| r.n));
        out.extend(
            OwnedTable::read()
                .get_index_pk()
                .get(&(n, n))
                .map(|r| r.item),
        );
        out
    }

    /// After [several]: opens `prefix` of the service database for
    /// reading, whoever's it is, and reads the row at `key`.
    #[action]
    fn read_at(n: u32, prefix: Vec<u8>, key: Vec<u8>) -> Option<Vec<u8>> {
        several(n);
        let handle = KvHandle::new(DbId::Service, &prefix, KvMode::Read);
        psibase::kv_get_bytes(&handle, &key)
    }

    /// After [several]: opens `prefix` of the service database for reading
    /// and writing, whoever's it is, and writes `value` at `key`.
    #[action]
    fn write_at(n: u32, prefix: Vec<u8>, key: Vec<u8>, value: Vec<u8>) {
        several(n);
        let handle = KvHandle::new(DbId::Service, &prefix, KvMode::ReadWrite);
        psibase::kv_put_bytes(&handle, &key, &value);
    }

    /// Writes two rows under each of `count` prefixes of the write-only
    /// database, which is not the service database: each prefix is opened
    /// for its first row, then each again for its second. Meanwhile `held`
    /// handles of this service's own range of the service database stay
    /// open, in the three modes in turn.
    #[action]
    fn logs(count: u32, held: u32) {
        let live: Vec<KvHandle> = (0..held)
            .map(|i| {
                let prefix = psibase::psio::to_key(&(psibase::get_service(), 1000u16, i));
                let mode = match i % 3 {
                    0 => KvMode::Read,
                    1 => KvMode::Write,
                    _ => KvMode::ReadWrite,
                };
                KvHandle::new(DbId::Service, &prefix, mode)
            })
            .collect();
        for round in 0..2u8 {
            for i in 0..count {
                let prefix = psibase::psio::to_key(&(psibase::get_service(), 2000u16, i));
                let log = KvHandle::new(DbId::WriteOnly, &prefix, KvMode::Write);
                psibase::kv_put(&log, &round, &i);
            }
        }
        drop(live);
    }

    /// The row `n` of the table, through a table that is opened for
    /// reading and writing and only reads.
    #[action]
    fn read_through_writer(n: u32) -> Option<u32> {
        NumberTable::new().get_index_pk().get(&n).map(|r| r.n)
    }

    /// Writes the row `n` and reads it back through tables opened where no
    /// dispatch is running, as the library counts it: there it keeps
    /// nothing the db service grants and asks for every open it does not
    /// answer itself. The service macro runs every action inside a
    /// dispatch, so this one leaves the dispatch it is in and enters it
    /// again.
    #[action]
    fn outside(n: u32) -> Option<u32> {
        // SAFETY: a service runs on one thread, and the two calls pair.
        unsafe { psibase_service::kv_open_dispatch_leave() };
        NumberTable::new().put(&Number { n }).unwrap();
        let read = NumberTable::read().get_index_pk().get(&n).map(|r| r.n);
        unsafe { psibase_service::kv_open_dispatch_enter() };
        read
    }

    /// [several], then an abort with `text`.
    #[action]
    fn fail_after(n: u32, text: String) {
        several(n);
        psibase::abort_message(&text)
    }

    /// [several], then a call of this service that aborts: the nested
    /// dispatch ends in the abort while this one waits on it.
    #[action]
    fn nested_fail(n: u32, text: String) {
        several(n);
        Wrapper::call().fail_after(n + 1, text);
    }

    fn bounds(lo: u32, lo_included: bool, hi: u32) -> (Bound<u32>, Bound<u32>) {
        let lo = if lo_included {
            Bound::Included(lo)
        } else {
            Bound::Excluded(lo)
        };
        (lo, Bound::Included(hi))
    }

    /// The rows of a range, read from the back.
    #[action]
    fn backward(lo: u32, lo_included: bool, hi: u32) -> Vec<u32> {
        NumberTable::read()
            .get_index_pk()
            .range(bounds(lo, lo_included, hi))
            .rev()
            .map(|r| r.n)
            .collect()
    }

    /// The rows of a range, read one from the front, one from the back, in turn.
    #[action]
    fn inward(lo: u32, lo_included: bool, hi: u32) -> Vec<u32> {
        let table = NumberTable::read();
        let index = table.get_index_pk();
        let mut it = index.range(bounds(lo, lo_included, hi));
        let mut out = Vec::new();
        loop {
            match it.next() {
                Some(r) => out.push(r.n),
                None => break,
            }
            match it.next_back() {
                Some(r) => out.push(r.n),
                None => break,
            }
        }
        out
    }
}

#[psibase::test_case(packages("TestPackage"))]
fn test_foo(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    assert_eq!(Wrapper::push(&chain).foo(42).get()?, 42);
    Ok(())
}

// gofractally/psibase#2358: a row at the included start of a range was not
// returned when the range was read from the back.
#[psibase::test_case(packages("TestPackage"))]
fn a_range_read_from_the_back(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    Wrapper::push(&chain).put(vec![1, 3, 5, 7, 9]).get()?;
    let back = |lo, inc, hi| Wrapper::push(&chain).backward(lo, inc, hi).get().unwrap();
    let inward = |lo, inc, hi| Wrapper::push(&chain).inward(lo, inc, hi).get().unwrap();

    assert_eq!(back(3, true, 7), [7, 5, 3]);
    assert_eq!(back(3, true, 3), [3]);
    assert_eq!(back(3, false, 7), [7, 5]);
    assert_eq!(back(3, false, 3), [] as [u32; 0]);
    assert_eq!(back(2, true, 8), [7, 5, 3]);
    assert_eq!(back(4, true, 4), [] as [u32; 0]);
    assert_eq!(back(0, true, 1), [1]);

    assert_eq!(inward(1, true, 9), [1, 9, 3, 7, 5]);
    assert_eq!(inward(3, true, 7), [3, 7, 5]);
    assert_eq!(inward(3, true, 5), [3, 5]);
    assert_eq!(inward(3, true, 3), [3]);
    assert_eq!(inward(3, false, 7), [5, 7]);
    Ok(())
}

/// The calls `sender` made to the `open` action of the db service, anywhere
/// below `trace`.
#[cfg(test)]
fn db_opens(trace: &psibase::ActionTrace, sender: psibase::AccountNumber) -> usize {
    let own = trace.action.service == psibase::services::db::SERVICE
        && trace.action.sender == sender
        && trace.action.method == psibase::MethodNumber::from("open");
    let below: usize = trace
        .inner_traces
        .iter()
        .map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(a) => db_opens(a, sender),
            _ => 0,
        })
        .sum();
    below + own as usize
}

#[cfg(test)]
fn tx_db_opens(trace: &psibase::TransactionTrace) -> usize {
    trace
        .action_traces
        .iter()
        .map(|a| db_opens(a, <Wrapper as psibase::ServiceWrapper>::SERVICE))
        .sum()
}

// gofractally/psibase#3406: a service's own table is not asked of the db
// service, however often it is opened. Every open of it is answered from
// the handle of its own rows that the instance starts with.
#[psibase::test_case(packages("TestPackage"))]
fn a_table_opened_many_times(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    let result = Wrapper::push(&chain).reopen(50, 100);
    assert_eq!(result.get()?, (100..150).collect::<Vec<u32>>());
    // 100 opens of one (db, prefix, mode)
    assert_eq!(tx_db_opens(&result.trace), 0);
    // What was written is there for a later transaction
    assert_eq!(
        Wrapper::push(&chain).backward(100, true, 149).get()?,
        (100..150).rev().collect::<Vec<u32>>()
    );
    Ok(())
}

// More prefixes than are kept, part of them held open: every handle still
// reaches its own prefix.
#[psibase::test_case(packages("TestPackage"))]
fn more_prefixes_than_are_kept(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    assert_eq!(Wrapper::push(&chain).prefixes(40, 20).get()?, 40 * 39 / 2);
    assert_eq!(Wrapper::push(&chain).prefixes(40, 0).get()?, 40 * 39 / 2);
    Ok(())
}

// The service calls itself: the nested dispatch runs in the same instance
// and returns before the outer one, which goes on using its handles.
#[psibase::test_case(packages("TestPackage"))]
fn a_table_opened_in_a_nested_call(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    let result = Wrapper::push(&chain).nested(10, 200);
    assert_eq!(result.get()?, (200..=210).collect::<Vec<u32>>());
    assert_eq!(tx_db_opens(&result.trace), 0);
    Ok(())
}

// Two actions of one transaction run in the same instance, one dispatch
// after the other: each opens the table from the handle the instance
// starts with, and the db service is not asked.
#[psibase::test_case(packages("TestPackage"))]
fn a_table_opened_by_two_actions_of_a_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::{Push, ServiceWrapper};
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions: vec![
            Wrapper::pack().reopen(5, 300),
            Wrapper::pack().reopen(5, 305),
        ],
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain
        .push(&psibase::SignedTransaction {
            transaction: psibase::psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
        .ok()?;
    chain.start_block();
    assert_eq!(tx_db_opens(&trace), 0);
    assert_eq!(
        Wrapper::push(&chain).backward(300, true, 309).get()?,
        (300..310).rev().collect::<Vec<u32>>()
    );
    Ok(())
}

/// A transaction of these actions, pushed: its trace.
#[cfg(test)]
fn pushed(chain: &psibase::Chain, actions: Vec<psibase::Action>) -> psibase::TransactionTrace {
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&psibase::SignedTransaction {
        transaction: psibase::psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    chain.start_block();
    trace
}

// gofractally/psibase#3406: the tables of a service cost no call to the db
// service, in whichever of the three modes they are opened: however many
// prefixes, however many actions, and a call of the service by itself.
#[psibase::test_case(packages("TestPackage"))]
fn the_tables_of_a_service_cost_no_call_to_db(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::{Push, ServiceWrapper};
    let trace = pushed(
        &chain,
        vec![
            Wrapper::pack().several(400),
            Wrapper::pack().several(401),
            Wrapper::pack().nested(3, 402),
        ],
    )
    .ok()?;
    // Opened for reading, for writing and for both
    assert_eq!(tx_db_opens(&trace), 0);

    // The next transaction runs in an instance of its own, which starts
    // with the two handles as the first did.
    let next = pushed(
        &chain,
        vec![Wrapper::pack().several(410), Wrapper::pack().several(411)],
    )
    .ok()?;
    assert_eq!(tx_db_opens(&next), 0);

    assert_eq!(
        Wrapper::push(&chain).backward(400, true, 499).get()?,
        [411, 410, 405, 404, 403, 402, 401, 400]
    );
    Ok(())
}

/// The row [several] wrote under its prefix that is no table: the prefix,
/// the key under it, and the value.
#[cfg(test)]
fn scratch_row(n: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        psibase::psio::to_key(&(Wrapper::SERVICE, 1000u16, n)),
        psibase::psio::to_key(&0u8),
        psibase::psio::to_pssz(&n),
    )
}

// A prefix that is not under the service's own account. To read under the
// 7 bytes it shares with the accounts beside it, the service is answered
// from the second handle the instance starts with, which only reads: no
// call to the db service. Every other open is asked of the db service as
// before, which refuses in its own words what it refused before.
#[psibase::test_case(packages("TestPackage"))]
fn a_prefix_outside_the_services_own_rows(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    let (own, key, value) = scratch_row(500);

    // The 7 bytes this account shares with the accounts beside it, read:
    // its own row is found under them.
    let mut rest = own[7..].to_vec();
    rest.extend_from_slice(&key);
    let shared = Wrapper::push(&chain).read_at(500, own[..7].to_vec(), rest.clone());
    assert_eq!(shared.get()?, Some(value.clone()));
    assert_eq!(tx_db_opens(&shared.trace), 0);

    // The account beside it (the same but for the last bit): read by the
    // same handle, and nothing is there. The handle of its own rows would
    // have found its own row at this key.
    let beside = psibase::AccountNumber::new(Wrapper::SERVICE.value ^ 1);
    let theirs = psibase::psio::to_key(&(beside, 1000u16, 500u32));
    let read = Wrapper::push(&chain).read_at(500, theirs.clone(), key.clone());
    assert_eq!(read.get()?, None);
    assert_eq!(tx_db_opens(&read.trace), 0);

    // Written, neither is the service's: asked of the db service, which
    // refuses both
    let no_write = format!(
        "{} cannot write to another service's prefix",
        Wrapper::SERVICE
    );
    Wrapper::push(&chain)
        .write_at(500, theirs, key.clone(), b"other".to_vec())
        .match_error(&no_write)?;
    Wrapper::push(&chain)
        .write_at(500, own[..7].to_vec(), rest, b"other".to_vec())
        .match_error(&no_write)?;
    // (its own row is what it was)
    assert_eq!(
        Wrapper::push(&chain).read_at(500, own, key).get()?,
        Some(value)
    );

    // An account that shares nothing with it: not read either
    let other = psibase::psio::to_key(&(psibase::services::transact::SERVICE, 0u16));
    Wrapper::push(&chain)
        .read_at(500, other, Vec::new())
        .match_error(&format!(
            "{} cannot read from another service's prefix",
            Wrapper::SERVICE
        ))?;
    Ok(())
}

// More prefixes than are kept that neither starting handle answers (of the
// write-only database here): each is asked of the db service and takes the
// place of the oldest kept, as before. With 45 handles of its own rows
// held, in the three modes, the service stays within the 64 handles the
// node allows (the two it starts with are of the 64), and every handle
// reaches its own prefix.
#[psibase::test_case(packages("TestPackage"))]
fn more_prefixes_than_are_kept_of_another_database(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::{Push, ServiceWrapper};
    let result = Wrapper::push(&chain).logs(40, 45);
    result.get()?;
    // Each of the 40 twice, since its place was taken before it was
    // opened again; none for the 45 of its own rows
    assert_eq!(tx_db_opens(&result.trace), 2 * 40);
    for i in 0..40u32 {
        for round in 0..2u8 {
            let key = psibase::psio::to_key(&(Wrapper::SERVICE, 2000u16, i, round));
            assert_eq!(
                chain.kv_get_bytes(psibase::DbId::WriteOnly, &key),
                Some(psibase::psio::to_pssz(&i)),
                "prefix {i}, row {round}"
            );
        }
    }

    // AS BEFORE, WHAT IS KEPT OF ANOTHER DATABASE IS CLOSED WHERE THE
    // ACTION ENDS: the second action asks for its ten prefixes again (each
    // once: ten are kept while an action runs).
    let trace = pushed(
        &chain,
        vec![Wrapper::pack().logs(10, 3), Wrapper::pack().logs(10, 3)],
    )
    .ok()?;
    assert_eq!(tx_db_opens(&trace), 10 + 10);
    Ok(())
}

// An action that aborts fails its transaction, whether it is the action
// itself or a call of the service by itself that it waits on. Nothing of
// it is left, and the transaction after it opens its tables as a first one
// does.
#[psibase::test_case(packages("TestPackage"))]
fn the_transaction_after_one_that_aborted(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::{Push, ServiceWrapper};
    pushed(
        &chain,
        vec![
            Wrapper::pack().several(600),
            Wrapper::pack().fail_after(601, "as asked".to_string()),
        ],
    )
    .match_error("as asked")?;
    pushed(
        &chain,
        vec![
            Wrapper::pack().several(602),
            Wrapper::pack().nested_fail(603, "from within".to_string()),
        ],
    )
    .match_error("from within")?;
    assert_eq!(
        Wrapper::push(&chain).backward(600, true, 699).get()?,
        [] as [u32; 0]
    );

    let next = pushed(&chain, vec![Wrapper::pack().several(610)]).ok()?;
    assert_eq!(tx_db_opens(&next), 0);
    assert_eq!(Wrapper::push(&chain).backward(600, true, 699).get()?, [610]);
    Ok(())
}

// Where nothing may be written (the run mode of a query), a table is read
// whatever it was opened for: the open is answered from the handle the
// instance starts with, and the node asks the run mode where a handle is
// used, not where one is derived (gofractally/psibase#3406). A write is
// refused there, in the node's words, as before.
#[psibase::test_case(packages("TestPackage"))]
fn a_table_is_read_where_nothing_may_be_written(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::{Push, ServiceWrapper};
    Wrapper::push(&chain).put(vec![700, 701]).get()?;
    chain.finish_block();

    let read = chain.run_action(
        psibase::RunMode::RPC,
        true,
        Wrapper::pack().backward(700, true, 799),
    );
    assert_eq!(read.error_text(), None);
    let rows: Vec<u32> = psibase::psio::from_pssz(&read.action_traces[0].raw_retval).unwrap();
    assert_eq!(rows, [701, 700]);

    // Opened for reading and writing, and only read. (Asked of the db
    // service, this open was refused in the words of the write below.)
    let through_writer = chain.run_action(
        psibase::RunMode::RPC,
        true,
        Wrapper::pack().read_through_writer(700),
    );
    assert_eq!(through_writer.error_text(), None);
    let row: Option<u32> =
        psibase::psio::from_pssz(&through_writer.action_traces[0].raw_retval).unwrap();
    assert_eq!(row, Some(700));

    let written = chain.run_action(psibase::RunMode::RPC, true, Wrapper::pack().put(vec![702]));
    written.match_error("database cannot be written in subjective context")?;
    Ok(())
}

// A table opened where no dispatch is running is answered from the same
// handle: no call to the db service there either, where the library keeps
// nothing and asked for every open (gofractally/psibase#3406).
#[psibase::test_case(packages("TestPackage"))]
fn a_table_opened_outside_a_dispatch_costs_no_call(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::Push;
    let result = Wrapper::push(&chain).outside(800);
    assert_eq!(result.get()?, Some(800));
    assert_eq!(tx_db_opens(&result.trace), 0);
    assert_eq!(Wrapper::push(&chain).backward(800, true, 899).get()?, [800]);
    Ok(())
}

/// `tpack+1`, this package's query service, as a test calls it: the one
/// action that serves its requests.
#[cfg(test)]
mod queries {
    #[psibase::service(name = "tpack+1", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod service {
        #[action]
        fn serveSys(request: psibase::HttpRequest) -> Option<psibase::HttpReply> {
            unimplemented!()
        }
    }
}

/// Every call to the db service anywhere below `trace`, whoever made it.
#[cfg(test)]
fn db_calls(trace: &psibase::ActionTrace) -> usize {
    let below: usize = trace
        .inner_traces
        .iter()
        .map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(a) => db_calls(a),
            _ => 0,
        })
        .sum();
    below + (trace.action.service == psibase::services::db::SERVICE) as usize
}

// gofractally/psibase#3406: the query service runs on the account beside
// this one (`tpack+1`) and reads this service's table. That open is under
// the 7 bytes the two accounts share, so it is answered from the read-only
// handle the query service's instance starts with: asked as a query, with
// its trace, the answer is the query's and nothing below calls the db
// service.
#[psibase::test_case(packages("TestPackage"))]
fn the_query_service_reads_the_table_of_the_account_beside_it_without_a_call(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::ServiceWrapper;
    owned_rows(&chain)?;
    let asked = "{ owned(owner: 2) { edges { node { owner item } } } }";
    let body = psibase::HttpBody::graphql(asked);
    let answered = chain.run_action(
        psibase::RunMode::RPC,
        true,
        queries::Wrapper::pack().serveSys(psibase::HttpRequest {
            host: format!("{}.psibase.io", Wrapper::SERVICE),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: body.contentType,
            headers: Vec::new(),
            body: body.body,
        }),
    );
    assert_eq!(answered.error_text(), None);
    let reply: Option<psibase::HttpReply> =
        psibase::psio::from_pssz(&answered.action_traces[0].raw_retval).unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&reply.unwrap().body).unwrap();
    let rows: Vec<(u64, u64)> = reply["data"]["owned"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|edge| {
            (
                edge["node"]["owner"].as_u64().unwrap(),
                edge["node"]["item"].as_u64().unwrap(),
            )
        })
        .collect();
    // (what the query's own door answers: the tests below)
    assert_eq!(rows, [(2, 20), (2, 21)]);
    assert_eq!(
        answered.action_traces.iter().map(db_calls).sum::<usize>(),
        0
    );
    Ok(())
}

/// Asks the query service for an owner's rows; returns `(owner, item)` of
/// every edge with its cursor, or the error.
#[cfg(test)]
fn owned(chain: &psibase::Chain, args: &str) -> Result<Vec<((u64, u64), String)>, String> {
    let query = format!("{{ owned({args}) {{ edges {{ cursor node {{ owner item }} }} }} }}");
    let reply: serde_json::Value = chain
        .graphql(Wrapper::SERVICE, &query)
        .map_err(|e| e.to_string())?;
    if let Some(error) = reply["errors"][0]["message"].as_str() {
        return Err(error.to_string());
    }
    Ok(reply["data"]["owned"]["edges"]
        .as_array()
        .ok_or_else(|| reply.to_string())?
        .iter()
        .map(|edge| {
            (
                (
                    edge["node"]["owner"].as_u64().unwrap(),
                    edge["node"]["item"].as_u64().unwrap(),
                ),
                edge["cursor"].as_str().unwrap().to_string(),
            )
        })
        .collect())
}

#[cfg(test)]
fn owned_rows(chain: &psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    Wrapper::push(chain)
        .put_owned(vec![(1, 10), (1, 11), (1, 12), (2, 20), (2, 21), (3, 30)])
        .get()?;
    chain.finish_block();
    Ok(())
}

// gofractally/psibase#2403: a query confined to one owner by a sub-index
// answers with that owner's rows only, whatever cursor the client sends.
// A cursor is the client's to make up: one taken from another owner's page
// (or made by hand) must not move the query outside its sub-index.
#[psibase::test_case(packages("TestPackage"))]
fn a_cursor_from_outside_a_sub_index_returns_no_rows_outside_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    owned_rows(&chain)?;
    let rows = |args: &str| {
        owned(&chain, args).map(|edges| edges.into_iter().map(|e| e.0).collect::<Vec<_>>())
    };

    // Each owner's own pages, with the cursors they hand out
    let two = owned(&chain, "owner: 2").unwrap();
    assert_eq!(
        two.iter().map(|e| e.0).collect::<Vec<_>>(),
        [(2, 20), (2, 21)]
    );
    let three = owned(&chain, "owner: 3").unwrap();
    assert_eq!(three.iter().map(|e| e.0).collect::<Vec<_>>(), [(3, 30)]);
    let last_of_2 = &two[1].1;
    let only_of_3 = &three[0].1;

    // Owner 1 asked with cursors that belong to owners 2 and 3
    for args in [
        format!(r#"owner: 1, after: "{last_of_2}""#),
        format!(r#"owner: 1, after: "{}""#, two[0].1),
        format!(r#"owner: 1, first: 5, after: "{}""#, two[0].1),
        format!(r#"owner: 1, last: 5, before: "{only_of_3}""#),
        format!(r#"owner: 1, last: 1, before: "{last_of_2}""#),
        format!(r#"owner: 1, before: "{only_of_3}""#),
        format!(r#"owner: 2, last: 5, before: "{only_of_3}00""#),
        format!(r#"owner: 3, after: "{}""#, two[0].1),
        // The one row of an owner and item, with another owner's cursors
        format!(r#"owner: 1, item: 10, after: "{}""#, two[0].1),
        format!(r#"owner: 1, item: 10, last: 1, before: "{only_of_3}""#),
        format!(r#"owner: 1, item: 99, last: 1, before: "{last_of_2}00""#),
    ] {
        let owner: u64 = args[7..8].parse().unwrap();
        // An answer or a refusal, but no row of another owner
        if let Ok(found) = rows(&args) {
            assert!(
                found.iter().all(|row| row.0 == owner),
                "owned({args}) returned rows outside owner {owner}: {found:?}"
            );
        }
    }
    Ok(())
}

// gofractally/psibase#2403: the last rows of a sub-index are asked for the
// same way whether the sub-index holds many rows or, its prefix being a
// whole key, one. And the cursors of a page read from the back are the
// cursors of the same rows read from the front.
#[psibase::test_case(packages("TestPackage"))]
fn the_last_rows_of_a_whole_key_sub_index_are_answered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    owned_rows(&chain)?;

    let forwards = owned(&chain, "owner: 1").unwrap();
    assert_eq!(
        forwards.iter().map(|e| e.0).collect::<Vec<_>>(),
        [(1, 10), (1, 11), (1, 12)]
    );
    // Read from the back: the same rows under the same cursors
    let backwards = owned(&chain, "owner: 1, last: 2").unwrap();
    assert_eq!(backwards, forwards[1..]);

    // The one row of a whole key
    let one = owned(&chain, "owner: 1, item: 11").unwrap();
    assert_eq!(one.iter().map(|e| e.0).collect::<Vec<_>>(), [(1, 11)]);
    assert_eq!(
        owned(&chain, "owner: 1, item: 11, first: 1"),
        Ok(one.clone())
    );
    assert_eq!(
        owned(&chain, "owner: 1, item: 11, last: 1"),
        Ok(one.clone())
    );
    assert_eq!(owned(&chain, "owner: 1, item: 11, last: 5"), Ok(one));
    assert_eq!(owned(&chain, "owner: 1, item: 99, last: 1"), Ok(vec![]));
    Ok(())
}
