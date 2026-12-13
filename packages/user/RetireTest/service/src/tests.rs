//! The collection of a retired table, on a test chain. The package under
//! test is the release that retired the table (shape 2), so the test first
//! makes the chain as the release before left it: table 1 in the recorded
//! schema, and rows under its prefix.

use psibase::services::packages::Wrapper as Packages;
use psibase::*;
use psibase_retire::packages::Wrapper as Retiring;

const SERVICE: AccountNumber = account!("retiretest");

/// Table 1 leaves the schema while it has `rows` rows (two keys each)
fn retire_table_with_rows(chain: &Chain, rows: u32) -> Result<(), Error> {
    let released = Packages::push(chain).getSchema(SERVICE).get()?.expect("the package recorded a schema");
    let mut before = released.clone();
    let tables = before.database.as_mut().unwrap().get_mut("service").unwrap();
    let mut old = tables[0].clone();
    old.table = 1;
    old.name = Some("OldTable".into());
    tables.push(old);
    Packages::push_from(chain, SERVICE).setSchema(before).get()?;
    crate::Wrapper::push_from(chain, SERVICE).plant(rows).get()?;
    assert!(Retiring::push(chain).retiring(SERVICE).get()?.is_empty());
    Packages::push_from(chain, SERVICE).setSchema(released).get()?;
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn cleanup_collects_a_retired_table(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    // Nothing is retiring: nothing is deleted
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?, 0);

    retire_table_with_rows(&chain, 6)?;
    let listed = Retiring::push(&chain).retiring(SERVICE).get()?;
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].table.db.as_str(), listed[0].table.table, listed[0].hasRows), ("service", 1, Some(true)));
    assert_eq!(listed[0].table.prefix, psio::to_key(&(SERVICE, 1u16)));

    // Anyone collects, a bounded number of keys a call
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?, 5);
    assert_eq!(Retiring::push(&chain).retiring(SERVICE).get()?.len(), 1);
    // The keys of the secondary index are collected too: 12 keys in all
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(100).get()?, 7);
    // The call that saw the table empty told `packages`
    assert!(Retiring::push(&chain).retiring(SERVICE).get()?.is_empty());
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(100).get()?, 0);
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn an_action_collects_one_key_on_its_way(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    retire_table_with_rows(&chain, 2)?;
    // The plain action deletes nothing
    crate::Wrapper::push_from(&chain, alice).touch(1).get()?;
    assert_eq!(Retiring::push(&chain).retiring(SERVICE).get()?[0].hasRows, Some(true));
    // Four keys: four actions with the piggyback, and a fifth that finds
    // nothing to delete and does its own work all the same
    for id in 0..5 {
        crate::Wrapper::push_from(&chain, alice).touchSweep(id).get()?;
        chain.finish_block();
        chain.start_block();
        let rows = Retiring::push(&chain).retiring(SERVICE).get()?[0].hasRows;
        assert_eq!(rows, Some(id < 3), "after {} actions", id + 1);
    }
    // The piggyback does not ask `packages`: anyone clears the entry
    assert_eq!(Retiring::push_from(&chain, alice).retired(SERVICE).get()?, 0);
    assert!(Retiring::push(&chain).retiring(SERVICE).get()?.is_empty());
    Ok(())
}
