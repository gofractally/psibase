//! WHAT THE NODE GIVES AN INDEX SERVICE AND AN EMITTER, in one place
//! (gofractally/psibase#2405): the two host functions the merkle service
//! and its emitters need. The library's own wrappers are not written yet
//! (`rust/psibase`, the node agent's); when they are, the bodies here
//! become one line each and nothing else in this crate changes.

use psibase::Checksum256;

/// Reports the root of the block's merkle tree as it now stands
/// (`indexSetRoot`). The header's `eventMerkleRoot` is the last one
/// reported in the block.
///
/// A STUB: it does nothing. Nothing calls `index` or `endBlock` until the
/// emitters are switched, and they are not switched before this is the
/// node's call.
pub fn set_root(root: &Checksum256) {
    let _ = root;
}
