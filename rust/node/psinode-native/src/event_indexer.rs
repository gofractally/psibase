//! `EventIndexer.{hpp,cpp}` (plan T27): the history index of a block,
//! built by the node-local service `x-index`.
//!
//! The service is called once for a block (`x-index::run(blockNum)`). It
//! registers a region of its own linear memory (`eventsRegion`) and reads
//! the block's history events out of it (`eventsWait`), one record after
//! another:
//!
//! ```text
//! [u32 size of the event][u64 service][the packed UiEvent]
//! ```
//!
//! and writes what it makes of them into the block's own history database
//! (`DbId::writeOnly`), in a `Database` of its own on the block's base
//! revision. The block then takes the tree it built (`adopt_root`) and puts
//! its own few changes to that database on top.
//!
//! **Where this differs from the C++.** There the indexer has a thread of
//! its own and reads the node's event ring while the block is built; the
//! chain thread waits for it at the end of the block. Here the service runs
//! on the thread that builds the block, at the point where the C++ chain
//! thread waits (`BlockContext::write_revision`, after `callOnBlock`), and
//! `eventsWait` never waits: every event of the block is already there.
//! What the service is given and what it may read are the same: the
//! history events of the transactions that succeeded, in order, and the
//! state of the block's base revision. So there is no ring between the
//! chain thread and the indexer: the block's own buffer
//! (`BlockContext::events`) is what the indexer reads, and the cost is the
//! service's run at the end of a block that has history events (a block
//! without any does not call it).
//!
//! The node (`psinode/src/run.rs`) and `psitest` set
//! `SystemContext::event_indexer`. The fork database marks the blocks it
//! builds and applies (`BlockContext::keep_ui_events`), produced and
//! received alike. Delivery to sockets is `ui_events.rs`.

use crate::block_context::BlockContext;
use crate::db::ConstRevisionPtr;
use crate::error::{check, Error, Result};
use crate::native_functions::MAX_UI_EVENT_SIZE;
use crate::system_context::SystemContext;
use psibase::{AccountNumber, Action, BlockNum, DbId, MethodNumber};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// C++ `EventKind::history`.
pub const EVENT_KIND_HISTORY: u32 = 1;

/// `EventIndexer::finished`, `abandoned`, `restart`.
pub const FINISHED: i64 = -1;
pub const ABANDONED: i64 = -2;
pub const RESTART: i64 = -3;

/// One history event of the block being indexed.
struct Record {
    service: AccountNumber,
    event: Vec<u8>,
}

/// C++ `SystemContext::indexerPort`: what the `eventsRegion` and
/// `eventsWait` host functions talk to while the service runs.
#[derive(Default)]
pub struct IndexerPort {
    /// Whether a block is being indexed (C++ `working == current`).
    working: Cell<bool>,
    records: RefCell<Vec<Record>>,
    /// On an index thread (`index_threads.rs`): the block's log of
    /// history events, read as the chain thread publishes it, in place of
    /// `records`.
    stream: RefCell<Option<crate::index_threads::LogReader<crate::index_threads::HistoryRecord>>>,
    /// The next record to hand over (C++ the hub's `indexCursor`).
    cursor: Cell<usize>,
    /// The region: where it is in the service's memory, and how far it is
    /// filled.
    region: Cell<Option<(u32, u32)>>,
    filled: Cell<u32>,
}

impl IndexerPort {
    /// C++ `registerRegion`. `region` is (pointer, size) in the calling
    /// service's linear memory.
    pub fn register_region(&self, region: (u32, u32)) -> Result<()> {
        check(self.working.get(), "No block is being indexed")?;
        check(
            self.region.get().is_none(),
            "The block's region is already registered",
        )?;
        check(region.1 >= 4096, "The region is too small")?;
        self.region.set(Some(region));
        self.filled.set(0);
        Ok(())
    }

    /// C++ `UiEventHub::indexRead`: copies the records that fit into
    /// `dest`. Returns how many bytes were written and whether the next
    /// record did not fit.
    fn index_read(&self, dest: &mut [u8]) -> (u32, bool) {
        let records = self.records.borrow();
        let stream = self.stream.borrow();
        let mut used = 0usize;
        let mut pos = self.cursor.get();
        let mut full = false;
        loop {
            let (service, event): (AccountNumber, &[u8]) = match &*stream {
                Some(log) => match log.get(pos) {
                    Some((service, event)) => (*service, event),
                    None => break,
                },
                None => match records.get(pos) {
                    Some(record) => (record.service, &record.event),
                    None => break,
                },
            };
            let bytes = event.len();
            if 12 + bytes > dest.len() - used {
                full = true;
                break;
            }
            dest[used..used + 4].copy_from_slice(&(bytes as u32).to_le_bytes());
            dest[used + 4..used + 12].copy_from_slice(&service.value.to_le_bytes());
            dest[used + 12..used + 12 + bytes].copy_from_slice(event);
            used += 12 + bytes;
            pos += 1;
        }
        self.cursor.set(pos);
        (used as u32, full)
    }

