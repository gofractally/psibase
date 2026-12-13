//! A table that left the schema, on a test chain: its rows deleted, its
//! number given to another table, and the table brought back. The package
//! under test is the release that dropped the table (shape 2), so the test
//! first makes the chain as the release before left it: table 1 in the
//! recorded schema, and rows under its number.

use psibase::services::packages::Wrapper as Packages;
use psibase::*;

const SERVICE: AccountNumber = account!("retiretest");

struct Schemas {
    /// As the package recorded it: tables 0 and 2
    released: ServiceSchema,
    /// The same with table 1 declared (`Old`)
    with_old: ServiceSchema,
    /// The same with table 1 declared with another row type
    with_other: ServiceSchema,
}

fn schemas(chain: &Chain) -> Result<Schemas, Error> {
    let released = Packages::push(chain)
        .getSchema(SERVICE)
        .get()?
        .expect("the package recorded a schema");
    let with = |from: usize, name: &str| {
        let mut schema = released.clone();
        let tables = schema
            .database
            .as_mut()
            .unwrap()
            .get_mut("service")
            .unwrap();
        let mut table = tables[from].clone();
        table.table = 1;
        table.name = Some(name.into());
        tables.push(table);
        schema
    };
    Ok(Schemas {
        with_old: with(0, "OldTable"),
        with_other: with(1, "OtherTable"),
        released,
    })
}

/// Table 1 leaves the schema while it has `rows` rows (two keys each)
fn drop_table_with_rows(chain: &Chain, rows: u32) -> Result<Schemas, Error> {
    let all = schemas(chain)?;
    // A number never declared, with nothing stored
    Packages::push_from(chain, SERVICE)
        .setSchema(all.with_old.clone())
        .get()?;
    crate::Wrapper::push_from(chain, SERVICE)
        .plant(rows)
        .get()?;
    // Left out while it has rows: accepted
    Packages::push_from(chain, SERVICE)
        .setSchema(all.released.clone())
        .get()?;
    Ok(all)
}

fn set(chain: &Chain, schema: &ServiceSchema) -> Result<(), Error> {
    chain.finish_block();
    chain.start_block();
    Packages::push_from(chain, SERVICE)
        .setSchema(schema.clone())
        .get()
}

fn refused(result: Result<(), Error>, why: &str) {
    let error = format!("{:#}", result.expect_err("accepted"));
    assert!(error.contains(why), "{error}");
}

#[psibase::test_case(packages("RetireTest"))]
fn the_schema_has_a_gap(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let released = schemas(&chain)?.released;
    let numbers: Vec<u16> = released.database.unwrap()["service"]
        .iter()
        .map(|table| table.table)
        .collect();
    assert_eq!(numbers, [0, 2]);
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn cleanup_empties_a_dropped_table(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    // Nothing is stored: nothing is deleted
    assert_eq!(
        crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?,
        0
    );

    let all = drop_table_with_rows(&chain, 6)?;
    // The number takes no other table over the rows
    refused(
        set(&chain, &all.with_other),
        "Incompatible update for table OldTable",
    );
    refused(
        set(&chain, &all.with_other),
        "table 1 (OldTable) still has rows: delete them first",
    );

    // This service lets anyone delete, a bounded number of keys a call
    assert_eq!(
        crate::Wrapper::push_from(&chain, alice).cleanup(5).get()?,
        5
    );
    refused(
        set(&chain, &all.with_other),
        "table 1 (OldTable) still has rows",
    );
    // The keys of the secondary index are deleted too: 12 keys in all
    assert_eq!(
        crate::Wrapper::push_from(&chain, alice)
            .cleanup(100)
            .get()?,
        7
    );
    chain.finish_block();
    chain.start_block();
    assert_eq!(
        crate::Wrapper::push_from(&chain, alice)
            .cleanup(100)
            .get()?,
        0
    );
    // Nothing is stored under the number: it takes any table, and nobody
    // had to be told
    set(&chain, &all.with_other)?;
    set(&chain, &all.released)?;
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn a_dropped_table_comes_back_over_its_rows(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    let all = drop_table_with_rows(&chain, 2)?;
    // With the declaration it had: accepted, rows and all
    set(&chain, &all.with_old)?;
    refused(
        set(&chain, &all.with_other),
        "Incompatible update for table OldTable",
    );
    // Nothing was deleted on the way: the four keys are still there
    set(&chain, &all.released)?;
    assert_eq!(
        crate::Wrapper::push_from(&chain, alice)
            .cleanup(100)
            .get()?,
        4
    );
    Ok(())
}

#[psibase::test_case(packages("RetireTest"))]
fn an_action_deletes_one_key_on_its_way(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    let all = drop_table_with_rows(&chain, 2)?;
    // The plain action deletes nothing
    crate::Wrapper::push_from(&chain, alice).touch(1).get()?;
    refused(
        set(&chain, &all.with_other),
        "table 1 (OldTable) still has rows",
    );
    // Four keys: four actions, and a fifth that finds nothing to delete
    // and does its own work all the same
    for id in 0..5 {
        if id == 4 {
            // empty after four
            assert_eq!(
                crate::Wrapper::push_from(&chain, alice)
                    .cleanup(100)
                    .get()?,
                0
            );
        }
        crate::Wrapper::push_from(&chain, alice)
            .touchSweep(id)
            .get()?;
        if id < 3 {
            refused(
                set(&chain, &all.with_other),
                "table 1 (OldTable) still has rows",
            );
        }
    }
    set(&chain, &all.with_other)?;
    Ok(())
}
