//! `doc/consensus/vectors/snapshot-own-rows.json`: which rows of the
//! node's own database (`nativeSubjective`, 65) the loader of a snapshot
//! file takes (gofractally/psibase#2284; SNAPSHOT-AND-BLOCKLOG.md, "Rows
//! of 65: the rule of the format"). A file with any row that is not taken
//! is refused whole.
//!
//! `PSIBASE_WRITE_SNAPSHOT_OWN_ROWS_VECTORS=1` writes the file from the
//! cases below; without it the file is read and held to the loader's
//! rule, and to the cases (so the file cannot be left behind).

use psibase as nt;
use psibase::Checksum256;
use psinode::load_snapshot::{is_block_data_of, NOT_BLOCK_DATA};
use std::collections::BTreeSet;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn id(num: u32, fill: u8) -> Checksum256 {
    let mut id = [fill; 32];
    id[..4].copy_from_slice(&num.to_be_bytes());
    id.into()
}

fn cases() -> Vec<serde_json::Value> {
    let log = [id(5, 0xa1), id(6, 0xb2), id(9, 0xc3)];
    let absent = id(7, 0xd4);
    let data = |of: &Checksum256, aux: Option<Vec<u8>>| {
        psio::to_pssz(&nt::BlockDataRow {
            blockId: *of,
            auxConsensusData: aux,
        })
    };
    let key = |of: &Checksum256| psio::to_key(&nt::block_data_key(of));
    let code = b"\0asm\x01\0\0\0".to_vec();
    let code_hash = psibase::sha256(&code);
    let service = psibase::AccountNumber::new(0x1234_5678);
    // (a row with a proof ends with the proof, so a byte after it is a
    // byte of the proof; a row without one ends where its fixed part
    // says, so a byte after it makes it no row)
    assert_eq!(
        [data(&log[1], Some(vec![1, 2, 3, 4, 5])), vec![0]].concat(),
        data(&log[1], Some(vec![1, 2, 3, 4, 5, 0]))
    );
    let rows: Vec<(&str, Vec<u8>, Vec<u8>, bool)> = vec![
        ("the data of a block of the log, with a proof", key(&log[1]), data(&log[1], Some(vec![1, 2, 3, 4, 5])), true),
        (
            "the data of a block of the log, with a proof and a byte after it: the row whose proof is one byte longer",
            key(&log[1]),
            [data(&log[1], Some(vec![1, 2, 3, 4, 5])), vec![0]].concat(),
            true,
        ),
        ("the data of a block of the log, without a proof", key(&log[0]), data(&log[0], None), true),
        ("the data of a block of the log, with an empty proof", key(&log[2]), data(&log[2], Some(Vec::new())), true),
        ("the data of a block that is not in the log", key(&absent), data(&absent, Some(vec![1])), false),
        ("the key of a block of the log, the data of another block of the log", key(&log[0]), data(&log[1], None), false),
        ("the key of a block of the log, the data of a block that is not in it", key(&log[0]), data(&absent, None), false),
        ("the key of a block that is not in the log, the data of one that is", key(&absent), data(&log[0], None), false),
        ("a byte after the data of a block of the log without a proof: not a row", key(&log[0]), [data(&log[0], None), vec![0]].concat(), false),
        ("the data cut short", key(&log[0]), data(&log[0], Some(vec![1, 2, 3]))[..35].to_vec(), false),
        ("no value", key(&log[0]), Vec::new(), false),
        ("a byte after the key", [key(&log[0]), vec![0]].concat(), data(&log[0], None), false),
        ("the key cut short", key(&log[0])[..20].to_vec(), data(&log[0], None), false),
        ("the prefix of the table alone", psio::to_key(&nt::block_data_prefix()), data(&log[0], None), false),
        (
            "a CodeRow",
            psio::to_key(&nt::code_key(service)),
            psio::to_pssz(&nt::CodeRow { codeNum: service, flags: nt::CodeRow::IS_PRIVILEGED, codeHash: code_hash, vmType: 0, vmVersion: 0 }),
            false,
        ),
        (
            "a CodeByHashRow",
            psio::to_key(&nt::code_by_hash_key(&code_hash, 0, 0)),
            psio::to_pssz(&nt::CodeByHashRow { codeHash: code_hash, vmType: 0, vmVersion: 0, inflatedSize: 0, code }),
            false,
        ),
        ("a row of the run queue", psio::to_key(&nt::run_key(1)), vec![1, 2, 3, 4], false),
        ("a row of the run queue whose value is the data of a block of the log", psio::to_key(&nt::run_key(1)), data(&log[0], None), false),
        ("the host configuration", psio::to_key(&nt::host_config_key()), vec![0], false),
        ("a consensus change row", psio::to_key(&nt::consensus_change_key(5)), vec![0; 12], false),
        ("an empty key", Vec::new(), data(&log[0], None), false),
    ];
    rows.into_iter()
        .map(|(name, key, value, taken)| {
            serde_json::json!({
                "name": name,
                "logIds": log.iter().map(|id| hex(&id[..])).collect::<Vec<_>>(),
                "key": hex(&key),
                "value": hex(&value),
                "taken": taken,
            })
        })
        .collect()
}

#[test]
fn the_loader_takes_the_rows_the_vector_says() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/snapshot-own-rows.json");
    let document = serde_json::json!({ "refusal": NOT_BLOCK_DATA, "cases": cases() });
    if std::env::var_os("PSIBASE_WRITE_SNAPSHOT_OWN_ROWS_VECTORS").is_some_and(|v| !v.is_empty()) {
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&document).unwrap() + "\n",
        )
        .unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file, document, "the file is not the one the cases make");
    assert_eq!(
        file["refusal"].as_str().unwrap(),
        "the snapshot holds a row of the node's own database that is not the data of one of its blocks: key "
    );
    let (mut taken, mut refused) = (0, 0);
    for case in file["cases"].as_array().unwrap() {
        let ids: BTreeSet<Checksum256> = case["logIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| unhex(id.as_str().unwrap()).try_into().unwrap())
            .collect();
        let expected = case["taken"].as_bool().unwrap();
        let got = is_block_data_of(
            &ids,
            &unhex(case["key"].as_str().unwrap()),
            &unhex(case["value"].as_str().unwrap()),
        );
        assert_eq!(got, expected, "{}", case["name"]);
        // with no block in the log nothing is taken
        assert!(!is_block_data_of(
            &BTreeSet::new(),
            &unhex(case["key"].as_str().unwrap()),
            &unhex(case["value"].as_str().unwrap())
        ));
        if expected {
            taken += 1
        } else {
            refused += 1
        }
    }
    assert_eq!((taken, refused), (4, 17));
}