    /// C++ `waitEvents`. `region` is where the caller says its region is,
    /// `memory` those bytes, `consumed` how far the caller has read.
    pub fn wait_events(&self, region: (u32, u32), memory: &mut [u8], consumed: u32) -> Result<i64> {
        if !self.working.get() {
            return Ok(ABANDONED);
        }
        // An instance whose memory moved cannot go on
        let Some(registered) = self.region.get() else {
            return Err(Error::msg("The indexer's region moved"));
        };
        check(region.0 == registered.0, "The indexer's region moved")?;
        let capacity = registered.1.min(memory.len() as u32);
        let mut filled = self.filled.get();
        check(
            consumed <= filled,
            "The indexer read past the block's events",
        )?;
        if consumed == filled
            && filled != 0
            && ((capacity - filled) as usize) < 12 + MAX_UI_EVENT_SIZE
        {
            // All of it was read and the next event may not fit: the region
            // is filled again from its front
            self.filled.set(0);
            return Ok(RESTART);
        }
        loop {
            let (got, full) = self.index_read(&mut memory[filled as usize..capacity as usize]);
            filled += got;
            self.filled.set(filled);
            if filled > consumed {
                return Ok(i64::from(filled));
            }
            if full {
                self.filled.set(0);
                return Ok(RESTART);
            }
            // Everything published was read. On an index thread the block
            // may still be running: this is where the thread waits for
            // the chain thread (the chain thread never waits here).
            let waited = self
                .stream
                .borrow()
                .as_ref()
                .map(|log| log.wait(self.cursor.get()));
            match waited {
                Some(crate::index_threads::Wait::Ready) => continue,
                Some(crate::index_threads::Wait::Abandoned) => {
                    self.working.set(false);
                    return Ok(ABANDONED);
                }
                // The block is over and everything was read.
                Some(crate::index_threads::Wait::Closed) | None => return Ok(FINISHED),
            }
        }
    }

    /// C++ `releaseRegion`: the call is over, however it ended.
    pub fn release_region(&self) {
        self.region.set(None);
        self.filled.set(0);
    }
}

/// C++ `EventIndexer`, without its thread.
pub struct EventIndexer {
    /// C++ `makeContext`: called once, at the first block.
    make_context: Box<dyn Fn() -> Result<SystemContext>>,
    context: RefCell<Option<Rc<SystemContext>>>,
    port: Rc<IndexerPort>,
    /// A failure is logged once (C++ `said`).
    said: Cell<bool>,
}

impl EventIndexer {
    /// `make_context`: a system context of the indexer's own, on the same
    /// database.
    pub fn new(make_context: Box<dyn Fn() -> Result<SystemContext>>) -> EventIndexer {
        EventIndexer {
            make_context,
            context: RefCell::new(None),
            port: Rc::new(IndexerPort::default()),
            said: Cell::new(false),
        }
    }

    fn context(&self) -> Result<Rc<SystemContext>> {
        if let Some(context) = &*self.context.borrow() {
            return Ok(context.clone());
        }
        let context = (self.make_context)()?;
        *context.indexer_port.borrow_mut() = Some(self.port.clone());
        let context = Rc::new(context);
        *self.context.borrow_mut() = Some(context.clone());
        Ok(context)
    }

    /// Indexes one block: the C++ `begin` ... `finish` of a block, and the
    /// runner of the indexer's thread in between. `base` is the revision
    /// the block was built on, `events` the history events of its
    /// transactions that succeeded, in order. Returns the revision that
    /// holds the index, or nothing if the block has no index (the indexer
    /// could not run, which is logged).
    pub fn index_block(
        &self,
        block_num: BlockNum,
        base: ConstRevisionPtr,
        events: Vec<(AccountNumber, Vec<u8>)>,
    ) -> Option<ConstRevisionPtr> {
        let port = &self.port;
        *port.records.borrow_mut() = events
            .into_iter()
            .map(|(service, event)| Record { service, event })
            .collect();
        port.cursor.set(0);
        port.region.set(None);
        port.filled.set(0);
        port.working.set(true);
        let result = (|| -> Result<Option<ConstRevisionPtr>> {
            let context = self.context()?;
            // One call of the indexer for the block, in one database
            // session: nothing of it is in a revision until the block
            // takes it.
            let writer = context.shared_database.create_writer();
            let block = BlockContext::new(&context, base, writer, true)?;
            block.db.set_owned_writer(
                DbId::WriteOnly,
                Some(context.shared_database.create_owned_writer()?),
            );
            let action = Action {
                sender: AccountNumber::default(),
                service: "x-index".parse().expect("a valid account name"),
                method: MethodNumber::from("run"),
                rawData: psio::to_pssz(&(block_num,)),
            };
            if block.exec_indexer_action(action)? {
                Ok(Some(block.db.get_modified_revision()?))
            } else {
                Ok(None)
            }
        })();
        // However the call ended, nothing is copied into its memory now
        port.release_region();
        port.working.set(false);
        port.records.borrow_mut().clear();
        match result {
            Ok(index) => index,
            Err(e) => {
                // A block is not held up, and never fails, for its index
                if !self.said.replace(true) {
                    log::warn!(target: "psinode",
                        "History events of block {block_num} are not indexed: {e}");
                }
                None
            }
        }
    }
}

