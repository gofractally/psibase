//! The live events: what tells an open page that something it shows
//! changed. None is stored; every one reports something already in a table.

use crate::rows::Account;
use event_wire::Audience;
use psio::{PsszPack, PsszUnpack, ToPsszSchema};

/// Content of a topic changed, or (topic 0) a community's lists. Public
/// and opaque: it names what to fetch and carries no content, since a
/// members-only community's readers are more than an audience holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Changed {
    pub community: u32,
    pub topic: u32,
}

/// The reader's notifications in a community changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Noticed {
    pub community: u32,
}

/// The reader's own membership: its whole new value. `present` false: the row is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Membership {
    pub community: u32,
    pub present: bool,
    pub member_no: u32,
    pub role: u8,
    pub standing: u8,
    pub until: u32,
}

/// Who can see or join changed, or the name, icon, description or categories did.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Settings {
    pub community: u32,
    pub flags: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Changed(Changed),
    Noticed(Vec<Account>, Noticed),
    Membership(Account, Membership),
    Settings(Settings),
}

pub mod index {
    pub const CHANGED: u8 = 0;
    pub const NOTICED: u8 = 1;
    pub const MEMBERSHIP: u8 = 2;
    pub const SETTINGS: u8 = 3;
}

impl Event {
    /// The record the node's `emitEvent` takes; none for an event that
    /// would reach nobody.
    pub fn pack(&self) -> Option<Vec<u8>> {
        Some(match self {
            Event::Changed(e) => {
                event_wire::pack(&Audience::Public, index::CHANGED, &psio::to_pssz(e))
            }
            Event::Noticed(to, e) => {
                if to.is_empty() {
                    return None;
                }
                event_wire::pack(&Audience::of(to), index::NOTICED, &psio::to_pssz(e))
            }
            Event::Membership(to, e) => {
                event_wire::pack(&Audience::of(&[*to]), index::MEMBERSHIP, &psio::to_pssz(e))
            }
            Event::Settings(e) => {
                event_wire::pack(&Audience::Public, index::SETTINGS, &psio::to_pssz(e))
            }
        })
    }
}
