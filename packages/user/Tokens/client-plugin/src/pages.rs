//! Rows of the user's lists beyond what the plugin keeps.
//!
//! The plugin's tables hold each list as far as its view does (the first
//! page of the subscription's answer, kept current by events, and how far
//! that reaches: `View::reach`). Rows after that are read from the
//! service's same root connections, a page at a time, at a block: they
//! are NOT folded with events. A view that shows such a page reads it
//! again when the wallet takes a movement.
//!
//! Where a list goes on is the view's own reach (`logic::held_through`),
//! which needs no query: never where the node's first page ends now,
//! which moves as rows inside the page come and go. The query's text and
//! the reading of its answer are `logic`'s (`list_page_query`,
//! `list_page_from_json`); this module is only the plugin's cursor.

/// The mark of a cursor that continues at the node, after the plugin's
/// tables: `n:<list>:<the service's cursor>`. (A table's cursor is hex.)
pub const NODE: &str = "n:";

/// Where a list is continued: in which of the lists a method joins (by
/// index), and after which of the service's cursors (empty: after what
/// the plugin's view holds of that list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    pub list: usize,
    pub cursor: String,
}

impl At {
    pub fn parse(cursor: &str) -> Option<At> {
        let rest = cursor.strip_prefix(NODE)?;
        let (list, cursor) = rest.split_once(':')?;
        Some(At {
            list: list.parse().ok()?,
            cursor: cursor.to_string(),
        })
    }
    pub fn text(&self) -> String {
        format!("{NODE}{}:{}", self.list, self.cursor)
    }
}
