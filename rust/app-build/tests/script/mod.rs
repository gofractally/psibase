//! A script that a test writes and then runs.
//!
//! THE TEST PROGRAM NEVER HAS SUCH A FILE OPEN FOR WRITING. The tests of
//! one program run on several threads of one process. While one thread has
//! a file open for writing, another may start a program, and the child it
//! makes holds a copy of every open file until it has become that program.
//! A script that is closed and run in that moment is refused by Linux,
//! because a process still has it open for writing: "Text file busy (os
//! error 26)". So another process writes the script. The file is open for
//! writing in that process alone, and it has ended when `write` returns:
//! nothing a thread of this program starts can hold the file.
//!
//! Every program a test writes and runs is written here. A file that is
//! only read (a source, a description) is written as any other.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// `text` becomes the file `path`, which can be run. Its folder is there.
pub fn write(path: &Path, text: &str) {
    // (`$1` the file, `$2` its text, whole: the shell's own `printf`)
    let ended = Command::new("/bin/sh")
        .args(["-c", "printf %s \"$2\" > \"$1\"", "sh"])
        .arg(path)
        .arg(text)
        .status()
        .unwrap_or_else(|e| panic!("/bin/sh could not be run: {e}"));
    assert!(
        ended.success(),
        "{} was not written: {ended}",
        path.display()
    );
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
