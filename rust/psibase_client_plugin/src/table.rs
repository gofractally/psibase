//! Tables: a module's state, declared and used as a service's is.
//!
//! One API, and one word of the declaration ([`table!`]) that says WHERE the
//! table is kept:
//!
//! - `transient`: in the module's linear memory (a mirror of chain state,
//!   rebuilt from the node). Gone when the module is started again.
//! - `local`: kept by the host, in its bucket for THIS DEVICE. What is about
//!   this device or this session: a device's own id, a read position, a
//!   cache of what the network holds, a request that waits for an answer on
//!   this screen, upload progress.
//! - `shared`: kept by the host, in its bucket for ALL DEVICES OF THIS USER.
//!   The person's own opinion, choice or list, which they expect on every
//!   device: contacts and nicknames, remembered permissions and "always
//!   trust" answers, dismissed answers, settings.
//!
//! There is no default: a kept table says `local` or `shared`
//! ([`Bucket`]), and a declaration that says neither does not compile. The
//! supervisor is where all state is stored on behalf of the plugins, in
//! those two buckets; every operation on a kept table is a message to it
//! that names the table's bucket, and a table has ONE bucket (a host refuses
//! a call that names another for it). Every call is `async` for all three
//! (a transient table answers at once).
//!
//! Between two awaits another task may run. A read, a wait, then a write of
//! the same row can lose somebody else's update: use [`Table::put_if`] (a
//! write conditional on what was read) or a [`Batch`] (writes applied
//! together, or not at all).
//!
//! # A kept table can change under a module
//!
//! Another instance of the same plugin, for the same user (another tab,
//! another frame), writes the same kept tables. The host that kept such a
//! write tells every OTHER running instance which table changed and which
//! keys ([`Changed`], the notification [`CHANGED`] from the host): never
//! the rows, never another app's tables, never another user's, and never
//! the instance that made the write. `export!` takes it from there:
//!
//! - every live query the module serves ([`crate::live::serve`]) is
//!   evaluated again, and answered again if what it selects changed. A
//!   module whose queries READ THE TABLE EACH TIME has nothing to write;
//! - a module that keeps rows in memory (read once, answered from memory)
//!   says how it takes the change in: `table_changed:` in its `export!`,
//!   run BEFORE the live queries are evaluated again:
//!
//! ```ignore
//! export! {
//!     contract: 2,
//!     interfaces: [api::Tag],
//!     tables: [Contact],
//!     table_changed: |change: pcp::table::Changed| async move { reload(&change.table).await },
//!     dispatch: |m| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
//! }
//! ```
//!
//! Transient tables are the instance's own memory and are never signalled.

use crate::call::{Signal, Waiting};
use crate::envelope::HOST;
use crate::host;
use crate::page::{Connection, Page};
use crate::rt::Incoming;
use crate::store::{Store, TableBucket, Write};
use crate::{Error, Result};
use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszUnpack};
use psio::Pssz;
use std::cell::RefCell;
use std::marker::PhantomData;

pub use crate::store::{Bucket, Changed};

/// The notification a host tells a module a [`Changed`] by.
pub const CHANGED: &str = crate::store::TABLE_CHANGED;

/// A row type and the table it lives in.
pub trait Row: PsszPack<Pssz> + PsszUnpack<Pssz> + Sized {
    /// The table's name: unique within the module.
    const NAME: &'static str;
    /// Where the table is kept. `None`: in the module's linear memory (a
    /// `transient` table). Otherwise by the host, in the bucket named:
    /// [`Bucket::Local`] (this device) or [`Bucket::Shared`] (all devices of
    /// this user).
    const BUCKET: Option<Bucket>;
    type Key: KeyPack;
    fn key(&self) -> Self::Key;
}

thread_local! {
    static TRANSIENT: RefCell<Store> = RefCell::new(Store::default());
    /// Announced each time the host said that a kept table changed under
    /// this module ([`answer_again`]).
    static UNDER: Signal = Signal::new();
}

pub(crate) fn reset_transient() {
    TRANSIENT.with(|s| *s.borrow_mut() = Store::default());
}

/// A module as new (`rt::testing::reset`): no live query waits to be told.
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub(crate) fn reset_told() {
    UNDER.with(|s| s.forget());
}

/// What `export!` does with a message before the module's own dispatcher
/// sees it: the host's word that a kept table changed under this module
/// ([`CHANGED`]), if the message is that. Only the HOST's word is taken:
/// a message of that name from a view or from another module is an
/// ordinary call of a method the module does not have.
#[inline]
pub fn changed(message: &Incoming) -> Option<Changed> {
    if message.from != HOST || message.method != CHANGED {
        return None;
    }
    psio::from_pssz::<Changed>(&message.body).ok()
}

/// Every live query this module serves is evaluated again (`export!` calls
/// this once the module took a [`Changed`] in).
#[inline]
pub fn answer_again() {
    UNDER.with(|s| s.notify_all());
}

