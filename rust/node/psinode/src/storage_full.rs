//! The storage-full stop (gap 12; `programs/psinode/main.cpp:1377-1382`,
//! `:1997-2023`, `:3159-3164`; gofractally/psibase#2322).
//!
//! A write the store has no room for is refused by the engine before it has
//! changed anything, and whoever made it sees a failed transaction, block
//! or request. None of them can make room, so the node stops: the run loop
//! is left, everything is stopped in order and the store is closed. It
//! opens again as it is, and goes on once `database-max-size` is raised or
//! the disk has room.
//!
//! The words are the C++ node's, at severity `critical`: one line when the
//! refusal is seen, one when the node has stopped. The exit status is 1.
//!
//! What is the Rust node's own (`SNAPSHOT-AND-BLOCKLOG.md`, "Storage full"):
//!
//! * the callback is installed as soon as the store is open, so a refusal
//!   while the node starts (reading the head, the start of the HTTP
//!   session, the usage counters) is reported the same way; the C++ node
//!   installs it later (`main.cpp:2004`) and ends such a start with the
//!   engine's text as an ordinary error;
//! * the loop is left at the end of the turn in which the refusal was
//!   seen, before anything else is handled. The C++ posts the stop to the
//!   chain's queue, behind whatever was posted before it.
//!
//! Nothing here is on the path of a block: the callback runs only when a
//! write was refused, and the loop reads one atomic flag per turn.

use psinode_native::db::SharedDatabase;
use psinode_storage::FullInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The node's last line after such a stop (`main.cpp:3161-3163`).
pub const STOPPED: &str =
    "Stopped because the database is full; see database-max-size and database-min-free-space";

/// The line for a refused write (`main.cpp:2009-2018`).
pub fn message(info: &FullInfo) -> String {
    if info.disk_bound {
        format!(
            "The database cannot grow: the disk has {} MiB free and database-min-free-space keeps {} MiB of it (database size {} MiB). Stopping.",
            info.disk_free_bytes >> 20,
            info.min_free_bytes >> 20,
            info.size_bytes >> 20
        )
    } else {
        format!(
            "The database has reached database-max-size: {} MiB of {} MiB. Stopping.",
            info.size_bytes >> 20,
            info.limit_bytes >> 20
        )
    }
}

/// The line for a block that had no room when the store's callback had not
/// reported the refusal (Rust only).
pub fn block_refused_message(block: &str, why: &str) -> String {
    format!("Block {block} was not executed because the database is full ({why}). Stopping.")
}

/// Whether a write of this run was refused for lack of room.
#[derive(Clone)]
pub struct Watch {
    seen: Arc<AtomicBool>,
    wake: Arc<tokio::sync::Notify>,
}

impl Watch {
    /// Has the store tell this watch (and the log, once) when a write is
    /// refused. The callback may run on any thread that writes.
    pub fn install(shared: &SharedDatabase) -> Watch {
        let watch = Watch {
            seen: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(tokio::sync::Notify::new()),
        };
        let (seen, wake) = (watch.seen.clone(), watch.wake.clone());
        shared.on_storage_full(move |info| {
            if seen.swap(true, Ordering::SeqCst) {
                return;
            }
            crate::logging::critical("psinode", &message(info));
            // A permit is kept if the loop is not waiting just now.
            wake.notify_one();
        });
        watch
    }

    pub fn seen(&self) -> bool {
        self.seen.load(Ordering::SeqCst)
    }

    /// The fork database did not execute a block because the store had no
    /// room for it (`ForkDb::refused_for_space`: the block's own typed
    /// error). The node stops for that whether or not the store's callback
    /// ran: a block that is neither executed nor invalid would otherwise
    /// be tried again each time a peer sends it. Says so once if the
    /// callback had not.
    pub fn block_refused(&self, block: &str, why: &str) {
        if self.seen.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::logging::critical("psinode", &block_refused_message(block, why));
        self.wake.notify_one();
    }

    /// Ends when a write has been refused: for the loop's `select!`, so
    /// that a refusal on another thread ends the loop's wait.
    pub async fn refused(&self) {
        if self.seen() {
            return;
        }
        self.wake.notified().await;
    }

    /// The end of the run: whatever still writes while the node is taken
    /// down is no longer reported, and a run that saw a refusal ends with
    /// [`STOPPED`] and status 1, whatever else it ended with (an error it
    /// ended with is the refused write's, and is logged before).
    pub fn finish(
        &self,
        shared: &SharedDatabase,
        result: Result<i32, String>,
    ) -> Result<i32, String> {
        shared.on_storage_full(|_| {});
        if !self.seen() {
            return result;
        }
        if let Err(message) = &result {
            log::error!(target: "psinode", "{message}");
        }
        crate::logging::critical("psinode", STOPPED);
        Ok(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_are_the_cpp_nodes() {
        let info = FullInfo {
            disk_bound: false,
            limit_bytes: 512 << 20,
            size_bytes: (480 << 20) + 12345,
            disk_free_bytes: 0,
            min_free_bytes: 1 << 30,
            what: String::new(),
        };
        assert_eq!(
            message(&info),
            "The database has reached database-max-size: 480 MiB of 512 MiB. Stopping."
        );
        let info = FullInfo {
            disk_bound: true,
            limit_bytes: 0,
            size_bytes: 300 << 20,
            disk_free_bytes: 1500 << 20,
            min_free_bytes: 1 << 30,
            what: String::new(),
        };
        assert_eq!(
            message(&info),
            "The database cannot grow: the disk has 1500 MiB free and database-min-free-space keeps 1024 MiB of it (database size 300 MiB). Stopping."
        );
    }

    /// A block the fork database had no room for stops the node also when
    /// the store's callback did not run (no callback installed at the time
    /// of the refusal): the watch is told by the loop, once.
    #[test]
    fn a_block_refused_for_space_is_seen_without_the_callback() {
        let watch = Watch {
            seen: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(tokio::sync::Notify::new()),
        };
        assert!(!watch.seen());
        watch.block_refused("0000002a", "store full");
        assert!(watch.seen());
        // again: nothing more
        watch.block_refused("0000002a", "store full");
        assert!(watch.seen());
        assert_eq!(
            block_refused_message("0000002a", "store full"),
            "Block 0000002a was not executed because the database is full (store full). Stopping."
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(5), watch.refused())
                .await
                .expect("the loop's wait ends");
        });
    }

    #[test]
    fn a_refusal_before_the_wait_is_not_lost() {
        let watch = Watch {
            seen: Arc::new(AtomicBool::new(false)),
            wake: Arc::new(tokio::sync::Notify::new()),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            // not refused: the wait does not end
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(20), watch.refused())
                    .await
                    .is_err()
            );
            let other = watch.clone();
            std::thread::spawn(move || {
                other.seen.store(true, Ordering::SeqCst);
                other.wake.notify_one();
            })
            .join()
            .unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), watch.refused())
                .await
                .expect("the refusal ends the wait");
            assert!(watch.seen());
        });
    }
}
