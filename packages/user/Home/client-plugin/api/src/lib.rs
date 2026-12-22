//! The interface of the dock's client plugin (`home`'s
//! `/client/client-plugin.wasm`).
//!
//! The dock keeps ONE thing for an account: its settings (how things
//! look, the favourites), as every app keeps its settings: a file in the
//! user's own files, `@<user>/apps/home/preferences`, whose bytes the
//! vault sealed (common-lib `settings.ts`). This plugin is how the dock's
//! page reaches that file: through the Files app's client plugin, as one
//! app asks another, so that Files sees `home` asking and holds it to
//! `home`'s folder and quota.
//!
//! The bytes are whatever the page hands over: the vault's sealed bytes.
//! Nothing here seals, opens or reads them, and no key is anywhere near.
//! Every method is for the dock's own page and no other caller.
//!
//! MORE THAN ONE WRITER CHANGES THE FILE: the page on each of a person's
//! devices, and the terminal. So it is read WITH THE ID IT WAS READ AT
//! (`settings_file`) and written by naming that id (`settings_write_if`),
//! which is Files' conditional write: the chain takes the write only while
//! the file is still what the writer read, and a writer that came second
//! is answered [`SettingsWrite::Changed`]. It then reads again, puts ITS
//! one change into what is there now and writes again. `settings_read` and
//! `settings_write` are the pair from before that: a write that replaces
//! whatever is there, unseen. They stay until the page has moved.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// What the settings ARE, as one typed packed record. (The file's bytes are
/// still whatever the page hands over: the page does not write this record
/// yet.)
pub mod settings;

pub const SERVICE: &str = "home";
/// The file's name in the dock's folder of the user's files.
pub const SETTINGS_FILE: &str = "preferences";
/// The most bytes of the file: the dock's folder is small.
pub const MAX_SETTINGS: usize = 32 * 1024;

/// What `settings_write` says where the user has not let the dock keep
/// files (they ended its folder in Files): an error of this kind. The
/// dock asks nobody; its settings stay on the device.
pub const NO_FOLDER: &str = "no-folder";

/// The settings file WITH THE ID IT WAS READ AT (`settings_file`): the
/// vault's sealed bytes, and what a writer names as `was` to
/// `settings_write_if`.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SettingsFile {
    /// The file's content id in binary, as Files answers it (36 bytes).
    /// Nothing is read out of it: it is handed back as it came.
    pub id: [u8; 36],
    pub bytes: Vec<u8>,
}

/// What `settings_write_if` answers. Both are answers, not failures.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum SettingsWrite {
    /// Written: the id of the file as it is now, which is the `was` of
    /// this writer's next write.
    Written([u8; 36]),
    /// NOT written, and nothing was changed: the file is not what the
    /// writer read. With it, the id the file has now (none: no file is
    /// there). The writer reads again (`settings_file`), puts its change
    /// into what it reads and writes again; nothing is tried again here.
    Changed(Option<[u8; 36]>),
}

interface! {
    pub trait Api = "home" {
        fn login(user: String, service: String, chain: String);

        /// The settings file's bytes. None: there is none. Asks nobody.
        fn settings_read() -> Option<Vec<u8>>;
        /// Puts these bytes in the settings file's place: one
        /// transaction, paid from the user's fuel. Asks nobody: where the
        /// dock has no folder in the user's files the error's kind is
        /// [`NO_FOLDER`].
        fn settings_write(bytes: Vec<u8>);

        /// The settings file's bytes WITH THE ID THEY WERE READ AT, from
        /// one read. None: there is none. Asks nobody.
        fn settings_file() -> Option<SettingsFile>;
        /// `settings_write`, NOT DONE WHERE THE FILE CHANGED SINCE THE
        /// WRITER READ IT. `was`: the id `settings_file` answered, or none
        /// where it answered that there is no file (the write then makes
        /// the file, and is not done where one is there). The chain
        /// decides, in the write's own transaction: of two writers that
        /// read the same file, one is answered `Changed`. The size, the
        /// [`NO_FOLDER`] refusal and the cost are `settings_write`'s.
        fn settings_write_if(bytes: Vec<u8>, was: Option<[u8; 36]>) -> SettingsWrite;
    }
}
