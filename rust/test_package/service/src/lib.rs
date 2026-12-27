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
// and so are the handles of the service's own range, which are kept for the
// whole transaction (gofractally/psibase#3345).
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

// gofractally/psibase#2366: a table opened again within one action is not
// asked of the db service again.
#[psibase::test_case(packages("TestPackage"))]
fn a_table_opened_many_times(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use psibase::Push;
    let result = Wrapper::push(&chain).reopen(50, 100);
    assert_eq!(result.get()?, (100..150).collect::<Vec<u32>>());
    // 100 opens of one (db, prefix, mode)
    assert_eq!(tx_db_opens(&result.trace), 1);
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
    assert_eq!(tx_db_opens(&result.trace), 1);
    Ok(())
}

// Two actions of one transaction run in the same instance, one dispatch
// after the other: the second finds the handle of the service's own range
// kept (gofractally/psibase#3345), and the db service is asked once.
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
    assert_eq!(tx_db_opens(&trace), 1);
    assert_eq!(
        Wrapper::push(&chain).backward(300, true, 309).get()?,
        (300..310).rev().collect::<Vec<u32>>()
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