/// A module's `table_changed` as `export!` calls it: given the host's word,
/// it answers when the module took the change in. (It only says the
/// closure's type, so that an author need not.)
#[doc(hidden)]
#[inline]
pub fn taking<F, Fut>(take: F) -> F
where
    F: FnOnce(Changed) -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    take
}

/// Waits for the next [`answer_again`].
pub(crate) fn told() -> Waiting {
    UNDER.with(|s| s.wait())
}

/// The bucket's word, as a table call carries it; none for a table that is
/// not kept.
fn word<R: Row>() -> Option<String> {
    R::BUCKET.map(|bucket| bucket.word().to_string())
}

/// What a write of `R`'s table alone says of buckets.
fn named<R: Row>() -> Vec<TableBucket> {
    word::<R>()
        .map(|bucket| TableBucket {
            table: R::NAME.to_string(),
            bucket,
        })
        .into_iter()
        .collect()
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

/// `buckets`: the bucket of every kept table the writes name; none: the
/// tables are transient. `counts`: the writes are a change of the module's
/// state (what a card may show), not only its bookkeeping.
async fn apply(writes: Vec<Write>, buckets: Vec<TableBucket>, counts: bool) -> Result<bool> {
    let any = !writes.is_empty();
    let applied = if !buckets.is_empty() {
        // ONE message whichever buckets the tables are in: the host
        // applies the group whole, or not at all.
        host::proxy().table_apply(writes, Some(buckets)).await?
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

    pub async fn get(&self, key: &R::Key) -> Result<Option<R>> {
        let key = psio::to_key(key);
        let row = if let Some(bucket) = word::<R>() {
            host::proxy()
                .table_get(R::NAME.to_string(), key, Some(bucket))
                .await?
        } else {
            TRANSIENT.with(|s| s.borrow().get(R::NAME, &key))
        };
        row.map(|bytes| unpack::<R>(&bytes)).transpose()
    }

    /// Writes the row under its key, replacing what was there.
    pub async fn put(&self, row: &R) -> Result<()> {
        apply(vec![self.write(row)], named::<R>(), true)
            .await
            .map(|_| ())
    }

    pub async fn erase(&self, key: &R::Key) -> Result<()> {
        apply(vec![self.erasure(key)], named::<R>(), true)
            .await
            .map(|_| ())
    }

    /// Writes `row` only if the row under its key is still `expected`
    /// (`None`: still absent). `false`: somebody changed it; read again.
    pub async fn put_if(&self, row: &R, expected: Option<&R>) -> Result<bool> {
        let mut write = self.write(row);
        write.check = true;
        write.expect = expected.map(|row| psio::to_pssz(row));
        apply(vec![write], named::<R>(), true).await
    }

    /// Removes the row under `key` only if it is still `expected`.
    /// `false`: somebody changed it (or it is gone); nothing was removed.
    pub async fn erase_if(&self, key: &R::Key, expected: &R) -> Result<bool> {
        let mut write = self.erasure(key);
        write.check = true;
        write.expect = Some(psio::to_pssz(expected));
        apply(vec![write], named::<R>(), true).await
    }

    /// A page of the table in the order of its primary key.
    pub async fn range(&self, page: Page) -> Result<Connection<R>> {
        let rows = if let Some(bucket) = word::<R>() {
            host::proxy()
                .table_range(R::NAME.to_string(), page, Some(bucket))
                .await?
        } else {
            TRANSIENT.with(|s| s.borrow().range(R::NAME, &page))?
        };
        rows.try_map(|bytes| unpack::<R>(&bytes))
    }

    /// How many rows a transient table holds. (A kept table is not
    /// counted: it need not fit in anything.)
    pub fn len(&self) -> usize {
        if R::BUCKET.is_some() {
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
/// of transient tables or of kept ones, not of both: the module's memory and
/// the host are different places. Kept tables of BOTH buckets may be in one
/// batch: it is one message to the host and one write on the device, all of
/// it or none, whichever buckets its tables are in.
#[derive(Default)]
pub struct Batch {
    /// How many of the writes are a change of state (not bookkeeping).
    counted: usize,
    writes: Vec<Write>,
    /// Whether the tables are kept by the host; none: no write yet.
    kept: Option<bool>,
    mixed: bool,
    /// The bucket of each kept table the writes name.
    buckets: Vec<TableBucket>,
}

impl Batch {
    pub fn new() -> Batch {
        Batch::default()
    }

    fn kind<R: Row>(&mut self) {
        let kept = R::BUCKET.is_some();
        match self.kept {
            None => self.kept = Some(kept),
            Some(kind) if kind != kept => self.mixed = true,
            _ => {}
        }
        for entry in named::<R>() {
            if !self.buckets.contains(&entry) {
                self.buckets.push(entry);
            }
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
                "a batch is of transient tables or of kept ones (local, shared), not both",
            ));
        }
        let counts = self.counted > 0;
        apply(self.writes, self.buckets, counts).await
    }
}

/// Declares the table a row type lives in, and WHERE it is kept: the second
/// word is `transient` (the module's memory), `local` (kept by the host for
/// this device) or `shared` (kept by the host for all devices of this user).
/// See the [module's text](crate::table) for which is which.
///
/// ```
/// use psibase_client_plugin::{table, Bucket, Row};
/// use psio::{PsszPack, PsszUnpack};
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct Balance { pub token: u32, pub own: u64 }
/// table!(Balance, transient, u32, |row| row.token);
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct ReadMark { pub thread: u32, pub seen: u64 }
/// table!(ReadMark, local, u32, |row| row.thread);
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct Watched { pub token: u32 }
/// // (The table's name, where it is not the row type's.)
/// table!(Watched as "WatchedTokens", shared, u32, |row| row.token);
///
/// assert_eq!(<Balance as Row>::BUCKET, None);
/// assert_eq!(<ReadMark as Row>::BUCKET, Some(Bucket::Local));
/// assert_eq!(<Watched as Row>::BUCKET, Some(Bucket::Shared));
/// ```
///
/// THERE IS NO DEFAULT. A declaration with no word does not compile, and
/// the compiler says to choose:
///
/// ```compile_fail
/// use psibase_client_plugin::table;
/// use psio::{PsszPack, PsszUnpack};
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct ReadMark { pub thread: u32, pub seen: u64 }
/// table!(ReadMark, u32, |row| row.thread);
/// ```
///
/// Nor does one with `persistent`, the word a kept table said before there
/// were two buckets: it says `local` or `shared` now.
///
/// ```compile_fail
/// use psibase_client_plugin::table;
/// use psio::{PsszPack, PsszUnpack};
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct ReadMark { pub thread: u32, pub seen: u64 }
/// table!(ReadMark, persistent, u32, |row| row.thread);
/// ```
///
/// (The same, with a word in that place and nothing else changed, compiles.)
///
/// ```
/// use psibase_client_plugin::table;
/// use psio::{PsszPack, PsszUnpack};
///
/// #[derive(PsszPack, PsszUnpack)]
/// pub struct ReadMark { pub thread: u32, pub seen: u64 }
/// table!(ReadMark, shared, u32, |row| row.thread);
/// ```
#[macro_export]
macro_rules! table {
    ($row:ty, transient, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, stringify!($row), ::core::option::Option::None, $key, $r, $expr);
    };
    ($row:ty, local, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, stringify!($row), ::core::option::Option::Some($crate::table::Bucket::Local), $key, $r, $expr);
    };
    ($row:ty, shared, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, stringify!($row), ::core::option::Option::Some($crate::table::Bucket::Shared), $key, $r, $expr);
    };
    // The table's name, where it is not the row type's.
    ($row:ty as $name:literal, transient, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, $name, ::core::option::Option::None, $key, $r, $expr);
    };
    ($row:ty as $name:literal, local, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, $name, ::core::option::Option::Some($crate::table::Bucket::Local), $key, $r, $expr);
    };
    ($row:ty as $name:literal, shared, $key:ty, |$r:ident| $expr:expr) => {
        $crate::table!(@impl $row, $name, ::core::option::Option::Some($crate::table::Bucket::Shared), $key, $r, $expr);
    };
    (@impl $row:ty, $name:expr, $bucket:expr, $key:ty, $r:ident, $expr:expr) => {
        impl $crate::table::Row for $row {
            const NAME: &'static str = $name;
            const BUCKET: ::core::option::Option<$crate::table::Bucket> = $bucket;
            type Key = $key;
            fn key(&self) -> $key {
                let $r = self;
                $expr
            }
        }
    };
    // WHAT DOES NOT COMPILE, and what the compiler then says. There is no
    // default and no other word: the author chooses.
    // `persistent`, the word a kept table said before there were two buckets.
    ($row:ty $(as $name:literal)?, persistent, $($rest:tt)*) => {
        ::core::compile_error!(
            "table!: `persistent` is no longer a word. Say where the host keeps this table: `local` (this device) or `shared` (all devices of this user). That is: table!(Row, local, Key, |row| row.key); or table!(Row, shared, Key, |row| row.key);"
        );
    };
    // No word.
    ($row:ty $(as $name:literal)?, $key:ty, |$r:ident| $expr:expr) => {
        ::core::compile_error!(
            "table!: say where this table is kept, after the row type: `transient` (the module's memory), `local` (kept by the host for this device) or `shared` (kept by the host for all devices of this user). That is: table!(Row, local, Key, |row| row.key); or with `transient` or `shared` in that place."
        );
    };
    // Anything else.
    ($($other:tt)*) => {
        ::core::compile_error!(
            "table!: a table is declared as table!(Row, <where>, Key, |row| row.key); or table!(Row as \"Name\", <where>, Key, |row| row.key); where <where> is `transient` (the module's memory), `local` (kept by the host for this device) or `shared` (kept by the host for all devices of this user)."
        );
    };
}
