//! THE MARKS: what a person did with their mail, kept on their own devices
//! and never sent to anybody else. One last-writer-wins map
//! (`chat_core::state::StateMap`), which two devices of the account merge.
//!
//! | key | value | means |
//! |---|---|---|
//! | `seen/<id>` | a time (8 bytes) | first read then; THE EARLIEST HOLDS on every device (the clock of "delete N after I read it") |
//! | `unread/<id>` | 1 | marked unread again after it was seen |
//! | `star/<id>` | 1 | starred |
//! | `box/<id>` | `a` `t` `s` | archived, in the trash, spam (absent: where it arrived) |
//! | `label/<id>/<name>` | 1 | it has the label |
//! | `labeldef/<name>` | a hue (2 bytes) | the label exists |
//! | `gone/<id>` | a time | deleted for good: never shown or fetched again |
//! | `rule/<n>` | a packed `Rule` | a rule |
//! | `spam-from/<account>` | 1 | mail from this account is spam |
//! | `ok-from/<account>` | 1 | never spam |

pub use chat_core::state::StateMap;

use crate::hex;
use crate::wire::{Id, MAX_LABEL};

pub const SEEN: &str = "seen/";
pub const UNREAD: &str = "unread/";
pub const STAR: &str = "star/";
pub const BOX: &str = "box/";
pub const LABEL: &str = "label/";
pub const LABELDEF: &str = "labeldef/";
pub const GONE: &str = "gone/";
pub const RULE: &str = "rule/";
pub const SPAM_FROM: &str = "spam-from/";
pub const OK_FROM: &str = "ok-from/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// Where it arrived: the inbox (or Sent, for one's own).
    #[default]
    Inbox,
    Archive,
    Trash,
    Spam,
}

impl Place {
    pub fn code(self) -> Option<&'static [u8]> {
        match self {
            Place::Inbox => None,
            Place::Archive => Some(b"a"),
            Place::Trash => Some(b"t"),
            Place::Spam => Some(b"s"),
        }
    }

    fn of(value: Option<&[u8]>) -> Place {
        match value {
            Some(b"a") => Place::Archive,
            Some(b"t") => Place::Trash,
            Some(b"s") => Place::Spam,
            _ => Place::Inbox,
        }
    }
}

pub fn key(prefix: &str, id: &Id) -> String {
    format!("{prefix}{}", hex(id))
}

pub fn label_key(id: &Id, label: &str) -> String {
    format!("{LABEL}{}/{label}", hex(id))
}

/// Whether text can be a label's name: 1 to 48 bytes, no `/`, no line
/// break, nothing but a space at either end.
pub fn label_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_LABEL && name.trim() == name && !name.contains(['/', '\n', '\r', '\0'])
}

/// What the marks say of one message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub read: bool,
    /// When it was first read.
    pub seen_ms: Option<u64>,
    pub starred: bool,
    pub place: Place,
    pub labels: Vec<String>,
    pub gone: bool,
}

pub fn facts(map: &StateMap, id: &Id) -> Facts {
    let seen_ms = map.time(&key(SEEN, id));
    let prefix = format!("{LABEL}{}/", hex(id));
    let mut labels: Vec<String> = map.prefix(&prefix).filter(|entry| !entry.deleted).map(|entry| entry.key[prefix.len()..].to_string()).collect();
    labels.sort();
    Facts {
        read: seen_ms.is_some() && map.get(&key(UNREAD, id)).is_none(),
        seen_ms,
        starred: map.get(&key(STAR, id)).is_some(),
        place: Place::of(map.get(&key(BOX, id))),
        labels,
        gone: map.get(&key(GONE, id)).is_some(),
    }
}

/// The labels that exist, with their hues, by name.
pub fn labels(map: &StateMap) -> Vec<(String, u16)> {
    let mut all: Vec<(String, u16)> = map
        .prefix(LABELDEF)
        .filter(|entry| !entry.deleted)
        .map(|entry| (entry.key[LABELDEF.len()..].to_string(), entry.value.get(..2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))))
        .collect();
    all.sort();
    all
}

