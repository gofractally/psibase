//! What a table is kept in: ordered rows of bytes under keys of bytes, with
//! writes applied as a group and conditional on what was read.
//!
//! One implementation serves both kinds of table: a module keeps its
//! transient tables in one of these in linear memory, and a host keeps the
//! kept ones (its two buckets, [`Bucket`]) in one of these that it loads
//! from and saves to a file.
//!
//! Here too is what a host and a module say to each other about WHERE a
//! kept table is: the bucket's word in every table call ([`TableBucket`],
//! [`Buckets`]), and the host's word that rows changed under a module
//! ([`Changed`]).

use crate::page::{page_of, Connection, Page};
use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

/// One of the two buckets a host keeps a plugin's tables in. A kept table
/// says which in its declaration (`table!`), and there is no default: the
/// plugin's author chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bucket {
    /// This device: what is about this device or this session (a device's
    /// own id, a read position, a cache of what the network holds, a
    /// request that waits for an answer on this screen).
    Local,
    /// All devices of this user: the person's own opinion, choice or list,
    /// which they expect on every device (contacts, remembered permissions,
    /// settings).
    Shared,
}

impl Bucket {
    /// The word a declaration says and every table call carries.
    pub const fn word(self) -> &'static str {
        match self {
            Bucket::Local => "local",
            Bucket::Shared => "shared",
        }
    }

    /// The bucket a word names; none for any other word.
    pub fn of_word(word: &str) -> Option<Bucket> {
        match word {
            "local" => Some(Bucket::Local),
            "shared" => Some(Bucket::Shared),
            _ => None,
        }
    }
}

impl std::fmt::Display for Bucket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.word())
    }
}

/// A table and the word of the bucket it is kept in ([`Bucket::word`]):
/// what `table_apply` says of every table its writes name.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TableBucket {
    pub table: String,
    pub bucket: String,
}

/// The host's word to a plugin that rows of one of ITS kept tables changed
/// under it: another instance of the same plugin, for the same user on the
/// same network (another tab, another frame), wrote them. It names the
/// table and the keys of the rows that were written or removed; no row
/// travels with it: the plugin reads what it wants, as it reads any row.
/// `keys` empty: more rows changed than a host lists ([`MAX_CHANGED_KEYS`]);
/// any row of the table may have.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Changed {
    pub table: String,
    pub keys: Vec<Vec<u8>>,
}

/// The most keys a host lists in one [`Changed`]: beyond it the list is
/// empty, which says "any row".
pub const MAX_CHANGED_KEYS: usize = 256;

/// The notification a host tells a plugin a [`Changed`] by.
pub const TABLE_CHANGED: &str = "table_changed";

/// What a host tells a module whose table call names no bucket: the module
/// was built with a `table!` that did not say one.
pub const BUILT_BEFORE_BUCKETS: &str =
    "this plugin was built before tables said local or shared: build it again";

/// WHAT A HOST REMEMBERS OF ONE PLUGIN'S TABLES while that plugin runs: the
/// bucket each table was named with. Every table call names the bucket of
/// the tables it touches, and the host holds each call to it:
/// - a call that names NO bucket is refused, in words that say what to do
///   ([`BUILT_BEFORE_BUCKETS`]);
/// - a word that is not a bucket's is refused;
/// - A TABLE HAS ONE BUCKET: a call that names another bucket than the one
///   the table was named with before is refused, so one table is never
///   served from two places.
///
/// A refused call changes nothing that is remembered. One of these is kept
/// per plugin instance: a plugin that is started again (new bytes) names
/// its tables anew.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Buckets(BTreeMap<String, Bucket>);

impl Buckets {
    /// The bucket `table` was named with; none: no call named it yet.
    pub fn of(&self, table: &str) -> Option<Bucket> {
        self.0.get(table).copied()
    }

    fn named(&self, table: &str, word: Option<&str>) -> Result<Bucket> {
        let Some(word) = word else {
            return Err(Error::new(format!(
                "the table {table} was named with no bucket: {BUILT_BEFORE_BUCKETS}"
            )));
        };
        let Some(bucket) = Bucket::of_word(word) else {
            return Err(Error::new(format!(
                "the table {table} was named with the bucket \"{word}\": a bucket is local or shared"
            )));
        };
        match self.of(table) {
            Some(known) if known != bucket => Err(Error::new(format!(
                "the table {table} is kept in the {known} bucket and was named as {bucket}: a table has one bucket"
            ))),
            _ => Ok(bucket),
        }
    }

    /// The bucket a read (`table_get`, `table_range`) names for `table`,
    /// remembered; or the refusal.
    pub fn read(&mut self, table: &str, word: Option<&str>) -> Result<Bucket> {
        let bucket = self.named(table, word)?;
        self.0.insert(table.to_string(), bucket);
        Ok(bucket)
    }

