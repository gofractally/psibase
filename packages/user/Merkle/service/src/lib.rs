//! The merkle service (gofractally/psibase#2447, `../INDEX.md`): the
//! chain's index service that cannot fail, and its event root service
//! (gofractally/psibase#2405).
//!
//! A service that wants an event to be provable asks for it with
//! `psibase::services::merkle::emit(key, value)`: an index request to this
//! service. The node gives each request to `index`, off the transaction's
//! path, on the index thread of the services that cannot fail; and calls
//! `endBlock` at the end of every block. What they do is
//! `merkle_core::handler`: the leaf (emitter, key, value), the block's
//! tree, the rows a proof is built from, the root reported after every
//! insert, the range tree, and the range-root leaf at a checkpoint.
//!
//! EVERYTHING IT KEEPS is in the index thread's own database, which this
//! service sees as its standard database. Its query service (`merkle+1`)
//! reads the same rows, as of the head block, and builds proofs.
//!
//! A proof is kept 30 days from its block, for every event.

pub use merkle_core as core;
pub use merkle_core::MAX_KEY;

pub mod indexed;

#[psibase::service(name = "merkle")]
#[allow(non_snake_case)]
pub mod service {
    use merkle_core::handler::RANGE_KEY;
    use merkle_core::range::is_range_length;
    use psibase::*;

    /// SETS THE RANGE LENGTH P: a power of two from 2 to 65,536. Only the
    /// `merkle` account. A range that is growing when the length changes
    /// is given up: its events get no checkpoint. So this is for a chain's
    /// set-up, before anything relies on its proofs.
    ///
    /// The length is the index's to keep: this is an index request of
    /// this service to itself (key `range`), which makes no leaf. It is
    /// one of the transaction's merkle events, and holds from the block
    /// it is in.
    #[action]
    fn setRange(length: u32) {
        if get_sender() != get_service() {
            abort_message("only the merkle account sets the range length");
        }
        if !is_range_length(length) {
            abort_message("a range length is a power of two from 2 to 65536");
        }
        index_event(0, CANNOT_FAIL_INDEX_THREAD, get_service(), RANGE_KEY, &length.to_le_bytes());
    }

    /// ONE INDEX REQUEST made to this service, given by the node. Sender
    /// 0: only the node calls it, and no transaction can. It cannot fail
    /// on anything it is given or finds.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn index(emitter: AccountNumber, key: Vec<u8>, value: Option<Vec<u8>>, eventNum: u32, gas: u64, blockNum: BlockNum, blockTime: BlockTime) {
        let _ = (eventNum, gas);
        if get_sender() != AccountNumber::new(0) {
            abort_message("only the node gives this service an index request");
        }
        crate::indexed::index(emitter, &key, value.as_deref(), blockNum, blockTime.floor::<psio::time::Seconds>().ticks());
    }

    /// THE END OF A BLOCK, called by the node in every block on a chain
    /// that names this service its event root service. Sender 0.
    #[action]
    fn endBlock(blockNum: BlockNum, blockTime: BlockTime) {
        if get_sender() != AccountNumber::new(0) {
            abort_message("only the node ends a block for this service");
        }
        crate::indexed::end_block(blockNum, blockTime.floor::<psio::time::Seconds>().ticks());
    }
}

#[cfg(test)]
mod tests;
