//! The service and the client both run exactly this schema. The implementors
//! read either authorized DTOs from the chain or confirmed fields from memory.
//! Account and ticket ownership are never supplied by a caller.
use crate::{Desk, Receipt, Scan};

pub const PAGE: u32 = 64;
pub const BATCH: usize = 32;

pub trait Read {
    fn roster(&self, _event: u64, _after: u64, _first: u32) -> Vec<crate::Usher> {
        Vec::new()
    }
    fn desk(&self, after: u64, first: u32) -> Desk;
    fn brochure(&self, id: u64, revision: u64) -> Option<String>;
    fn scan(&self, event: u64, id: u32) -> Option<Scan>;
    fn receipt(&self, event: u64, id: u32) -> Option<Receipt>;
}

pub struct Query(pub Box<dyn Read>);

fn batch<K, V>(keys: Vec<K>, f: impl FnMut(K) -> Option<V>) -> Result<Vec<Option<V>>, String> {
    if keys.len() > BATCH {
        return Err("At most 32 lookups at a time".into());
    }
    Ok(keys.into_iter().map(f).collect())
}

#[psio::graphql_object]
impl Query {
    /// Events and resale offers, plus tickets, usher appointments and
    /// admission counts visible to this session. Each list has a key cursor.
    fn desk(&self, after: Option<u64>, first: Option<u32>) -> Desk {
        self.0
            .desk(after.unwrap_or(0), first.unwrap_or(PAGE).min(PAGE))
    }

    /// An event's public Markdown at the selected revision.
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        self.0.brochure(id, revision)
    }

    /// Public event brochures at a common revision in input order.
    fn brochures(&self, ids: Vec<u64>, revision: u64) -> Result<Vec<Option<String>>, String> {
        batch(ids, |id| self.0.brochure(id, revision))
    }

    /// The selected event's usher may see the admission context and public-key commitment.
    fn scan(&self, event: u64, id: u32) -> Option<Scan> {
        self.0.scan(event, id)
    }

    /// Admission contexts in input order. An inaccessible record is null.
    fn scans(&self, event: u64, ids: Vec<u32>) -> Result<Vec<Option<Scan>>, String> {
        batch(ids, |id| self.0.scan(event, id))
    }

    /// The winning usher's check-in receipt, when visible to the reader.
    fn receipt(&self, event: u64, id: u32) -> Option<Receipt> {
        self.0.receipt(event, id)
    }

    /// Receipts in input order. A hidden or missing receipt is null.
    fn receipts(&self, event: u64, ids: Vec<u32>) -> Result<Vec<Option<Receipt>>, String> {
        batch(ids, |id| self.0.receipt(event, id))
    }

    /// A page of an organizer's usher roster, after the given account number.
    fn roster(&self, event: u64, after: Option<u64>) -> Vec<crate::Usher> {
        self.0.roster(event, after.unwrap_or(0), PAGE)
    }
}
