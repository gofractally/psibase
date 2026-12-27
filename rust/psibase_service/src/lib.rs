use psibase::{native_raw, services, DbId, KvHandle, KvMode, ServiceWrapper};

// The handles the db service granted during the current action dispatch
// (gofractally/psibase#2366). A table never holds one of these: an open is
// answered with a handle derived from it (kvOpenAt, empty prefix, same
// mode), which the caller owns and closes as before. So an entry can be
// closed or replaced at any time without anyone being left with a closed
// handle.
//
// Every entry is one more open handle of this service, beside the ones its
// tables hold, and the node allows WasmConfigRow::MAX_HANDLES (64) at once,
// the two a service starts with included (below): 62 beside them. The bound
// leaves 45 to the service: those 62, less these sixteen, less one entry
// more that is open for a moment while the oldest is being replaced (which
// is what happens when all entries are in use).
const MAX_KEPT_HANDLES: usize = 16;

// No bounds check below can fail (an index is under KEPT_COUNT, which is at
// most MAX_KEPT_HANDLES; a kept prefix is at most MAX_KEPT_PREFIX), so the
// entries are reached unchecked: a checked index would put a panic and its
// place in the source into every service's data.
//
// No allocation: the entries are a fixed array in the instance's zeroed
// memory, each with its prefix in place. A prefix longer than
// MAX_KEPT_PREFIX is not kept: such an open calls the db service each
// time, as before. (A table's prefix is the service, the table and at
// most an index: 11 bytes.)
const MAX_KEPT_PREFIX: usize = 20;

#[derive(Clone, Copy)]
struct KeptHandle {
    handle: native_raw::KvHandle,
    db: u32,
    mode: u8,
    len: u8,
    prefix: [u8; MAX_KEPT_PREFIX],
}

// Zeroed, so it takes no room in the module's data; an entry means
// something only below KEPT_COUNT.
static mut KEPT: core::mem::MaybeUninit<[KeptHandle; MAX_KEPT_HANDLES]> =
    core::mem::MaybeUninit::zeroed();
static mut KEPT_COUNT: usize = 0;
static mut KEPT_NEXT: usize = 0;

// THE TWO HANDLES A SERVICE STARTS WITH (gofractally/psibase#3406). The node
// gives every instance of a service two open handles of the service
// database: number 0, the rows under the service's own account (its 8 bytes
// as a key), to read and to write; and number 1, the rows under the first 7
// of those bytes, which the service shares with the accounts beside it, to
// read only. (On an index thread the two are of the thread's events
// database, which is the service's standard database there.)
//
// An open that one of the two answers is not asked of the db service: it is
// answered with a handle derived from that one (kvOpenAt, the rest of the
// prefix, the mode of the open), inside a dispatch and outside one. That is
// the handle the db service would have granted for the whole prefix: the
// same database, prefix and mode. So the tables of a service cost no call
// between services, and none of the entries above.
//
// The node asks no run mode where a handle is derived. It holds every use
// of the handle to the handle's mode and to the run mode of the call in
// hand: a table opened for writing where nothing may be written (a query)
// is opened, and a write through it is refused there.
//
// The two are never closed: the node refuses it, and the refusal ends the
// transaction. They are named here as the raw handle type, which does not
// close, and only a handle derived from one is given to a table.

// The same instance (one linear memory, one set of native handles) runs
// every call to a service within a transaction context, including a
// recursive one. A dispatch that aborts leaves this above zero; that
// instance is never entered again (the transaction context fails, or its
// callers may not call anything further).
static mut DISPATCH_DEPTH: u32 = 0;

/// The start of an action dispatch. Until the matching
/// [kv_open_dispatch_leave] of the outermost dispatch, the handles the db
/// service grants are kept and a repeated open of the same
/// (db, prefix, mode) does not call it again. Outside a dispatch nothing is
/// kept or looked up. (An open that one of the two handles a service starts
/// with answers is never asked of the db service, inside a dispatch or
/// outside one.) Called by what `#[psibase::service]` generates.
///
/// # Safety
///
/// A service runs on one thread.
pub unsafe fn kv_open_dispatch_enter() {
    DISPATCH_DEPTH = DISPATCH_DEPTH.wrapping_add(1);
}

