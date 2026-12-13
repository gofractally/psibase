//! What `kvScan` writes: one pSSZ object, the same bytes on every node and
//! in both forms of the destination (`doc/consensus/host-api.md`).
//!
//! The node packs it and a service reads it, so its bytes are a consensus
//! rule: `doc/consensus/host-api-vectors/scan-result.json` pins them for
//! both nodes and both SDKs.

use psio::pssz::{BoundedBytes, BoundedList};

/// The most rows one `kvScan` returns.
pub const MAX_SCAN_ROWS: usize = 64;
/// The longest key of any database (`maxKeySize` is held to it).
pub const MAX_SCAN_KEY: usize = 128;
/// The longest value of any database (`maxValueSize` is held to it).
pub const MAX_SCAN_VALUE: usize = 15 << 20;
/// The bytes of a result with no rows: `more`, `need` and three offsets.
pub const SCAN_RESULT_FIXED: usize = 17;

#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct ScanResult {
    /// The row limit or the room stopped the scan; false when the range is
    /// done.
    pub more: bool,
    /// When a row did not fit: the size that holds the rows returned and
    /// that row. Otherwise 0.
    pub need: u32,
    /// The TRUE size of each row's value, whatever was copied of it.
    pub value_sizes: BoundedList<u32, MAX_SCAN_ROWS>,
    /// The keys, without the handle's prefix.
    pub keys: BoundedList<BoundedBytes<MAX_SCAN_KEY>, MAX_SCAN_ROWS>,
    /// Each value's first `min(size, maxValue)` bytes; no elements at all
    /// when `maxValue` is 0.
    pub values: BoundedList<BoundedBytes<MAX_SCAN_VALUE>, MAX_SCAN_ROWS>,
}

