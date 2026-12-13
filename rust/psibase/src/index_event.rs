//! Index requests: the native layer (gofractally/psibase#2405;
//! `rust/node/psinode-native/INDEX-THREADS.md`).
//!
//! A service in a transaction asks an *index service* to index an event
//! ([`index_event`]). The node runs the index service later, off the
//! transaction's path, on one of its index threads, by calling the
//! service's action [`INDEX_ACTION`] with [`IndexArgs`]. An index service
//! is an ordinary service: it keeps its tables as any service does, and on
//! an index thread they are in that thread's own database
//! ([`crate::DbId::events`]), which a transaction reads one block late.
//!
//! This module is the calls and the shapes only. The service macros are
//! built on it.

use crate::{native_raw, AccountNumber, BlockNum, BlockTime, Checksum256, MethodNumber};

/// The index thread of the index services that cannot fail
/// ([`crate::CodeRow::INDEX_CANNOT_FAIL`]): only they are indexed there,
/// with `gas` 0, and a request's value is at most
/// [`MAX_CANNOT_FAIL_EVENT_VALUE`] bytes.
pub const CANNOT_FAIL_INDEX_THREAD: u32 = crate::IndexConfigRow::CANNOT_FAIL_INDEX_THREAD;
/// The index threads of every other index service. Their events run under
/// the gas their request stated, and may fail.
pub const INDEX_THREADS: [u32; 2] = [2, 3];
/// The most bytes of key an index request has.
pub const MAX_INDEX_KEY: usize = 64;
/// The most bytes of value of a request to [`CANNOT_FAIL_INDEX_THREAD`].
/// (To another thread: what a UI event may carry.)
pub const MAX_CANNOT_FAIL_EVENT_VALUE: usize =
    crate::IndexConfigRow::MAX_CANNOT_FAIL_EVENT_VALUE as usize;
/// `flags` of `indexEvent`: the request is a tombstone; it has no value.
pub const INDEX_TOMBSTONE: u32 = 1;

/// The action of an index service the node calls for each index request
/// made to it: `index`, with [`IndexArgs`], sender 0.
pub const INDEX_ACTION: &str = "index";
/// The action of the chain's root service
/// ([`crate::IndexConfigRow::eventRootService`]) the node calls at the end
/// of every block: `endBlock`, with [`EndBlockArgs`], sender 0.
pub const END_BLOCK_ACTION: &str = "endBlock";

/// [`INDEX_ACTION`] as a method number.
pub fn index_method() -> MethodNumber {
    MethodNumber::from(INDEX_ACTION)
}

/// [`END_BLOCK_ACTION`] as a method number.
pub fn end_block_method() -> MethodNumber {
    MethodNumber::from(END_BLOCK_ACTION)
}

/// The arguments of [`INDEX_ACTION`], in this order. An index service
/// declares
///
/// ```ignore
/// #[action]
/// fn index(emitter: AccountNumber, key: Vec<u8>, value: Option<Vec<u8>>,
///          eventNum: u32, gas: u64, blockNum: BlockNum, blockTime: BlockTime)
/// ```
///
/// and the packed arguments of that action are the packed form of this.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct IndexArgs {
    /// The service that made the request.
    pub emitter: AccountNumber,
    /// The request's key (at most [`MAX_INDEX_KEY`] bytes).
    pub key: Vec<u8>,
    /// Its value; `None` for a tombstone.
    pub value: Option<Vec<u8>>,
    /// The number of the request among the index requests of its block,
    /// from 0 (what `indexEvent` returned).
    pub eventNum: u32,
    /// The gas the request stated (0 on [`CANNOT_FAIL_INDEX_THREAD`]).
    pub gas: u64,
    /// The block the request was made in.
    pub blockNum: BlockNum,
    /// That block's time.
    pub blockTime: BlockTime,
}