/// The end of an action dispatch: the kept handles are closed when the
/// outermost one ends.
///
/// # Safety
///
/// A service runs on one thread. Pairs with [kv_open_dispatch_enter].
pub unsafe fn kv_open_dispatch_leave() {
    DISPATCH_DEPTH = DISPATCH_DEPTH.wrapping_sub(1);
    if DISPATCH_DEPTH == 0 {
        let kept = &*(core::ptr::addr_of!(KEPT) as *const [KeptHandle; MAX_KEPT_HANDLES]);
        let mut i = 0;
        while i < KEPT_COUNT {
            native_raw::kvClose(kept.get_unchecked(i).handle);
            i += 1;
        }
        KEPT_COUNT = 0;
        KEPT_NEXT = 0;
    }
}

/// Which of the two handles a service starts with answers an open of
/// `prefix` of database `db` in `mode` (the numbers the caller gave), and
/// how many bytes of the prefix that handle holds already. `None`: neither
/// does, and the db service is asked.
fn starting_handle(
    own: &[u8; 8],
    db: u32,
    mode: u8,
    prefix: &[u8],
) -> Option<(native_raw::KvHandle, usize)> {
    if db != DbId::Service as u32 {
        None
    } else if (1..=3).contains(&mode) && prefix.starts_with(own) {
        Some((native_raw::KvHandle::STARTING_OWN, 8))
    } else if mode == KvMode::Read as u8 && prefix.starts_with(&own[..7]) {
        Some((native_raw::KvHandle::STARTING_FAMILY, 7))
    } else {
        None
    }
}

unsafe fn open_through_service(db: DbId, prefix: &[u8], mode: KvMode) -> native_raw::KvHandle {
    match db {
        DbId::Service | DbId::WriteOnly | DbId::BlockLog | DbId::Native => KvHandle::import_raw(
            services::db::Wrapper::call().open(db, prefix.to_vec().into(), mode as u8),
        ),
        _ => KvHandle::import_raw(services::x_db::Wrapper::call().open(
            db,
            prefix.to_vec().into(),
            mode as u8,
        )),
    }
}

