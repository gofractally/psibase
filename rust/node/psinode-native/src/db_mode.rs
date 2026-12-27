//! Which database a context may open, and how: C++ `DbMode`
//! (`ExecutionContext.hpp:266-293`) and the rules of `kvOpen` and
//! `getDbWrite` (`NativeFunctions.cpp:74-100`, `:868-930`).
//!
//! The native functions themselves are a later task (T09); these are the
//! parts of them that depend only on the kind of database, kept beside the
//! database layer so that the two are read together. The database layer
//! itself enforces only what `usePsitri.cpp` enforces: a write needs a write
//! session, and a write to a node-local database needs a section.

use crate::bucket_set::{Bucket, KvMode};
use psibase::{AccountNumber, DbId, RunMode};

/// C++ `DbMode`: what the databases are to the code that is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbMode {
    pub is_subjective: bool,
    pub is_sync: bool,
    pub sockets: bool,
    pub verify_only: bool,
    /// In verify mode, who the checker is. False: the code a transaction's
    /// claim names by its id (doc/consensus/claims-build.md, 3.2), which
    /// has no account and no flag. True: a verify service of the
    /// consensus, named by its account, which checks a producer's claim
    /// (until step 5 of the same notes).
    pub verify_listed: bool,
    /// The index thread the code runs on for an index request
    /// (`index_threads.rs`); `None` everywhere else. On thread `n` the
    /// code reads and writes `events`n and no other chain database.
    pub index: Option<u8>,
}

impl DbMode {
    /// If true, a write session for the database is not required
    pub const fn is_read_only(&self) -> bool {
        !self.is_subjective && !self.is_sync && !self.sockets
    }
    pub const fn transaction() -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: true,
            sockets: true,
            verify_only: false,
            verify_listed: false,
            index: None,
        }
    }
    pub const fn speculative() -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: true,
            sockets: false,
            verify_only: false,
            verify_listed: false,
            index: None,
        }
    }
    pub const fn verify() -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: false,
            sockets: false,
            verify_only: true,
            verify_listed: false,
            index: None,
        }
    }
    /// Verify mode for a producer's claim: the checker is a verify service
    /// of the consensus, named by its account.
    pub const fn verify_listed() -> DbMode {
        DbMode {
            verify_listed: true,
            ..DbMode::verify()
        }
    }
    /// Verify mode in which the checker is code named by its id.
    pub const fn verify_by_id(&self) -> bool {
        self.verify_only && !self.verify_listed
    }
    pub const fn callback() -> DbMode {
        DbMode {
            is_subjective: true,
            is_sync: true,
            sockets: true,
            verify_only: false,
            verify_listed: false,
            index: None,
        }
    }
    /// An index request on index thread `thread`: deterministic, and the
    /// one mode in which an `events` database is written.
    pub const fn index(thread: u8) -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: true,
            sockets: false,
            verify_only: false,
            verify_listed: false,
            index: Some(thread),
        }
    }
    pub const fn rpc() -> DbMode {
        DbMode {
            is_subjective: true,
            is_sync: false,
            sockets: true,
            verify_only: false,
            verify_listed: false,
            index: None,
        }
    }
    /// C++ `DbMode::from(RunMode)`; "Unknown RunMode" for any other number.
    pub fn from(mode: RunMode) -> Result<DbMode, &'static str> {
        match mode {
            RunMode::VERIFY => Ok(DbMode::verify()),
            RunMode::SPECULATIVE => Ok(DbMode::speculative()),
            RunMode::RPC => Ok(DbMode::rpc()),
            RunMode::CALLBACK => Ok(DbMode::callback()),
            _ => Err("Unknown RunMode"),
        }
    }
}

