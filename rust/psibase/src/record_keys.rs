use std::marker::PhantomData;

use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszUnpack};
use psio::Pssz;

use crate::{DbId, RawKey, TableIndex, TableRecord};

/// A value a table stores: the row is its PSSZ.
pub trait TableRow: PsszPack<Pssz> + PsszUnpack<Pssz> {}

impl<T: PsszPack<Pssz> + PsszUnpack<Pssz>> TableRow for T {}

/// The keys of a table over a record that another crate declares.
///
/// `#[table(index = N, record = "Record")]` on a unit struct implements
/// it for the table, from the key functions written beside the struct.
/// A record declared beside its table implements [TableRecord] itself.
pub trait RecordKeys: Sized {
    type Record: TableRow;
    type PrimaryKey: KeyPack;
    const SECONDARY_KEYS: u8;
    const DB: DbId = DbId::Service;

    fn get_primary_key(record: &Self::Record) -> RawKey;

    /// The secondary keys, in the order of their indexes
    /// ([TableRecord::get_secondary_keys]).
    fn get_secondary_keys(_record: &Self::Record) -> Vec<RawKey> {
        Vec::new()
    }
}

/// A record as a row of the table `Keys`: the record's own bytes, under
/// the keys the table declares ([RecordKeys]).
#[derive(psio::PsszPack, psio::PsszUnpack)]
#[psio(transparent)]
#[repr(transparent)]
pub struct Keyed<Keys: RecordKeys>(pub Keys::Record);

impl<Keys: RecordKeys> Keyed<Keys> {
    /// A record seen as a row of the table.
    pub fn of(record: &Keys::Record) -> &Self {
        // SAFETY: `Keyed` is `repr(transparent)` over the record, and it has
        // no invariant of its own: every record is a valid `Keyed`.
        unsafe { &*(record as *const Keys::Record).cast::<Self>() }
    }
}

impl<Keys: RecordKeys> TableRecord for Keyed<Keys> {
    type PrimaryKey = Keys::PrimaryKey;
    const SECONDARY_KEYS: u8 = Keys::SECONDARY_KEYS;
    const DB: DbId = Keys::DB;

    fn get_primary_key(&self) -> RawKey {
        Keys::get_primary_key(&self.0)
    }

    fn get_secondary_keys(&self) -> Vec<RawKey> {
        Keys::get_secondary_keys(&self.0)
    }
}

impl<Key: KeyPack, Keys: RecordKeys> TableIndex<Key, Keyed<Keys>> {
    /// The same index, read as the records themselves.
    pub fn records(self) -> TableIndex<Key, Keys::Record> {
        TableIndex {
            db: self.db,
            prefix: self.prefix,
            is_secondary: self.is_secondary,
            own: self.own,
            key_type: PhantomData,
            record_type: PhantomData,
        }
    }
}

/// What a table refuses a row with ([crate::Table::put]).
pub type TableError = crate::table::Error;
