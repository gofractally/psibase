//! Vectors for a second implementation of index threads (the C++ node):
//! files of plain lines that say, byte for byte and gas for gas, what this
//! node does. Each test here writes its lines again from the code and
//! holds the file to them, so a file cannot drift from the node.
//!
//! * `tests/data/index-bytes-vectors.txt`: the bytes of everything a block,
//!   a database or a signature holds for index requests.
//! * `tests/data/index-event-vectors.txt`: index events run as an index
//!   thread runs them: whether each ends or fails, and the gas it used.
//!
//! Written again with `PSINODE_WRITE_INDEX_VECTORS=1`. The engine's own
//! vectors (operators, bulk memory, traps) are
//! `../psizam/tests/engine-data/gas-vectors.txt`; the rule of the standard
//! open is `tests/data/standard-open-vectors.txt`.

mod common;
use common::index_services::{
    account, assemble, escaped, sha256_check, sha256_pattern, IMPORTS, SHA256_IMPORT,
};
use common::Scratch;
use psibase::{AccountNumber, Action, BlockTime, Checksum256, CodeByHashRow, CodeRow, DbId};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::index_threads::{
    pack_record, unpack_record, FailedBits, IndexRequest, IndexThreads, Spawn,
};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Holds the file to `text`, or writes it when asked.
fn hold(file: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file);
    if std::env::var_os("PSINODE_WRITE_INDEX_VECTORS").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    assert!(
        recorded == text,
        "{file} is not what the node does (PSINODE_WRITE_INDEX_VECTORS=1 writes it again)"
    );
}

// ── Bytes ───────────────────────────────────────────────────────────────────

/// A set of event numbers as the file writes it: numbers and ranges
/// `first-last` or `first-last/step`, separated by commas; `-` is none.
fn set_of(spec: &str) -> Vec<u32> {
    let mut set = Vec::new();
    if spec == "-" {
        return set;
    }
    for part in spec.split(',') {
        let (range, step) = part
            .split_once('/')
            .map_or((part, 1), |(range, step)| (range, step.parse().unwrap()));
        let (first, last) = range.split_once('-').map_or((range, range), |pair| pair);
        set.extend((first.parse::<u32>().unwrap()..=last.parse().unwrap()).step_by(step));
    }
    set
}

const TIME: u32 = 1_700_000_000;

