//! What a table is kept in: ordered rows of bytes under keys of bytes, with
//! writes applied as a group and conditional on what was read.
//!
//! One implementation serves both kinds of table: a module keeps its
//! transient tables in one of these in linear memory, and a host keeps the
//! persistent ones in one of these that it loads from and saves to a file.

use crate::page::{
    page_of, window, Connection, Page, ScanConnection, ScanEdge, ScanPage, ScanPageInfo,
};
use crate::Result;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// One write of a group. `value: None` erases the row. With `check`, the
/// group is applied only if the row is now exactly `expect` (`None`: absent).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Write {
    pub table: String,
    pub key: Vec<u8>,
    pub value: Option<Vec<u8>>,
    pub check: bool,
    pub expect: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Store {
    pub tables: BTreeMap<String, BTreeMap<Vec<u8>, Vec<u8>>>,
}

impl Store {
    pub fn get(&self, table: &str, key: &[u8]) -> Option<Vec<u8>> {
        self.get_ref(table, key).map(<[u8]>::to_vec)
    }

    /// Borrow a stored row while preparing a host reply.
    pub fn get_ref(&self, table: &str, key: &[u8]) -> Option<&[u8]> {
        self.tables.get(table)?.get(key).map(Vec::as_slice)
    }

    /// A page of a table in key order; a row's cursor is the hex of its key.
    pub fn range(&self, table: &str, page: &Page) -> Result<Connection<Vec<u8>>> {
        static EMPTY: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        page_of(self.tables.get(table).unwrap_or(&EMPTY), page, |_, row| {
            row.clone()
        })
    }

    /// Reads the selected rows with binary cursors.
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
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: 0,
        })
    }

    /// Pack a binary page directly from borrowed keys and values.
    pub fn scan_packed(&self, table: &str, page: &ScanPage) -> Result<Vec<u8>> {
        static EMPTY: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        let window = window(self.tables.get(table).unwrap_or(&EMPTY), page)?;
        // Keep this borrowed wire shape in step with ScanConnection.
        let edges: Vec<_> = window
            .rows
            .into_iter()
            .map(|(k, v)| (v.as_slice(), k.as_slice()))
            .collect();
        let info = (
            window.has_next_page,
            window.has_previous_page,
            edges.first().map(|e| e.1).unwrap_or_default(),
            edges.last().map(|e| e.1).unwrap_or_default(),
        );
        Ok(psio::to_pssz(&(edges, info, 0u32)))
    }

    /// Applies all of `writes`, or none: `false` if a checked row is not as
    /// expected.
    pub fn apply(&mut self, writes: &[Write]) -> bool {
        for write in writes {
            if write.check && self.get_ref(&write.table, &write.key) != write.expect.as_deref() {
                return false;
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
        true
    }

    pub fn len(&self, table: &str) -> usize {
        self.tables.get(table).map_or(0, |t| t.len())
    }
}