/// What one more row adds to the packed size: `key` bytes of key and, when
/// values are asked for, `copied` bytes of value.
pub fn scan_row_size(key: usize, copied: Option<usize>) -> usize {
    4 + 2 + key + copied.map_or(0, |copied| 4 + copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const PATH: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../doc/consensus/host-api-vectors/scan-result.json"
    );

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }
    /// `len` bytes that differ from place to place and from row to row.
    fn bytes(seed: u8, len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| seed.wrapping_add(i as u8).wrapping_mul(31))
            .collect()
    }

    /// name, more, need, maxValue, rows (key, the value's true size).
    fn cases() -> Vec<(&'static str, bool, u32, u32, Vec<(Vec<u8>, usize)>)> {
        let full = |n: usize| {
            (0..n)
                .map(|i| (bytes(i as u8, MAX_SCAN_KEY), i))
                .collect::<Vec<_>>()
        };
        vec![
            ("no rows: the 17 bytes", false, 0, 0, vec![]),
            ("no rows, a row did not fit", true, 30, 100, vec![]),
            (
                "one row with the empty key, keys only",
                false,
                0,
                0,
                vec![(vec![], 5)],
            ),
            (
                "one row with the empty key and the empty value",
                false,
                0,
                100,
                vec![(vec![], 0)],
            ),
            ("one row", false, 0, 100, vec![(b"key".to_vec(), 7)]),
            (
                "a value that is cut",
                true,
                0,
                4,
                vec![(b"a".to_vec(), 70_000), (b"b".to_vec(), 3)],
            ),
            (
                "rows, keys only: no element in values",
                true,
                0,
                0,
                vec![
                    (b"a".to_vec(), 1),
                    (b"bb".to_vec(), 0),
                    (b"ccc".to_vec(), 300),
                ],
            ),
            (
                "the same rows with values",
                true,
                359,
                1000,
                vec![
                    (b"a".to_vec(), 1),
                    (b"bb".to_vec(), 0),
                    (b"ccc".to_vec(), 300),
                ],
            ),
            (
                "64 rows of the longest key, keys only",
                true,
                0,
                0,
                full(64),
            ),
            (
                "64 rows of the longest key with values",
                false,
                0,
                64,
                full(64),
            ),
        ]
    }

    fn made() -> Value {
        let cases: Vec<Value> = cases()
            .into_iter()
            .map(|(name, more, need, max_value, rows)| {
                let values: Vec<Vec<u8>> = if max_value == 0 {
                    vec![]
                } else {
                    rows.iter()
                        .enumerate()
                        .map(|(i, (_, size))| {
                            bytes(0x80 + i as u8, (*size).min(max_value as usize))
                        })
                        .collect()
                };
                let result = ScanResult {
                    more,
                    need,
                    value_sizes: BoundedList(rows.iter().map(|(_, size)| *size as u32).collect()),
                    keys: BoundedList(
                        rows.iter()
                            .map(|(key, _)| BoundedList(key.clone()))
                            .collect(),
                    ),
                    values: BoundedList(values.iter().cloned().map(BoundedList).collect()),
                };
                let packed = psio::to_pssz(&result);
                // The size as the definition states it, row by row
                let stated = SCAN_RESULT_FIXED
                    + rows
                        .iter()
                        .map(|(key, size)| {
                            scan_row_size(
                                key.len(),
                                (max_value != 0).then(|| (*size).min(max_value as usize)),
                            )
                        })
                        .sum::<usize>();
                assert_eq!(packed.len(), stated, "{name}");
                assert_eq!(
                    psio::from_pssz::<ScanResult>(&packed).expect(name),
                    result,
                    "{name}"
                );
                json!({
                    "name": name,
                    "maxValue": max_value,
                    "more": more,
                    "need": need,
                    "valueSizes": rows.iter().map(|(_, size)| *size).collect::<Vec<_>>(),
                    "keys": rows.iter().map(|(key, _)| hex(key)).collect::<Vec<_>>(),
                    "values": values.iter().map(|v| hex(v)).collect::<Vec<_>>(),
                    "size": packed.len(),
                    "packed": hex(&packed),
                })
            })
            .collect();
        json!({
            "description": "ScanResult, what kvScan writes (doc/consensus/host-api.md): for each case the members and the packed bytes. keys, values and packed are hex. more and need are only members here (what a node sets them to is the conformance service's matter). values has no element when maxValue is 0, and otherwise each value's first min(valueSizes[i], maxValue) bytes. size is 17 + for each row 4 + 2 + the key's length, and 4 + the copied length when maxValue is not 0. Made by rust/psibase/src/scan_result.rs (PSIBASE_WRITE_VECTORS=1), which also reads it back.",
            "cases": cases,
        })
    }

    #[test]
    fn the_vectors() {
        let made = made();
        if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
            std::fs::write(PATH, serde_json::to_string_pretty(&made).unwrap() + "\n").unwrap();
        }
        let file: Value =
            serde_json::from_str(&std::fs::read_to_string(PATH).expect(PATH)).unwrap();
        assert_eq!(file, made, "the file is not what this test makes");
        // And from the file alone: the bytes unpack to the members
        for case in file["cases"].as_array().unwrap() {
            let result: ScanResult =
                psio::from_pssz(&unhex(case["packed"].as_str().unwrap())).unwrap();
            assert_eq!(result.more, case["more"].as_bool().unwrap());
            assert_eq!(result.need as u64, case["need"].as_u64().unwrap());
            assert_eq!(result.keys.0.len(), case["keys"].as_array().unwrap().len());
            assert_eq!(
                result.values.0.len(),
                case["values"].as_array().unwrap().len()
            );
        }
    }

    #[test]
    fn the_empty_result() {
        let packed = psio::to_pssz(&ScanResult::default());
        assert_eq!(hex(&packed), "0000000000110000001100000011000000");
        assert_eq!(packed.len(), SCAN_RESULT_FIXED);
    }

    #[test]
    fn more_rows_than_a_scan_returns_are_not_a_result() {
        let mut result = ScanResult::default();
        result.value_sizes = BoundedList(vec![0; MAX_SCAN_ROWS + 1]);
        result.keys = BoundedList(vec![BoundedList(vec![]); MAX_SCAN_ROWS + 1]);
        assert!(psio::try_to_pssz(&result).is_err());
    }
}
