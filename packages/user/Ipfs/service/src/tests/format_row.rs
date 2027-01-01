//! THE TABLE OF CHUNKS AND THE STORE'S FORMAT DECLARE ONE ROW, IN TWO
//! PLACES. The service keeps a chunk's small row through its table
//! (`tables::Chunk`, which gives the row its schema and its queries); a
//! node that writes an image of a chain, and one that loads it, read the
//! same row through the format (`core::stored_chunk::Row`), which a crate
//! outside the chain can depend on. These tests hold the two together:
//! the value member for member, both ways, and the key the table makes to
//! the key the format gives.
//!
//! They boot no chain and read no package and no built module: what they
//! hold is in this test module as it is compiled. So a change of either
//! declaration, or of how a table makes its key, fails here before
//! anything is deployed. (The chain test of the rows the service WRITES,
//! `a_chunks_two_rows_are_at_the_keys_the_format_gives…`, holds the same
//! against `vectors/chunk-rows.json`, on the built module.)

use super::IPFS;
use crate::core::{self, stored_chunk};
use crate::tables::{Chunk, ChunkTable};
use psibase::{Table, TableRecord};

/// A chunk's row as each declaration has it, every member different from
/// every other, so that two members which changed places show.
fn rows() -> Vec<(Chunk, stored_chunk::Row)> {
    [
        (
            b"a page".as_slice(),
            0x0102_0304,
            0x0506_0708,
            core::REPLICATED,
        ),
        (
            b"code".as_slice(),
            0x1112_1314,
            0x1516_1718,
            core::OBJECTIVE,
        ),
        (b"".as_slice(), 0, 0, core::REPLICATED),
        (
            b"the most".as_slice(),
            u32::MAX,
            u32::MAX - 1,
            core::OBJECTIVE,
        ),
    ]
    .into_iter()
    .map(|(bytes, size, refs, tier)| {
        let hash = core::sha256(bytes);
        (
            Chunk {
                hash: hash.into(),
                size,
                refs,
                tier,
            },
            stored_chunk::Row {
                hash,
                size,
                refs,
                tier,
            },
        )
    })
    .collect()
}

/// What the service's derive packs, the format's reader reads, and says of
/// it what the table's record says; what the format packs, the table's
/// record reads (validated, as a table reads a row it did not write); and
/// the two pack to the same bytes.
#[test]
fn a_row_the_table_packs_is_the_row_the_format_reads_member_for_member_and_the_other_way_round() {
    for (chunk, row) in rows() {
        let by_the_table = psio::to_pssz(&chunk);
        let read = stored_chunk::read_row(&by_the_table)
            .expect("the format reads the row the table packs");
        assert_eq!(
            (read.hash, read.size, read.refs, read.tier),
            (chunk.hash.into(), chunk.size, chunk.refs, chunk.tier),
            "the format's reading of the table's row"
        );
        let by_the_format = psio::to_pssz(&row);
        let back: Chunk =
            psio::from_pssz(&by_the_format).expect("the table reads the row the format packs");
        assert_eq!(
            (back.hash, back.size, back.refs, back.tier),
            (row.hash.into(), row.size, row.refs, row.tier),
            "the table's reading of the format's row"
        );
        assert_eq!(by_the_table, by_the_format);
    }
}

/// The whole key the table keeps a chunk's row under is the key the
/// format gives for its hash, byte for byte; and the whole key the service
/// keeps the chunk's bytes under is the format's too.
#[test]
fn the_keys_the_service_keeps_a_chunks_two_rows_under_are_the_formats() {
    // A table on no database. It is asked for the key it makes of a
    // row's primary key, by the function its `put`, `remove` and `erase`
    // call; nothing is read or written through it, and it is never
    // closed (nothing was opened).
    let table = std::mem::ManuallyDrop::new(ChunkTable::from_handle_owned(
        unsafe { psibase::KvHandle::from_raw(psibase::native_raw::KvHandle::INVALID) },
        true,
    ));
    for (chunk, _) in rows() {
        // The small row. What the SDK opens a table's handle under is the
        // account and the table's number (`Table::with_service_mode`,
        // which has no function for it: it is spelled here as there);
        // under that handle the table's own key: the byte of an index (0,
        // the primary one, as `put` gives it) and the primary key.
        let mut key = psio::to_key(&(IPFS, <ChunkTable as Table<Chunk>>::TABLE_INDEX));
        key.extend_from_slice(&table.serialize_key(0, &chunk.get_primary_key()).data);
        assert_eq!(
            core::hex(&key),
            core::hex(&stored_chunk::row_key(IPFS.value, &chunk.hash)),
            "the key of a chunk's small row"
        );
        assert!(key.starts_with(&stored_chunk::row_prefix(IPFS.value)));
        // The bytes. The service opens a handle under the format's prefix
        // (`store::chunk_data`) and gives the hash as the key under it.
        let mut key = stored_chunk::data_prefix(IPFS.value);
        key.extend_from_slice(&chunk.hash[..]);
        assert_eq!(
            core::hex(&key),
            core::hex(&stored_chunk::data_key(IPFS.value, &chunk.hash)),
            "the key of a chunk's bytes"
        );
        assert_eq!(key, crate::store::chunk_data_key(IPFS, &chunk.hash));
    }
}
