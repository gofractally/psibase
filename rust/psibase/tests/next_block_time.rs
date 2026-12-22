//! The earliest time the next block can have
//! (`psibase::earliest_next_block_time`), by the vectors the C++ function
//! is held to as well (`libraries/psibase/common/tests/block_time.cpp`):
//! the same answer for each time, and none where the file says there is
//! none.

use psibase::{earliest_next_block_time, BlockTime};

#[test]
fn the_earliest_time_of_the_next_block_is_as_the_vectors_say() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../doc/consensus/vectors/next-block-time.json"
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    let mut refused = 0;
    for case in cases {
        let time = u32::try_from(case["time"].as_u64().unwrap()).unwrap();
        let said = earliest_next_block_time(BlockTime::from_ticks(time)).map(|next| next.ticks());
        let next = case["next"]
            .as_u64()
            .map(|next| u32::try_from(next).unwrap());
        assert_eq!(said, next, "time {time}");
        refused += usize::from(next.is_none());
    }
    assert_eq!(refused, 1);
}
