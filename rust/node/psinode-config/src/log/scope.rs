//! Attributes of whatever this thread is doing, for every record it logs
//! meanwhile (the C++ `BOOST_LOG_SCOPED_LOGGER_TAG`, `BOOST_LOG_SCOPED_
//! THREAD_TAG` and `PSIBASE_LOG_CONTEXT_BLOCK`).
//!
//! ```ignore
//! let _block = scope::block(&header, &id);       // BlockHeader, BlockId
//! let _trace = scope::scoped("Trace", Value::Trace(trace.into()));
//! log::info!(target: "block", "Accepted block");  // carries all three
//! ```
//!
//! A scope costs what its value costs to make (a block header is copied),
//! whether or not anything is logged inside it: where that matters ask
//! [`super::core::Logger::wants`] first. Entering and leaving take no lock
//! and, after a thread's first scope, no allocation of their own.

use super::{Record, Value};
use psibase::{BlockHeader, Checksum256};
use std::cell::RefCell;
use std::sync::Arc;

thread_local! {
    static SCOPE: RefCell<Vec<(&'static str, Value)>> = const { RefCell::new(Vec::new()) };
}

/// Ends the scope when dropped. Scopes end in the reverse of the order
/// they began (they are stack variables).
#[must_use = "the attribute is there while this lives"]
pub struct Scope {
    len: usize,
    /// A scope is its thread's.
    _thread: std::marker::PhantomData<*const ()>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        SCOPE.with(|scope| scope.borrow_mut().truncate(self.len));
    }
}

fn enter(attributes: impl IntoIterator<Item = (&'static str, Value)>) -> Scope {
    SCOPE.with(|scope| {
        let mut scope = scope.borrow_mut();
        let len = scope.len();
        scope.extend(attributes);
        Scope {
            len,
            _thread: std::marker::PhantomData,
        }
    })
}

/// One attribute, by the name it is registered with
/// ([`super::ATTRIBUTES`]).
pub fn scoped(name: &'static str, value: Value) -> Scope {
    enter([(name, value)])
}

/// `BlockHeader` and `BlockId` (C++ `scopedBlockHeader`): the header
/// without its `authCode`, which is code and not for a log.
pub fn block(header: &BlockHeader, id: &Checksum256) -> Scope {
    let mut header = header.clone();
    header.authCode = None;
    enter([
        ("BlockHeader", Value::BlockHeader(Arc::new(header))),
        ("BlockId", Value::Hash(*id)),
    ])
}

/// Gives a record the attributes in scope. An inner scope's value is the
/// one that counts; what the record has already is kept. A record that
/// names another block than the one in scope does not get that block's
/// header.
pub fn apply(record: &mut Record) {
    SCOPE.with(|scope| {
        let scope = scope.borrow();
        if scope.is_empty() {
            return;
        }
        let other_block = match record.get("BlockId") {
            Some(Value::Hash(own)) => scope
                .iter()
                .rev()
                .find(|(name, _)| *name == "BlockId")
                .is_some_and(|(_, value)| !matches!(value, Value::Hash(id) if id == own)),
            _ => false,
        };
        for (name, value) in scope.iter().rev() {
            if !record.has(name) && !(other_block && *name == "BlockHeader") {
                record.set(name, value.clone());
            }
        }
    });
}

/// Whether this thread is in any scope
pub fn any() -> bool {
    SCOPE.with(|scope| !scope.borrow().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Level;

    #[test]
    fn scopes_nest_and_end() {
        let mut header = BlockHeader {
            blockNum: 7,
            ..Default::default()
        };
        header.authCode = Some(Vec::new());
        let id = Checksum256::from([7u8; 32]);
        let record = || {
            let mut r = Record::empty().with("Severity", Level::Info);
            apply(&mut r);
            r
        };
        assert!(!any());
        {
            let _block = block(&header, &id);
            let r = record();
            match r.get("BlockHeader") {
                Some(Value::BlockHeader(h)) => {
                    assert_eq!(h.blockNum, 7);
                    assert!(h.authCode.is_none());
                }
                other => panic!("{other:?}"),
            }
            assert!(matches!(r.get("BlockId"), Some(Value::Hash(h)) if *h == id));
            {
                let _peer = scoped("PeerId", Value::Int(3));
                let _inner = scoped("PeerId", Value::Int(4));
                assert!(matches!(record().get("PeerId"), Some(Value::Int(4))));
                // What the record says itself is kept
                let mut own = Record::empty().with("PeerId", Value::Int(9));
                apply(&mut own);
                assert!(matches!(own.get("PeerId"), Some(Value::Int(9))));
            }
            assert!(!record().has("PeerId"));
            assert!(record().has("BlockHeader"));
        }
        assert!(!record().has("BlockHeader"));
        assert!(!any());
        // Another thread has its own
        let _here = scoped("PeerId", Value::Int(1));
        std::thread::spawn(|| assert!(!any())).join().unwrap();
    }
}
