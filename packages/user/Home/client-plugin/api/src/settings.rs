//! WHAT THE DOCK KEEPS AS AN ACCOUNT'S SETTINGS, as one typed packed
//! record: [`HomeSettings`]. How things look, what each app may do, and
//! the home screen as the person arranged it.
//!
//! This file is the record's ONE declaration. The page declares it again
//! in its own language and is held to this one by two files beside this
//! crate, which the plugin's `tests/record.rs` writes and compares:
//! `settings-vectors.txt` (records as text and as bytes) and
//! `settings.schema.json` (psio's schema of the record).
//!
//! THE RULES OF THE RECORD:
//! - `v` first, then members that are ALL optional. A new member goes at
//!   the end and is optional; none is taken out, moved or retyped. A
//!   member that is not set, with none set after it, takes no byte.
//! - AN APP IS ITS ACCOUNT'S NUMBER (8 bytes), never a text.
//! - ONE WRITTEN FORM PER VALUE. A map from apps is written as the list of
//!   its pairs in the ascending order of the apps' NUMBERS, which is not
//!   the order of their names. Bytes with the pairs in another order, or
//!   with an app twice, are no record: psio's reader refuses them.
//! - THE CAP. The record declares psio's cap, [`MOST`] bytes, and takes no
//!   more: psio refuses a packed form past it, on the way out and on the
//!   way in. Every list, map and text has a bound of its own besides, the
//!   page's own. The bounds do NOT add up to the cap (filled to their
//!   bounds the members would take far more): the cap holds the whole,
//!   and a person whose settings pass it is told that they are not kept.

use psibase_client_plugin::settings::Record;
use psibase_client_plugin::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// The most plain bytes of the record: the cap it declares.
pub const MOST: usize = 16_256;

/// How things look. The numbers are the record's and do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[repr(u8)]
pub enum Appearance {
    Dark = 0,
    Auto = 1,
    Light = 2,
}

/// A folder of apps on a page of the home screen.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[pssz(max_dynamic_data = 16256)]
pub struct Folder {
    /// What the view keys the folder by while it is renamed, moved and
    /// filled: the number of the page's `f:<n>`.
    pub id: u32,
    /// What the person called it: at most 120 BYTES (the page cuts a name
    /// at 30 characters; a character is at most 4 bytes).
    #[psio(max = 120)]
    pub name: String,
    /// Its apps, in order.
    #[psio(max = 1024)]
    pub apps: Vec<AccountNumber>,
}

/// What stands in one place of a page: an app, or a folder of apps.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Slot {
    App(AccountNumber),
    Folder(Folder),
}

/// The home screen as the person arranged it: pages, each an ordered list
/// of what stands on it. Nothing of a device's screen is here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[pssz(max_dynamic_data = 16256)]
pub struct Launcher {
    #[psio(max = 1024, element(max = 1024))]
    pub pages: Vec<Vec<Slot>>,
}

/// The dock's settings of one account.
///
/// (`favourites`, which the page's older form names, is not here: nothing
/// writes it.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[pssz(max_dynamic_data = 16256)]
pub struct HomeSettings {
    /// The version of what the members MEAN: 1.
    pub v: u8,
    pub appearance: Option<Appearance>,
    /// "May reach me when closed", app by app, where the account said so.
    #[psio(max = 64)]
    pub reach: Option<BTreeMap<AccountNumber, bool>>,
    /// "May use the camera and microphone", app by app, where the account
    /// said so.
    #[psio(max = 64)]
    pub media: Option<BTreeMap<AccountNumber, bool>>,
    /// "May ask for approvals", app by app, where the account said so.
    #[psio(max = 64)]
    pub asks: Option<BTreeMap<AccountNumber, bool>>,
    /// "Asked and not allowed", app by app: the domains the person
    /// refused, in the order they refused them. A domain is at most 253
    /// bytes; what a domain is, the page and the Hosts registry say.
    #[psio(max = 64, values(max = 16, element(max = 253)))]
    pub hosts_refused: Option<BTreeMap<AccountNumber, Vec<String>>>,
    pub launcher: Option<Launcher>,
}

impl Record for HomeSettings {
    const NAME: &'static str = crate::SETTINGS_FILE;
    const MOST: usize = MOST;
}