#[test]
fn index_bytes_vectors() {
    let mut lines: Vec<String> = [
        "# The bytes of index requests, for a second implementation (INDEX-THREADS.md, \"Vectors\").",
        "# The test index_bytes_vectors (psinode-native/tests/index_vectors.rs) writes these lines from the node's code",
        "# and fails if the file differs. Fields are separated by a tab. Bytes are in hexadecimal; \"-\" is no bytes",
        "# or an absent value, as each line says. Accounts and methods are given as their numbers (u64).",
        "#",
        "# record <count> <failed> <bytes>",
        "#   The block's record of failed events for <count> index requests of which the set <failed> failed",
        "#   (numbers and ranges first-last or first-last/step, separated by commas; \"-\" is none).",
        "#   <bytes> \"none\": the block has no record.",
        "# record-refused <bytes>",
        "#   A record a node refuses (\"the block's record of failed events is not valid\").",
        "# failed-key <blockNum> <eventNum> <key>",
        "#   The key of a row of the table of failed events in an events database.",
        "# failed-row <blockNum> <blockTime, seconds> <eventNum> <service> <emitter> <request key> <request value, \"none\" for a tombstone> <gas> <value>",
        "#   The value of that row.",
        "# index-config-key <key>",
        "# index-config <maxCannotFailEventsPerTransaction> <maxCannotFailEventsPerBlock> <eventRootService> <value>",
        "#   The row IndexConfigRow of the native database. The first line is the row a chain without one is taken to have.",
        "# state-checksum <serviceRoot> <nativeRoot> <events1 root> <events2 root> <events3 root> <rows in events1> <in events2> <in events3> <headDelta: id/size, or \"-\"> <bytes>",
        "#   The packed StateChecksum (what producers sign is sha256 of it after 4 fixed bytes).",
        "#   With no row in the three databases the member eventsRoots is absent.",
        "#   headDelta names the state delta of the block the state is of (doc/consensus/state-deltas.md, section 6a):",
        "#   there on every chain a node runs; \"-\" is the checksum of a chain whose headers carry no previousDelta.",
        "# state-checksum-refused <bytes>",
        "#   A packed StateChecksum that is not in its one form.",
        "# events-root <rows: key=value, separated by commas, in key order> <root>",
        "#   The root of an events database (KvMerkle over every row in key order), as in eventsRoots. \"-\" is no rows.",
        "# method <name> <number>",
        "# index-action <service> <emitter> <key> <value, \"none\" for a tombstone> <eventNum> <gas> <blockNum> <blockTime> <packed Action> <its rawData alone>",
        "#   The action the node gives an index service for a request: sender 0, method index.",
        "# end-block-action <service> <blockNum> <blockTime> <packed Action> <its rawData alone>",
        "#   The action the node gives the root service at the end of a block: sender 0, method endBlock.",
        "# sha256 <input> <digest>",
        "#   The host function sha256(data, len, out): the 32 bytes it writes for these input bytes (SHA-256, FIPS 180-4).",
        "# sha256-repeat <byte> <count> <digest>",
        "#   The same for an input of <count> bytes that are all <byte>.",
    ]
    .iter()
    .map(|line| line.to_string())
    .collect();

    // The record
    for (count, failed) in [
        (1u32, "-"),
        (1, "0"),
        (2, "0"),
        (2, "1"),
        (2, "0-1"),
        (3, "2"),
        (3, "1-2"),
        (64, "63"),
        (65, "0,64"),
        (65, "64"),
        (128, "0-63"),
        (128, "0-64"),
        (256, "0-127"),
        (500, "-"),
        (500, "250"),
        (500, "0-499/2"),
        (500, "0-249,251-499"),
        (500, "0-499"),
        (800, "1-3,500,799"),
        (1000, "0-999/3"),
        (65_535, "-"),
        (65_535, "0"),
        (65_535, "40000"),
        (65_535, "65534"),
        (65_535, "0,65534"),
        (65_535, "0-65534/2"),
        (65_535, "0-39999,40001-65534"),
        (65_535, "1-65534"),
        (65_535, "0-65534"),
    ] {
        let set = set_of(failed);
        let bits = FailedBits::default();
        for event in &set {
            bits.set(*event);
        }
        let record = pack_record(count, &bits);
        assert_eq!(record.is_none(), set.is_empty());
        if let Some(record) = &record {
            let (got, words) = unpack_record(record).unwrap();
            assert_eq!(got, count);
            let marked: Vec<u32> = (0..count)
                .filter(|n| words[*n as usize / 64] >> (n % 64) & 1 != 0)
                .collect();
            assert_eq!(marked, set);
        }
        lines.push(format!(
            "record\t{count}\t{failed}\t{}",
            record.map_or("none".to_string(), |record| hex(&record))
        ));
    }
    for refused in [
        // No bytes; no count; a count of zero; a first byte that is not 0 or 1
        vec![],
        vec![0, 3],
        vec![0, 0, 0, 0, 0],
        vec![2, 3, 0, 0x01, 0b0100],
        // A bit past the count; no failed event; all failed said as "none indexed" the wrong way
        vec![0, 3, 0, 0x01, 0b1000],
        vec![0, 3, 0, 0, 0],
        vec![1, 3, 0, 0x01, 0b0111],
        // The meaning that sets more bits
        vec![0, 3, 0, 0x01, 0b0110],
        vec![1, 3, 0, 0x01, 0b0110],
        vec![1, 2, 0, 0x01, 0b10],
        // A run of zero words cut in two; too few words; too many; bytes left over
        vec![0, 0x20, 0x03, 0x01, 1, 0x00, 5, 0x00, 5],
        vec![0, 0x20, 0x03, 0x01, 1, 0x00, 10],
        vec![0, 0x20, 0x03, 0x01, 1, 0x00, 12],
        vec![0, 0x20, 0x03, 0x01, 1, 0x00, 11, 0x00],
        // Two full words not counted together (256 events, the first 128 failed)
        [0u8, 0, 1]
            .into_iter()
            .chain([0xff; 9])
            .chain([0])
            .chain([0xff; 9])
            .chain([0])
            .chain([0, 1])
            .collect(),
    ] {
        assert!(unpack_record(&refused).is_err(), "{refused:?}");
        lines.push(format!("record-refused\t{}", hex(&refused)));
    }

    // The table of failed events
    let (service, emitter) = (account("idxvec"), account("emitter"));
    for (block, event) in [
        (0u32, 0u32),
        (3, 2),
        (0x0102_0304, 0x0a0b_0c0d),
        (u32::MAX, 65_534),
    ] {
        lines.push(format!(
            "failed-key\t{block}\t{event}\t{}",
            hex(&psio::to_key(&psibase::failed_index_event_key(
                block, event
            )))
        ));
    }
    for (block, event, key, value, gas) in [
        (
            3u32,
            2u32,
            &b"k1"[..],
            Some(&b"hello"[..]),
            1_000_000_000u64,
        ),
        (3, 2, b"k1", None, 1_000_000_000),
        (3, 2, b"k1", Some(b""), 0),
        (
            0x0102_0304,
            65_534,
            &[0xab; 64],
            Some(&[0xcd; 300]),
            u64::MAX,
        ),
        (7, 0, b"", None, 1),
    ] {
        let row = psibase::FailedIndexEventRow {
            blockNum: block,
            blockTime: BlockTime::from_ticks(TIME),
            eventNum: event,
            service,
            emitter,
            key: key.to_vec(),
            value: value.map(<[u8]>::to_vec),
            gas,
        };
        let packed = psio::to_pssz(&row);
        assert_eq!(
            psio::from_pssz::<psibase::FailedIndexEventRow>(&packed).unwrap(),
            row
        );
        lines.push(format!(
            "failed-row\t{block}\t{TIME}\t{event}\t{}\t{}\t{}\t{}\t{gas}\t{}",
            service.value,
            emitter.value,
            hex(key),
            value.map_or("none".to_string(), hex),
            hex(&packed)
        ));
    }

    // The settings row
    lines.push(format!(
        "index-config-key\t{}",
        hex(&psio::to_key(&psibase::index_config_key()))
    ));
    for (per_transaction, per_block, root) in [
        (7u32, 1000u32, 0u64),
        (7, 1000, account("merkle").value),
        (1, 65_535, account("idxtree").value),
        (0, 0, u64::MAX),
    ] {
        let row = psibase::IndexConfigRow {
            maxCannotFailEventsPerTransaction: per_transaction,
            maxCannotFailEventsPerBlock: per_block,
            eventRootService: AccountNumber::new(root),
        };
        let packed = psio::to_pssz(&row);
        assert_eq!(packed.len(), 16);
        lines.push(format!(
            "index-config\t{per_transaction}\t{per_block}\t{root}\t{}",
            hex(&packed)
        ));
    }

    // The signed state checksum, and the root of an events database
    let rows: Vec<(Vec<u8>, Vec<u8>)> = {
        let own = psio::to_key(&service);
        let mut rows = vec![(
            psio::to_key(&psibase::failed_index_event_key(3, 2)),
            psio::to_pssz(&psibase::FailedIndexEventRow {
                blockNum: 3,
                blockTime: BlockTime::from_ticks(TIME),
                eventNum: 2,
                service,
                emitter,
                key: b"k1".to_vec(),
                value: Some(b"hello".to_vec()),
                gas: 1_000_000_000,
            }),
        )];
        for (key, value) in [
            (&b""[..], &b"empty key"[..]),
            (b"e\x00", b"first"),
            (b"e\x01", b""),
            (b"n", b"\x02\x00\x00\x00"),
        ] {
            rows.push(([&own[..], key].concat(), value.to_vec()));
        }
        rows.sort();
        rows
    };
    let root_of = |rows: &[(Vec<u8>, Vec<u8>)]| -> Checksum256 {
        let mut merkle = psibase::KvMerkle::new();
        for (key, value) in rows {
            merkle.push(key, value).unwrap();
        }
        merkle.root()
    };
    let empty = root_of(&[]);
    assert_eq!(empty, [0u8; 32]);
    for rows in [&rows[..0], &rows[..1], &rows[1..2], &rows[..]] {
        let text: Vec<String> = rows
            .iter()
            .map(|(key, value)| format!("{}={}", hex(key), hex(value)))
            .collect();
        lines.push(format!(
            "events-root\t{}\t{}",
            if text.is_empty() {
                "-".to_string()
            } else {
                text.join(",")
            },
            hex(&root_of(rows))
        ));
    }
    let (service_root, native_root) = ([0x11u8; 32], [0x22u8; 32]);
    let some = root_of(&rows);
    // The same checksums for `doc/consensus/vectors/state-checksum.json`
    let mut checksum_cases: Vec<String> = Vec::new();
    let full =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    for (roots, counts) in [
        ([empty; 3], [0u64; 3]),
        ([empty, empty, some], [0, 0, 5]),
        ([some, empty, empty], [5, 0, 0]),
        ([root_of(&rows[..1]), root_of(&rows[1..2]), some], [1, 1, 5]),
    ] {
        let head_delta = psibase::StateDeltaRef {
            id: [0x33; 32],
            size: 0x0102_0304,
        };
        for head_delta in [None, Some(head_delta)] {
            let checksum =
                psibase::StateChecksum::with_events(service_root, native_root, roots, counts)
                    .with_head_delta(head_delta);
            assert!(checksum.is_canonical());
            let packed = psio::to_pssz(&checksum);
            // The fixed part: its size, the two roots, then a place of
            // one byte for eventsRoots when a member follows it or it is
            // there, and one for headDelta when it is there.
            assert_eq!(
                packed.len(),
                match (counts == [0; 3], head_delta.is_some()) {
                    (true, false) => 65,
                    (false, false) => 162,
                    (true, true) => 107,
                    (false, true) => 203,
                }
            );
            assert_eq!(
                psio::from_pssz::<psibase::StateChecksum>(&packed).unwrap(),
                checksum
            );
            {
                // (the node's own: what its producers sign)
                let signed = psibase::snapshot::StateSignatureInfo::new(&checksum).data;
                assert_eq!(signed[..4], [0x00, 0xce, 0xa8, 0x43]);
                let events = if counts == [0; 3] {
                    "null".to_string()
                } else {
                    format!(
                        "{{\"events1\": \"{}\", \"events2\": \"{}\", \"events3\": \"{}\"}}",
                        full(&roots[0]),
                        full(&roots[1]),
                        full(&roots[2])
                    )
                };
                let delta = match &head_delta {
                    Some(named) => format!(
                        "{{\"id\": \"{}\", \"size\": {}}}",
                        full(&named.id),
                        named.size
                    ),
                    None => "null".to_string(),
                };
                checksum_cases.push(format!(
                    "    {{\n      \"name\": \"eventsRoots {}, headDelta {}\",\n      \"serviceRoot\": \"{}\",\n      \"nativeRoot\": \"{}\",\n      \"eventsRows\": [{}, {}, {}],\n      \"eventsRoots\": {events},\n      \"headDelta\": {delta},\n      \"size\": {},\n      \"packed\": \"{}\",\n      \"signed\": \"{}\"\n    }}",
                    if counts == [0; 3] { "absent".to_string() } else { format!("there (rows {}, {}, {})", counts[0], counts[1], counts[2]) },
                    if head_delta.is_some() { "there" } else { "absent" },
                    full(&service_root),
                    full(&native_root),
                    counts[0],
                    counts[1],
                    counts[2],
                    packed.len(),
                    full(&packed),
                    full(&signed)
                ));
            }
            lines.push(format!(
                "state-checksum\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                hex(&service_root),
                hex(&native_root),
                hex(&roots[0]),
                hex(&roots[1]),
                hex(&roots[2]),
                counts[0],
                counts[1],
                counts[2],
                match &head_delta {
                    Some(named) => format!("{}/{}", hex(&named.id), named.size),
                    None => "-".to_string(),
                },
                hex(&packed)
            ));
        }
    }
    let twice = psibase::StateChecksum {
        eventsRoots: Some(psibase::EventsRoots {
            events1: empty,
            events2: empty,
            events3: empty,
        }),
        headDelta: None,
        ..psibase::StateChecksum::without_events(service_root, native_root)
    };
    assert!(!twice.is_canonical());
    lines.push(format!(
        "state-checksum-refused\t{}",
        hex(&psio::to_pssz(&twice))
    ));
    {
        let refused = psio::to_pssz(&twice);
        let text = format!(
            "{{\n  \"definition\": \"doc/consensus/state-deltas.md, section 6a; doc/consensus/header-v2.md, section 10\",\n  \"note\": \"bytes are lower-case hex. packed is the PSSZ of StateChecksum {{serviceRoot, nativeRoot, eventsRoots?, headDelta?}}. signed is what a producer signs: 00 ce a8 43, then sha256 of packed. eventsRows is the number of rows in events1, events2, events3: eventsRoots is absent exactly when all three are 0. The same bytes are the lines state-checksum of rust/node/psinode-native/tests/data/index-bytes-vectors.txt. refused: packed bytes a node does not take (a checksum has one form).\",\n  \"vectors\": [\n{}\n  ],\n  \"refused\": [\n    {{\"name\": \"eventsRoots there with three empty databases\", \"packed\": \"{}\"}}\n  ]\n}}\n",
            checksum_cases.join(",\n"),
            full(&refused)
        );
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../doc/consensus/vectors/state-checksum.json");
        if std::env::var_os("PSINODE_WRITE_INDEX_VECTORS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let recorded =
            std::fs::read_to_string(&path).expect("doc/consensus/vectors/state-checksum.json");
        assert!(recorded == text, "doc/consensus/vectors/state-checksum.json is not what the node does (PSINODE_WRITE_INDEX_VECTORS=1 writes it again)");
        // Read back as a second implementation would: the bytes are the
        // checksum the members say, and the refused bytes are refused.
        let file: serde_json::Value = serde_json::from_str(&recorded).unwrap();
        let unhex = |text: &str| -> Vec<u8> {
            (0..text.len() / 2)
                .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
                .collect()
        };
        let cases = file["vectors"].as_array().unwrap();
        assert_eq!(cases.len(), 8);
        let mut forms = std::collections::BTreeSet::new();
        for case in cases {
            let packed = unhex(case["packed"].as_str().unwrap());
            let checksum: psibase::StateChecksum = psio::from_pssz(&packed).unwrap();
            assert!(checksum.is_canonical());
            assert_eq!(
                full(&checksum.serviceRoot),
                case["serviceRoot"].as_str().unwrap()
            );
            assert_eq!(
                full(&checksum.nativeRoot),
                case["nativeRoot"].as_str().unwrap()
            );
            assert_eq!(
                checksum.eventsRoots.is_some(),
                !case["eventsRoots"].is_null()
            );
            if let Some(roots) = &checksum.eventsRoots {
                assert_eq!(
                    full(&roots.events1),
                    case["eventsRoots"]["events1"].as_str().unwrap()
                );
                assert_eq!(
                    full(&roots.events2),
                    case["eventsRoots"]["events2"].as_str().unwrap()
                );
                assert_eq!(
                    full(&roots.events3),
                    case["eventsRoots"]["events3"].as_str().unwrap()
                );
            }
            assert_eq!(checksum.headDelta.is_some(), !case["headDelta"].is_null());
            if let Some(named) = &checksum.headDelta {
                assert_eq!(full(&named.id), case["headDelta"]["id"].as_str().unwrap());
                assert_eq!(named.size, case["headDelta"]["size"].as_u64().unwrap());
            }
            assert_eq!(packed.len() as u64, case["size"].as_u64().unwrap());
            assert_eq!(psio::to_pssz(&checksum), packed);
            forms.insert((
                checksum.eventsRoots.is_some(),
                checksum.headDelta.is_some(),
                packed.len(),
            ));
        }
        // the four packed forms
        assert_eq!(
            forms.into_iter().collect::<Vec<_>>(),
            vec![
                (false, false, 65),
                (false, true, 107),
                (true, false, 162),
                (true, true, 203)
            ]
        );
        for case in file["refused"].as_array().unwrap() {
            let packed = unhex(case["packed"].as_str().unwrap());
            assert!(!psio::from_pssz::<psibase::StateChecksum>(&packed)
                .is_ok_and(|checksum| checksum.is_canonical()));
        }
    }

    // The two actions the node makes
    lines.push(format!("method\tindex\t{}", psibase::index_method().value));
    lines.push(format!(
        "method\tendBlock\t{}",
        psibase::end_block_method().value
    ));
    for (key, value, event, gas, block) in [
        (
            &b"k1"[..],
            Some(&b"hello"[..]),
            0u32,
            1_000_000_000u64,
            7u32,
        ),
        (b"k1", None, 1, 1_000_000_000, 7),
        (b"", Some(b""), 65_534, 0, u32::MAX),
        (
            &[0xab; 64],
            Some(&[0xcd; 300]),
            0x0a0b_0c0d,
            u64::MAX,
            0x0102_0304,
        ),
    ] {
        let args = psibase::IndexArgs {
            emitter,
            key: key.to_vec(),
            value: value.map(<[u8]>::to_vec),
            eventNum: event,
            gas,
            blockNum: block,
            blockTime: BlockTime::from_ticks(TIME),
        };
        let data = psio::to_pssz(&args);
        let action = Action {
            sender: AccountNumber::default(),
            service,
            method: psibase::index_method(),
            rawData: data.clone().into(),
        };
        lines.push(format!(
            "index-action\t{}\t{}\t{}\t{}\t{event}\t{gas}\t{block}\t{TIME}\t{}\t{}",
            service.value,
            emitter.value,
            hex(key),
            value.map_or("none".to_string(), hex),
            hex(&psio::to_pssz(&action)),
            hex(&data)
        ));
    }
    for block in [7u32, u32::MAX] {
        let data = psio::to_pssz(&psibase::EndBlockArgs {
            blockNum: block,
            blockTime: BlockTime::from_ticks(TIME),
        });
        let action = Action {
            sender: AccountNumber::default(),
            service,
            method: psibase::end_block_method(),
            rawData: data.clone().into(),
        };
        lines.push(format!(
            "end-block-action\t{}\t{block}\t{TIME}\t{}\t{}",
            service.value,
            hex(&psio::to_pssz(&action)),
            hex(&data)
        ));
    }
    // The host function sha256. The digests are computed here by another
    // implementation than the host function's, and three are the
    // standard's own examples; then the host function is run on every
    // input, in a service on an index thread, and must give them.
    let nist = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let mut inputs: Vec<Vec<u8>> = vec![Vec::new(), b"abc".to_vec(), nist.to_vec()];
    // (around the end of a block of 64 bytes, where the padding takes a
    // block more; and over many blocks)
    inputs.extend([1usize, 55, 56, 63, 64, 65, 119, 120, 1100].map(sha256_pattern));
    let digest = |bytes: &[u8]| -> [u8; 32] { psibase::sha256(bytes).into() };
    let mut checks = Vec::new();
    for input in &inputs {
        lines.push(format!("sha256\t{}\t{}", hex(input), hex(&digest(input))));
        let (data, len) = escaped(input);
        checks.push(self::service(
            &format!("{SHA256_IMPORT}\n(data (i32.const 4096) \"{data}\")"),
            "",
            &sha256_check(4096, len as u32, 8192, &digest(input)),
        ));
    }
    let million = vec![b'a'; 1_000_000];
    lines.push(format!(
        "sha256-repeat\t61\t1000000\t{}",
        hex(&digest(&million))
    ));
    checks.push(self::service(
        SHA256_IMPORT,
        "",
        &format!(
            "(drop (memory.grow (i32.const 16))) (memory.fill (i32.const 196608) (i32.const 0x61) (i32.const 1000000)) {}",
            sha256_check(196608, 1_000_000, 8192, &digest(&million))
        ),
    ));
    let line = |start: &str| {
        lines
            .iter()
            .find(|line| line.starts_with(start))
            .cloned()
            .unwrap_or_default()
    };
    assert!(line("sha256\t-\t")
        .ends_with("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
    assert!(line("sha256\t616263\t")
        .ends_with("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    assert!(line(&format!("sha256\t{}\t", hex(nist)))
        .ends_with("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"));
    assert!(line("sha256-repeat\t")
        .ends_with("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"));
    let bench = Bench::new();
    for (n, module) in checks.into_iter().enumerate() {
        let state = bench.state(account("idxvec"), &Code::Module(module));
        // (on thread 1, where no gas is counted, and on thread 3)
        assert!(
            matches!(run(&bench, &state, 1, &[event(0)])[0], Outcome::Ends(_)),
            "sha256 vector {n}, thread 1"
        );
        assert!(
            matches!(
                run(&bench, &state, 3, &[event(1 << 40)])[0],
                Outcome::Ends(_)
            ),
            "sha256 vector {n}, thread 3"
        );
    }
    // (and the comparison is made: a digest with one bit changed fails)
    let mut wrong = digest(b"abc");
    wrong[0] ^= 1;
    let module = self::service(
        &format!("{SHA256_IMPORT}\n(data (i32.const 4096) \"abc\")"),
        "",
        &sha256_check(4096, 3, 8192, &wrong),
    );
    let state = bench.state(account("idxvec"), &Code::Module(module));
    assert_eq!(run(&bench, &state, 3, &[event(AMPLE)])[0], Outcome::Fails);
    hold("index-bytes-vectors.txt", &(lines.join("\n") + "\n"));
}

// ── Events ──────────────────────────────────────────────────────────────────

/// A store with nothing in it but what a case puts there, and the index
/// work done on this thread.
struct Bench {
    _scratch: Scratch,
    shared: SharedDatabase,
    writer: WriterPtr,
    empty: ConstRevisionPtr,
    threads: IndexThreads,
}

/// What a case finds under the service's account.
enum Code {
    /// This module, deployed.
    Module(Vec<u8>),
    /// These bytes as its code, with this `vmType`.
    Raw(Vec<u8>, u8),
    /// No such account.
    NoAccount,
    /// An account without code (a code hash of zeros).
    NoCode,
    /// An account whose code record is missing.
    NoRecord,
}

impl Bench {
    fn new() -> Bench {
        let scratch = Scratch::new("index-vectors");
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 28),
            OpenMode::CreateNew,
        )
        .unwrap();
        let database = shared.clone();
        let threads = IndexThreads::new(Spawn::Inline(Box::new(move |metered| {
            let cache = if metered {
                WasmCache::metered(16, None)?
            } else {
                WasmCache::new(16, None)?
            };
            let mut context = SystemContext::new(database.clone(), cache);
            context.trace = false;
            Ok(context)
        })));
        let writer = shared.create_writer();
        let empty = shared.get_head();
        Bench {
            _scratch: scratch,
            shared,
            writer,
            empty,
            threads,
        }
    }

    /// The state a case runs on: the code rows of the service and nothing
    /// else. Every `events` database is empty.
    fn state(&self, service: AccountNumber, code: &Code) -> ConstRevisionPtr {
        let database = Database::new(self.shared.clone(), self.empty.clone());
        let session = database.start_write(self.writer.clone()).unwrap();
        let (bytes, vm_type, has_record) = match code {
            Code::Module(bytes) => (bytes.clone(), 0, true),
            Code::Raw(bytes, vm_type) => (bytes.clone(), *vm_type, true),
            Code::NoRecord => (b"gone".to_vec(), 0, false),
            Code::NoAccount | Code::NoCode => (Vec::new(), 0, false),
        };
        // The record holds the bytes compressed, as any code row does
        // (also bytes that are no module: what is refused is running them).
        let stored = has_record.then(|| CodeByHashRow::of_module(&bytes, vm_type, 1));
        let hash = match (&stored, code) {
            (_, Code::NoCode) => [0u8; 32],
            (Some(row), _) => row.codeHash,
            (None, _) => psibase::sha256(&bytes),
        };
        if !matches!(code, Code::NoAccount) {
            let row = CodeRow {
                codeNum: service,
                flags: 0,
                codeHash: hash,
                vmType: vm_type,
                vmVersion: 1,
            };
            database
                .kv_put(CodeRow::DB, &psibase::code_key(service), &row)
                .unwrap();
        }
        if let Some(row) = stored {
            database
                .kv_put(CodeByHashRow::DB, &row.key(), &row)
                .unwrap();
        }
        let revision = database.get_modified_revision().unwrap();
        drop(session);
        revision
    }
}

/// The request every case makes unless it says otherwise.
const KEY: &[u8] = b"k1";
const VALUE: &[u8] = b"hello";
const AMPLE: u64 = 10_000_000;
const BLOCK: u32 = 7;

struct Event {
    key: Vec<u8>,
    value: Option<Vec<u8>>,
    gas: u64,
}
fn event(gas: u64) -> Event {
    Event {
        key: KEY.to_vec(),
        value: Some(VALUE.to_vec()),
        gas,
    }
}

/// What an event came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// It ended and used this much gas.
    Ends(u64),
    /// The event failed: on a thread that counts gas it is marked in the
    /// block's record and has a row in the table of failed events.
    Fails,
    /// Not the event's failure but the node's: nothing is marked and the
    /// block is not valid on this node.
    Node,
}

/// The events of one case, in one block, on one thread, as that index
/// thread runs them: one instance of the service for the block, a new one
/// after a failed event.
fn run(bench: &Bench, state: &ConstRevisionPtr, thread: usize, events: &[Event]) -> Vec<Outcome> {
    let requests: Vec<(usize, IndexRequest)> = events
        .iter()
        .enumerate()
        .map(|(n, event)| {
            (
                thread,
                IndexRequest {
                    event_num: n as u32,
                    trx_num: 0,
                    emitter: account("emitter"),
                    service: account("idxvec"),
                    gas: event.gas,
                    key: event.key.clone(),
                    value: event.value.clone(),
                },
            )
        })
        .collect();
    match bench
        .threads
        .trial(state.clone(), BLOCK, BlockTime::from_ticks(TIME), &requests)
    {
        Ok(samples) => {
            assert_eq!(samples.len(), events.len());
            samples
                .iter()
                .map(|sample| {
                    if sample.failed {
                        Outcome::Fails
                    } else {
                        Outcome::Ends(sample.gas_used)
                    }
                })
                .collect()
        }
        Err(_) => vec![Outcome::Node; events.len()],
    }
}

/// The import of a host function by its name, as `$name`, and a call of
/// it with every argument zero.
fn probe(name: &str) -> (String, String) {
    let function = psizam::admission::HOST_FUNCTIONS
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("{name} is not a host function"));
    let kind = |code: &u8| match code {
        0x7f => "i32",
        0x7e => "i64",
        other => panic!("{name}: type {other:#x}"),
    };
    let params: String = function
        .params
        .iter()
        .map(|code| format!(" {}", kind(code)))
        .collect();
    let results: String = function
        .results
        .iter()
        .map(|code| format!(" {}", kind(code)))
        .collect();
    let import = format!(
        "(import \"env\" \"{name}\" (func $probe_{name}{}{}))",
        if params.is_empty() {
            String::new()
        } else {
            format!(" (param{params})")
        },
        if results.is_empty() {
            String::new()
        } else {
            format!(" (result{results})")
        },
    );
    let zeros: String = function
        .params
        .iter()
        .map(|code| format!(" ({}.const 0)", kind(code)))
        .collect();
    let call = format!("(call $probe_{name}{zeros})");
    (
        import,
        if function.results.is_empty() {
            call
        } else {
            format!("(drop {call})")
        },
    )
}