    /// The buckets a group of writes (`table_apply`) names: every table a
    /// write names must be among `named`, with one word. All are
    /// remembered, or (a refusal) none: a group is one write on the device,
    /// whichever buckets its tables are in.
    pub fn write(&mut self, writes: &[Write], named: Option<&[TableBucket]>) -> Result<()> {
        let mut said: BTreeMap<&str, Bucket> = BTreeMap::new();
        for entry in named.unwrap_or_default() {
            let bucket = self.named(&entry.table, Some(&entry.bucket))?;
            if said
                .insert(&entry.table, bucket)
                .is_some_and(|b| b != bucket)
            {
                return Err(Error::new(format!(
                    "the table {} was named in two buckets: a table has one bucket",
                    entry.table
                )));
            }
        }
        for write in writes {
            if !said.contains_key(write.table.as_str()) {
                // (Says "no bucket", in the words that say what to do.)
                self.named(&write.table, None)?;
            }
        }
        for (table, bucket) in said {
            self.0.insert(table.to_string(), bucket);
        }
        Ok(())
    }
}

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
        self.tables.get(table)?.get(key).cloned()
    }

    /// A page of a table in key order; a row's cursor is the hex of its key.
    pub fn range(&self, table: &str, page: &Page) -> Result<Connection<Vec<u8>>> {
        static EMPTY: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        page_of(self.tables.get(table).unwrap_or(&EMPTY), page, |_, row| {
            row.clone()
        })
    }

    /// Applies all of `writes`, or none: `false` if a checked row is not as
    /// expected.
    pub fn apply(&mut self, writes: &[Write]) -> bool {
        for write in writes {
            if write.check && self.get(&write.table, &write.key) != write.expect {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn write(table: &str) -> Write {
        Write {
            table: table.to_string(),
            key: vec![1],
            value: Some(vec![2]),
            ..Write::default()
        }
    }

    fn named(table: &str, bucket: &str) -> TableBucket {
        TableBucket {
            table: table.to_string(),
            bucket: bucket.to_string(),
        }
    }

    #[test]
    fn a_host_holds_every_table_call_to_the_bucket_it_names() {
        let mut buckets = Buckets::default();
        assert_eq!(buckets.of("Contact"), None);
        assert_eq!(buckets.read("Contact", Some("shared")), Ok(Bucket::Shared));
        assert_eq!(buckets.read("Asked", Some("local")), Ok(Bucket::Local));
        assert_eq!(
            (buckets.of("Contact"), buckets.of("Asked")),
            (Some(Bucket::Shared), Some(Bucket::Local))
        );
        // Named again as it was: served.
        assert_eq!(buckets.read("Contact", Some("shared")), Ok(Bucket::Shared));
        assert_eq!(
            buckets.write(
                &[write("Contact"), write("Asked")],
                Some(&[named("Contact", "shared"), named("Asked", "local")])
            ),
            Ok(())
        );
        let known = buckets.clone();
        // A word that is no bucket's; "persistent" is none either.
        for word in ["", "Local", "device", "persistent", "transient"] {
            assert_eq!(
                buckets.read("New", Some(word)).unwrap_err().to_string(),
                format!("the table New was named with the bucket \"{word}\": a bucket is local or shared")
            );
        }
        // No bucket at all.
        assert!(buckets
            .read("New", None)
            .unwrap_err()
            .to_string()
            .ends_with(BUILT_BEFORE_BUCKETS));
        // The other bucket than before.
        assert_eq!(
            buckets.read("Asked", Some("shared")).unwrap_err().to_string(),
            "the table Asked is kept in the local bucket and was named as shared: a table has one bucket"
        );
        assert_eq!(buckets, known, "a refused read is not remembered");
    }

    #[test]
    fn a_group_of_writes_names_the_bucket_of_every_table_it_writes_or_nothing_of_it_is_taken() {
        let mut buckets = Buckets::default();
        // A write whose table has no bucket among those named.
        let refused = buckets
            .write(
                &[write("Contact"), write("Asked")],
                Some(&[named("Contact", "shared")]),
            )
            .unwrap_err()
            .to_string();
        assert_eq!(
            refused,
            format!("the table Asked was named with no bucket: {BUILT_BEFORE_BUCKETS}")
        );
        assert_eq!(
            buckets.of("Contact"),
            None,
            "the group's other table is not remembered"
        );
        // No buckets at all (a module built before them).
        assert!(buckets.write(&[write("Contact")], None).is_err());
        // One table in two buckets in one group.
        assert_eq!(
            buckets
                .write(
                    &[write("Contact")],
                    Some(&[named("Contact", "shared"), named("Contact", "local")])
                )
                .unwrap_err()
                .to_string(),
            "the table Contact was named in two buckets: a table has one bucket"
        );
        // A word that is no bucket's, for a table the group names beside a good one.
        assert!(buckets
            .write(
                &[write("Contact"), write("Asked")],
                Some(&[named("Contact", "shared"), named("Asked", "here")])
            )
            .is_err());
        assert_eq!(buckets, Buckets::default());
        // A table that is kept somewhere already, named otherwise by a group: the whole group is refused.
        assert_eq!(buckets.read("Asked", Some("local")), Ok(Bucket::Local));
        assert!(buckets
            .write(
                &[write("Contact"), write("Asked")],
                Some(&[named("Contact", "shared"), named("Asked", "shared")])
            )
            .is_err());
        assert_eq!(
            (buckets.of("Contact"), buckets.of("Asked")),
            (None, Some(Bucket::Local))
        );
        // A group of no writes names nothing and is taken.
        assert_eq!(buckets.write(&[], Some(&[])), Ok(()));
        assert_eq!(buckets.write(&[], None), Ok(()));
    }
}
