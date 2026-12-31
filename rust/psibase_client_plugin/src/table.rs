//! Tables: a module's state, declared and used as a service's is.
//!
//! Two kinds, one API. A *transient* table is in the module's linear memory
//! (a mirror of chain state, rebuilt from the node). A *persistent* table is
//! kept by the host, for the device, and every operation on it is a message.
//! Which kind a table is, is one word of its declaration ([`table!`]); every
//! call is `async` for both (a transient table answers at once).
//!
//! Between two awaits another task may run. A read, a wait, then a write of
//! the same row can lose somebody else's update: use [`Table::put_if`] (a
//! write conditional on what was read) or a [`Batch`] (writes applied
//! together, or not at all).

use crate::host;
use crate::page::{
    key_out_of_bounds, name_out_of_bounds, Connection, Page, ScanConnection, ScanPage,
};
use crate::store::{writes_out_of_bounds, Store, Write};
use crate::{Error, Result};
use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszUnpack};
use psio::Pssz;
use std::cell::RefCell;
use std::marker::PhantomData;

/// A row type and the table it lives in.
pub trait Row: PsszPack<Pssz> + PsszUnpack<Pssz> + Sized {
    /// The table's name: unique within the module.
    const NAME: &'static str;
    /// Kept by the host (true) or in linear memory (false).
    const PERSISTENT: bool;
    type Key: KeyPack;
    fn key(&self) -> Self::Key;
}

thread_local! {
    static TRANSIENT: RefCell<Store> = RefCell::new(Store::default());
}

pub(crate) fn reset_transient() {
    TRANSIENT.with(|s| *s.borrow_mut() = Store::default());
}

/// Empties every transient table: before rebuilding from the node.
pub fn clear_transient() {
    reset_transient();
}

/// The handle of a table. It holds nothing: `Table::<Balance>::new()`
/// anywhere names the same table.
pub struct Table<R: Row>(PhantomData<R>);

impl<R: Row> Default for Table<R> {
    fn default() -> Self {
        Table(PhantomData)
    }
}

fn unpack<R: Row>(bytes: &[u8]) -> Result<R> {
    psio::from_pssz::<R>(bytes).map_err(Error::from)
}

/// A rule's words as the failure they are; `None`: within the rule. THE
/// MOSTS OF A TABLE CALL ([`crate::page`]) are held here BEFORE anything
/// is packed or sent: a get, a put, an erase, a group and a scan each
/// pass what they hold through its rule, and fail in the rule's words.
/// The name, the key and the value hold for a table of either kind; the
/// count of a group, and what the group packs to, hold where the group
/// goes to the host.
fn held(words: Option<&'static str>) -> Result<()> {
    words.map_or(Ok(()), |words| Err(Error::new(words)))
}

/// `counts`: the writes are a change of the module's state (what a card
/// may show), not only its bookkeeping.
async fn apply(persistent: bool, writes: Vec<Write>, counts: bool) -> Result<bool> {
    let any = !writes.is_empty();
    let applied = if persistent {
        // The whole group, or none: before the host is asked anything,
        // and before anything is packed (its length is counted).
        held(writes_out_of_bounds(&writes))?;
        host::proxy().table_apply(writes).await?
    } else {
        // (The store holds every write to its bounds; a group that stays
        // in the module's own memory is not counted, and is no call.)
        TRANSIENT.with(|s| s.borrow_mut().apply_uncounted(&writes))?
    };
    if applied && any && counts {
        crate::rt::state_changed();
    }
    Ok(applied)
}

impl<R: Row> Table<R> {
    pub const fn new() -> Table<R> {
        Table(PhantomData)
    }

    pub async fn get(&self, key: &R::Key) -> Result<Option<R>> {
        let key = psio::to_key(key);
        held(name_out_of_bounds(R::NAME))?;
        held(key_out_of_bounds(&key))?;
        let row = if R::PERSISTENT {
            host::proxy().table_get(R::NAME.to_string(), key).await?
        } else {
            TRANSIENT.with(|s| s.borrow().get(R::NAME, &key))?
        };
        row.map(|bytes| unpack::<R>(&bytes)).transpose()
    }

