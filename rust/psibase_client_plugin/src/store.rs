//! What a table is kept in: ordered rows of bytes under keys of bytes, with
//! writes applied as a group and conditional on what was read.
//!
//! One implementation serves both kinds of table: a module keeps its
//! transient tables in one of these in linear memory, and a host keeps the
//! persistent ones in one of these that it loads from and saves to a file
//! (and holds to the mosts once, as it is loaded: [`Store::out_of_bounds`]).

use crate::page::{
    key_out_of_bounds, name_out_of_bounds, table_call_too_long, value_out_of_bounds, window,
    ScanConnection, ScanEdge, ScanPage, ScanPageInfo, MAX_PAGE_BYTES, MAX_WRITES,
};
use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// One write of a group. `value: None` erases the row. With `check`, the
/// group is applied only if the row is now exactly `expect` (`None`: absent).
///
/// The key is at most [`crate::page::MAX_KEY`] bytes, and the value and
/// the expected value each at most [`crate::page::MAX_VALUE`], held on the
/// type: a host that unpacks a group is refused a longer one. The table's
/// name is at most [`crate::page::MAX_TABLE_NAME`] bytes, held by
/// [`Write::out_of_bounds`] as it is in a get and in a scan, where the
/// name is the call's argument by itself. (The record's bytes are as they
/// were: the name has no bound on the type, and a value may be 8 MiB, so
/// its places stay 4 wide.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Write {
    pub table: String,
    #[psio(max = 1024)]
    pub key: Vec<u8>,
    #[psio(max = 8388608)]
    pub value: Option<Vec<u8>>,
    pub check: bool,
    #[psio(max = 8388608)]
    pub expect: Option<Vec<u8>>,
}

impl Write {
    /// Why this write is out of bounds, in fixed words; `None`: within
    /// them. Its table's name, its key, its value and the value it
    /// expects, each by its own rule ([`crate::page`]).
    pub fn out_of_bounds(&self) -> Option<&'static str> {
        name_out_of_bounds(&self.table)
            .or_else(|| key_out_of_bounds(&self.key))
            .or_else(|| self.value.as_deref().and_then(value_out_of_bounds))
            .or_else(|| self.expect.as_deref().and_then(value_out_of_bounds))
    }
}

/// The length of the body of `table_apply` for this group, as it packs:
/// psio counts it, nothing is packed.
fn apply_body_len(writes: &[Write]) -> usize {
    psio::pssz::PsszPack::<psio::Pssz>::pssz_size(&(writes,))
}

/// Why one group of writes (the argument of `table_apply`) is out of
/// bounds, in fixed words; `None`: within them. At most
/// [`MAX_WRITES`] writes; every one of them within its own bounds
/// ([`Write::out_of_bounds`]); and the group, as the call's arguments
/// pack, at most [`crate::page::MAX_TABLE_CALL`] bytes
/// ([`table_call_too_long`]). THE ONE STATEMENT OF THE RULE: [`Store::apply`]
/// holds a group to it before anything is written, [`crate::Table`] holds
/// a group for a persistent table to it before anything is sent, and a
/// host that keeps its rows otherwise calls it.
///
/// (A host holds the call's most FIRST, by the length that came and
/// before it unpacks: [`table_call_too_long`]. Here the group is already
/// in hand.)
pub fn writes_out_of_bounds(writes: &[Write]) -> Option<&'static str> {
    if writes.len() > MAX_WRITES {
        // The words say MAX_WRITES's figure a second time: a test holds
        // the two together (`a_group_is_at_most_1024_writes`).
        return Some("one group of table writes holds at most 1024 writes");
    }
    if let Some(words) = writes.iter().find_map(Write::out_of_bounds) {
        return Some(words);
    }
    // A body is longer than the bytes in it. Looking at their sum first
    // (which saturates) keeps the exact count below a sum of at most
    // 32 MiB and the places of at most 1024 writes: it cannot wrap on any
    // target.
    let bytes = writes.iter().fold(0usize, |sum, write| {
        sum.saturating_add(write.table.len())
            .saturating_add(write.key.len())
            .saturating_add(write.value.as_ref().map_or(0, Vec::len))
            .saturating_add(write.expect.as_ref().map_or(0, Vec::len))
    });
    table_call_too_long(bytes).or_else(|| table_call_too_long(apply_body_len(writes)))
}

