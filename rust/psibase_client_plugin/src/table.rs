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

use crate::call::{ReadBuffer, Remote};
use crate::envelope::{span_of, Payload, HOST};
use crate::host;
use crate::page::{
    Connection, ConnectionPsszAccessors, Edge, EdgePsszAccessors, Page, PageInfo,
    PageInfoPsszAccessors, ScanConnection, ScanConnectionPsszAccessors, ScanEdgePsszAccessors,
    ScanPage, ScanPageInfo,
};
use crate::store::{Store, Write};
use crate::{Error, Result};
use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszUnpack, PsszValidate};
use psio::{Pssz, PsszView};
use std::cell::RefCell;
use std::marker::PhantomData;

/// A checked table row. Read its fields through [`RowBuffer::view`].
pub type RowBuffer<R> = ReadBuffer<R>;

/// A checked table page. Every row and cursor borrows the same reply.
pub struct PageBuffer<R> {
    reply: ReadBuffer<ScanConnection>,
    ty: PhantomData<R>,
}

impl<R> PageBuffer<R> {
    pub fn len(&self) -> usize {
        self.reply.view().edges().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn bytes(&self) -> &[u8] {
        self.reply.bytes()
    }

    pub fn get(&self, index: usize) -> Option<PsszView<'_, R>> {
        let edges = self.reply.view().edges();
        (index < edges.len()).then(|| PsszView::trusted(edges.get(index).node().bytes()))
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = PsszView<'_, R>> + '_ {
        self.reply
            .view()
            .edges()
            .iter()
            .map(|edge| PsszView::trusted(edge.node().bytes()))
    }

    pub fn cursor(&self, index: usize) -> Option<&[u8]> {
        let edges = self.reply.view().edges();
        (index < edges.len()).then(|| edges.get(index).cursor().bytes())
    }

    pub fn page_info(&self) -> PsszView<'_, ScanPageInfo> {
        self.reply.view().page_info()
    }

    pub fn block(&self) -> u32 {
        self.reply.view().block().get()
    }
}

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

/// `counts`: the writes are a change of the module's state (what a card
/// may show), not only its bookkeeping.
async fn apply(persistent: bool, writes: Vec<Write>, counts: bool) -> Result<bool> {
    let any = !writes.is_empty();
    let applied = if persistent {
        host::proxy().table_apply(writes).await?
    } else {
        TRANSIENT.with(|s| s.borrow_mut().apply(&writes))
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

    async fn read_payload(&self, key: &R::Key) -> Result<Option<Payload>> {
        let key = psio::to_key(key);
        if !R::PERSISTENT {
            return Ok(TRANSIENT
                .with(|s| s.borrow().get(R::NAME, &key))
                .map(Payload::whole));
        }
        Remote::new(HOST)
            .call_as(
                host::api::args::table_get {
                    table: R::NAME.to_string(),
                    key,
                },
                |body| {
                    let row = PsszView::<Option<Vec<u8>>>::new(&body)?;
                    let span = row.get().map(|r| span_of(&body, r.bytes()));
                    Ok(span.map(|span| body.retain(span)))
                },
            )
            .await
    }

    /// Read a row in place. Retain the buffer while borrowing its fields.
    pub async fn read(&self, key: &R::Key) -> Result<Option<RowBuffer<R>>>
    where
        R: PsszValidate<Pssz>,
    {
        self.read_payload(key)
            .await?
            .map(ReadBuffer::checked)
            .transpose()
            .map_err(Error::from)
    }

    /// Materialize an owned row for editing. Use [`Self::read`] for reads.
    pub async fn get(&self, key: &R::Key) -> Result<Option<R>> {
        self.read_payload(key)
            .await?
            .map(|row| unpack::<R>(&row))
            .transpose()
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

    async fn scan_payload(&self, page: ScanPage) -> Result<ReadBuffer<ScanConnection>> {
        let (size, _) = page.size()?;
        let reply = if R::PERSISTENT {
            Remote::new(HOST)
                .call_view(host::api::args::table_scan {
                    table: R::NAME.to_string(),
                    page,
                })
                .await?
        } else {
            let bytes = TRANSIENT.with(|s| s.borrow().scan_packed(R::NAME, &page))?;
            ReadBuffer::from_bytes(bytes)?
        };
        if reply.view().edges().len() > size {
            return Err(Error::new("table scan exceeded the requested page size"));
        }
        Ok(reply)
    }

    /// Borrow the checked rows of a page using the public pagination API.
    pub async fn scan(&self, page: Page) -> Result<PageBuffer<R>>
    where
        R: PsszValidate<Pssz>,
    {
        self.scan_bytes(ScanPage::try_from(&page)?).await
    }

    /// Read a page in place with binary, exclusive key bounds.
    pub async fn scan_bytes(&self, page: ScanPage) -> Result<PageBuffer<R>>
    where
        R: PsszValidate<Pssz>,
    {
        let reply = self.scan_payload(page).await?;
        for edge in reply.view().edges().iter() {
            PsszView::<R>::new(edge.node().bytes())?;
        }
        Ok(PageBuffer {
            reply,
            ty: PhantomData,
        })
    }

    /// Materialize an owned page. Use [`Self::scan`] for reads.
    pub async fn range(&self, page: Page) -> Result<Connection<R>> {
        if !R::PERSISTENT {
            let rows = TRANSIENT.with(|s| s.borrow().range(R::NAME, &page))?;
            return rows.try_map(|bytes| unpack::<R>(&bytes));
        }
        let (size, _) = page.size()?;
        let reply = Remote::new(HOST)
            .call_view(host::api::args::table_range {
                table: R::NAME.to_string(),
                page,
            })
            .await?;
        let page = reply.view();
        if page.edges().len() > size {
            return Err(Error::new("table range exceeded the requested page size"));
        }
        let info = page.page_info();
        let edges = page
            .edges()
            .iter()
            .map(|edge| {
                Ok(Edge {
                    node: unpack::<R>(edge.node().bytes())?,
                    cursor: edge.cursor().view()?.to_owned(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Connection {
            edges,
            page_info: PageInfo {
                has_next_page: info.has_next_page().get(),
                has_previous_page: info.has_previous_page().get(),
                start_cursor: info.start_cursor().view()?.to_owned(),
                end_cursor: info.end_cursor().view()?.to_owned(),
            },
            block: page.block().get(),
        })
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
/// in different places.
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
