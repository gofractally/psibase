//! Starting a binary this test process has just copied.
//!
//! Linux refuses to run a file that any process holds open for writing
//! ("Text file busy"). A test copies the node into its own directory and
//! runs the copy; while the copy is being written, another test's thread
//! may start a process, and until that new process has replaced itself it
//! holds every file this one had open, the half-written copy among them.
//! The refusal passes within moments, so the start is tried again.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// `command.spawn()`, tried again for as long as the file is busy (at
/// most ten seconds).
pub fn spawn(command: &mut Command) -> Child {
    let started = Instant::now();
    loop {
        match command.spawn() {
            Ok(child) => return child,
            Err(e)
                if e.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && started.elapsed() < Duration::from_secs(10) =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("cannot start {:?}: {e}", command.get_program()),
        }
    }
}