/// A service for a case. `more`: imports, functions, tables and data
/// besides the usual; `start`: the body of its `start` export; `body`:
/// what it does with an action. Its memory has `k1` at 16, `k2` at 20,
/// `hello` at 32, 64 bytes of `K` at 100, and a call at 3000 when `more`
/// puts one there.
fn service(more: &str, start: &str, body: &str) -> Vec<u8> {
    let imports: String = ["writeConsole"].iter().map(|name| probe(name).0).collect();
    let (more_imports, more_rest): (Vec<&str>, Vec<&str>) = more
        .lines()
        .partition(|line| line.trim_start().starts_with("(import"));
    assemble(format!(
        r#"
(module
  {IMPORTS}
  {imports}
  {more_imports}
  (memory (export "memory") 3)
  (global $count (mut i32) (i32.const 0))
  (data (i32.const 16) "k1")
  (data (i32.const 20) "k2")
  (data (i32.const 32) "hello")
  (data (i32.const 100) "KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK")
  {more_rest}
  (func $spin (param $turns i32)
    (local $i i32) (local $x i32)
    (block $done
      (loop $turn
        (br_if $done (i32.ge_u (local.get $i) (local.get $turns)))
        (local.set $x (i32.add (i32.rotl (i32.xor (local.get $x) (local.get $i)) (i32.const 7)) (i32.const 40503)))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $turn))))
  (func (export "start") (param i64)
    {start})
  (func $called (param i64 i64 i32)
    (local $h i32) (local $n i32)
    {body}))
"#,
        more_imports = more_imports.join("\n"),
        more_rest = more_rest.join("\n"),
    ))
}

