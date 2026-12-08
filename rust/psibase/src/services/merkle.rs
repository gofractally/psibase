//! The merkle service: a service's provable events
//! (gofractally/psibase#2447, `packages/user/Merkle`).

use crate as psibase;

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

    /// The start of a block: takes the event root of the block before
    /// into the range tree, and in a checkpoint block whose range held a
    /// merkle event returns the hash of the range-root leaf. From the
    /// `events` service and nobody else.
    #[action]
    fn blockStart() -> Option<crate::Checksum256> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
