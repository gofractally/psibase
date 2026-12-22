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
//! THE RULES OF THE RECORD (those of every settings record,
//! `psibase_client_plugin::settings`, and its own):
//! - `v` first, then members that are ALL optional. A new member goes at
//!   the end and is optional; none is taken out, moved or retyped. A
//!   member that is not set, with none set after it, takes no byte.
//! - A NEW CASE NEEDS A NEW `v`: a fourth [`Appearance`], a third
//!   [`Slot`]. A build that does not know a case cannot skip it; with a
//!   new `v` it answers that the settings are a newer version's, which
//!   the page can word, and with the same `v` the bytes would only be no
//!   record to it.
//! - AN APP IS ITS ACCOUNT'S NUMBER (8 bytes), never a text.
//! - ONE WRITTEN FORM PER VALUE. A map from apps is written as the list of
//!   its pairs in the ascending order of the apps' NUMBERS, which is not
//!   the order of their names. Bytes with the pairs in another order, or
//!   with an app twice, are no record: psio's reader refuses them.
//! - THE CAP. The record declares psio's cap, 65,535 bytes, and takes no
//!   more: psio refuses a packed form past it, on the way out and on the
//!   way in. It is the record's most (`Record::MOST`, taken from the
//!   declaration) and THE REAL LIMIT OF THE WHOLE. 65,535 is the largest
//!   cap for which psio writes a record's header and offsets in two
//!   bytes: one more is the next class, four bytes, and other bytes for
//!   every record. The folder and the launcher inside it declare the
//!   same.
//!   WHAT IT HOLDS: 1024 apps, each with a place on the home screen and
//!   its three flags set, are 48,153 bytes (`tests/record.rs` measures
//!   it).
//!   EACH MEMBER'S BOUND IS ITS OWN SANITY LIMIT, and "apps" is one
//!   number, 1024, wherever a member is app by app. The bounds do NOT
//!   add up to the cap: filled to their bounds the members would take
//!   far more, and a person whose settings pass the cap is told that
//!   they are not kept.
//!   THE CAP IS RAISED ONLY TOGETHER WITH A NEW `v`, AND NEVER LOWERED.
//!   There is no higher cap of its class: a higher one is four bytes
//!   for the header and each offset, another layout for every record.
//!   Of such bytes a build of THIS record says that they are too large
//!   where they are longer than 65,535 (the size is judged first). Of
//!   the others it does not find the `v` where it looks, so to it
//!   they are no record (psio's refusal: the settings module's tests
//!   hold that). Neither way can it say that they are a newer
//!   version's. Lowered, a build would refuse what was written under
//!   this cap.

use psibase_client_plugin::settings::Record;
use psibase_client_plugin::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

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
#[pssz(max_dynamic_data = 65535)]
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
#[pssz(max_dynamic_data = 65535)]
pub struct Launcher {
    #[psio(max = 1024, element(max = 1024))]
    pub pages: Vec<Vec<Slot>>,
}

/// The dock's settings of one account.
///
/// (`favourites`, which the page's older form names, is not here: nothing
/// writes it.)
///
/// (It is psio's JSON text too, `JsonText`: the vectors file has each
/// record as text, and the terminal's settings view prints the record.)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[pssz(max_dynamic_data = 65535)]
pub struct HomeSettings {
    /// The version of what the members MEAN: [`Record::V`], 1.
    pub v: u8,
    pub appearance: Option<Appearance>,
    /// "May reach me when closed", app by app, where the account said so.
    /// (At most 1024 apps, here and in the three maps below: the one
    /// number for "apps".)
    #[psio(max = 1024)]
    pub reach: Option<BTreeMap<AccountNumber, bool>>,
    /// "May use the camera and microphone", app by app, where the account
    /// said so.
    #[psio(max = 1024)]
    pub media: Option<BTreeMap<AccountNumber, bool>>,
    /// "May ask for approvals", app by app, where the account said so.
    #[psio(max = 1024)]
    pub asks: Option<BTreeMap<AccountNumber, bool>>,
    /// "Asked and not allowed", app by app: the domains the person
    /// refused, in the order they refused them: at most 16 for an app. A
    /// domain is at most 253 bytes; what a domain is, the page and the
    /// Hosts registry say.
    #[psio(max = 1024, values(max = 16, element(max = 253)))]
    pub hosts_refused: Option<BTreeMap<AccountNumber, Vec<String>>>,
    pub launcher: Option<Launcher>,
}

impl Record for HomeSettings {
    const V: u8 = 1;
    fn v(&self) -> u8 {
        self.v
    }
}

/// The record with nothing set: of the version this build knows, so that
/// it is one that can be written.
impl Default for HomeSettings {
    fn default() -> HomeSettings {
        HomeSettings {
            v: <HomeSettings as Record>::V,
            appearance: None,
            reach: None,
            media: None,
            asks: None,
            hosts_refused: None,
            launcher: None,
        }
    }
}