/// A call of `service::method(data)` as `sender`: its three numbers as a
/// data segment at 3000 and its arguments as one at 3100 (clear of the
/// action the service is given, which is at 1024), and the length
/// of the arguments. [`CALL`] makes it.
fn call_at_2000(
    sender: AccountNumber,
    service: AccountNumber,
    method: psibase::MethodNumber,
    data: &[u8],
) -> (String, usize) {
    let mut words = Vec::new();
    for word in [sender.value, service.value, method.value] {
        words.extend(word.to_le_bytes());
    }
    let (words, _) = escaped(&words);
    let (bytes, len) = escaped(data);
    (
        format!("(data (i32.const 3000) \"{words}\")\n(data (i32.const 3100) \"{bytes}\")"),
        len,
    )
}

/// `db::open(db, prefix, mode)` by the service itself.
fn open_at_2000(db: DbId, prefix: &[u8], mode: u8) -> (String, usize) {
    use psibase::ServiceWrapper;
    let action = psibase::services::db::Wrapper::pack().open(db, prefix.to_vec(), mode);
    call_at_2000(
        account("idxvec"),
        action.service,
        action.method,
        &action.rawData,
    )
}

/// The call [`call_at_2000`] put in memory, with these flags and this
/// many bytes of arguments: what `call` answered, an `i64`.
fn call_made(len: usize, flags: u64) -> String {
    format!(
        "(call $call (i64.load (i32.const 3000)) (i64.load (i32.const 3008)) (i64.load (i32.const 3016)) \
         (i32.const 3100) (i32.const {len}) (i64.const {flags}) (i32.const 61000) (i32.const 64))"
    )
}

struct Case {
    name: String,
    thread: usize,
    code: Code,
    events: Vec<Event>,
    /// Also find the least gas the (one) event ends with, and one less.
    edge: bool,
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut one = |name: &str, more: &str, start: &str, body: &str| {
        cases.push(Case {
            name: name.to_string(),
            thread: 3,
            code: Code::Module(service(more, start, body)),
            events: vec![event(AMPLE)],
            edge: true,
        });
    };
    const OPEN: &str = "(local.set $h (call $own (local.get 0)))";
    const PUT: &str = "(drop (call $kvPutFlags (local.get $h) (i32.const 16) (i32.const 2) (i32.const 32) (i32.const 5) (i32.const 0)))";

    // What an event costs before it does anything, and its `start`
    one("empty", "", "", "");
    one(
        "data-segment-4096",
        &format!("(data (i32.const 70000) \"{}\")", "\\5a".repeat(4096)),
        "",
        "",
    );
    one(
        "start-export-1000-turns",
        "",
        "(call $spin (i32.const 1000))",
        "",
    );
    one(
        "start-function-1000-turns",
        "(func $init (call $spin (i32.const 1000)))\n(start $init)",
        "",
        "",
    );
    one("1000-turns", "", "", "(call $spin (i32.const 1000))");

