//! The list as a text the user can save and give back: how it moves to
//! another device.
//!
//! Written: JSON,
//! `{"format":"psibase-contacts","version":1,"contacts":[{"account":…,"nickname":…,"note":…,"addedAt":…}]}`.
//!
//! Read: that; or a bare JSON array of such objects (the form the old
//! Profiles plugin's list had: `account`, `nickname`, `email`, `phone`,
//! where an email and a phone number go into the note); or plain lines,
//! one contact each, `account, nickname, note` (the nickname and the note
//! may be left out; a line that is empty or begins with `#` is skipped).

use crate::Kept;
use serde_json::{json, Value};

pub const FORMAT: &str = "psibase-contacts";

/// A contact as a text names it, before anything is checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub account: String,
    pub nickname: String,
    pub note: String,
    /// Seconds since 1970; 0: the text does not say.
    pub added_at: u64,
}

pub fn write(rows: &[Kept]) -> String {
    let contacts: Vec<Value> = rows
        .iter()
        .map(|row| json!({ "account": row.account, "nickname": row.nickname, "note": row.note, "addedAt": row.added_at }))
        .collect();
    let mut text = serde_json::to_string_pretty(
        &json!({ "format": FORMAT, "version": 1, "contacts": contacts }),
    )
    .unwrap_or_default();
    text.push('\n');
    text
}

fn word(item: &Value, name: &str) -> String {
    item.get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn from_json(value: &Value) -> Result<Vec<Entry>, String> {
    let items = match value {
        Value::Array(items) => items,
        Value::Object(object) => match object.get("contacts") {
            Some(Value::Array(items)) => items,
            _ => {
                return Err("That text has no list of contacts in it (no \"contacts\").".to_string())
            }
        },
        _ => return Err("That text is not a list of contacts.".to_string()),
    };
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        if !item.is_object() || item.get("account").and_then(Value::as_str).is_none() {
            return Err("One of the contacts in that text has no account.".to_string());
        }
        let mut note = word(item, "note");
        // The old list's email and phone number: kept, in the note.
        for (name, label) in [("email", "email"), ("phone", "phone")] {
            let more = word(item, name);
            if !more.is_empty() {
                if !note.is_empty() {
                    note.push_str("; ");
                }
                note.push_str(&format!("{label}: {more}"));
            }
        }
        let added_at = item
            .get("addedAt")
            .or_else(|| item.get("added_at"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        entries.push(Entry {
            account: word(item, "account"),
            nickname: word(item, "nickname"),
            note,
            added_at,
        });
    }
    Ok(entries)
}

fn from_lines(text: &str) -> Vec<Entry> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(3, ',').map(|part| part.trim().to_string());
            Entry {
                account: parts.next().unwrap_or_default(),
                nickname: parts.next().unwrap_or_default(),
                note: parts.next().unwrap_or_default(),
                added_at: 0,
            }
        })
        .collect()
}

/// The contacts a text names; or, in words, why it is not a list.
pub fn read(text: &str) -> Result<Vec<Entry>, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("There is nothing in that text.".to_string());
    }
    if text.starts_with('{') || text.starts_with('[') {
        let value: Value = serde_json::from_str(text).map_err(|_| {
            "That text is cut off or was changed: it cannot be read as a list of contacts."
                .to_string()
        })?;
        return from_json(&value);
    }
    Ok(from_lines(text))
}