/// How `kvOpen` refuses: `abortMessage` goes through the service-abort path
/// (the calling service's caller can see it); a failed `check` is the node's
/// error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenRefused {
    Abort(&'static str),
    Fail(&'static str),
}

/// The refusal of a write to a database only the node writes.
pub const NODE_WRITES_ONLY: &str = "database is written by the node only";

/// What the run mode lets the running code do with a database: C++
/// `checkDbAccess`. The one rule, applied when a handle is opened
/// ([`check_open`]) and again each time a row is read or written through a
/// handle (`kvPut`, `kvRemove`, `kvGet`, `kvGreaterEqual`, `kvLessThan`,
/// `kvMax`).
///
/// It is applied at use because a handle outlives the call that opened it:
/// the instance a service runs in for calls in another run mode is the same
/// for both of those modes, so a handle opened for writing in callback
/// mode, where writeOnly may be written, was still there in subjective
/// (rpc) mode in the same transaction, where it may not
/// (gofractally/psibase#2416). The mode is looked at as it is now, so a
/// handle is good again whenever the mode permits what is asked of it.
/// Nothing is read and nothing is locked: the mode and the handle's
/// database are at hand.
///
/// The stronger form, in which a context that cannot write is given a
/// read-only session before it starts, so that there is nothing for a kept
/// handle to write to, comes with the storage rework.
#[inline]
pub fn check_db_access(
    db: Option<DbId>,
    is_read: bool,
    is_write: bool,
    db_mode: &DbMode,
) -> Result<(), &'static str> {
    let check = |condition: bool, message: &'static str| {
        if condition {
            Ok(())
        } else {
            Err(message)
        }
    };
    // An index request reads and writes the `events` database of its own
    // thread and nothing else of the chain's (storage.md, "Databases by
    // thread": one writer a database).
    if let Some(thread) = db_mode.index {
        return check(
            db.and_then(DbId::events_thread) == Some(u32::from(thread)) && thread != 0,
            "an index service reads and writes the events database of its own thread only",
        );
    }
    match db {
        // The `events` databases of index threads 1 and up: consensus
        // state that only its index thread writes. Everything else reads
        // one as the block before left it (PB-I10), in any mode but a
        // proof's.
        Some(DbId::Events1 | DbId::Events2 | DbId::Events3) => {
            check(
                db_mode.is_subjective || db_mode.is_sync,
                "database access disabled during proof verification",
            )?;
            check(
                !is_write,
                "an events database is written by its index thread only",
            )
        }
        // Objective databases
        Some(DbId::Native | DbId::Service) => {
            check(
                db_mode.is_subjective || db_mode.is_sync,
                "database access disabled during proof verification",
            )?;
            check(
                !is_write || !db_mode.is_subjective,
                "database cannot be written in subjective context",
            )?;
            check(
                !is_write || db_mode.is_sync,
                "database cannot be written in async context",
            )
        }
        // Subjective databases that follow forks
        Some(DbId::BlockLog | DbId::WriteOnly) => {
            check(
                !is_read || db_mode.is_subjective,
                "subjective databases cannot be read in a deterministic context",
            )?;
            check(
                !is_write || db_mode.is_sync,
                "database cannot be written in async context",
            )
        }
        // What the node alone writes: the block signatures, and the node's
        // records (`LIGHT-RECORDS.md`). Read where the block log is read,
        // outside blocks; never written by a service.
        Some(
            DbId::BlockProof
            | DbId::BlockConfirm
            | DbId::ProducerChange
            | DbId::FirstBlock
            | DbId::DeltaReveal,
        ) => {
            check(!is_write, NODE_WRITES_ONLY)?;
            check(
                !is_read || db_mode.is_subjective,
                // The C++ node's text for blockProof inside a block
                "service may not read this db, or must use another intrinsic",
            )
        }
        // Chain independent databases
        Some(
            DbId::NativeSubjective
            | DbId::NativeSession
            | DbId::Subjective
            | DbId::Session
            | DbId::Temporary,
        ) => check(
            db_mode.is_subjective,
            "subjective databases cannot be accessed in a deterministic context",
        ),
        _ => Err("service may not read this db, or must use another intrinsic"),
    }
}