/// The arguments of [`END_BLOCK_ACTION`]:
///
/// ```ignore
/// #[action]
/// fn endBlock(blockNum: BlockNum, blockTime: BlockTime)
/// ```
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct EndBlockArgs {
    /// The block that ends.
    pub blockNum: BlockNum,
    /// Its time.
    pub blockTime: BlockTime,
}

/// Asks `service` to index an event, on index thread `thread`
/// ([`CANNOT_FAIL_INDEX_THREAD`] or one of [`INDEX_THREADS`]). Returns the
/// number of the request among its block's.
///
/// `gas` is the most the event may use when it is indexed; the event fails
/// when it needs more, and a failed event leaves no row. It must be 0 on
/// [`CANNOT_FAIL_INDEX_THREAD`], where nothing is counted.
///
/// Only a transaction may call it (also when it is tried before it is in a
/// block). The transaction fails if the request is not one the chain takes:
/// a thread there is none of, a service that does not belong on the
/// thread, a key or value too long, or more requests than a transaction or
/// a block may make.
pub fn index_event(gas: u64, thread: u32, service: AccountNumber, key: &[u8], value: &[u8]) -> u32 {
    unsafe {
        native_raw::indexEvent(
            gas,
            thread,
            service.value,
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
            0,
        )
    }
}

/// As [`index_event`], for a tombstone: a request with a key and no value.
pub fn index_tombstone(gas: u64, thread: u32, service: AccountNumber, key: &[u8]) -> u32 {
    unsafe {
        native_raw::indexEvent(
            gas,
            thread,
            service.value,
            key.as_ptr(),
            key.len() as u32,
            core::ptr::null(),
            0,
            INDEX_TOMBSTONE,
        )
    }
}

/// For the chain's root service, on its index thread: `root` is the
/// service's root now. The header of a block has the last root the service
/// reported in it (32 zero bytes if none). A report by any other service
/// is not kept.
pub fn index_set_root(root: &Checksum256) {
    unsafe { native_raw::indexSetRoot(root.as_ptr(), root.len() as u32) }
}

/// For a privileged service, in a transaction: the gas the transaction's
/// index requests have stated so far. What a service that bills
/// transactions adds to the bill.
pub fn index_gas_stated() -> u64 {
    unsafe { native_raw::indexGasStated() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The node packs the arguments as a list in this order; the shapes
    /// here are the same bytes.
    #[test]
    fn the_shapes_are_the_lists_the_node_packs() {
        let time = BlockTime::from_ticks(1_700_000_000_000_000);
        for value in [Some(b"hello".to_vec()), None] {
            let args = IndexArgs {
                emitter: AccountNumber::new(7),
                key: b"k1".to_vec(),
                value: value.clone(),
                eventNum: 3,
                gas: 1_000_000,
                blockNum: 9,
                blockTime: time,
            };
            let list = (
                AccountNumber::new(7),
                b"k1".to_vec(),
                value,
                3u32,
                1_000_000u64,
                9u32,
                time,
            );
            assert_eq!(psio::to_pssz(&args), psio::to_pssz(&list));
            assert_eq!(
                psio::from_pssz::<IndexArgs>(&psio::to_pssz(&list)).unwrap(),
                args
            );
        }
        let end = EndBlockArgs {
            blockNum: 9,
            blockTime: time,
        };
        assert_eq!(psio::to_pssz(&end), psio::to_pssz(&(9u32, time)));
        assert_eq!(index_method(), MethodNumber::from("index"));
        assert_eq!(end_block_method(), MethodNumber::from("endBlock"));
    }

    /// A package's manifest names the flag of an index service that
    /// cannot fail; the installer hands it to `setcode::setFlags`.
    #[test]
    fn a_package_names_the_flag() {
        let info = crate::ServiceInfo {
            flags: vec!["indexCannotFail".into()],
            ..Default::default()
        };
        assert_eq!(info.parse_flags(), crate::CodeRow::INDEX_CANNOT_FAIL);
        assert_eq!(crate::CodeRow::INDEX_CANNOT_FAIL, 1 << 4);
    }
}
