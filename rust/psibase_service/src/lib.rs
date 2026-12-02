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

struct KeptHandle {
    db: u32,
    mode: u8,
    handle: native_raw::KvHandle,
    prefix: Vec<u8>,
}

static mut KEPT: Vec<KeptHandle> = Vec::new();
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
        let kept = &mut *core::ptr::addr_of_mut!(KEPT);
        for entry in kept.iter() {
            native_raw::kvClose(entry.handle);
        }
        kept.clear();
        KEPT_NEXT = 0;
    }
}

unsafe fn open_through_service(db: DbId, prefix: &[u8], mode: KvMode) -> native_raw::KvHandle {
    match db {
        DbId::Service | DbId::WriteOnly | DbId::BlockLog | DbId::Native => KvHandle::import_raw(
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
        | DbId::Subjective
        | DbId::Session
        | DbId::Temporary => {
            if DISPATCH_DEPTH == 0 {
                open_through_service(db, prefix, mode)
            } else {
                let kept = &*core::ptr::addr_of!(KEPT);
                let found = kept
                    .iter()
                    .find(|e| e.db == raw_db && e.mode == raw_mode && e.prefix == prefix)
                    .map(|e| e.handle);
                let source = match found {
                    Some(handle) => handle,
                    None => {
                        let handle = open_through_service(db, prefix, mode);
                        // Not borrowed across the call above: the service
                        // can be entered again while it waits.
                        let kept = &mut *core::ptr::addr_of_mut!(KEPT);
                        let entry = KeptHandle {
                            db: raw_db,
                            mode: raw_mode,
                            handle,
                            prefix: prefix.to_vec(),
                        };
                        if kept.len() < MAX_KEPT_HANDLES {
                            kept.push(entry);
                        } else {
                            let pos = KEPT_NEXT;
                            KEPT_NEXT = (pos + 1) % MAX_KEPT_HANDLES;
                            if let Some(old) = kept.get_mut(pos) {
                                native_raw::kvClose(old.handle);
                                *old = entry;
                            }
                        }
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
