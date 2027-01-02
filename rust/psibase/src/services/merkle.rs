//! The merkle service: a service's provable events
//! (gofractally/psibase#2447, `packages/user/Merkle`).

#[crate::service(name = "merkle", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    /// Emits a merkle event of the calling service: `thread` the
    /// partition (0), `key` the sender's name for the event (at most 64
    /// bytes), `value` its packed bytes, `days` how long its proof is kept
    /// (1 to 30). The leaf is (the caller, key, value). Whoever can name
    /// the emitter and the key is given the value and the proof. Returns
    /// the leaf's place in the block's tree, from 0 (provisional: not a
    /// lasting name for the event).
    #[action]
    fn emit(thread: u8, key: Vec<u8>, value: Vec<u8>, days: u16) -> u32 {
        unimplemented!()
    }

    /// Sets the range length: a power of two from 2 to 65,536. Only the
    /// `merkle` account.
    #[action]
    fn setRange(length: u32) {
        unimplemented!()
    }

    /// Opens the tree: from here on a merkle event can be emitted. Only
    /// the `merkle` account.
    #[action]
    fn init() {
        unimplemented!()
    }

    /// Whether a merkle event can be emitted now: the tree is open and
    /// this service is the chain's event indexer. Where it is false
    /// `emit` fails: a service that must not fail for want of a proof
    /// asks first.
    #[action]
    fn merkleOpen() -> bool {
        unimplemented!()
    }

    /// This service is, or is no longer, the chain's event indexer. From
    /// `transact` and nobody else.
    #[action]
    fn indexerSet(indexer: bool) {
        unimplemented!()
    }

    /// The start of a block. From `transact` and nobody else.
    #[action]
    fn startBlock() {
        unimplemented!()
    }

    /// The root of this block's merkle events so far. From `transact`
    /// and nobody else.
    #[action]
    fn saveMerkle() -> crate::Checksum256 {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
