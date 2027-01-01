//! A database that was not written by a node of this version is refused
//! when it is opened (`psinode::run::open_database`, through
//! `check_status_row`), in one sentence, before any thread reads a row: the
//! status row is read raw from the head state and has to unpack. A node from
//! before a change of the row's form (the last: a block's time became 4
//! bytes) left a row that does not; nothing is converted. A new store, which
//! has no status row, and a store with a row of this version open.

use psibase::{BlockInfo, BlockTime, Checksum256, StatusRow};
use psinode::options::{self, Environment, Outcome};
use psinode::run::{check_status_row, open_database};
use psinode::settings::Settings;
use psinode::startup::prepare;
use psinode_native::db::{Database, SharedDatabase};
use psinode_storage::layout::{self, BlockPart};
use psinode_storage::OpenMode;
use std::path::PathBuf;

const BEGINS: &str = "the status row of this database cannot be read (";
const ENDS: &str = "): it was not written by a node of this version";

/// The seconds of the rows' block time: four bytes found nowhere else in
/// the row.
const TIME: u32 = 0x6b5a_4938;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinoder-integ-old-database-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(std::fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The settings of `psinode db` run in the scratch directory.
fn settings(scratch: &Scratch) -> Settings {
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    let Outcome::Run(options) = options::parse(&["db".to_string()], &env) else {
        panic!("the command line is not read");
    };
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    Settings::new(&options, &startup, None).unwrap()
}

fn block_id(num: u32) -> Checksum256 {
    let mut id = [0x5a; 32];
    id[..4].copy_from_slice(&num.to_be_bytes());
    id.into()
}

/// A status row of this version, packed: the state of block 1.
fn status_row() -> Vec<u8> {
    let mut head = BlockInfo::default();
    head.header.blockNum = 1;
    head.header.time = BlockTime::from_ticks(TIME);
    head.blockId = block_id(1);
    psio::to_pssz(&StatusRow {
        chainId: block_id(1),
        current: head.header.clone(),
        head: Some(head),
        consensus: psibase::JointConsensus::default(),
        debug: None,
    })
}

/// The row with four more bytes after the first block time in it: where a
/// header's time is, eight bytes, as a node that kept a wider time wrote it.
fn wider_time(row: &[u8]) -> Vec<u8> {
    let time = TIME.to_le_bytes();
    let at = row
        .windows(time.len())
        .position(|w| w == time)
        .expect("the block time is in the row");
    let mut wider = row[..at + time.len()].to_vec();
    wider.extend_from_slice(&[0; 4]);
    wider.extend_from_slice(&row[at + time.len()..]);
    wider
}

/// Stores a status row of this version as the state of block `num` and
/// makes that state the head, as a node does at the end of a block.
fn write_status(shared: &SharedDatabase, num: u32) {
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let session = database.start_write(writer.clone()).unwrap();
    database
        .kv_put_raw(
            StatusRow::DB,
            &psio::to_key(&psibase::status_key()),
            &status_row(),
        )
        .unwrap();
    let revision = session.write_revision(&block_id(num)).unwrap();
    shared.set_head(&writer, revision).unwrap();
}

/// The store of a node of another version: the state of block `num` is
/// written and made the head as above, and then `bytes` are put in the
/// place of its status row through the storage interface alone, in the
/// head's entry of the fork database and in the head cache. (The node's own
/// interface does not store a state whose status row it cannot read: it
/// reads the row when the state becomes a revision.) The store is closed.
fn write_other_status(settings: &Settings, num: u32, bytes: &[u8]) {
    let shared = SharedDatabase::open(&settings.database, &settings.db, OpenMode::Resize).unwrap();
    write_status(&shared, num);
    let writer = shared.create_writer();
    let entry = layout::block_part_key(&block_id(num), BlockPart::Objective);
    let mut row = vec![StatusRow::DB as u32 as u8];
    row.extend_from_slice(&psio::to_key(&psibase::status_key()));
    let objective = writer
        .edit_top_root(true, |top| {
            let mut objective = writer.get_tree(top, &entry)?.expect("the head's state");
            writer.upsert(&mut objective, &row, bytes)?;
            writer.upsert_tree(top, &entry, &objective)?;
            Ok::<_, psinode_storage::Error>(objective)
        })
        .unwrap();
    writer.set_head_cache(&objective).unwrap();
}

fn assert_refused(refused: &str, what: &str) {
    assert!(
        refused.starts_with(BEGINS) && refused.ends_with(ENDS),
        "{what}: {refused}"
    );
    assert!(
        refused.len() > BEGINS.len() + ENDS.len(),
        "{what}: the reason is not said: {refused}"
    );
}

/// The check itself: no status row, a row of this version, and rows that
/// are not one.
#[test]
fn a_status_row_that_does_not_unpack_is_refused_in_one_sentence() {
    let scratch = Scratch::new("check");
    let settings = settings(&scratch);
    let open = || SharedDatabase::open(&settings.database, &settings.db, OpenMode::Resize).unwrap();
    let row = status_row();
    assert!(psio::from_pssz::<StatusRow>(&row).is_ok());
    {
        // A new store has no status row.
        let shared = open();
        assert_eq!(check_status_row(&shared), Ok(()));
        write_status(&shared, 1);
        assert_eq!(check_status_row(&shared), Ok(()));
    }
    assert_eq!(check_status_row(&open()), Ok(()));
    // The same bytes put there through the storage interface are the row.
    write_other_status(&settings, 2, &row);
    assert_eq!(check_status_row(&open()), Ok(()));

    let wider = wider_time(&row);
    assert_eq!(wider.len(), row.len() + 4);
    let not_rows: [(&str, Vec<u8>); 4] = [
        ("a wider block time", wider),
        ("a row cut short", row[..row.len() / 2].to_vec()),
        ("an empty row", Vec::new()),
        ("other bytes", vec![0xff; row.len()]),
    ];
    for (num, (what, bytes)) in not_rows.iter().enumerate() {
        write_other_status(&settings, 3 + num as u32, bytes);
        assert_refused(&check_status_row(&open()).unwrap_err(), what);
    }

    // And with a row of this version over it the store is read again.
    write_other_status(&settings, 9, &row);
    assert_eq!(check_status_row(&open()), Ok(()));
}

/// The node's own way in (`open_database`): a directory that does not
/// exist yet opens, a store with a row of this version opens, and a store
/// whose row has a wider block time is refused in the sentence.
#[test]
fn the_node_opens_a_new_store_and_refuses_one_of_another_version() {
    let scratch = Scratch::new("open");
    let settings = settings(&scratch);
    assert!(!settings.database.exists(), "the directory is new");
    let opened = || match open_database(&settings) {
        Ok((system_context, shared)) => {
            drop(system_context);
            drop(shared);
            Ok(())
        }
        Err(e) => Err(e),
    };
    // Twice: created, and found as it was left (still with no status row).
    assert_eq!(opened(), Ok(()), "a new directory");
    assert_eq!(opened(), Ok(()), "a store with no status row");

    let row = status_row();
    write_other_status(&settings, 1, &row);
    assert_eq!(opened(), Ok(()), "a row of this version");

    write_other_status(&settings, 2, &wider_time(&row));
    let refused = opened().unwrap_err();
    println!("{refused}");
    assert_refused(&refused, "a wider block time");
    // Refused again, and nothing was changed by the refusal.
    assert_eq!(opened().unwrap_err(), refused);
}