    /// Writes the row under its key, replacing what was there.
    pub async fn put(&self, row: &R) -> Result<()> {
        apply(R::PERSISTENT, vec![self.write(row)], true)
            .await
            .map(|_| ())
    }

    pub async fn erase(&self, key: &R::Key) -> Result<()> {
        apply(R::PERSISTENT, vec![self.erasure(key)], true)
            .await
            .map(|_| ())
    }

    /// Writes `row` only if the row under its key is still `expected`
    /// (`None`: still absent). `false`: somebody changed it; read again.
    pub async fn put_if(&self, row: &R, expected: Option<&R>) -> Result<bool> {
        let mut write = self.write(row);
        write.check = true;
        write.expect = expected.map(|row| psio::to_pssz(row));
        apply(R::PERSISTENT, vec![write], true).await
    }

    /// Removes the row under `key` only if it is still `expected`.
    /// `false`: somebody changed it (or it is gone); nothing was removed.
    pub async fn erase_if(&self, key: &R::Key, expected: &R) -> Result<bool> {
        let mut write = self.erasure(key);
        write.check = true;
        write.expect = Some(psio::to_pssz(expected));
        apply(R::PERSISTENT, vec![write], true).await
    }

    /// The one read of a page, for both kinds: by KEYS (`table_scan` for
    /// a persistent table: bytes to the host and bytes back). A name or a
    /// bound over its most fails before anything is sent, and an answer of
    /// more rows than were asked for is refused: a host does not decide
    /// HOW MANY ROWS a module is handed. (How many BYTES they are is the
    /// host's to hold, and is not counted here: a store ends a page by
    /// [`crate::page::MAX_PAGE_BYTES`], and no row of a store that is
    /// within its bounds is over [`crate::page::MAX_VALUE`].)
    ///
    /// FEWER ROWS THAN WERE ASKED FOR IS NOT THE END OF THE TABLE: a page
    /// ends early where its rows together would pass
    /// [`crate::page::MAX_PAGE_BYTES`]. Whether rows lie beyond a page is
    /// what its `has_next_page` and `has_previous_page` say; nothing else
    /// about it does.
    async fn scan_rows(&self, page: ScanPage) -> Result<ScanConnection> {
        let (size, _) = page.size()?;
        held(name_out_of_bounds(R::NAME))?;
        held(page.out_of_bounds())?;
        let rows = if R::PERSISTENT {
            host::proxy().table_scan(R::NAME.to_string(), page).await?
        } else {
            TRANSIENT.with(|s| s.borrow().scan(R::NAME, &page))?
        };
        if rows.edges.len() > size {
            return Err(Error::new("table scan exceeded the requested page size"));
        }
        Ok(rows)
    }

    /// A page of the table in the order of its primary key, BY KEYS: the
    /// two bounds of `page` are keys as bytes and are both left out, and
    /// each row comes as its packed bytes with its key. Nothing is text,
    /// and the empty key is a key like any other. The ends of the page are
    /// none where it has no rows ([`crate::page::ScanPageInfo`]).
    ///
    /// The rows are bytes, and every one of them unpacks as the table's
    /// row: a page with a row that does not is refused whole.
    pub async fn scan(&self, page: ScanPage) -> Result<ScanConnection> {
        let rows = self.scan_rows(page).await?;
        for edge in &rows.edges {
            unpack::<R>(&edge.node)?;
        }
        Ok(rows)
    }

    /// A page of the table in the order of its primary key, by TEXT
    /// cursors: what a plugin's own method hands on to its caller.
    ///
    /// ONE WAY FOR BOTH KINDS, and the same read as [`Self::scan`]: the
    /// page's cursors (the hex of keys) become keys here, the table is
    /// scanned by keys, and the keys of what came are made cursors again.
    /// A cursor that is no key's hex fails here, and the host is asked
    /// nothing; so does an EMPTY cursor ([`crate::page::key_of`]). Text
    /// cannot name the empty key: a table with a row under it is paged
    /// with [`Self::scan`].
    pub async fn range(&self, page: Page) -> Result<Connection<R>> {
        let rows = self.scan_rows(ScanPage::try_from(&page)?).await?;
        rows.into_connection().try_map(|bytes| unpack::<R>(&bytes))
    }