/// The handles an instance of `account` starts with, in the run mode it
/// is made in (gofractally/psibase#3406; doc/consensus/host-api.md, "The
/// two handles a service starts with"). They are the first entries of its
/// table, numbers 0 and 1, before any of its code runs:
///
/// * 0: the service's own rows, read and write. The prefix is the
///   account's number as 8 bytes, most significant first.
/// * 1: its family's rows, read only. The prefix is the first 7 of those
///   bytes: the account whose last byte is 0 and its sub-accounts.
///
/// Both are of the service database; on an index thread, of that thread's
/// `events` database in its place. A verify run has neither: such code
/// reads no database.
///
/// The rule names index threads 1 to 3, and no other is made
/// (`index_threads.rs`). For thread 0 this gives the two on the write-only
/// database, which [`check_db_access`] refuses every use of there, and for
/// a number above 3 it panics: no run mode names either.
///
/// Nothing is asked and nothing is read to make them: they follow from
/// the account and the run mode. What may be done through them is decided
/// where it is for every handle, at each use: the handle's mode, then
/// [`check_db_access`] in the run mode of that moment.
pub fn starting_handles(account: AccountNumber, db_mode: &DbMode) -> Vec<Bucket> {
    if db_mode.verify_only {
        return Vec::new();
    }
    let db = match db_mode.index {
        Some(thread) => DbId::events(u32::from(thread)).expect("an index thread"),
        None => DbId::Service,
    };
    let own = account.value.to_be_bytes();
    vec![
        Bucket {
            db,
            prefix: own.to_vec(),
            mode: KvMode::ReadWrite,
        },
        Bucket {
            db,
            prefix: own[..7].to_vec(),
            mode: KvMode::Read,
        },
    ]
}

/// THE RULE OF THE `db` SERVICE, WRITTEN A SECOND TIME. Whether `caller`
/// may open the prefix `prefix` of its standard database with `mode` (1
/// read, 2 write, 3 both).
///
/// It is `Db::open` for `DbId::service` in
/// `packages/system/Db/src/Db.cpp`, and must say what that says:
///
/// * to write, the prefix begins with the caller's account (its 8 bytes
///   as a key);
/// * to read only, the prefix begins with the first 7 of those bytes
///   (the accounts that share them read each other's rows).
///
/// An ordinary service reaches its rows by calling `db::open`. An index
/// service may call no service, so on an index thread the node answers
/// that one call itself (`native_functions.rs`, `standard_open`) and
/// needs the rule here. The vectors in
/// `tests/data/standard-open-vectors.txt` hold both to the same answers.
pub fn standard_open_allowed(
    caller: AccountNumber,
    prefix: &[u8],
    mode: u32,
) -> Result<(), String> {
    let mut expected = psio::to_key(&caller);
    match mode {
        2 | 3 => {
            if !prefix.starts_with(&expected) {
                return Err(format!("{caller} cannot write to another service's prefix"));
            }
        }
        1 => {
            expected.pop();
            if !prefix.starts_with(&expected) {
                return Err(format!(
                    "{caller} cannot read from another service's prefix"
                ));
            }
        }
        _ => return Err("invalid mode".to_string()),
    }
    Ok(())
}

/// The checks of `kvOpen(db, prefix, mode)` after "key is too big" (which
/// needs the chain's configuration and comes first) and before a handle is
/// allocated, in the order the C++ applies them. `mode` is the `KvMode`
/// number as the service passed it: 1 read, 2 write, 3 both.
pub fn check_open(
    db_raw: u32,
    mode: u32,
    db_mode: &DbMode,
    is_privileged: bool,
    is_local: bool,
) -> Result<DbId, OpenRefused> {
    use OpenRefused::*;
    let (is_read, is_write) = match mode {
        1 => (true, false),
        2 => (false, true),
        3 => (true, true),
        _ => return Err(Abort("invalid mode")),
    };
    if !is_privileged {
        return Err(Abort("service may not open databases"));
    }
    let db = DbId::from_u32(db_raw);
    // The run mode's rule, the same one every use of the handle is held to
    // (gofractally/psibase#2416)
    check_db_access(db, is_read, is_write, db_mode).map_err(Fail)?;
    let db = db.expect("check_db_access refuses a number that is no database");
    if matches!(
        db,
        DbId::NativeSubjective
            | DbId::NativeSession
            | DbId::Subjective
            | DbId::Session
            | DbId::Temporary
    ) && !is_local
    {
        return Err(Fail("service may not open this db"));
    }
    Ok(db)
}