pub unsafe fn psibase_proxy_kv_open_impl(
    db: u32,
    prefix: *const u8,
    prefix_len: u32,
    mode: u8,
) -> u32 {
    let raw_db = db;
    let raw_mode = mode;
    let db = *(&db as *const u32 as *const DbId);
    let mode = *(&mode as *const u8 as *const KvMode);
    let prefix = std::slice::from_raw_parts(prefix, prefix_len as usize);
    let result = match db {
        DbId::Service
        | DbId::WriteOnly
        | DbId::BlockLog
        | DbId::Native
        | DbId::Subjective
        | DbId::Session
        | DbId::Temporary => {
            let own = psibase::get_service().value.to_be_bytes();
            if let Some((handle, held)) = starting_handle(&own, raw_db, raw_mode, prefix) {
                native_raw::kvOpenAt(
                    handle,
                    prefix.as_ptr().add(held),
                    (prefix.len() - held) as u32,
                    mode,
                )
            } else if DISPATCH_DEPTH == 0 {
                open_through_service(db, prefix, mode)
            } else if prefix.len() > MAX_KEPT_PREFIX {
                open_through_service(db, prefix, mode)
            } else {
                let mut found: Option<native_raw::KvHandle> = None;
                {
                    let kept =
                        &*(core::ptr::addr_of!(KEPT) as *const [KeptHandle; MAX_KEPT_HANDLES]);
                    let mut i = 0;
                    while i < KEPT_COUNT {
                        let e = kept.get_unchecked(i);
                        if e.db == raw_db
                            && e.mode == raw_mode
                            && e.len as usize == prefix.len()
                            && core::slice::from_raw_parts(e.prefix.as_ptr(), prefix.len())
                                == prefix
                        {
                            found = Some(e.handle);
                            break;
                        }
                        i += 1;
                    }
                }
                let source = match found {
                    Some(handle) => handle,
                    None => {
                        let handle = open_through_service(db, prefix, mode);
                        // Nothing of KEPT is held across the call above:
                        // the service can be entered again while it
                        // waits, and that call keeps handles of its own.
                        let kept = &mut *(core::ptr::addr_of_mut!(KEPT)
                            as *mut [KeptHandle; MAX_KEPT_HANDLES]);
                        let pos = if KEPT_COUNT < MAX_KEPT_HANDLES {
                            KEPT_COUNT += 1;
                            KEPT_COUNT - 1
                        } else {
                            let pos = KEPT_NEXT;
                            KEPT_NEXT = (pos + 1) % MAX_KEPT_HANDLES;
                            native_raw::kvClose(kept.get_unchecked(pos).handle);
                            pos
                        };
                        let e = kept.get_unchecked_mut(pos);
                        e.handle = handle;
                        e.db = raw_db;
                        e.mode = raw_mode;
                        e.len = prefix.len() as u8;
                        core::ptr::copy_nonoverlapping(
                            prefix.as_ptr(),
                            e.prefix.as_mut_ptr(),
                            prefix.len(),
                        );
                        handle
                    }
                };
                native_raw::kvOpenAt(source, prefix.as_ptr(), 0, mode)
            }
        }
        _ => native_raw::kvOpen(db, prefix.as_ptr(), prefix.len() as u32, mode),
    };
    *(&result as *const native_raw::KvHandle as *const u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An account's 8 bytes as a key.
    const OWN: [u8; 8] = [0x09, 0x17, 0x8f, 0, 0, 0, 0, 0x40];

    /// The number of the starting handle that answers the open and the
    /// bytes of the prefix it holds, for the service `OWN`.
    fn answer(db: DbId, mode: u8, prefix: &[u8]) -> Option<(u32, usize)> {
        starting_handle(&OWN, db as u32, mode, prefix).map(|(handle, held)| {
            // (the raw handle is its number and nothing else)
            (
                unsafe { *(&handle as *const native_raw::KvHandle as *const u32) },
                held,
            )
        })
    }

    // Rules 16 to 18 of gofractally/psibase#3406: which opens the library
    // answers from the two handles, and that it leaves every other to the
    // db service.
    #[test]
    fn which_opens_the_two_starting_handles_answer() {
        let table = [&OWN[..], &[0, 1]].concat();
        // (the account beside it: the same but for the last byte)
        let beside = [&OWN[..7], &[0x41, 0, 1]].concat();

        // RULE 16: under the service's own 8 bytes, in every mode: handle
        // 0, which holds those 8.
        for mode in 1..=3 {
            assert_eq!(
                answer(DbId::Service, mode, &table),
                Some((0, 8)),
                "mode {mode}"
            );
            assert_eq!(
                answer(DbId::Service, mode, &OWN),
                Some((0, 8)),
                "mode {mode}"
            );
        }

        // RULE 17: to read, under the 7 bytes and not under the 8: handle
        // 1, which holds those 7.
        assert_eq!(answer(DbId::Service, 1, &beside), Some((1, 7)));
        assert_eq!(answer(DbId::Service, 1, &OWN[..7]), Some((1, 7)));

        // RULE 18: every other open is the db service's to grant or to
        // refuse. A write under the 7 bytes:
        for mode in [2, 3] {
            assert_eq!(answer(DbId::Service, mode, &beside), None, "mode {mode}");
            assert_eq!(answer(DbId::Service, mode, &OWN[..7]), None, "mode {mode}");
        }
        // A number that is no mode to open in:
        for mode in [0, 4] {
            assert_eq!(answer(DbId::Service, mode, &table), None, "mode {mode}");
            assert_eq!(answer(DbId::Service, mode, &beside), None, "mode {mode}");
        }
        // A prefix under neither: too short, or another account's.
        let mut other = table.clone();
        other[0] ^= 1;
        for mode in 1..=3 {
            assert_eq!(answer(DbId::Service, mode, &OWN[..6]), None, "mode {mode}");
            assert_eq!(answer(DbId::Service, mode, &[]), None, "mode {mode}");
            assert_eq!(answer(DbId::Service, mode, &other), None, "mode {mode}");
        }
        // Another database, though the prefix is the service's own:
        for db in [
            DbId::WriteOnly,
            DbId::Native,
            DbId::BlockLog,
            DbId::Events1,
            DbId::Subjective,
            DbId::Session,
            DbId::Temporary,
        ] {
            for mode in 1..=3 {
                assert_eq!(answer(db, mode, &table), None, "{db:?}, mode {mode}");
                assert_eq!(answer(db, mode, &beside), None, "{db:?}, mode {mode}");
            }
        }
    }
}
