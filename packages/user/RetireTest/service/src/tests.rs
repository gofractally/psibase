//! Deleting the rows of a table that left the schema, on a test chain. The
//! package under test is the release that dropped the table (shape 2), so
//! the test first makes the chain as the release before left it: table 1
//! in the recorded schema, and rows under its number.

use psibase::services::packages::Wrapper as Packages;
use psibase::*;

const SERVICE: AccountNumber = account!("retiretest");

/// The schema of the release, and the same with table 1 declared
fn schemas(chain: &Chain) -> Result<(ServiceSchema, ServiceSchema), Error> {
    let released = Packages::push(chain).getSchema(SERVICE).get()?.expect("the package recorded a schema");
    let mut with_old = released.clone();
    let tables = with_old.database.as_mut().unwrap().get_mut("service").unwrap();
    let mut old = tables[0].clone();
    old.table = 1;
    old.name = Some("OldTable".into());
    tables.push(old);
    Ok((released, with_old))
}

/// Table 1 leaves the schema while it has `rows` rows (two keys each)
fn drop_table_with_rows(chain: &Chain, rows: u32) -> Result<(), Error> {
    let (released, with_old) = schemas(chain)?;
    // A number the recorded schema does not have, with nothing stored
    Packages::push_from(chain, SERVICE).setSchema(with_old).get()?;
    crate::Wrapper::push_from(chain, SERVICE).plant(rows).get()?;
    // Left out while it has rows: accepted
    Packages::push_from(chain, SERVICE).setSchema(released).get()?;
    Ok(())
}

fn refused(result: Result<(), Error>, why: &str) {
    let error = format!("{:#}", result.expect_err("accepted"));
    assert!(error.contains(why), "{error}");
}

#[psibase::test_case(packages("RetireTest"))]
fn the_schema_has_a_gap(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (released, _) = schemas(&chain)?;
    let numbers: Vec<u16> = released.database.unwrap()["service"].iter().map(|table| table.table).collect();
    assert_eq!(numbers, [0, 2]);
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn cleanup_empties_a_dropped_table(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    // Nothing is stored: nothing is deleted
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?, 0);

    drop_table_with_rows(&chain, 6)?;
    let (released, with_old) = schemas(&chain)?;
    // The number is not declared again over the rows
    let declare = || Packages::push_from(&chain, SERVICE).setSchema(with_old.clone()).get();
    refused(declare(), "Cannot declare table OldTable: table 1 still has rows: delete them first");

    // This service lets anyone delete, a bounded number of keys a call
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?, 5);
    chain.finish_block();
    chain.start_block();
    refused(declare(), "table 1 still has rows");
    // The keys of the secondary index are deleted too: 12 keys in all
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(100).get()?, 7);
    chain.finish_block();
    chain.start_block();
    assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(100).get()?, 0);
    // Nothing is stored under the number: it takes a table again, and
    // nobody had to be told
    chain.finish_block();
    chain.start_block();
    declare()?;
    Packages::push_from(&chain, SERVICE).setSchema(released).get()?;
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn an_action_deletes_one_key_on_its_way(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    drop_table_with_rows(&chain, 2)?;
    let (_, with_old) = schemas(&chain)?;
    let declare = || Packages::push_from(&chain, SERVICE).setSchema(with_old.clone()).get();
    // The plain action deletes nothing
    crate::Wrapper::push_from(&chain, alice).touch(1).get()?;
    refused(declare(), "table 1 still has rows");
    // Four keys: four actions, and a fifth that finds nothing to delete
    // and does its own work all the same
    for id in 0..5 {
        if id == 4 {
            // empty after four
            assert_eq!(crate::Wrapper::push_from(&chain, alice).cleanup(100).get()?, 0);
        }
        crate::Wrapper::push_from(&chain, alice).touchSweep(id).get()?;
        chain.finish_block();
        chain.start_block();
        if id < 3 {
            refused(declare(), "table 1 still has rows");
        }
    }
    declare()?;
    Ok(())
}