/// C++ `Writable`: whether a write to a database is charged to the writing
/// service's resource delta, and whether replacing or removing a row gives
/// back what the old row was charged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writable {
    pub chargeable: bool,
    pub refundable: bool,
}

/// C++ `getDbWrite`: how `kvPut` / `kvRemove` treat a write to `db`, or the
/// text of the failure ("service may not write this db (N), or must use
/// another intrinsic") for a database that is not written through them.
pub fn get_db_write(db: DbId, db_mode: &DbMode) -> Result<Writable, String> {
    match db {
        DbId::Subjective
        | DbId::Session
        | DbId::Temporary
        | DbId::NativeSubjective
        | DbId::NativeSession => Ok(Writable {
            chargeable: false,
            refundable: false,
        }),
        DbId::WriteOnly => Ok(Writable {
            chargeable: !db_mode.is_subjective,
            refundable: false,
        }),
        DbId::Service | DbId::Native => Ok(Writable {
            chargeable: true,
            refundable: true,
        }),
        // Written on an index thread only (`check_db_access`). Not charged
        // here: the bill for index work is not built (index-billing.md).
        DbId::Events1 | DbId::Events2 | DbId::Events3 => Ok(Writable {
            chargeable: false,
            refundable: false,
        }),
        _ => Err(format!(
            "service may not write this db ({}), or must use another intrinsic",
            db as u32
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OpenRefused::*;

    const READ: u32 = 1;
    const WRITE: u32 = 2;
    const BOTH: u32 = 3;

    #[test]
    fn modes_are_the_cpp_ones() {
        assert!(DbMode::verify().is_read_only());
        for mode in [
            DbMode::transaction(),
            DbMode::speculative(),
            DbMode::callback(),
            DbMode::rpc(),
        ] {
            assert!(!mode.is_read_only());
        }
        assert_eq!(DbMode::from(RunMode::VERIFY), Ok(DbMode::verify()));
        assert_eq!(
            DbMode::from(RunMode::SPECULATIVE),
            Ok(DbMode::speculative())
        );
        assert_eq!(DbMode::from(RunMode::RPC), Ok(DbMode::rpc()));
        assert_eq!(DbMode::from(RunMode::CALLBACK), Ok(DbMode::callback()));
        assert_eq!(DbMode::from(RunMode(4)), Err("Unknown RunMode"));
    }

    /// The two handles of `alice`, whose number is 09 17 8F 00 00 00 00 00
    /// as a key, in each run mode.
    #[test]
    fn the_handles_an_instance_starts_with() {
        let alice = AccountNumber::from_exact("alice").unwrap();
        let own = vec![0x09, 0x17, 0x8F, 0, 0, 0, 0, 0];
        let two = |db: DbId| {
            vec![
                Bucket {
                    db,
                    prefix: own.clone(),
                    mode: KvMode::ReadWrite,
                },
                Bucket {
                    db,
                    prefix: own[..7].to_vec(),
                    mode: KvMode::Read,
                },
            ]
        };
        for mode in [
            DbMode::transaction(),
            DbMode::speculative(),
            DbMode::callback(),
            DbMode::rpc(),
        ] {
            assert_eq!(starting_handles(alice, &mode), two(DbId::Service));
        }
        for (thread, db) in [(1, DbId::Events1), (2, DbId::Events2), (3, DbId::Events3)] {
            assert_eq!(starting_handles(alice, &DbMode::index(thread)), two(db));
            assert_eq!(db as u32, 16 + u32::from(thread));
        }
        for mode in [DbMode::verify(), DbMode::verify_listed()] {
            assert_eq!(starting_handles(alice, &mode), Vec::new());
        }
    }

    /// `tests/data/standard-open-vectors.txt`: caller, prefix (hex), mode,
    /// and whether `db::open` of the `service` database allows it.
    #[test]
    fn standard_open_vectors() {
        let mut count = 0;
        for line in include_str!("../tests/data/standard-open-vectors.txt").lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [caller, prefix, mode, allowed] = fields[..] else {
                panic!("{line}");
            };
            let caller = AccountNumber::new(caller.parse().unwrap());
            let prefix = if prefix == "-" {
                Vec::new()
            } else {
                psio::hex::from_hex(prefix).unwrap()
            };
            let got = standard_open_allowed(caller, &prefix, mode.parse().unwrap()).is_ok();
            assert_eq!(got, allowed == "allowed", "{line}");
            count += 1;
        }
        assert_eq!(count, 25);
    }

    #[test]
    fn open_rules_in_order() {
        let tx = DbMode::transaction();
        // mode first, then privilege, then the database
        assert_eq!(
            check_open(99, 0, &tx, false, false),
            Err(Abort("invalid mode"))
        );
        assert_eq!(
            check_open(99, 4, &tx, true, true),
            Err(Abort("invalid mode"))
        );
        assert_eq!(
            check_open(99, READ, &tx, false, true),
            Err(Abort("service may not open databases"))
        );
        let other = Err(Fail(
            "service may not read this db, or must use another intrinsic",
        ));
        for db in [5, 6, 63, 69, 95, 99, u32::MAX] {
            assert_eq!(check_open(db, READ, &tx, true, true), other, "{db}");
        }

        // service, native
        for db in [0, 2] {
            for mode in [DbMode::transaction(), DbMode::speculative()] {
                for m in [READ, WRITE, BOTH] {
                    assert!(check_open(db, m, &mode, true, false).is_ok());
                }
            }
            for m in [READ, WRITE, BOTH] {
                assert_eq!(
                    check_open(db, m, &DbMode::verify(), true, false),
                    Err(Fail("database access disabled during proof verification"))
                );
            }
            for mode in [DbMode::rpc(), DbMode::callback()] {
                assert!(check_open(db, READ, &mode, true, false).is_ok());
                for m in [WRITE, BOTH] {
                    assert_eq!(
                        check_open(db, m, &mode, true, false),
                        Err(Fail("database cannot be written in subjective context"))
                    );
                }
            }
        }
        // writeOnly, blockLog
        for db in [1, 3] {
            for mode in [
                DbMode::transaction(),
                DbMode::speculative(),
                DbMode::verify(),
            ] {
                for m in [READ, BOTH] {
                    assert_eq!(
                        check_open(db, m, &mode, true, false),
                        Err(Fail(
                            "subjective databases cannot be read in a deterministic context"
                        ))
                    );
                }
            }
            assert!(check_open(db, WRITE, &DbMode::transaction(), true, false).is_ok());
            assert!(check_open(db, WRITE, &DbMode::speculative(), true, false).is_ok());
            assert_eq!(
                check_open(db, WRITE, &DbMode::verify(), true, false),
                Err(Fail("database cannot be written in async context"))
            );
            assert!(check_open(db, READ, &DbMode::rpc(), true, false).is_ok());
            assert_eq!(
                check_open(db, BOTH, &DbMode::rpc(), true, false),
                Err(Fail("database cannot be written in async context"))
            );
            assert!(check_open(db, BOTH, &DbMode::callback(), true, false).is_ok());
        }
        // blockProof and the node's records: read outside blocks by a
        // privileged service, local or not; written by no service
        for db in [4, 96, 97, 98] {
            for mode in [DbMode::rpc(), DbMode::callback()] {
                assert_eq!(
                    check_open(db, READ, &mode, true, false),
                    Ok(DbId::from_u32(db).unwrap())
                );
                assert_eq!(
                    check_open(db, READ, &mode, false, true),
                    Err(Abort("service may not open databases"))
                );
            }
            for mode in [
                DbMode::transaction(),
                DbMode::speculative(),
                DbMode::verify(),
            ] {
                assert_eq!(
                    check_open(db, READ, &mode, true, true),
                    Err(Fail(
                        "service may not read this db, or must use another intrinsic"
                    )),
                    "{db} {mode:?}"
                );
            }
            for mode in [
                DbMode::transaction(),
                DbMode::speculative(),
                DbMode::verify(),
                DbMode::callback(),
                DbMode::rpc(),
            ] {
                for m in [WRITE, BOTH] {
                    assert_eq!(
                        check_open(db, m, &mode, true, true),
                        Err(Fail(NODE_WRITES_ONLY)),
                        "{db} {mode:?}"
                    );
                }
                assert!(get_db_write(DbId::from_u32(db).unwrap(), &mode).is_err());
            }
        }
        // node-local
        for db in 64..=68 {
            for mode in [
                DbMode::transaction(),
                DbMode::speculative(),
                DbMode::verify(),
            ] {
                assert_eq!(
                    check_open(db, READ, &mode, true, true),
                    Err(Fail(
                        "subjective databases cannot be accessed in a deterministic context"
                    ))
                );
            }
            for mode in [DbMode::rpc(), DbMode::callback()] {
                assert_eq!(
                    check_open(db, BOTH, &mode, true, false),
                    Err(Fail("service may not open this db"))
                );
                assert_eq!(
                    check_open(db, BOTH, &mode, true, true),
                    Ok(DbId::from_u32(db).unwrap())
                );
            }
        }
    }

    /// gofractally/psibase#2416: what a use of a handle is held to is what
    /// its open was, for every database, access and mode.
    #[test]
    fn a_use_is_held_to_the_rule_of_the_open() {
        for db in (0..=6).chain(63..=69).chain(95..=99) {
            for mode in [
                DbMode::transaction(),
                DbMode::speculative(),
                DbMode::verify(),
                DbMode::callback(),
                DbMode::rpc(),
            ] {
                for (m, read, write) in [(READ, true, false), (WRITE, false, true)] {
                    let at_use = check_db_access(DbId::from_u32(db), read, write, &mode);
                    let at_open = check_open(db, m, &mode, true, true);
                    assert_eq!(
                        at_use.map_err(Fail),
                        at_open.map(|_| ()),
                        "db {db} mode {m} {mode:?}"
                    );
                }
            }
        }
        // The hole: writeOnly is written in callback mode and not in rpc mode
        let write = |mode| check_db_access(Some(DbId::WriteOnly), false, true, &mode);
        assert_eq!(write(DbMode::callback()), Ok(()));
        assert_eq!(
            write(DbMode::rpc()),
            Err("database cannot be written in async context")
        );
        assert_eq!(write(DbMode::callback()), Ok(()));
    }

    #[test]
    fn what_a_write_is_charged() {
        let free = Writable {
            chargeable: false,
            refundable: false,
        };
        for db in [
            DbId::Subjective,
            DbId::Session,
            DbId::Temporary,
            DbId::NativeSubjective,
            DbId::NativeSession,
        ] {
            assert_eq!(get_db_write(db, &DbMode::callback()), Ok(free));
        }
        assert_eq!(
            get_db_write(DbId::WriteOnly, &DbMode::transaction()),
            Ok(Writable {
                chargeable: true,
                refundable: false
            })
        );
        assert_eq!(get_db_write(DbId::WriteOnly, &DbMode::callback()), Ok(free));
        for db in [DbId::Service, DbId::Native] {
            assert_eq!(
                get_db_write(db, &DbMode::transaction()),
                Ok(Writable {
                    chargeable: true,
                    refundable: true
                })
            );
        }
        assert_eq!(
            get_db_write(DbId::BlockLog, &DbMode::transaction()),
            Err("service may not write this db (3), or must use another intrinsic".to_string())
        );
        assert_eq!(
            get_db_write(DbId::PrevAuthServices, &DbMode::transaction()),
            Err("service may not write this db (5), or must use another intrinsic".to_string())
        );
    }
}
