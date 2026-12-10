use psibase::{native_raw, services, DbId, KvHandle, KvMode, ServiceWrapper};

// The handles the db service granted during the current action dispatch
// (gofractally/psibase#2366). A table never holds one of these: an open is
// answered with a handle derived from it (kvOpenAt, empty prefix, same
// mode), which the caller owns and closes as before. So an entry can be
// closed or replaced at any time without anyone being left with a closed
// handle.
//
// Every entry is one more open handle of this service, beside the ones its
// tables hold, and the node allows WasmConfigRow::maxHandles (64) at once.
// The bound leaves 47 to the service (one entry more is open for a moment
// while the oldest is being replaced, which is what happens when all
// entries are in use).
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
// The same instance (one linear memory, one set of native handles) runs
// every call to a service within a transaction context, including a
// recursive one. A dispatch that aborts leaves this above zero; that
// instance is never entered again (the transaction context fails, or its
// callers may not call anything further).
static mut DISPATCH_DEPTH: u32 = 0;

/// The start of an action dispatch. Until the matching
/// [kv_open_dispatch_leave] of the outermost dispatch, the handles the db
/// service grants are kept and a repeated open of the same
/// (db, prefix, mode) does not call it again. Outside a dispatch nothing
/// is kept. Called by what `#[psibase::service]` generates.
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

unsafe fn open_through_service(db: DbId, prefix: &[u8], mode: KvMode) -> native_raw::KvHandle {
    match db {
        // (An events database is opened through `db` too: read only,
        // under the rule of the service database. On an index thread a
        // service opens its own as `Service`, which the node maps.)
        DbId::Service | DbId::WriteOnly | DbId::BlockLog | DbId::Native | DbId::Events1 | DbId::Events2 | DbId::Events3 => KvHandle::import_raw(
            services::db::Wrapper::call().open(db, prefix.to_vec().into(), mode as u8),
        ),
        _ => KvHandle::import_raw(
            services::x_db::Wrapper::call().open(db, prefix.to_vec().into(), mode as u8),
        ),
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
        | DbId::Events1
        | DbId::Events2
        | DbId::Events3
        | DbId::Subjective
        | DbId::Session
        | DbId::Temporary => {
            if DISPATCH_DEPTH == 0 || prefix.len() > MAX_KEPT_PREFIX {
                open_through_service(db, prefix, mode)
            } else {
                let mut found: Option<native_raw::KvHandle> = None;
                {
                    let kept = &*(core::ptr::addr_of!(KEPT) as *const [KeptHandle; MAX_KEPT_HANDLES]);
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
