//! A flush of the store that failed (gofractally/psitri#64).
//!
//! When an `msync`, an `fsync` or the write protection of a sync fails, what
//! the device holds is unknown, and asking again proves nothing. The C++
//! engine ends the process there, with exit code 74. The Rust engine is a
//! library and does not: the failure becomes the store's
//! (`psitri::Error::FlushFailed`), every later commit, sync and close of
//! that store answers with it, and whoever owns the process is expected to
//! end it with the same code.
//!
//! This is where the adapter remembers it. Every engine error that crosses
//! the boundary is looked at once ([`note`], from `From<psitri::Error>`), and
//! so is the answer of the close at the end, which is the only place a
//! failure of the compactor's own flush shows when no commit came after it.
//! The record is the process's, not one store's: a node has one store, and a
//! process that has seen one flush fail should end whichever store it was.
//! It is never cleared.

use std::sync::OnceLock;

/// What the process ends with: C++ `sal::durable_io_failure_exit_code`,
/// Rust `sal::FLUSH_FAILURE_EXIT_CODE` (compared in this crate's tests).
pub const EXIT_CODE: i32 = 74;

static FAILURE: OnceLock<String> = OnceLock::new();

/// Remembers `error` if it is the store's flush failure. The first one is
/// kept.
pub fn note(error: &psitri::Error) {
    if error.is_flush_failure() {
        let _ = FAILURE.set(error.to_string());
    }
}

/// The engine's text of the first flush failure this process saw, if any.
pub fn seen() -> Option<&'static str> {
    FAILURE.get().map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_code_is_the_engines() {
        assert_eq!(EXIT_CODE, sal::FLUSH_FAILURE_EXIT_CODE);
    }

    /// One test, because the record is the process's: nothing is seen
    /// before, another error is not one, the failure is kept through the
    /// adapter's own conversion, and the first is the one that stays.
    #[test]
    fn a_flush_failure_is_kept_and_nothing_else_is() {
        assert_eq!(seen(), None);
        let other: crate::Error = psitri::Error::InvalidArgument("no".into()).into();
        assert!(!other.is_flush_failure());
        assert_eq!(seen(), None);
        let failed = |operation, os_error| psitri::Error::FlushFailed {
            operation,
            path: "/store/data/segs".into(),
            os_error,
        };
        let text = failed("fsync", 5).to_string();
        let error: crate::Error = failed("fsync", 5).into();
        assert!(error.is_flush_failure());
        assert_eq!(seen(), Some(text.as_str()));
        note(&failed("msync", 28));
        assert_eq!(seen(), Some(text.as_str()));
    }
}
