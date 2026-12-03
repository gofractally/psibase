//! Which database a context may open, and how: C++ `DbMode`
//! (`ExecutionContext.hpp:266-293`) and the rules of `kvOpen` and
//! `getDbWrite` (`NativeFunctions.cpp:74-100`, `:868-930`).
//!
//! The native functions themselves are a later task (T09); these are the
//! parts of them that depend only on the kind of database, kept beside the
//! database layer so that the two are read together. The database layer
//! itself enforces only what `usePsitri.cpp` enforces: a write needs a write
//! session, and a write to a node-local database needs a section.

use psibase::{DbId, RunMode};

/// C++ `DbMode`: what the databases are to the code that is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbMode {
    pub is_subjective: bool,
    pub is_sync: bool,
    pub sockets: bool,
    pub verify_only: bool,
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
        }
    }
    pub const fn speculative() -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: true,
            sockets: false,
            verify_only: false,
        }
    }
    pub const fn verify() -> DbMode {
        DbMode {
            is_subjective: false,
            is_sync: false,
            sockets: false,
            verify_only: true,
        }
    }
    pub const fn callback() -> DbMode {
        DbMode {
            is_subjective: true,
            is_sync: true,
            sockets: true,
            verify_only: false,
        }
    }
    pub const fn rpc() -> DbMode {
        DbMode {
            is_subjective: true,
            is_sync: false,
            sockets: true,
            verify_only: false,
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
    let check = |condition: bool, message: &'static str| {
        if condition {
            Ok(())
        } else {
            Err(Fail(message))
        }
    };
    let db = DbId::from_u32(db_raw);
    match db {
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
            )?;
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
            )?;
        }
        // Chain independent databases
        Some(
            DbId::NativeSubjective
            | DbId::NativeSession
            | DbId::Subjective
            | DbId::Session
            | DbId::Temporary,
        ) => {
            check(
                db_mode.is_subjective,
                "subjective databases cannot be accessed in a deterministic context",
            )?;
            check(is_local, "service may not open this db")?;
        }
        _ => {
            return Err(Fail(
                "service may not read this db, or must use another intrinsic",
            ))
        }
    }
    Ok(db.expect("matched"))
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
        for db in [4, 5, 6, 63, 69, u32::MAX] {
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