/// When a message read at `seen_ms` is to be deleted on this account's
/// devices, by the receiver's own timer (`after_s` seconds after reading;
/// 0: never).
pub fn delete_at_ms(seen_ms: Option<u64>, after_s: u32) -> Option<u64> {
    (after_s != 0).then_some(())?;
    Some(seen_ms? + after_s as u64 * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Id = [1; 16];
    const B: Id = [2; 16];

    fn time(ms: u64) -> [u8; 8] {
        ms.to_le_bytes()
    }

    #[test]
    fn a_message_is_unread_until_seen_and_can_be_marked_unread_again() {
        let mut map = StateMap::new([9; 16]);
        assert!(!facts(&map, &A).read);
        map.set(&key(SEEN, &A), &time(5000));
        assert_eq!((facts(&map, &A).read, facts(&map, &A).seen_ms), (true, Some(5000)));
        map.set(&key(UNREAD, &A), &[1]);
        assert!(!facts(&map, &A).read);
        // Read again: the flag goes; the first time read holds.
        map.delete(&key(UNREAD, &A));
        map.set(&key(SEEN, &A), &time(9000));
        assert_eq!((facts(&map, &A).read, facts(&map, &A).seen_ms), (true, Some(5000)));
        assert!(!facts(&map, &B).read);
    }

    #[test]
    fn stars_places_and_labels() {
        let mut map = StateMap::new([9; 16]);
        map.set(&key(STAR, &A), &[1]);
        map.set(&key(BOX, &A), Place::Trash.code().unwrap());
        map.set(&label_key(&A, "Work"), &[1]);
        map.set(&label_key(&A, "Fractally"), &[1]);
        map.set(&label_key(&B, "Work"), &[1]);
        map.set(&format!("{LABELDEF}Work"), &20u16.to_le_bytes());
        let facts_a = facts(&map, &A);
        assert_eq!((facts_a.starred, facts_a.place, facts_a.labels.clone()), (true, Place::Trash, vec!["Fractally".to_string(), "Work".to_string()]));
        map.delete(&label_key(&A, "Work"));
        map.delete(&key(BOX, &A));
        map.delete(&key(STAR, &A));
        let facts_a = facts(&map, &A);
        assert_eq!((facts_a.starred, facts_a.place, facts_a.labels), (false, Place::Inbox, vec!["Fractally".to_string()]));
        assert_eq!(labels(&map), [("Work".to_string(), 20)]);
    }

    #[test]
    fn two_devices_that_marked_differently_end_equal_whatever_the_order() {
        let (mut phone, mut laptop) = (StateMap::new([1; 16]), StateMap::new([2; 16]));
        let mut sent = Vec::new();
        sent.extend(phone.set(&key(SEEN, &A), &time(7000)));
        sent.extend(phone.set(&key(STAR, &A), &[1]));
        let mut back = Vec::new();
        back.extend(laptop.set(&key(SEEN, &A), &time(3000)));
        back.extend(laptop.set(&key(BOX, &A), Place::Archive.code().unwrap()));
        back.extend(laptop.set(&label_key(&A, "Work"), &[1]));
        laptop.merge(&sent);
        phone.merge(&back);
        phone.merge(&back);
        assert_eq!(facts(&phone, &A), facts(&laptop, &A));
        let facts_a = facts(&phone, &A);
        assert_eq!((facts_a.seen_ms, facts_a.starred, facts_a.place), (Some(3000), true, Place::Archive), "the earliest time read holds");
        assert_eq!(phone.snapshot(), laptop.snapshot());
    }

    #[test]
    fn the_receivers_timer_counts_from_the_first_reading() {
        assert_eq!(delete_at_ms(Some(5000), 60), Some(65_000));
        assert_eq!(delete_at_ms(None, 60), None);
        assert_eq!(delete_at_ms(Some(5000), 0), None);
    }

    #[test]
    fn a_labels_name() {
        assert!(label_name("Work") && label_name("To do"));
        assert!(!label_name("") && !label_name("a/b") && !label_name(" x") && !label_name(&"x".repeat(49)));
    }
}