/// [`EventIndexer::index_block`] on an index thread: `x-index::run` for
/// one block, in `context` (the thread's own, whose port is `port`),
/// reading the block's history events from `log` while the block is
/// built. Returns when the block is closed or given up. The revision
/// holds the index (`None`: the service was not given every event; the
/// block was given up, or the service ended early).
pub fn index_stream(
    context: &Rc<SystemContext>,
    port: &Rc<IndexerPort>,
    block_num: BlockNum,
    base: ConstRevisionPtr,
    log: crate::index_threads::LogReader<crate::index_threads::HistoryRecord>,
) -> Result<Option<ConstRevisionPtr>> {
    port.records.borrow_mut().clear();
    *port.stream.borrow_mut() = Some(log);
    port.cursor.set(0);
    port.region.set(None);
    port.filled.set(0);
    port.working.set(true);
    let result = (|| -> Result<Option<ConstRevisionPtr>> {
        let writer = context.shared_database.create_writer();
        let block = BlockContext::new(context, base, writer, true)?;
        block.db.set_owned_writer(
            DbId::WriteOnly,
            Some(context.shared_database.create_owned_writer()?),
        );
        let action = Action {
            sender: AccountNumber::default(),
            service: "x-index".parse().expect("a valid account name"),
            method: MethodNumber::from("run"),
            rawData: psio::to_pssz(&(block_num,)),
        };
        if block.exec_indexer_action(action)? {
            Ok(Some(block.db.get_modified_revision()?))
        } else {
            Ok(None)
        }
    })();
    port.release_region();
    port.working.set(false);
    port.stream.borrow_mut().take();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port_with(events: &[(u64, Vec<u8>)]) -> IndexerPort {
        let port = IndexerPort::default();
        *port.records.borrow_mut() = events
            .iter()
            .map(|(service, event)| Record {
                service: AccountNumber::new(*service),
                event: event.clone(),
            })
            .collect();
        port.working.set(true);
        port
    }

    #[test]
    fn records_are_handed_over_in_order_and_then_the_block_is_finished() {
        let port = port_with(&[(7, vec![1, 2, 3]), (9, vec![4])]);
        let mut memory = vec![0u8; 8192];
        // Nothing is registered yet.
        assert!(port.wait_events((64, 8192), &mut memory, 0).is_err());
        assert!(port.register_region((64, 100)).is_err());
        port.register_region((64, 8192)).unwrap();
        assert!(port.register_region((64, 8192)).is_err());
        // Another place is not the region.
        assert!(port.wait_events((65, 8192), &mut memory, 0).is_err());
        let filled = port.wait_events((64, 8192), &mut memory, 0).unwrap();
        assert_eq!(filled, 12 + 3 + 12 + 1);
        assert_eq!(&memory[0..4], &3u32.to_le_bytes());
        assert_eq!(&memory[4..12], &7u64.to_le_bytes());
        assert_eq!(&memory[12..15], &[1, 2, 3]);
        assert_eq!(&memory[15..19], &1u32.to_le_bytes());
        assert_eq!(&memory[19..27], &9u64.to_le_bytes());
        assert_eq!(memory[27], 4);
        // Reading past what was given is refused; all read: finished.
        assert!(port.wait_events((64, 8192), &mut memory, 29).is_err());
        assert_eq!(
            port.wait_events((64, 8192), &mut memory, 28).unwrap(),
            FINISHED
        );
        port.release_region();
        port.working.set(false);
        assert_eq!(
            port.wait_events((64, 8192), &mut memory, 0).unwrap(),
            ABANDONED
        );
        assert!(port.register_region((64, 8192)).is_err());
    }

    #[test]
    fn a_full_region_is_filled_again_from_its_front() {
        // Three events of 2,000 bytes in a region of 4,096: two fit.
        let events: Vec<(u64, Vec<u8>)> = (0..3).map(|i| (i, vec![i as u8; 2000])).collect();
        let port = port_with(&events);
        let mut memory = vec![0u8; 4096];
        port.register_region((0, 4096)).unwrap();
        assert_eq!(port.wait_events((0, 4096), &mut memory, 0).unwrap(), 4024);
        assert_eq!(
            port.wait_events((0, 4096), &mut memory, 4024).unwrap(),
            RESTART
        );
        assert_eq!(port.wait_events((0, 4096), &mut memory, 0).unwrap(), 2012);
        assert_eq!(memory[12], 2);
        // All of it was read and another event might not fit: once more
        // from the front, where there is nothing left.
        assert_eq!(
            port.wait_events((0, 4096), &mut memory, 2012).unwrap(),
            RESTART
        );
        assert_eq!(
            port.wait_events((0, 4096), &mut memory, 0).unwrap(),
            FINISHED
        );
    }

    #[test]
    fn a_block_without_events_is_finished_at_once() {
        let port = port_with(&[]);
        let mut memory = vec![0u8; 4096];
        port.register_region((0, 4096)).unwrap();
        assert_eq!(
            port.wait_events((0, 4096), &mut memory, 0).unwrap(),
            FINISHED
        );
    }
}
