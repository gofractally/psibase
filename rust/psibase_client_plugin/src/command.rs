//! A command: a method of a client plugin made to be asked in one line
//! by a person or a script, with nothing drawn.
//!
//! A convention, like [`crate::card`]: a plugin that has commands names
//! their methods `cmd_<word>`, each answering a [`Progress`]. A host with
//! a command line offers them under the app's name (the terminal client:
//! `clpsi <app> <word> …`):
//!
//! - the method's parameters are the command's options, by name, and its
//!   words in order (`clpsi ipfs ls @bob/site`, `--to @me/docs`);
//! - the words left over are files of the device that the user named on
//!   the command line: the host takes them as CHOSEN by the user, and
//!   they are what the plugin's next [`crate::host::pick_files`] answers
//!   (no chooser is shown); `-o <file>` is likewise what its next
//!   [`crate::host::save_file`] answers. The plugin sees handles, as ever;
//! - a command that takes long does a part of its work in each call and
//!   says so: `done` false. The host prints the lines and asks
//!   [`NEXT`] (`cmd_next() -> Progress`) until it is done. No call waits
//!   longer than a request may; nothing is polled between;
//! - a failure is the call's failure, in words.
//!
//! `cmd_help() -> Progress` is the app's own word on its commands.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// What a command said since it was last asked, and whether it is over.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Progress {
    /// For the person: printed as they are, one a line.
    pub lines: Vec<String>,
    pub done: bool,
}

impl Progress {
    pub fn done(lines: Vec<String>) -> Progress {
        Progress { lines, done: true }
    }
    pub fn more(lines: Vec<String>) -> Progress {
        Progress { lines, done: false }
    }
}

/// What a command's method is called: `cmd_` and the word, `-` as `_`.
pub const PREFIX: &str = "cmd_";
/// The method that goes on with the command that is running.
pub const NEXT: &str = "cmd_next";

/// The method of the command `word`.
pub fn method_of(word: &str) -> String {
    format!("{PREFIX}{}", word.replace('-', "_"))
}
