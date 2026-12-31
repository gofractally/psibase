//! What a table is kept in: ordered rows of bytes under keys of bytes, with
//! writes applied as a group and conditional on what was read.
//!
//! One implementation serves both kinds of table: a module keeps its
//! transient tables in one of these in linear memory, and a host keeps the
//! persistent ones in one of these that it loads from and saves to a file.

use crate::page::{key_out_of_bounds, window, ScanConnection, ScanEdge, ScanPage, ScanPageInfo};
use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// One write of a group. `value: None` erases the row. With `check`, the
/// group is applied only if the row is now exactly `expect` (`None`: absent).
///
/// The key is at most [`crate::page::MAX_KEY`] bytes, held on the type: a
/// host that unpacks a group is refused a longer one. (The record's bytes
/// are as they were: `value` has no bound, so its places stay 4 wide.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Write {
    pub table: String,
    #[psio(max = 1024)]
    pub key: Vec<u8>,
    pub value: Option<Vec<u8>>,
    pub check: bool,
    pub expect: Option<Vec<u8>>,
}

/// THE STORE HOLDS A KEY'S BOUND ITSELF, in a read of one row, in a page
/// and in a group of writes: a key over [`crate::page::MAX_KEY`] bytes is
/// REFUSED in the rule's words ([`key_out_of_bounds`]), so a host that
/// answers `table_get`, `table_scan` and `table_apply` from one of these
/// refuses it without a check of its own to remember. A refusal is an
/// `Err` and never "no row" or "the condition failed": a caller cannot
/// take it for an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Store {
    pub tables: BTreeMap<String, BTreeMap<Vec<u8>, Vec<u8>>>,
}

/// A rule's words as the refusal they are; `None`: within the rule.
fn held(words: Option<&'static str>) -> Result<()> {
    words.map_or(Ok(()), |words| Err(Error::new(words)))
}

impl Store {
    /// The row under `key`; `None`: there is none. A key over its bound
    /// is refused: it is not "no row".
    pub fn get(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        held(key_out_of_bounds(key))?;
        Ok(self
            .tables
            .get(table)
            .and_then(|rows| rows.get(key))
            .cloned())
    }

    /// The rows a scan selects, in key order: each with its key as its
    /// cursor, in bytes. What a host answers `table_scan` with, and what a
    /// transient table is read by: THE ONE WAY A TABLE'S PAGE IS READ. (A
    /// page by text cursors is this one, asked with the keys the texts
    /// stand for and handed on with [`ScanConnection::into_connection`].)
    /// The two ends of a page with no rows are none.
    pub fn scan(&self, table: &str, page: &ScanPage) -> Result<ScanConnection> {
        static EMPTY: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        let window = window(self.tables.get(table).unwrap_or(&EMPTY), page)?;
        let edges: Vec<_> = window
            .rows
            .into_iter()
            .map(|(k, v)| ScanEdge {
                node: v.clone(),
                cursor: k.clone(),
            })
            .collect();
        Ok(ScanConnection {
            page_info: ScanPageInfo {
                has_next_page: window.has_next_page,
                has_previous_page: window.has_previous_page,
                start_cursor: edges.first().map(|e| e.cursor.clone()),
                end_cursor: edges.last().map(|e| e.cursor.clone()),
            },
            edges,
            block: 0,
        })
    }

    /// Applies all of `writes`, or none: `false` if a checked row is not as
    /// expected. A group with a key over its bound in ANY of its writes is
    /// refused whole, before a condition is looked at and before anything
    /// is written.
    pub fn apply(&mut self, writes: &[Write]) -> Result<bool> {
        for write in writes {
            held(key_out_of_bounds(&write.key))?;
        }
        for write in writes {
            if write.check && self.get(&write.table, &write.key)? != write.expect {
                return Ok(false);
            }
        }
        for write in writes {
            let table = self.tables.entry(write.table.clone()).or_default();
            match &write.value {
                Some(value) => {
                    table.insert(write.key.clone(), value.clone());
                }
                None => {
                    table.remove(&write.key);
                }
            }
        }
        Ok(true)
    }

    pub fn len(&self, table: &str) -> usize {
        self.tables.get(table).map_or(0, |t| t.len())
    }
}