    // Each host function an index service may call
    one(
        "getResult-none",
        "",
        "",
        "(drop (call $getResult (i32.const 8192) (i32.const 4) (i32.const 0)))",
    );
    one(
        "setRetval-10-bytes",
        "",
        "",
        "(call $setRetval (i32.const 100) (i32.const 10))",
    );
    one(
        "writeConsole-10-bytes",
        "",
        "",
        "(call $probe_writeConsole (i32.const 100) (i32.const 10))",
    );
    one(
        "importHandles-none",
        "",
        "",
        "(drop (call $importHandles (i32.const 61000) (i32.const 256)))",
    );
    one("open", "", "", OPEN);
    one("kvOpenAt", "", "", &format!("{OPEN} (drop (call $kvOpenAt (local.get $h) (i32.const 16) (i32.const 2) (i32.const 3)))"));
    one(
        "kvClose",
        "",
        "",
        &format!("{OPEN} (call $kvClose (local.get $h))"),
    );
    one("kvPut-2-5", "", "", &format!("{OPEN} {PUT}"));
    one("kvPut-64-1000", "", "", &format!("{OPEN} (drop (call $kvPutFlags (local.get $h) (i32.const 100) (i32.const 64) (i32.const 4096) (i32.const 1000) (i32.const 0)))"));
    one("kvPut-twice", "", "", &format!("{OPEN} {PUT} {PUT}"));
    one("kvGet-none", "", "", &format!("{OPEN} (drop (call $kvGet (local.get $h) (i32.const 16) (i32.const 2) (i32.const 8192) (i32.const 64) (i32.const 0)))"));
    one("kvGet-5", "", "", &format!("{OPEN} {PUT} (drop (call $kvGet (local.get $h) (i32.const 16) (i32.const 2) (i32.const 8192) (i32.const 64) (i32.const 0)))"));
    one(
        "kvRemove-none",
        "",
        "",
        &format!("{OPEN} (call $kvRemove (local.get $h) (i32.const 16) (i32.const 2))"),
    );
    one(
        "kvRemove",
        "",
        "",
        &format!("{OPEN} {PUT} (call $kvRemove (local.get $h) (i32.const 16) (i32.const 2))"),
    );
    // A scan of the service's rows from `k1` on, one row at most, with
    // its value; the same from the end; and the removal of that range
    const SCAN: &str = "(drop (call $kvScan (local.get $h) (i32.const 16) (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 8192) (i32.const 256) (i32.const 1) (i32.const 64)))";
    const SCAN_BACK: &str = "(drop (call $kvScan (local.get $h) (i32.const 16) (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8192) (i32.const 256) (i32.const 1) (i32.const 64)))";
    const REMOVE_RANGE: &str = "(drop (call $kvRemoveRange (local.get $h) (i32.const 16) (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 8)))";
    one("kvScan-none", "", "", &format!("{OPEN} {SCAN}"));
    one("kvScan", "", "", &format!("{OPEN} {PUT} {SCAN}"));
    one(
        "kvScan-from-the-end-none",
        "",
        "",
        &format!("{OPEN} {SCAN_BACK}"),
    );
    one(
        "kvScan-from-the-end",
        "",
        "",
        &format!("{OPEN} {PUT} {SCAN_BACK}"),
    );
    one(
        "kvRemoveRange-none",
        "",
        "",
        &format!("{OPEN} {REMOVE_RANGE}"),
    );
    one(
        "kvRemoveRange",
        "",
        "",
        &format!("{OPEN} {PUT} {REMOVE_RANGE}"),
    );
    for len in [0usize, 55, 64, 65, 170, 1100] {
        let expected: [u8; 32] = psibase::sha256(&vec![0u8; len]).into();
        one(
            &format!("sha256-{len}-bytes"),
            SHA256_IMPORT,
            "",
            &sha256_check(4096, len as u32, 8192, &expected),
        );
    }
    // (more memory than a module may have: -1, and the event goes on)
    one(
        "memory-grow-refused",
        "",
        "",
        "(drop (memory.grow (i32.const 65536)))",
    );
    drop(one);

    // The request's own bytes are paid for as the service is given them
    for (name, key, value) in [
        ("action-tombstone", KEY.to_vec(), None),
        ("action-value-1000", KEY.to_vec(), Some(vec![0x61; 1000])),
        ("action-key-64", vec![0x4b; 64], Some(VALUE.to_vec())),
    ] {
        cases.push(Case {
            name: name.to_string(),
            thread: 3,
            code: Code::Module(service("", "", "")),
            events: vec![Event {
                key,
                value,
                gas: AMPLE,
            }],
            edge: true,
        });
    }

    // Who pays for `start`: the event that finds no instance of its
    // service. That is the service's first event of the block, and its
    // first after an event of it failed. Here the third event of every
    // instance fails.
    let counting = "(global.set $count (i32.add (global.get $count) (i32.const 1))) (if (i32.eq (global.get $count) (i32.const 3)) (then unreachable))";
    cases.push(Case {
        name: "start-is-paid-by-the-event-that-needs-the-instance".to_string(),
        thread: 3,
        code: Code::Module(service("", "(call $spin (i32.const 1000))", counting)),
        events: (0..7).map(|_| event(AMPLE)).collect(),
        edge: false,
    });
    // The same when `start` takes more than the event has: every event
    // fails in `start`, and none ever finds an instance
    cases.push(Case {
        name: "start-out-of-gas".to_string(),
        thread: 3,
        code: Code::Module(service("", "(call $spin (i32.const 1000))", "")),
        events: (0..3).map(|_| event(5_000)).collect(),
        edge: false,
    });

