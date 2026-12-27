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
// With the three handles of the service's own range of the service database
// (OWN, below) the bound leaves 44 to the service: 64, less these sixteen,
// less those three, less one entry more that is open for a moment while
// the oldest is being replaced (which is what happens when all entries are
// in use). It left 47 before those three were kept
// (gofractally/psibase#3345).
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

// THE SERVICE'S OWN RANGE OF THE SERVICE DATABASE (gofractally/psibase#3345).
// A prefix of the service database that begins with this service's own
// account (its 8 bytes as a key) is not asked of the db service prefix by
// prefix. The db service is asked once for those 8 bytes alone, in the mode
// of the open, and every such open is answered with a handle derived from
// that one: kvOpenAt, the rest of the prefix, the same mode. That is the
// handle the db service would have granted for the whole prefix (the same
// database, prefix and mode), so a table has no more right than it had.
// The tables of a service cost one call to the db service in each mode they
// are opened in, however many they are and however many actions open them.
//
// These handles are kept for as long as the instance lives, which is the
// transaction's context: they are not closed where a dispatch returns. For
// the service database the db service decides on who asks, the prefix and
// the mode, and on nothing a transaction can change; and it grants a
// service its own 8 bytes in a mode exactly when it grants a prefix under
// them in that mode. So a handle kept here is never one it would now
// refuse. (For the other databases that is not so, and they stay as they
// were: the answer for the native database and the block log follows the
// caller's code row, which a transaction can change.)
//
// AN INDEX SERVICE'S INSTANCE IS A BLOCK'S, not a transaction's: the node
// makes one at the service's first event of a block, and a new one after
// an event of the service that failed, on every node alike. There the node
// itself answers the open of the service's standard database. With the
// handle kept, the open is paid for by the first event an instance runs
// and by none after it, so the gas an event uses depends on its place in
// the block: the same on every node, since the life of the instance is.
//
// ONE HANDLE FOR EACH MODE: read (1), write (2) and both (3), reached by
// the mode's number. The node derives no handle with a mode the kept one
// does not have, so one handle of a lesser mode would not do. And one
// handle of both, narrowed for a table that only reads, would not do
// either: it would have to be asked of the db service for writing, and
// where the run mode allows no write (a query) that is refused, so a read
// that is granted today would fail. Each mode is asked for as itself, by
// the open that first wants it.
//
// They are beside the entries above, not among them, and are never
// replaced: three more handles this service may have open, which is why
// the bound at the head of this file leaves 44 where it left 47.
//
// The db service calls nobody, so this service is not entered again while
// it waits for a handle of its own range.
static mut OWN: core::mem::MaybeUninit<[native_raw::KvHandle; 4]> =
    core::mem::MaybeUninit::zeroed();
// Bit `mode` is set where OWN holds the handle of that mode.
static mut OWN_HELD: u8 = 0;
// The same instance (one linear memory, one set of native handles) runs
// every call to a service within a transaction context, including a
// recursive one. A dispatch that aborts leaves this above zero; that
// instance is never entered again (the transaction context fails, or its
// callers may not call anything further).
static mut DISPATCH_DEPTH: u32 = 0;

/// The start of an action dispatch. Until the matching
/// [kv_open_dispatch_leave] of the outermost dispatch, the handles the db
/// service grants are kept and a repeated open of the same
/// (db, prefix, mode) does not call it again. The handle of the service's
/// own range of the service database is kept longer: for the life of the
/// instance. Outside a dispatch nothing is kept or looked up. Called by
/// what `#[psibase::service]` generates.
///
/// # Safety
///
/// A service runs on one thread.
pub unsafe fn kv_open_dispatch_enter() {
    DISPATCH_DEPTH = DISPATCH_DEPTH.wrapping_add(1);
}

/// The end of an action dispatch: the kept handles are closed when the
/// outermost one ends, but for those of the service's own range of the
/// service database.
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
            let own = psibase::get_service().value;
            if DISPATCH_DEPTH == 0 {
                open_through_service(db, prefix, mode)
            } else if raw_db == DbId::Service as u32
                && (1..=3).contains(&raw_mode)
                && prefix.starts_with(&own.to_be_bytes())
            {
                // (the index is the mode, 1 to 3, of four places)
                let place = (core::ptr::addr_of_mut!(OWN) as *mut native_raw::KvHandle)
                    .add(raw_mode as usize);
                let bit = 1u8 << raw_mode;
                if OWN_HELD & bit == 0 {
                    *place = open_through_service(
                        db,
                        core::slice::from_raw_parts(prefix.as_ptr(), 8),
                        mode,
                    );
                    OWN_HELD |= bit;
                }
                native_raw::kvOpenAt(
                    *place,
                    prefix.as_ptr().add(8),
                    prefix.len() as u32 - 8,
                    mode,
                )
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
