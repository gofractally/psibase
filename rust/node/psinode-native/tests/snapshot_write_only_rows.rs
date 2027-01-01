//! The rows of the write-only database a snapshot holds
//! (gofractally/psibase#3522): the bytes of every chunk the snapshot's own
//! state names in the file store's replicated tier, and no other row of
//! that database.
//!
//! The state is made by hand here, with the file store's own format
//! (`psibase::files_format::stored_chunk`: the keys of a chunk's two rows,
//! its small row, the check of bytes against their hash), in a store as a
//! node has it. What is asked:
//!
//! - what a writer of a snapshot is given: those rows and no others, in
//!   key order, each read and checked; a chunk the state names whose bytes
//!   the node does not have, or has wrong, is an error that names it;
//! - what a loader asks of a row of that database in a file: that it is
//!   the bytes of a chunk the state names there;
//! - how many the state names, and the first of them that has no bytes.

mod common;

use common::Scratch;
use psibase::files_format::{self, stored_chunk};
use psibase::DbId;
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{
    check_named_write_only_row, first_replicated_chunk_without_bytes, named_write_only_rows,
    replicated_chunk_count, NOT_A_CHUNK_ROW, NOT_A_NAMED_CHUNK,
};
use psinode_storage::{DatabaseConfig, OpenMode};

const IPFS: u64 = psibase::services::ipfs::SERVICE.value;

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn id(bytes: &[u8]) -> String {
    files_format::Cid::raw(files_format::sha256(bytes)).to_string()
}

/// The small row of a chunk, as the store's format writes it.
fn small_row(bytes: &[u8], size: u32, refs: u32, tier: u8) -> (Vec<u8>, Vec<u8>) {
    let hash = files_format::sha256(bytes);
    (
        stored_chunk::row_key(IPFS, &hash),
        psio::to_pssz(&stored_chunk::Row {
            hash,
            size,
            refs,
            tier,
        }),
    )
}

/// A chunk as the store keeps it: its small row, and its bytes in the
/// database of its tier.
fn keep(database: &Database, bytes: &[u8], refs: u32, tier: u8) {
    let (key, row) = small_row(bytes, bytes.len() as u32, refs, tier);
    database.kv_put_raw(DbId::Service, &key, &row).unwrap();
    let db = if tier == files_format::REPLICATED {
        DbId::WriteOnly
    } else {
        DbId::Service
    };
    database.kv_put_raw(db, &data_key(bytes), bytes).unwrap();
}

fn data_key(bytes: &[u8]) -> Vec<u8> {
    stored_chunk::data_key(IPFS, &files_format::sha256(bytes))
}