    // Every way an event fails
    let mut fails = |name: &str, more: &str, start: &str, body: &str, gas: u64| {
        cases.push(Case {
            name: name.to_string(),
            thread: 3,
            code: Code::Module(service(more, start, body)),
            events: vec![event(gas)],
            edge: false,
        });
    };
    fails(
        "fails-abortMessage",
        "",
        "",
        "(call $abortMessage (i32.const 32) (i32.const 5))",
        AMPLE,
    );
    fails("fails-out-of-gas", "", "", "(loop $l (br $l))", 100_000);
    fails(
        "fails-out-of-gas-in-a-host-call",
        "",
        "",
        &format!("{OPEN} {PUT}"),
        5_600,
    );
    fails("fails-trap-unreachable", "", "", "unreachable", AMPLE);
    fails(
        "fails-trap-divide-by-zero",
        "",
        "",
        "(drop (i32.div_u (i32.const 1) (local.get $n)))",
        AMPLE,
    );
    fails(
        "fails-trap-integer-overflow",
        "",
        "",
        "(drop (i32.div_s (i32.const 0x80000000) (i32.sub (local.get $n) (i32.const 1))))",
        AMPLE,
    );
    fails(
        "fails-trap-memory-read-out-of-bounds",
        "",
        "",
        "(drop (i32.load (i32.add (i32.const 0x7ffffff0) (local.get $n))))",
        AMPLE,
    );
    fails(
        "fails-trap-memory-write-out-of-bounds",
        "",
        "",
        "(i32.store (i32.add (i32.const 0x7ffffff0) (local.get $n)) (i32.const 1))",
        AMPLE,
    );
    fails(
        "fails-trap-fill-out-of-bounds",
        "",
        "",
        "(memory.fill (i32.const 196000) (i32.const 7) (i32.const 4096))",
        AMPLE,
    );
    let table = "(type $t (func (param i32) (result i32)))\n(table 2 funcref)\n(elem (i32.const 0) $wrong)\n(func $wrong (param i64) (result i32) (i32.const 1))";
    fails(
        "fails-trap-indirect-call-null",
        table,
        "",
        "(drop (call_indirect (type $t) (i32.const 0) (i32.const 1)))",
        AMPLE,
    );
    fails(
        "fails-trap-indirect-call-signature",
        table,
        "",
        "(drop (call_indirect (type $t) (i32.const 0) (i32.const 0)))",
        AMPLE,
    );
    fails(
        "fails-trap-table-out-of-bounds",
        table,
        "",
        "(drop (call_indirect (type $t) (i32.const 0) (i32.const 2)))",
        AMPLE,
    );
    fails(
        "fails-trap-stack-overflow",
        "(func $deep (param i32) (result i32) (i32.add (call $deep (i32.add (local.get 0) (i32.const 1))) (i32.const 1)))",
        "",
        "(drop (call $deep (i32.const 0)))",
        1 << 40,
    );
    fails("fails-trap-in-start", "", "unreachable", "", AMPLE);
    fails(
        "fails-trap-in-start-function",
        "(func $init unreachable)\n(start $init)",
        "",
        "",
        AMPLE,
    );
    // A host function's refusal of what it was given
    fails("fails-host-pointer-out-of-memory", "", "", &format!("{OPEN} (drop (call $kvPutFlags (local.get $h) (i32.const 0x7ffffff0) (i32.const 16) (i32.const 32) (i32.const 5) (i32.const 0)))"), AMPLE);
    fails("fails-host-no-such-handle", "", "", "(drop (call $kvPutFlags (i32.const 99) (i32.const 16) (i32.const 2) (i32.const 32) (i32.const 5) (i32.const 0)))", AMPLE);
    fails("fails-host-key-too-long", "", "", &format!("{OPEN} (drop (call $kvPutFlags (local.get $h) (i32.const 4096) (i32.const 100000) (i32.const 32) (i32.const 5) (i32.const 0)))"), AMPLE);
    // A value of more bytes than the chain's maxValueSize (8 MiB): the
    // service first grows its memory to hold it (129 pages more)
    let big = |bytes: u32| {
        format!("{OPEN} (drop (memory.grow (i32.const 129))) (drop (call $kvPutFlags (local.get $h) (i32.const 16) (i32.const 2) (i32.const 65536) (i32.const {bytes}) (i32.const 0)))")
    };
    fails(
        "kvPut-value-of-maxValueSize",
        "",
        "",
        &big(8 << 20),
        1 << 40,
    );
    fails(
        "fails-host-value-too-big",
        "",
        "",
        &big((8 << 20) + 1),
        1 << 40,
    );
    // Handles: 64 at one time (MAX_HANDLES), the two a service starts
    // with included and the one `OPEN` takes; the 65th fails
    let handles = |more: u32| {
        format!("{OPEN} (loop $next (drop (call $kvOpenAt (local.get $h) (i32.const 16) (i32.const 2) (i32.const 3))) (local.set $n (i32.add (local.get $n) (i32.const 1))) (br_if $next (i32.lt_u (local.get $n) (i32.const {more}))))")
    };
    fails("kvOpenAt-to-64-handles", "", "", &handles(61), AMPLE);
    fails("fails-host-65-handles", "", "", &handles(62), AMPLE);
    // (a handle that was closed is free again)
    fails(
        "kvOpenAt-65-opens-one-closed",
        "",
        "",
        &format!(
            "{} (global.set $count (call $kvOpenAt (local.get $h) (i32.const 16) (i32.const 2) (i32.const 3))) (call $kvClose (global.get $count)) (drop (call $kvOpenAt (local.get $h) (i32.const 16) (i32.const 2) (i32.const 3)))",
            handles(60)
        ),
        AMPLE,
    );
    // The hash. Each case that ends also compares the digest and would
    // fail by a trap on another. The memory of these services is 196,608
    // bytes, all zero from 4096
    let zeros = |len: usize| -> [u8; 32] { psibase::sha256(&vec![0u8; len]).into() };
    fails(
        "fails-host-sha256-data-out-of-memory",
        SHA256_IMPORT,
        "",
        "(call $sha256 (i32.const 0x7ffffff0) (i32.const 16) (i32.const 8192))",
        AMPLE,
    );
    fails(
        "fails-host-sha256-length-out-of-memory",
        SHA256_IMPORT,
        "",
        "(call $sha256 (i32.const 4096) (i32.const 192513) (i32.const 8192))",
        AMPLE,
    );
    fails(
        "fails-host-sha256-digest-out-of-memory",
        SHA256_IMPORT,
        "",
        "(call $sha256 (i32.const 4096) (i32.const 64) (i32.const 196577))",
        AMPLE,
    );
    fails(
        "fails-host-sha256-digest-pointer-out-of-memory",
        SHA256_IMPORT,
        "",
        "(call $sha256 (i32.const 4096) (i32.const 64) (i32.const 0x7ffffff0))",
        AMPLE,
    );
    fails(
        "sha256-digest-at-the-end-of-memory",
        SHA256_IMPORT,
        "",
        &sha256_check(4096, 64, 196576, &zeros(64)),
        AMPLE,
    );
    fails(
        "sha256-data-to-the-end-of-memory",
        SHA256_IMPORT,
        "",
        &sha256_check(65536, 131072, 8192, &zeros(131072)),
        AMPLE,
    );
    fails(
        "sha256-no-bytes-at-the-end-of-memory",
        SHA256_IMPORT,
        "",
        &sha256_check(196608, 0, 8192, &zeros(0)),
        AMPLE,
    );
    // (the digest is written over the input: the 64 `K` at 100)
    fails(
        "sha256-digest-over-its-input",
        SHA256_IMPORT,
        "",
        &sha256_check(100, 64, 116, &psibase::sha256(&[b'K'; 64]).into()),
        AMPLE,
    );
    // 100,000 bytes are 2,000,000 gas and the call's 500: with a million
    // the event is out of gas in the call, before a byte is hashed
    fails(
        "fails-out-of-gas-in-sha256",
        SHA256_IMPORT,
        "",
        "(call $sha256 (i32.const 4096) (i32.const 100000) (i32.const 8192))",
        1_000_000,
    );
    fails(
        "fails-host-getResult-out-of-memory",
        "",
        "",
        "(drop (call $getResult (i32.const 0x7ffffff0) (i32.const 64) (i32.const 0)))",
        AMPLE,
    );
    let me = account("idxvec");
    let own = psio::to_key(&me);
    // The standard open, and every call that is not it
    let (data, len) = open_at_2000(DbId::Service, &own, 1);
    fails(
        "fails-write-through-a-handle-to-read",
        &data,
        "",
        &format!("(drop {}) (drop (call $importHandles (i32.const 61000) (i32.const 256))) (drop (call $kvPutFlags (i32.const 2) (i32.const 16) (i32.const 2) (i32.const 32) (i32.const 5) (i32.const 0)))", call_made(len, 0)),
        AMPLE,
    );
    let calling = |len: usize, flags: u64| format!("(drop {})", call_made(len, flags));
    let (data, len) = open_at_2000(DbId::Service, &psio::to_key(&account("idxa")), 3);
    fails(
        "fails-open-another-services-rows",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = open_at_2000(DbId::Service, &[0u8; 8], 1);
    fails(
        "fails-open-the-table-of-failed-events",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = open_at_2000(DbId::Service, &own[..7], 3);
    fails(
        "fails-open-7-bytes-to-write",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = open_at_2000(DbId::Service, &own, 4);
    fails(
        "fails-open-no-such-mode",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    for (name, db) in [
        ("native", DbId::Native),
        ("writeOnly", DbId::WriteOnly),
        ("events1", DbId::Events1),
        ("events2", DbId::Events2),
        ("events3", DbId::Events3),
    ] {
        let (data, len) = open_at_2000(db, &own, 3);
        fails(
            &format!("fails-open-{name}-by-number"),
            &data,
            "",
            &calling(len, 0),
            AMPLE,
        );
    }
    let (data, len) = open_at_2000(DbId::Service, &own, 3);
    fails(
        "fails-open-with-call-flags",
        &data,
        "",
        &calling(len, 1),
        AMPLE,
    );
    let (data, len) = {
        use psibase::ServiceWrapper;
        let action = psibase::services::db::Wrapper::pack().open(DbId::Service, own.clone(), 3);
        call_at_2000(
            account("idxa"),
            action.service,
            action.method,
            &action.rawData,
        )
    };
    fails(
        "fails-open-as-another-sender",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = call_at_2000(
        me,
        psibase::services::db::SERVICE,
        psibase::MethodNumber::from("close"),
        &Vec::new(),
    );
    fails(
        "fails-call-another-action-of-db",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = call_at_2000(
        me,
        account("idxa"),
        psibase::MethodNumber::from("index"),
        &Vec::new(),
    );
    fails(
        "fails-call-another-service",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = call_at_2000(me, me, psibase::MethodNumber::from("index"), &Vec::new());
    fails("fails-call-itself", &data, "", &calling(len, 0), AMPLE);
    let (data, len) = call_at_2000(
        me,
        psibase::services::db::SERVICE,
        psibase::MethodNumber::from("open"),
        &vec![1, 2, 3],
    );
    fails(
        "fails-open-with-arguments-that-do-not-unpack",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    // (no numbers at 3000: service 0)
    fails(
        "fails-call-of-no-service",
        "(data (i32.const 3100) \"\\ff\\ff\\ff\")",
        "",
        &calling(3, 0),
        AMPLE,
    );
    // The same three calls that are not the open, each with the arguments
    // of an open that is allowed: the arguments do not make it one
    let good = {
        use psibase::ServiceWrapper;
        let action = psibase::services::db::Wrapper::pack().open(DbId::Service, own.clone(), 3);
        action.rawData.to_vec()
    };
    let (data, len) = call_at_2000(
        me,
        psibase::services::db::SERVICE,
        psibase::MethodNumber::from("close"),
        &good,
    );
    fails(
        "fails-call-another-action-of-db-with-the-arguments-of-an-open",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = call_at_2000(
        me,
        account("idxa"),
        psibase::MethodNumber::from("open"),
        &good,
    );
    fails(
        "fails-call-another-service-with-the-arguments-of-an-open",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    let (data, len) = call_at_2000(me, me, psibase::MethodNumber::from("open"), &good);
    fails(
        "fails-call-itself-with-the-arguments-of-an-open",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );
    // The prefix of an open is held to maxKeySize (128: these chains have
    // the default configuration). One of 128 bytes opens, and the event
    // writes a row under it with an empty key; one of 129 does not.
    let prefix = |len: usize| {
        let mut prefix = own.clone();
        prefix.resize(len, 0x5a);
        prefix
    };
    let (data, len) = open_at_2000(DbId::Service, &prefix(128), 3);
    fails(
        "open-prefix-of-maxKeySize",
        &data,
        "",
        &format!(
                "(if (i64.lt_s {} (i64.const 0)) (then unreachable)) \
                 (local.set $n (i32.wrap_i64 (call $importHandles (i32.const 61000) (i32.const 256)))) \
                 (drop (call $kvPutFlags (i32.load (i32.add (i32.const 60996) (local.get $n))) (i32.const 16) (i32.const 0) (i32.const 32) (i32.const 5) (i32.const 0)))",
            call_made(len, 0)
        ),
        AMPLE,
    );
    let (data, len) = open_at_2000(DbId::Service, &prefix(129), 3);
    fails(
        "fails-open-prefix-longer-than-maxKeySize",
        &data,
        "",
        &calling(len, 0),
        AMPLE,
    );

    // Two events of one case tell each other apart by the size of their
    // action: the first has a value of 1000 bytes, the second `hello`.
    let mut two = Vec::new();
    let long = || Event {
        key: KEY.to_vec(),
        value: Some(vec![0x5a; 1000]),
        gas: AMPLE,
    };
    const IS_FIRST: &str = "(i32.gt_u (local.get 2) (i32.const 500))";
    // An event that writes and then fails: its write is taken back. The
    // first event writes a row and fails; the second fails if it finds
    // the row, and ends.
    two.push(Case {
        name: "the-write-of-a-failed-event-is-taken-back".to_string(),
        thread: 3,
        code: Code::Module(service(
            "",
            "",
            &format!(
                "{OPEN} (if {IS_FIRST} (then {PUT} unreachable)) \
                 (if (i64.ne (call $kvGet (local.get $h) (i32.const 16) (i32.const 2) (i32.const 8192) (i32.const 64) (i32.const 0)) (i64.const -1)) (then unreachable))"
            ),
        )),
        events: vec![long(), event(AMPLE)],
        edge: false,
    });
    // What an open leaves to be imported is the event's: the first event
    // opens and does not call importHandles; the second, of the same
    // instance, calls it and is given no handle (it fails otherwise).
    let (data, len) = open_at_2000(DbId::Service, &own, 3);
    two.push(Case {
        name: "an-open-is-not-left-for-the-next-event-to-import".to_string(),
        thread: 3,
        code: Code::Module(service(
            &data,
            "",
            &format!(
                "(if {IS_FIRST} \
                   (then (if (i64.lt_s {} (i64.const 0)) (then unreachable)) \
                         (global.set $count (i32.const 1))) \
                   (else (if (i32.ne (global.get $count) (i32.const 1)) (then unreachable)) \
                         (local.set $n (i32.wrap_i64 (call $importHandles (i32.const 61000) (i32.const 256)))) \
                         (if (i32.ne (local.get $n) (i32.const 0)) (then unreachable))))",
                call_made(len, 0)
            ),
        )),
        events: vec![long(), event(AMPLE)],
        edge: false,
    });
    // The root is reported on the thread of the services that cannot fail
    fails(
        "fails-indexSetRoot-on-a-thread-that-counts-gas",
        "",
        "",
        "(call $indexSetRoot (i32.const 100) (i32.const 32))",
        AMPLE,
    );
    // Every host function an index service is refused
    for (name, rule) in psinode_native::index_gas::RULES {
        let importable = psizam::admission::HOST_FUNCTIONS
            .iter()
            .any(|function| function.name == *name);
        if *rule == psinode_native::index_gas::Rule::Refused && importable {
            let (import, call) = probe(name);
            fails(&format!("fails-refused-{name}"), &import, "", &call, AMPLE);
        }
    }
    drop(fails);

    // A service that is not there, or is not what the node can run
    let mut code = |name: &str, code: Code| {
        cases.push(Case {
            name: name.to_string(),
            thread: 3,
            code,
            events: vec![event(AMPLE)],
            edge: false,
        });
    };
    code("fails-no-such-account", Code::NoAccount);
    code("fails-account-without-code", Code::NoCode);
    code("fails-code-record-missing", Code::NoRecord);
    code(
        "fails-code-that-is-not-wasm",
        Code::Raw(b"not wasm".to_vec(), 0),
    );
    code("fails-vm-type-1", Code::Raw(service("", "", ""), 1));
    code(
        "fails-no-called-export",
        Code::Module(
            wat::parse_str(
                r#"(module (memory (export "memory") 1) (func (export "start") (param i64)))"#,
            )
            .unwrap(),
        ),
    );
    code(
        "fails-no-start-export",
        Code::Module(
            wat::parse_str(
                r#"(module (memory (export "memory") 1) (func (export "called") (param i64 i64)))"#,
            )
            .unwrap(),
        ),
    );
    drop(code);

    // Thread 1, the services that cannot fail: no gas is stated and none
    // is counted. A failure there is logged, marked nowhere, and has no
    // row.
    let mut first = |name: &str, more: &str, body: &str| {
        cases.push(Case {
            name: name.to_string(),
            thread: 1,
            code: Code::Module(service(more, "", body)),
            events: vec![event(0)],
            edge: false,
        });
    };
    first("thread-1-1000-turns", "", "(call $spin (i32.const 1000))");
    first(
        "thread-1-sha256-1100-bytes",
        SHA256_IMPORT,
        &sha256_check(4096, 1100, 8192, &psibase::sha256(&[0u8; 1100]).into()),
    );
    first("thread-1-kvPut", "", &format!("{OPEN} {PUT}"));
    first(
        "thread-1-indexSetRoot",
        "",
        "(call $indexSetRoot (i32.const 100) (i32.const 32))",
    );
    first(
        "thread-1-fails-indexSetRoot-31-bytes",
        "",
        "(call $indexSetRoot (i32.const 100) (i32.const 31))",
    );
    first("thread-1-fails-trap", "", "unreachable");
    first(
        "thread-1-fails-refused-clockTimeGet",
        &probe("clockTimeGet").0,
        &probe("clockTimeGet").1,
    );
    drop(first);
    cases.extend(two);
    cases
}

#[test]
fn index_event_vectors() {
    use psinode_native::index_gas::{DATABASE_CALL, HOST_BYTE, HOST_CALL};
    let bench = Bench::new();
    let mut lines: Vec<String> = [
        "# Index events as an index thread of the Rust node runs them, for a second implementation",
        "# (INDEX-THREADS.md, \"Vectors\"). The test index_event_vectors (psinode-native/tests/index_vectors.rs)",
        "# runs every line and fails if the file differs.",
        "#",
        "# Fields, separated by a tab:",
        "#   case      the events of one case are the index requests of one block for one service, in this order",
        "#   number    the event's number in the block (from 0)",
        "#   thread    1 (the services that cannot fail: no gas is counted) or 3 (gas is counted; thread 2 is the same)",
        "#   code      what the account of the service holds: the module in hexadecimal (vmType 0, vmVersion 1, no flags),",
        "#             or \"no-account\", \"no-code\" (a code hash of zeros), \"no-record\" (the row of the code is missing),",
        "#             or \"vmtype-N:\" and the code in hexadecimal",
        "#   key       the request's key, hexadecimal (\"-\": empty)",
        "#   value     the request's value, hexadecimal (\"-\": empty; \"none\": a tombstone)",
        "#   gas       the gas the request states",
        "#   outcome   \"ends\", \"fails\" (the event failed) or \"node\" (not the event's failure: the node cannot go on)",
        "#   used      the gas the event used when it ends",
        "#",
        "# Every case: the service is the account idxvec, the emitter the account emitter, the block number 7,",
        "# the block time 1700000000 seconds, and every events database is empty when the block begins.",
        "# The node gives the service the action index (index-bytes-vectors.txt, index-action) as sender 0.",
        "# A case named X/least states the least gas with which the event of case X ends, and X/short one less.",
        "# The chain has no configuration row: maxKeySize is 128.",
        "#",
        "# Cases whose outcome needs a word (the events of a case with two tell each other apart by their value):",
        "#   open-prefix-of-maxKeySize  the service opens its database with a prefix of 128 bytes and writes a row",
        "#       under it with an empty key; with one byte more the open is refused (fails-open-prefix-longer-...).",
        "#   fails-call-...-with-the-arguments-of-an-open  a call to another action of db, to another service and",
        "#       to the service itself, each with the packed arguments of an open that is allowed.",
        "#   the-write-of-a-failed-event-is-taken-back  event 0 writes a row and fails; event 1 fails if it finds",
        "#       the row, and ends.",
        "#   an-open-is-not-left-for-the-next-event-to-import  event 0 opens and does not call importHandles;",
        "#       event 1, of the same instance (it fails if its global is not what event 0 left), calls",
        "#       importHandles and fails unless the list it is given is empty (no bytes).",
    ]
    .iter()
    .map(|line| line.to_string())
    .collect();
    let mut used = std::collections::BTreeMap::new();
    let mut edges = std::collections::BTreeMap::new();
    let mut outcomes = std::collections::BTreeMap::new();
    for case in cases() {
        let state = bench.state(account("idxvec"), &case.code);
        let code = match &case.code {
            Code::Module(bytes) => hex(bytes),
            Code::Raw(bytes, vm_type) => format!("vmtype-{vm_type}:{}", hex(bytes)),
            Code::NoAccount => "no-account".to_string(),
            Code::NoCode => "no-code".to_string(),
            Code::NoRecord => "no-record".to_string(),
        };
        let mut write = |name: &str, events: &[Event], results: &[Outcome]| {
            for (n, (event, outcome)) in events.iter().zip(results).enumerate() {
                let (word, gas) = match outcome {
                    Outcome::Ends(used) => ("ends", used.to_string()),
                    Outcome::Fails => ("fails", String::new()),
                    Outcome::Node => ("node", String::new()),
                };
                lines.push(format!(
                    "{name}\t{n}\t{}\t{code}\t{}\t{}\t{}\t{word}\t{gas}",
                    case.thread,
                    hex(&event.key),
                    event.value.as_deref().map_or("none".to_string(), hex),
                    event.gas,
                ));
            }
        };
        let results = run(&bench, &state, case.thread, &case.events);
        // The same again
        assert_eq!(
            run(&bench, &state, case.thread, &case.events),
            results,
            "{}",
            case.name
        );
        write(&case.name, &case.events, &results);
        outcomes.insert(case.name.clone(), results.clone());
        if case.name.starts_with("sha256-") || case.name.starts_with("thread-1-sha256") {
            // (a digest that is not SHA-256's would have failed the event)
            assert!(
                results
                    .iter()
                    .all(|outcome| matches!(outcome, Outcome::Ends(_))),
                "{}",
                case.name
            );
        }
        if case.name.contains("fails-") {
            assert_eq!(*results.last().unwrap(), Outcome::Fails, "{}", case.name);
        }
        if case.edge {
            let Outcome::Ends(uses) = results[0] else {
                panic!("{} does not end", case.name)
            };
            used.insert(case.name.clone(), uses);
            let with = |gas: u64| {
                let events = [Event {
                    key: case.events[0].key.clone(),
                    value: case.events[0].value.clone(),
                    gas,
                }];
                (run(&bench, &state, case.thread, &events)[0], events)
            };
            // The least gas it ends with is near what it uses, and not
            // always that: the engine looks at the gas left only at the
            // head of a loop and at the entry of a function, where it
            // wants some left. So it can be a few operators less, or
            // more.
            let mut least = uses;
            if matches!(with(uses).0, Outcome::Ends(_)) {
                while least > 0 && matches!(with(least - 1).0, Outcome::Ends(_)) {
                    least -= 1;
                    assert!(uses - least <= 64, "{}", case.name);
                }
            } else {
                while !matches!(with(least).0, Outcome::Ends(_)) {
                    least += 1;
                    assert!(least - uses <= 64, "{}", case.name);
                }
            }
            edges.insert(case.name.clone(), least as i64 - uses as i64);
            let (outcome, events) = with(least);
            write(&format!("{}/least", case.name), &events, &[outcome]);
            if least > 0 {
                let (outcome, events) = with(least - 1);
                assert_eq!(outcome, Outcome::Fails, "{}", case.name);
                write(&format!("{}/short", case.name), &events, &[outcome]);
            }
        }
    }
    hold("index-event-vectors.txt", &(lines.join("\n") + "\n"));

    // What the vectors say, in the words of the rules
    // (`src/index_gas.rs`). A byte costs HOST_BYTE:
    assert_eq!(
        used["kvPut-64-1000"] - used["kvPut-2-5"],
        (62 + 995) * HOST_BYTE
    );
    // (the action's bytes, as the service is given them)
    assert_eq!(used["action-value-1000"] - used["empty"], 995 * HOST_BYTE);
    assert_eq!(used["action-key-64"] - used["empty"], 62 * HOST_BYTE);
    // (a tombstone's action is shorter by the value and its offset)
    assert!(used["action-tombstone"] < used["empty"]);
    // (nothing to give: the call, and the operators that make it)
    assert_eq!(used["getResult-none"] - used["empty"], HOST_CALL + 4);
    // a second put costs what the first did: DATABASE_CALL, its bytes,
    // and the seven operators that make the call (a `drop` costs nothing)
    assert_eq!(
        used["kvPut-twice"] - used["kvPut-2-5"],
        DATABASE_CALL + 7 * HOST_BYTE + 7
    );
    assert_eq!(
        used["kvPut-2-5"] - used["open"],
        DATABASE_CALL + 7 * HOST_BYTE + 7
    );
    // a read pays for the key it gives and for what it finds
    assert_eq!(
        used["kvGet-none"] - used["open"],
        DATABASE_CALL + 2 * HOST_BYTE + 7
    );
    assert_eq!(
        used["kvGet-5"] - used["kvPut-2-5"],
        DATABASE_CALL + (2 + 5) * HOST_BYTE + 7
    );
    assert_eq!(
        used["kvRemove"] - used["kvPut-2-5"],
        DATABASE_CALL + 2 * HOST_BYTE + 4
    );
    assert_eq!(used["kvClose"] - used["open"], HOST_CALL + 2);
    // a scan pays for the key it starts at, for each row it steps over,
    // and for the bytes of its answer: the 17 of an answer without rows,
    // and for a row its value's size (4), its key (2 and the key) and its
    // value (4 and the value)
    let scan_row = psinode_native::index_gas::SCAN_ROW;
    let remove_row = psinode_native::index_gas::REMOVE_ROW;
    assert_eq!(
        used["kvScan-none"] - used["open"],
        DATABASE_CALL + (2 + 17) * HOST_BYTE + 11
    );
    assert_eq!(
        used["kvScan"] - used["kvPut-2-5"],
        DATABASE_CALL + scan_row + (2 + 17 + 4 + 2 + 2 + 4 + 5) * HOST_BYTE + 11
    );
    // (from the end it is the same)
    assert_eq!(used["kvScan-from-the-end"], used["kvScan"]);
    assert_eq!(used["kvScan-from-the-end-none"], used["kvScan-none"]);
    // a removal of a range pays for the key it starts at and, for each
    // row it removes, REMOVE_ROW and the row's key
    assert_eq!(
        used["kvRemoveRange-none"] - used["open"],
        DATABASE_CALL + 2 * HOST_BYTE + 8
    );
    assert_eq!(
        used["kvRemoveRange"] - used["kvPut-2-5"],
        DATABASE_CALL + remove_row + (2 + 2) * HOST_BYTE + 8
    );
    // Data segments cost nothing; `start` is the event's, by either way
    // a module has one
    assert_eq!(used["data-segment-4096"], used["empty"]);
    assert_eq!(used["start-export-1000-turns"], used["1000-turns"]);
    assert_eq!(
        used["start-function-1000-turns"] - used["empty"],
        used["1000-turns"] - used["empty"] + 1
    );
    // Who pays for `start`: the first event of the block and the first
    // after a failed one
    let paid = &outcomes["start-is-paid-by-the-event-that-needs-the-instance"];
    let (with_start, without) = match (paid[0], paid[1]) {
        (Outcome::Ends(with_start), Outcome::Ends(without)) => (with_start, without),
        other => panic!("{other:?}"),
    };
    // (an instance that is there costs not even the one gas of an empty
    // `start`)
    assert_eq!(
        with_start - without,
        used["start-export-1000-turns"] - used["empty"] + 1
    );
    assert_eq!(
        paid[..],
        [
            Outcome::Ends(with_start),
            Outcome::Ends(without),
            Outcome::Fails,
            Outcome::Ends(with_start),
            Outcome::Ends(without),
            Outcome::Fails,
            Outcome::Ends(with_start)
        ]
    );
    assert_eq!(outcomes["start-out-of-gas"], [Outcome::Fails; 3]);
    assert!(matches!(
        outcomes["open-prefix-of-maxKeySize"][..],
        [Outcome::Ends(_)]
    ));
    assert!(matches!(
        outcomes["the-write-of-a-failed-event-is-taken-back"][..],
        [Outcome::Fails, Outcome::Ends(_)]
    ));
    assert!(matches!(
        outcomes["an-open-is-not-left-for-the-next-event-to-import"][..],
        [Outcome::Ends(_), Outcome::Ends(_)]
    ));
    // The thread of the services that cannot fail counts nothing
    for name in [
        "thread-1-1000-turns",
        "thread-1-kvPut",
        "thread-1-indexSetRoot",
    ] {
        assert_eq!(outcomes[name], [Outcome::Ends(0)], "{name}");
    }
    // Nothing here is the node's failure
    assert!(outcomes
        .values()
        .flatten()
        .all(|outcome| *outcome != Outcome::Node));
    if std::env::var_os("PSINODE_PRINT_INDEX_VECTORS").is_some() {
        for (name, uses) in &used {
            println!("{name}\t{uses}\t{}", edges[name]);
        }
    }
}
