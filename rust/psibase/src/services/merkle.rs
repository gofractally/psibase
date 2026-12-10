//! The merkle service: a service's provable events
//! (gofractally/psibase#2447, `packages/user/Merkle`).
//!
//! It is the chain's index service that cannot fail and its event root
//! service (gofractally/psibase#2405): a service asks for a merkle event
//! with [`emit`], which is an index request to it; the node calls its
//! `index` for each request and its `endBlock` at the end of every block,
//! off the transaction's path.

use crate as psibase;

/// How long a merkle event's proof is kept: 30 days from its block, for
/// every event. No emitter states a number.
pub const PROOF_DAYS: u16 = 30;

/// EMITS A MERKLE EVENT of the calling service: the leaf is (the caller,
/// `key`, `value`), under the event root of this block's header.
///
/// `key`: bytes the sender names the event by, at most 64
/// ([`crate::MAX_INDEX_KEY`]). `value`: the event's packed bytes, at most
/// 1,024 ([`crate::MAX_CANNOT_FAIL_EVENT_VALUE`]). A transaction may emit
/// 7 and a block 1,000, unless the chain set other limits
/// ([`crate::IndexConfigRow`]); the node fails the transaction that goes
/// over any of these.
///
/// PUBLIC: anyone who names the emitter and the key is given the value
/// and its proof, with no session.
///
/// NOTHING IS RETURNED. The leaf's place in the block's tree is the merkle
/// index's to say (`merkle+1`: `events(emitter, key) { block event }`).
/// The event is indexed after the transaction, and cannot fail it.
pub fn emit(key: &[u8], value: &[u8]) {
    crate::index_event(0, crate::CANNOT_FAIL_INDEX_THREAD, SERVICE, key, value);
}

#[crate::service(name = "merkle", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, BlockNum, BlockTime};

    /// Sets the range length: a power of two from 2 to 65,536. Only the
    /// `merkle` account.
    #[action]
    fn setRange(length: u32) {
        unimplemented!()
    }

    /// One index request made to this service, given by the node on the
    /// index thread of the services that cannot fail. Sender 0.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn index(emitter: AccountNumber, key: Vec<u8>, value: Option<Vec<u8>>, eventNum: u32, gas: u64, blockNum: BlockNum, blockTime: BlockTime) {
        unimplemented!()
    }

    /// The end of a block, called by the node in every block. Sender 0.
    #[action]
    fn endBlock(blockNum: BlockNum, blockTime: BlockTime) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
