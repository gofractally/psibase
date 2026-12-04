//! The answer of `GET /native/admin/health/info`
//! (gofractally/psibase#2396): the constants of the format and the store's
//! sizes that a reader of the records needs (the admin page's health view
//! draws segments against them). `doc/node-files/health-ring.md`, "The
//! constants"; the example is `doc/node-files/vectors/health/info.json`.

use super::record::RECORD_SIZE;
use super::ring::VERSION;
pub use psinode_storage::StoreSizes;

/// The body: these members in this order, no spaces, every number a JSON
/// number (all are far below 2^53). The C++ node writes the same bytes
/// (`psibase::health::infoBody`).
pub fn body(capacity: u32, sizes: &StoreSizes, enabled: bool) -> String {
    format!(
        "{{\"version\":{VERSION},\"recordSize\":{RECORD_SIZE},\"capacity\":{capacity},\
         \"segmentSize\":{},\"compactThreshold\":{},\"compactThresholdPinned\":{},\"enabled\":{enabled}}}",
        sizes.segment_size, sizes.compact_threshold, sizes.compact_threshold_pinned
    )
}