    /// How many rows a transient table holds. (A persistent table is not
    /// counted: it need not fit in anything.)
    pub fn len(&self) -> usize {
        if R::PERSISTENT {
            0
        } else {
            TRANSIENT.with(|s| s.borrow().len(R::NAME))
        }
    }

    /// The write `put` makes, for a [`Batch`].
    pub fn write(&self, row: &R) -> Write {
        Write {
            table: R::NAME.to_string(),
            key: psio::to_key(&row.key()),
            value: Some(psio::to_pssz(row)),
            check: false,
            expect: None,
        }
    }

    pub fn erasure(&self, key: &R::Key) -> Write {
        Write {
            table: R::NAME.to_string(),
            key: psio::to_key(key),
            value: None,
            check: false,
            expect: None,
        }
    }
}

/// Writes applied together: all, or (if a condition fails) none. A batch is
/// of transient tables or of persistent ones, not of both: the two are kept
/// in different places. A batch of persistent tables is one `table_apply`:
/// it holds at most [`crate::page::MAX_WRITES`] writes and packs to at
/// most [`crate::page::MAX_TABLE_CALL`] bytes, and one over either fails
/// whole at [`Batch::commit`], before the host is asked anything.
#[derive(Default)]
pub struct Batch {
    /// How many of the writes are a change of state (not bookkeeping).
    counted: usize,
    writes: Vec<Write>,
    persistent: Option<bool>,
    mixed: bool,
}

impl Batch {
    pub fn new() -> Batch {
        Batch::default()
    }

    fn kind<R: Row>(&mut self) {
        match self.persistent {
            None => self.persistent = Some(R::PERSISTENT),
            Some(kind) if kind != R::PERSISTENT => self.mixed = true,
            _ => {}
        }
    }

    pub fn put<R: Row>(mut self, row: &R) -> Batch {
        self.kind::<R>();
        self.writes.push(Table::<R>::new().write(row));
        self.counted += 1;
        self
    }

    /// A row that is the module's bookkeeping (the block it is current as
    /// of, say): written with the rest, but not by itself a change of
    /// state that anybody is told of.
    pub fn put_bookkeeping<R: Row>(mut self, row: &R) -> Batch {
        self.kind::<R>();
        self.writes.push(Table::<R>::new().write(row));
        self
    }

    /// The whole batch is applied only if this row is still `expected`.
    pub fn put_if<R: Row>(mut self, row: &R, expected: Option<&R>) -> Batch {
        self.kind::<R>();
        let mut write = Table::<R>::new().write(row);
        write.check = true;
        write.expect = expected.map(|row| psio::to_pssz(row));
        self.writes.push(write);
        self
    }

    pub fn erase<R: Row>(mut self, key: &R::Key) -> Batch {
        self.kind::<R>();
        self.writes.push(Table::<R>::new().erasure(key));
        self
    }

    /// `false`: a condition failed and nothing was written.
    pub async fn commit(self) -> Result<bool> {
        if self.mixed {
            return Err(Error::new(
                "a batch is of transient tables or of persistent ones, not both",
            ));
        }
        let counts = self.counted > 0;
        apply(self.persistent.unwrap_or(false), self.writes, counts).await
    }
}

/// Declares the table a row type lives in.
///
/// ```ignore
/// #[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
/// pub struct Balance { pub token: u32, pub own: u64 }
/// table!(Balance, transient, u32, |row| row.token);
/// table!(Watched, persistent, u32, |row| row.token);
/// ```
#[macro_export]
macro_rules! table {
    ($row:ty, transient, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, stringify!($row), false, $key, $r, $expr);
    };
    ($row:ty, persistent, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, stringify!($row), true, $key, $r, $expr);
    };
    // The table's name, where it is not the row type's.
    ($row:ty as $name:literal, transient, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, $name, false, $key, $r, $expr);
    };
    ($row:ty as $name:literal, persistent, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, $name, true, $key, $r, $expr);
    };
    (@impl $row:ty, $name:expr, $persistent:expr, $key:ty, $r:ident, $expr:expr) => {
        impl $crate::table::Row for $row {
            const NAME: &'static str = $name;
            const PERSISTENT: bool = $persistent;
            type Key = $key;
            fn key(&self) -> $key {
                let $r = self;
                $expr
            }
        }
    };
}