/// THE STORE HOLDS THE MOSTS OF A TABLE CALL ITSELF ([`crate::page`]):
/// a table's name and a key in a read of one row, the name and the two
/// bounds in a page, and a whole group of writes
/// ([`writes_out_of_bounds`]). What is over one is REFUSED in that rule's
/// words, so a host that answers `table_get`, `table_scan` and
/// `table_apply` from one of these refuses without a check of its own to
/// remember. A refusal is an `Err` and never "no row" or "the condition
/// failed": a caller cannot take it for an answer.
///
/// WHAT THE CALLS DO NOT HOLD: THE ROWS ALREADY IN A STORE. A store that
/// was only ever written through [`Store::apply`] holds no name, key or
/// value over its most. One that was unpacked, or whose `tables` were
/// filled by hand, may: see [`Store::out_of_bounds`], which a host calls
/// once on a store it loads.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Store {
    pub tables: BTreeMap<String, BTreeMap<Vec<u8>, Vec<u8>>>,
}

/// A rule's words as the refusal they are; `None`: within the rule.
fn held(words: Option<&'static str>) -> Result<()> {
    words.map_or(Ok(()), |words| Err(Error::new(words)))
}

impl Store {
    /// THE RULE FOR A STORE A HOST LOADS. Why the rows this store HOLDS
    /// are out of bounds, in fixed words; `None`: all are within them. The
    /// first of: a table's name over [`crate::page::MAX_TABLE_NAME`] (a
    /// table of no rows has a name too), a key over
    /// [`crate::page::MAX_KEY`], a value over [`crate::page::MAX_VALUE`];
    /// each in that rule's own words ([`name_out_of_bounds`],
    /// [`key_out_of_bounds`], [`value_out_of_bounds`]).
    ///
    /// WHY IT IS NEEDED. The calls hold what they are HANDED, not what is
    /// already there. A store unpacks with no bound and its `tables` are
    /// open to whoever holds it, so a file that another build wrote, or
    /// another program, may hold a row that no call would have written.
    /// Nothing holds such a row afterwards: [`Self::get`] hands a longer
    /// value out, [`Self::scan`] hands it out alone, a page that selects
    /// a row under a longer key is refused every time, and no write can
    /// name that key to erase it.
    ///
    /// SO A HOST THAT LOADS A STORE, from a file or from any other place
    /// it did not write in this run, CALLS THIS ONCE, AT THE LOAD, and
    /// refuses the whole store in the words it is answered. It removes
    /// nothing by itself, and nothing moves older rows into the bounds: no
    /// chain's and no device's data is carried over from a build without
    /// these mosts, so a store that is refused is the person's to remove.
    /// A store that passes and is then written only through
    /// [`Self::apply`] stays within them.
    ///
    /// (It looks at every name, key and value's LENGTH once: no row is
    /// copied or unpacked. Neither the number of rows nor what a store
    /// holds altogether has a most.)
    pub fn out_of_bounds(&self) -> Option<&'static str> {
        let rows = || self.tables.values().flatten();
        self.tables
            .keys()
            .find_map(|name| name_out_of_bounds(name))
            .or_else(|| rows().find_map(|(key, _)| key_out_of_bounds(key)))
            .or_else(|| rows().find_map(|(_, value)| value_out_of_bounds(value)))
    }

    /// The row under `key`; `None`: there is none. A name or a key over
    /// its bound is refused: it is not "no row".
    pub fn get(&self, table: &str, key: &[u8]) -> Result<Option<Vec<u8>>> {
        held(name_out_of_bounds(table))?;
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
    /// The two ends of a page with no rows are none. A name or a bound
    /// over its most is refused.
    ///
    /// THE ROWS OF ONE PAGE ARE AT MOST [`MAX_PAGE_BYTES`] TOGETHER: the
    /// page ends before the row that would pass it, so it may hold FEWER
    /// ROWS THAN WERE ASKED FOR while more lie beyond; it then says so (a
    /// next page going forward, a previous one going backward), and its
    /// two ends are those of the rows it holds. See [`Self::scan_within`].
    pub fn scan(&self, table: &str, page: &ScanPage) -> Result<ScanConnection> {
        self.scan_within(table, page, MAX_PAGE_BYTES)
    }

    /// [`Self::scan`] with the most bytes of a page's rows given: for a
    /// host that hands out less at a time than [`MAX_PAGE_BYTES`], and for
    /// a test of the rule with rows of a few bytes. NEVER MORE than the
    /// constant: a larger figure is taken as the constant.
    ///
    /// The rows are taken from the end the scan reads from (the first
    /// rows going forward, the last going backward) for as long as their
    /// values together are within the most. THE FIRST OF THEM IS ALWAYS
    /// TAKEN, whatever its length: a page that selects a row never comes
    /// back empty, or a reader would stand still. Where the page ends
    /// early, rows lie beyond it on the side it was read towards, and the
    /// page says so.
    pub fn scan_within(
        &self,
        table: &str,
        page: &ScanPage,
        most_bytes: usize,
    ) -> Result<ScanConnection> {
        static EMPTY: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        held(name_out_of_bounds(table))?;
        let most = most_bytes.min(MAX_PAGE_BYTES);
        let window = window(self.tables.get(table).unwrap_or(&EMPTY), page)?;
        let (_, forward) = page.size()?;
        let within = |lengths: &mut dyn Iterator<Item = usize>| {
            let (mut bytes, mut rows) = (0usize, 0usize);
            for length in lengths {
                bytes = bytes.saturating_add(length);
                if rows > 0 && bytes > most {
                    break;
                }
                rows += 1;
            }
            rows
        };
        let mut lengths = window.rows.iter().map(|(_, value)| value.len());
        let taken = if forward {
            within(&mut lengths)
        } else {
            within(&mut lengths.rev())
        };
        let selected = window.rows.len();
        let cut = taken < selected;
        let rows = if forward {
            &window.rows[..taken]
        } else {
            &window.rows[selected - taken..]
        };
        let edges: Vec<_> = rows
            .iter()
            .map(|(k, v)| ScanEdge {
                node: (*v).clone(),
                cursor: (*k).clone(),
            })
            .collect();
        Ok(ScanConnection {
            page_info: ScanPageInfo {
                has_next_page: window.has_next_page || (forward && cut),
                has_previous_page: window.has_previous_page || (!forward && cut),
                start_cursor: edges.first().map(|e| e.cursor.clone()),
                end_cursor: edges.last().map(|e| e.cursor.clone()),
            },
            edges,
            block: 0,
        })
    }

    /// Applies all of `writes`, or none: `false` if a checked row is not as
    /// expected. A group out of its bounds ([`writes_out_of_bounds`]: too
    /// many writes, ANY write with a name, a key or a value over its
    /// most, or a group that packs to more than one call's most) is
    /// refused whole, before a condition is looked at and before anything
    /// is written.
    pub fn apply(&mut self, writes: &[Write]) -> Result<bool> {
        held(writes_out_of_bounds(writes))?;
        self.write(writes)
    }

    /// A group for a TRANSIENT table: the module's own memory, which no
    /// `table_apply` carries, so the group is not counted and is not held
    /// to a call's most. Every write is held to its own bounds, as in
    /// [`Self::apply`].
    pub(crate) fn apply_uncounted(&mut self, writes: &[Write]) -> Result<bool> {
        for write in writes {
            held(write.out_of_bounds())?;
        }
        self.write(writes)
    }

    /// The writes of a group that was looked at: all, or none.
    fn write(&mut self, writes: &[Write]) -> Result<bool> {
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