/// What a writer is given: (key, value) of each row, in the order given.
fn listed(database: &Database) -> Result<Vec<(Vec<u8>, Vec<u8>)>, String> {
    let mut rows = Vec::new();
    named_write_only_rows(database, &mut |key, value| {
        rows.push((key.to_vec(), value.to_vec()));
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(rows)
}

fn refused(database: &Database, key: &[u8], value: &[u8]) -> String {
    check_named_write_only_row(database, key, value)
        .expect_err("the row is refused")
        .to_string()
}

#[test]
fn a_snapshot_holds_of_the_write_only_database_the_bytes_of_the_replicated_chunks_its_state_names_and_no_other_row(
) {
    let scratch = Scratch::new("write-only-rows");
    let shared = SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 28),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let _session = database.start_write(writer.clone()).unwrap();

    // A state with nothing of the file store names no row.
    assert_eq!(listed(&database).unwrap(), vec![]);
    assert_eq!(replicated_chunk_count(&database).unwrap(), 0);
    assert_eq!(
        first_replicated_chunk_without_bytes(&database).unwrap(),
        None
    );

    // THE STATE. Four chunks of the store: one a transaction can read, and
    // three replicated ones, of which one is held by nothing any more (its
    // count is 0: it waits to be released, and until it is, every node
    // has its row).
    let objective = b"bytes a transaction can read".to_vec();
    let page = files_format::pattern(70_000);
    let plugin = b"a client plugin".to_vec();
    let let_go = b"held by nothing, not yet released".to_vec();
    keep(&database, &objective, 1, files_format::OBJECTIVE);
    keep(&database, &page, 1, files_format::REPLICATED);
    keep(&database, &plugin, 3, files_format::REPLICATED);
    keep(&database, &let_go, 0, files_format::REPLICATED);
    // Rows of the store beside its table of chunks (the table before it
    // and the one after it), and a row of another service at the same
    // table number.
    let mut settings = psio::to_key(&(IPFS, 0u16));
    settings.push(0);
    database
        .kv_put_raw(DbId::Service, &settings, &[9; 8])
        .unwrap();
    let mut node = psio::to_key(&(IPFS, 2u16));
    node.push(0);
    node.extend_from_slice(&[0; 32]);
    database.kv_put_raw(DbId::Service, &node, &[7; 50]).unwrap();
    let other: u64 = IPFS + 1;
    database
        .kv_put_raw(
            DbId::Service,
            &stored_chunk::row_key(other, &files_format::sha256(&page)),
            &small_row(&page, page.len() as u32, 1, files_format::REPLICATED).1,
        )
        .unwrap();
    // Rows of the write-only database that are not the store's chunks: a
    // node's own (its history index), and a row of another service at the
    // key a chunk's bytes would have under it, whose value is the bytes of
    // a chunk the state names.
    database
        .kv_put_raw(DbId::WriteOnly, &[0, 1, 2, 3], b"a node's own row")
        .unwrap();
    let others_key = stored_chunk::data_key(other, &files_format::sha256(&page));
    database
        .kv_put_raw(DbId::WriteOnly, &others_key, &page)
        .unwrap();

    // WHAT A WRITER IS GIVEN: the three replicated chunks' rows, in key
    // order, whatever their counts, and nothing else.
    let mut expected: Vec<(Vec<u8>, Vec<u8>)> = [&page, &plugin, &let_go]
        .into_iter()
        .map(|bytes| (data_key(bytes), bytes.clone()))
        .collect();
    expected.sort();
    assert_eq!(listed(&database).unwrap(), expected);
    assert_eq!(replicated_chunk_count(&database).unwrap(), 3);
    assert_eq!(
        first_replicated_chunk_without_bytes(&database).unwrap(),
        None
    );

    // WHAT A LOADER ASKS OF A ROW: each of those passes;
    for (key, value) in &expected {
        check_named_write_only_row(&database, key, value).unwrap();
    }
    // a row that is not the bytes of a chunk the state names in that tier
    // is refused, with its key:
    let never = b"never stored".to_vec();
    let short = data_key(&page)[..41].to_vec();
    let long = [&data_key(&page)[..], &[0]].concat();
    let mut links = psio::to_key(&(IPFS, 101u16));
    links.extend_from_slice(&files_format::sha256(&page));
    for (what, key, value) in [
        ("a row of another service", &others_key, &page),
        (
            "a node's own row",
            &vec![0, 1, 2, 3],
            &b"a node's own row".to_vec(),
        ),
        (
            "the bytes of a chunk a transaction can read",
            &data_key(&objective),
            &objective,
        ),
        (
            "the bytes of a chunk the state does not name",
            &data_key(&never),
            &never,
        ),
        ("a key one byte short", &short, &page),
        ("a key one byte longer", &long, &page),
        ("a key under another number of the store", &links, &page),
        (
            "the small row of a chunk",
            &stored_chunk::row_key(IPFS, &files_format::sha256(&page)),
            &page,
        ),
    ] {
        assert_eq!(
            refused(&database, key, value),
            format!("{NOT_A_NAMED_CHUNK}{}", hex_upper(key)),
            "{what}"
        );
    }
    // and bytes that are not the chunk's are refused, with the chunk's id
    // and the store's words for it: a byte changed, a byte more, a byte less.
    let mut changed = page.clone();
    changed[69_999] ^= 1;
    for (what, value) in [
        ("a byte changed", changed.clone()),
        ("a byte more", [&page[..], &[0]].concat()),
        ("a byte less", page[..69_999].to_vec()),
    ] {
        let said = refused(&database, &data_key(&page), &value);
        assert!(
            said.starts_with(&format!(
                "the snapshot's bytes for chunk {} are not that chunk's: ",
                id(&page)
            )),
            "{what}: {said}"
        );
    }
    assert!(
        refused(&database, &data_key(&page), &changed).ends_with(stored_chunk::WRONG_HASH),
        "{}",
        refused(&database, &data_key(&page), &changed)
    );

    // A NODE THAT DOES NOT HAVE THE BYTES of a chunk the state names: no
    // list; the error names the chunk. It is the first without bytes.
    database
        .kv_remove_raw(DbId::WriteOnly, &data_key(&plugin))
        .unwrap();
    let said = listed(&database).unwrap_err();
    assert!(
        said.contains(&id(&plugin)) && said.contains("does not have its bytes"),
        "{said}"
    );
    assert_eq!(
        first_replicated_chunk_without_bytes(&database).unwrap(),
        Some(files_format::sha256(&plugin)).map(Into::into)
    );
    assert_eq!(replicated_chunk_count(&database).unwrap(), 3);
    // The same of the chunk whose count is 0.
    database
        .kv_put_raw(DbId::WriteOnly, &data_key(&plugin), &plugin)
        .unwrap();
    database
        .kv_remove_raw(DbId::WriteOnly, &data_key(&let_go))
        .unwrap();
    let said = listed(&database).unwrap_err();
    assert!(said.contains(&id(&let_go)), "{said}");
    database
        .kv_put_raw(DbId::WriteOnly, &data_key(&let_go), &let_go)
        .unwrap();
    assert_eq!(listed(&database).unwrap(), expected);

    // A NODE WHOSE BYTES ARE WRONG: no list; the error names the chunk.
    database
        .kv_put_raw(DbId::WriteOnly, &data_key(&page), &changed)
        .unwrap();
    let said = listed(&database).unwrap_err();
    assert!(
        said.contains(&id(&page)) && said.ends_with(stored_chunk::WRONG_HASH),
        "{said}"
    );
    database
        .kv_put_raw(DbId::WriteOnly, &data_key(&page), &page)
        .unwrap();
    assert_eq!(listed(&database).unwrap(), expected);

    // THE LENGTH THE STATE GIVES is held to as well: a chunk whose small
    // row says another size than its bytes have (they have its hash) is
    // not written and not taken.
    let odd = b"its row says one byte more".to_vec();
    let (key, row) = small_row(&odd, odd.len() as u32 + 1, 1, files_format::REPLICATED);
    database.kv_put_raw(DbId::Service, &key, &row).unwrap();
    database
        .kv_put_raw(DbId::WriteOnly, &data_key(&odd), &odd)
        .unwrap();
    let said = listed(&database).unwrap_err();
    assert!(
        said.contains(&id(&odd)) && said.contains(&format!("{} bytes", odd.len() + 1)),
        "{said}"
    );
    let said = refused(&database, &data_key(&odd), &odd);
    assert!(
        said.starts_with(&format!(
            "the snapshot's bytes for chunk {} are not that chunk's: ",
            id(&odd)
        )) && said.contains(&format!("{} bytes", odd.len() + 1)),
        "{said}"
    );
    database.kv_remove_raw(DbId::Service, &key).unwrap();
    database
        .kv_remove_raw(DbId::WriteOnly, &data_key(&odd))
        .unwrap();
    assert_eq!(listed(&database).unwrap(), expected);

    // A ROW OF THE STORE'S TABLE OF CHUNKS THAT IS NOT ONE (no service
    // wrote it): nothing is listed, counted or taken on a guess of it,
    // and each says which row, by its key.
    let not_a_row = |key: &[u8]| format!("{NOT_A_CHUNK_ROW}{}", hex_upper(key));
    let count = |database: &Database| replicated_chunk_count(database).map_err(|e| e.to_string());
    let (key, row) = small_row(&never, never.len() as u32, 1, files_format::REPLICATED);
    database
        .kv_put_raw(DbId::Service, &key, &row[..row.len() - 1])
        .unwrap();
    assert_eq!(listed(&database).unwrap_err(), not_a_row(&key));
    assert_eq!(count(&database), Err(not_a_row(&key)));
    assert_eq!(
        refused(&database, &data_key(&never), &never),
        not_a_row(&key)
    );
    database.kv_remove_raw(DbId::Service, &key).unwrap();
    assert_eq!(listed(&database).unwrap(), expected);

    // A WHOLE ROW UNDER THE KEY OF ANOTHER HASH is not a chunk's row
    // either. The row of `never`, well formed, is kept where the row of
    // `other` belongs: a key says which chunk a row is of, and a row that
    // names another is no row of the table. Nothing is listed or counted
    // past it, and the bytes of neither chunk are taken on it.
    let other = b"the chunk whose key the row is under".to_vec();
    let (other_key, _) = small_row(&other, other.len() as u32, 1, files_format::REPLICATED);
    database
        .kv_put_raw(DbId::Service, &other_key, &row)
        .unwrap();
    assert_eq!(listed(&database).unwrap_err(), not_a_row(&other_key));
    assert_eq!(count(&database), Err(not_a_row(&other_key)));
    assert_eq!(
        refused(&database, &data_key(&other), &other),
        not_a_row(&other_key)
    );
    // (the chunk the row names has no row at its own key: not named)
    assert_eq!(
        refused(&database, &data_key(&never), &never),
        format!("{NOT_A_NAMED_CHUNK}{}", hex_upper(&data_key(&never)))
    );
    database.kv_remove_raw(DbId::Service, &other_key).unwrap();
    assert_eq!(listed(&database).unwrap(), expected);
}
