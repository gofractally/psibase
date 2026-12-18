//! Bytes: the layout shared by every service that emits events.

pub use event_wire::bytes::{Reader, Writer};

use crate::Handle;

/// A file's handle: its 36 bytes, as they are.
pub fn put_handle(w: &mut Writer, handle: &Handle) {
    w.0.extend_from_slice(handle);
}

/// Reads what [`put_handle`] wrote; `None` where fewer than 36 bytes are
/// left.
pub fn handle(r: &mut Reader<'_>) -> Option<Handle> {
    let (head, tail) = r.0.split_at_checked(36)?;
    r.0 = tail;
    head.try_into().ok()
}
