//! Writes and checks the example files of the health format
//! (`doc/node-files/vectors/health/`, described in
//! `doc/node-files/health-ring.md`), which the C++ node's tests read too:
//!
//! * `ring-small.bin`: a ring file of 16 records;
//! * `records.json`: what lies in each of its slots, as numbers and as hex;
//! * `range.json`: range requests on that ring and their answers;
//! * `frames.json`: one frame of each type of the stream;
//! * `info.json`: answers of `GET /native/admin/health/info`;
//! * `resize.json`, `ring-resized-8.bin`, `ring-resized-40.bin`: the small
//!   ring made anew with another capacity.
//!
//! This test fails when a file is not what the code here gives. Run it with
//! `PSIBASE_WRITE_HEALTH_VECTORS=1` to rewrite them; a rewrite is a change
//! of the format or of the examples and belongs in a commit that says
//! which.

use psinode_native::health::counters::NodeTotals;
use psinode_native::health::frame::{self, Segment};
use psinode_native::health::record::{self, flags, is_valid, Record, FIELDS, RECORD_SIZE};
use psinode_native::health::reduce;
use psinode_native::health::ring::{self, Ring};
use psinode_native::health::sampler::{
    HttpTotals, MachineTotals, ProcessTotals, Recorder, StoreTotals,
};
use psinode_native::health::Sample;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// The second of slot 0 of the small ring: 1,800,000,000 is a multiple of 16.
const BASE: u64 = 1_800_000_000;

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../doc/node-files/vectors/health")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The node's totals after `step` seconds of a made-up run: every figure
/// moves, each by its own amount, so that no two fields of a record are
/// equal by accident.
fn sample(step: u64) -> Sample {
    let mut operations = [0u64; 25];
    for (kind, total) in operations.iter_mut().enumerate() {
        *total = 1_000_000 + step * (kind as u64 * 3 + 1) + (step * step) % (kind as u64 + 2);
    }
    Sample {
        node: NodeTotals {
            has_chain: step != 0,
            head_block: if step == 0 { 0 } else { 4000 + step as u32 },
            head_block_time: if step == 0 {
                0
            } else {
                (BASE + step - 1) as u32
            },
            irreversible_block: if step == 0 { 0 } else { 3998 + step as u32 },
            blocks_applied: 4000 + step,
            transactions_applied: 9000 + step * 5 + step % 3,
            worst_block_us: 800 + (step as u32 * 137) % 500,
            worst_block_number: 4000 + step as u32,
            largest_block_bytes: 2000 + (step as u32 * 911) % 3000,
            peers: 2 + (step as u32 / 6),
            websockets: 1 + (step as u32 % 3),
        },
        http: HttpTotals {
            connections: 10 + step % 4,
            requests: 50_000 + step * 120 + (step * 7) % 11,
            request_time_us: 9_000_000 + step * 43_000 + (step * 13) % 17,
        },
        process: ProcessTotals {
            memory: Some([
                (300 << 20) + step * 4096,
                10 << 20,
                (2 << 20) + step * 16384,
                (64 << 20) + (step % 2) * 65536,
                (48 << 20) + step * 1024,
                (350 << 20) - step * 8192,
            ]),
            cpu_user_us: 70_000_000 + step * 310_000 + step % 5,
            cpu_system_us: 8_000_000 + step * 41_000,
            threads: 35,
            major_page_faults: 500 + step / 4,
            io: Some(((7 << 30) + step * 8192, (9 << 30) + step * 262_144)),
        },
        machine: MachineTotals {
            volume: Some((1 << 40, (600 << 30) - step * 262_144)),
            memory_mib: Some((131_072, 62_000 - step as u32 * 3)),
            load_x100: Some(310 + step as u16 * 2),
            cpus: 18,
        },
        store: Some(StoreTotals {
            store_size: (9 * 32) << 20,
            store_limit: 64 << 30,
            limit_kind: 1,
            cannot_grow: false,
            compactor: step % 8 != 6,
            prior_shutdown: 1,
            sessions: 7 + (step as u32 % 2),
            recycled_queue: step as u32 % 3,
            segments: 9,
            segments_free: 2,
            segments_active: 2,
            segments_read_only: 4 - (step as u32 % 2),
            segments_pending: step as u32 % 2,
            segments_queued: 0,
            segments_pinned: 0,
            segments_compactable: 1 + (step as u32 % 2),
            reclaimable: (40 << 20) + step * 100_000,
            oldest_reader_lag: step as u32 % 4,
            compactor_heartbeat_age_ms: 3 + step * 2,
            control_block_zones: 1,
            cache_difficulty: 0xffc0_0000_0000_0000,
            bytes_written: (5 << 30) + step * 300_000,
            // the compactor copies in every other second, and between
            // steps 11 and 12 more than a u32 holds (that record saturates)
            compactor_bytes_copied: (3 << 30) + (step / 2) * 1_500_000 + (step / 12) * (5 << 32),
            mlock_failures: 0,
            operations,
        }),
    }
}

/// What lies in the 16 slots of the small ring: a note, and the bytes
/// (`None`: never written).
fn slots() -> Vec<(String, Option<[u8; RECORD_SIZE]>)> {
    let mut slots: Vec<(String, Option<[u8; RECORD_SIZE]>)> =
        vec![("empty: never written".to_string(), None); 16];
    // An earlier run wrote second BASE - 2, which is slot 14; nothing has
    // overwritten it. It is a valid record, of another second than BASE + 14.
    let mut earlier = Recorder::new();
    for step in 0..3 {
        let record = earlier.record(BASE - 4 + step, &sample(900 + step), false);
        if step == 2 {
            slots[14] = (
                format!(
                    "valid, but of second {} (the lap before): not the record of second {}",
                    BASE - 2,
                    BASE + 14
                ),
                Some(record.encode()),
            );
        }
    }
    // This run: seconds BASE + 1 to BASE + 13.
    let mut recorder = Recorder::new();
    for step in 1..=13u64 {
        let second = BASE + step;
        // step 1 is taken before the chain has a head block
        let totals = sample(if step == 1 { 0 } else { step });
        if step == 5 {
            // the sampler missed this second: the next record covers two
            continue;
        }
        if step == 9 {
            recorder.turned_off();
            // (off during second 9; on again for second 10)
            continue;
        }
        let record = recorder.record(second, &totals, step == 11);
        let mut bytes = record.encode();
        let note = match step {
            1 => "the first record after a start (flag bit 0), before the chain has a head block (bit 2)".to_string(),
            6 => "the record after a second without one: its differences cover two seconds".to_string(),
            7 => {
                // one byte changed after the check was computed
                bytes[100] ^= 0x10;
                "a wrong check (byte 100 was changed after the record was written): treated as empty".to_string()
            }
            10 => "the recorder was off before this record (flag bit 7): its differences are 0".to_string(),
            11 => "the clock stepped back before this record (flag bit 1)".to_string(),
            _ => "a record".to_string(),
        };
        slots[(second % 16) as usize] = (note, Some(bytes));
    }
    slots[5].0 = "empty: the sampler missed this second".to_string();
    slots[9].0 = "empty: the recorder was off".to_string();
    slots
}

fn ring_bytes() -> Vec<u8> {
    let mut file = ring::header(ring::TEST_CAPACITY, BASE - 100).to_vec();
    for (_, bytes) in slots() {
        file.extend_from_slice(&bytes.unwrap_or([0; RECORD_SIZE]));
    }
    file
}

fn records_json() -> Value {
    let mut list = Vec::new();
    for (slot, (note, bytes)) in slots().into_iter().enumerate() {
        let mut entry = Map::new();
        entry.insert("slot".into(), json!(slot));
        entry.insert("second".into(), json!(BASE + slot as u64));
        entry.insert("note".into(), json!(note));
        let bytes = bytes.unwrap_or([0; RECORD_SIZE]);
        let asked = BASE + slot as u64;
        entry.insert(
            "isRecordOfSecond".into(),
            json!(is_valid(&bytes) && record::time_of(&bytes) == asked),
        );
        entry.insert(
            "checkStored".into(),
            json!(u16::from_le_bytes([bytes[14], bytes[15]])),
        );
        entry.insert("checkComputed".into(), json!(record::check_of(&bytes)));
        let mut fields = Map::new();
        for (name, value) in Record::decode(&bytes).values() {
            fields.insert(name.to_string(), json!(value));
        }
        entry.insert("fields".into(), Value::Object(fields));
        entry.insert("hex".into(), json!(hex(&bytes)));
        list.push(Value::Object(entry));
    }
    let layout: Vec<Value> = FIELDS
        .iter()
        .map(|f| json!({"name": f.name, "offset": f.offset, "size": f.size, "reduce": format!("{:?}", f.rule)}))
        .collect();
    json!({
        "about": "The 16 slots of ring-small.bin. `fields` are the slot's bytes read as the record's fields (little-endian), whatever the slot holds; `isRecordOfSecond` says whether the slot holds the record of `second` = 1800000000 + slot (time equal and check right).",
        "capacity": ring::TEST_CAPACITY,
        "headerHex": hex(&ring::header(ring::TEST_CAPACITY, BASE - 100)[..40]),
        "layout": layout,
        "slots": list,
    })
}

fn range_json(ring: &Ring) -> Value {
    let cases: [(&str, u64, u64, u64); 6] = [
        ("one bucket over the whole ring", BASE, BASE + 16, 1),
        ("four buckets of four seconds; the second has two records (one slot empty, one with a wrong check), the last two (the stale slot does not count)", BASE, BASE + 16, 4),
        ("two buckets without a record: slots 14 and 15, and seconds 16 and 17 whose slots hold other seconds", BASE + 14, BASE + 18, 2),
        ("wider than the ring: clipped to its last 16 seconds", 0, BASE + 16, 8),
        ("points that do not divide the range: 3 seconds a bucket, 4 buckets, the last one reaching 2 seconds past `to`", BASE + 1, BASE + 11, 4),
        ("more points than seconds: one second a bucket", BASE + 10, BASE + 13, 2000),
    ];
    let mut list = Vec::new();
    for (note, from, to, points) in cases {
        let plan = reduce::plan(from, to, points, ring.capacity()).unwrap();
        let answer = reduce::range(ring, &plan).unwrap();
        let counts: Vec<u32> = (0..plan.buckets as usize)
            .map(|i| {
                let at = reduce::RANGE_HEADER_SIZE + i * reduce::BUCKET_SIZE;
                u32::from_le_bytes(answer[at..at + 4].try_into().unwrap())
            })
            .collect();
        list.push(json!({
            "note": note,
            "from": from, "to": to, "points": points,
            "start": plan.start, "bucketSeconds": plan.length, "buckets": plan.buckets,
            "recordsPerBucket": counts,
            "answerHex": hex(&answer),
        }));
    }
    let refused: Vec<Value> = [(10u64, 10u64, 5u64), (11, 10, 5), (1, 10, 0), (1, 10, 2001)]
        .iter()
        .map(|(from, to, points)| {
            json!({"from": from, "to": to, "points": points,
                   "status": 400, "reason": reduce::plan(*from, *to, *points, 16).unwrap_err()})
        })
        .collect();
    json!({
        "about": "GET /native/admin/health/range?from=&to=&points= on ring-small.bin (capacity 16). `answerHex` is the whole body: u64 start, u32 bucketSeconds, u32 buckets, then per bucket u32 records, u32 zero, and three records (minimum, maximum, mean).",
        "cases": list,
        "refused": refused,
    })
}

fn frames_json() -> Value {
    let slots = slots();
    let record = |slot: usize| slots[slot].1.unwrap();
    let segments = [
        Segment {
            flags: 1,
            freed: 9_438_208,
            vage_ms: 5_000_000 - 69_500,
        },
        Segment {
            flags: 4,
            freed: 3_373_000,
            vage_ms: 5_000_000 - 57_000,
        },
        Segment {
            flags: 1 | 8,
            freed: 33_554_432,
            vage_ms: 5_000_000 - 1_999,
        },
        Segment {
            flags: 16,
            freed: 0,
            vage_ms: 0,
        },
        Segment {
            flags: 32,
            freed: 63,
            vage_ms: 5_000_001,
        },
    ];
    let now_ms = 5_000_000u64;
    json!({
        "about": "One binary WebSocket message of each type of GET /native/admin/health/stream. The first byte is the type.",
        "frames": [
            {"type": 1, "meaning": "the record of second 1800000002 (slot 2 of ring-small.bin)",
             "hex": hex(&frame::record(&record(2)))},
            {"type": 2, "meaning": "a backfill of two records, oldest first (seconds 1800000002 and 1800000003): u32 count, then the records",
             "count": 2, "hex": hex(&frame::backfill(&[record(2), record(3)]))},
            {"type": 2, "meaning": "a backfill when the ring holds nothing of the last 300 seconds", "count": 0,
             "hex": hex(&frame::backfill(&[]))},
            {"type": 3, "meaning": "five segments at unix second 1800000012, the store's clock at 5000000 ms: u32 unix seconds, u32 count, then per segment u32 (flags & 63) | (freed / 64) << 6 and u32 age in seconds",
             "unixSeconds": BASE + 12, "storeClockMs": now_ms,
             "segments": segments.iter().map(|s| json!({
                 "flags": s.flags, "freedBytes": s.freed, "ageStampMs": s.vage_ms,
                 "word": frame::segment_word(s), "ageSeconds": frame::segment_age(s, now_ms)})).collect::<Vec<_>>(),
             "hex": hex(&frame::segments(BASE + 12, now_ms, &segments))},
            {"type": 4, "meaning": "the notice when the recorder is off", "text": frame::NOTICE_OFF,
             "hex": hex(&frame::notice(frame::NOTICE_OFF))},
            {"type": 4, "meaning": "the notice when a record could not be written: the fixed words, then the system's",
             "text": format!("{}No space left on device (os error 28)", frame::NOTICE_WRITE_ERROR),
             "hex": hex(&frame::notice(&format!("{}No space left on device (os error 28)", frame::NOTICE_WRITE_ERROR)))},
        ],
    })
}

/// The small ring made anew with other capacities (`health-span` changed
/// between two starts): (capacity, file, note).
const RESIZES: [(u32, &str, &str); 2] = [
    (8, "ring-resized-8.bin", "shorter: the last 8 seconds up to the newest record (of second 1800000013) are kept"),
    (40, "ring-resized-40.bin", "longer: every record is kept, the one of the lap before too (it is within 40 seconds of the newest); the wrong check is not"),
];

fn resize_json() -> Value {
    let old = ring_bytes();
    json!({
        "about": "A ring opened by a node whose health-span is not the ring's capacity is made anew. `from` is the old ring, `file` the new one, whole: both nodes make these bytes. Kept are the records (right check, time not 0, lying in the slot of their time) with time > newest - capacity, newest being the greatest time of a record in the old ring; each lies in slot time mod capacity. The header is the old one with the new capacity. `slots` lists the new ring's records as [slot, time].",
        "cases": RESIZES.iter().map(|(capacity, file, note)| {
            let (new, kept) = ring::resized(&old, *capacity);
            let slots: Vec<Value> = new[4096..].chunks_exact(RECORD_SIZE).enumerate()
                .filter(|(_, r)| record::read(r, 0, 8) != 0)
                .map(|(slot, r)| json!([slot, record::read(r, 0, 8)]))
                .collect();
            json!({ "note": note, "from": "ring-small.bin", "capacity": capacity, "file": file, "kept": kept, "slots": slots })
        }).collect::<Vec<_>>(),
    })
}

fn info_json() -> Value {
    use psinode_native::health::info::{body, StoreSizes};
    // (capacity, segment size, threshold, pinned threshold, enabled, span)
    let cases: [(u32, u64, u64, u64, bool, u32, &str); 6] = [
        (ring::CAPACITY, 32 << 20, 16 << 20, 4 << 20, true, ring::CAPACITY, "a node with psitri's sizes at 207d27eb and the default span, the recorder on"),
        (0, 32 << 20, 16 << 20, 4 << 20, false, ring::CAPACITY, "the same, the recorder turned off: no ring; `span` is the ring that turning it on would make"),
        (86_400, 32 << 20, 16 << 20, 4 << 20, true, 86_400, "health-span = 86400"),
        (0, 32 << 20, 16 << 20, 4 << 20, false, 86_400, "health-span = 86400, the recorder turned off"),
        (0, 32 << 20, 16 << 20, 4 << 20, false, 0, "health-span = 0: no record, and no `span` member (it is the capacity)"),
        (ring::TEST_CAPACITY, 1 << 26, 255 << 20, 0, true, ring::TEST_CAPACITY, "other sizes: every member is what the node holds, none is fixed text"),
    ];
    json!({
        "about": "GET /native/admin/health/info. `body` is the whole answer (application/json): these members in this order, no spaces. `capacity` is the ring's (0: the node holds no ring), the three sizes are the store's (bytes), `enabled` is the recorder's setting. `span` (a case's input: the node's health-span) is a member of the body, the last, only when it is not the capacity.",
        "cases": cases.iter().map(|(capacity, segment, threshold, pinned, enabled, span, note)| {
            let sizes = StoreSizes { segment_size: *segment, compact_threshold: *threshold, compact_threshold_pinned: *pinned };
            json!({
                "note": note,
                "capacity": capacity, "segmentSize": segment, "compactThreshold": threshold,
                "compactThresholdPinned": pinned, "enabled": enabled, "span": span,
                "body": body(*capacity, &sizes, *enabled, *span),
            })
        }).collect::<Vec<_>>(),
    })
}

#[test]
fn the_info_body_is_json_with_the_members_in_order() {
    use psinode_native::health::info::{body, StoreSizes};
    let sizes = StoreSizes {
        segment_size: 32 << 20,
        compact_threshold: 16 << 20,
        compact_threshold_pinned: 4 << 20,
    };
    let text = body(ring::CAPACITY, &sizes, true, ring::CAPACITY);
    assert_eq!(
        text,
        r#"{"version":1,"recordSize":384,"capacity":604800,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":true}"#
    );
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        parsed,
        json!({"version": 1, "recordSize": RECORD_SIZE, "capacity": 604800, "segmentSize": 33554432u64,
               "compactThreshold": 16777216, "compactThresholdPinned": 4194304, "enabled": true})
    );
    assert!(body(0, &sizes, false, 0).ends_with(r#""capacity":0,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":false}"#));
    let off = body(0, &sizes, false, 86_400);
    assert!(off.ends_with(r#""enabled":false,"span":86400}"#), "{off}");
    assert_eq!(
        serde_json::from_str::<Value>(&off).unwrap()["span"],
        json!(86400)
    );
}

fn pretty(value: &Value) -> Vec<u8> {
    let mut text = serde_json::to_string_pretty(value).unwrap();
    text.push('\n');
    text.into_bytes()
}

#[test]
fn the_example_files_are_what_the_code_gives() {
    let dir = directory();
    let ring_file = ring_bytes();
    // The range answers come from the ring file itself, opened as a node
    // opens it (in a scratch copy: opening validates the header and length).
    let scratch =
        std::env::temp_dir().join(format!("psinode-health-vectors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let scratch_ring = scratch.join("ring-small.bin");
    std::fs::write(&scratch_ring, &ring_file).unwrap();
    let (ring, opened) = Ring::open(&scratch_ring, ring::TEST_CAPACITY, 0).unwrap();
    assert_eq!(
        opened,
        ring::Opened::Existing,
        "the example is a ring file as a node accepts one"
    );
    let mut files: Vec<(&str, Vec<u8>)> = RESIZES
        .iter()
        .map(|(capacity, name, _)| (*name, ring::resized(&ring_file, *capacity).0))
        .collect();
    // What a node makes of the file is what the function makes of the bytes.
    for (capacity, name, _) in RESIZES {
        let copy = scratch.join(name);
        std::fs::write(&copy, &ring_file).unwrap();
        let (resized, opened) = Ring::open(&copy, capacity, 5).unwrap();
        drop(resized);
        let (expected, kept) = ring::resized(&ring_file, capacity);
        assert_eq!(
            opened,
            ring::Opened::Resized {
                from: ring::TEST_CAPACITY,
                kept
            }
        );
        assert!(std::fs::read(&copy).unwrap() == expected, "{name}");
    }
    files.extend([
        ("ring-small.bin", ring_file.clone()),
        ("records.json", pretty(&records_json())),
        ("range.json", pretty(&range_json(&ring))),
        ("frames.json", pretty(&frames_json())),
        ("info.json", pretty(&info_json())),
        ("resize.json", pretty(&resize_json())),
    ]);
    drop(ring);
    std::fs::remove_dir_all(&scratch).unwrap();
    let write = std::env::var_os("PSIBASE_WRITE_HEALTH_VECTORS").is_some_and(|v| v == "1");
    for (name, bytes) in &files {
        let path = dir.join(name);
        if write {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, bytes).unwrap();
        } else {
            let on_disk =
                std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(
                on_disk == *bytes,
                "{} is stale: run this test with PSIBASE_WRITE_HEALTH_VECTORS=1 and commit the result",
                path.display()
            );
        }
    }
}

/// The files as a reader that has only the format document would use them:
/// nothing here calls the encoder.
#[test]
fn the_example_files_agree_with_each_other_and_with_the_decoder() {
    let dir = directory();
    let read_json = |name: &str| -> Value {
        serde_json::from_slice(
            &std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}")),
        )
        .unwrap()
    };
    let file = std::fs::read(dir.join("ring-small.bin")).unwrap();
    assert_eq!(file.len(), 4096 + 16 * 384);
    assert_eq!(ring::header_capacity(&file[..4096]), Ok(16));
    assert_eq!(file[32], 1);

    // records.json against the file, field by field, by the layout the file itself gives
    let records = read_json("records.json");
    let layout = records["layout"].as_array().unwrap();
    assert_eq!(layout.len(), FIELDS.len());
    let slots = records["slots"].as_array().unwrap();
    assert_eq!(slots.len(), 16);
    let mut seen = [false; 4]; // empty, wrong check, first, clock back
    for (slot, entry) in slots.iter().enumerate() {
        let bytes = &file[4096 + slot * 384..4096 + (slot + 1) * 384];
        assert_eq!(unhex(entry["hex"].as_str().unwrap()), bytes, "slot {slot}");
        let mut sum = 0u32;
        for (at, byte) in bytes.iter().enumerate() {
            if at != 14 && at != 15 {
                sum += *byte as u32;
            }
        }
        assert_eq!(
            entry["checkComputed"].as_u64().unwrap(),
            (sum % 65536) as u64
        );
        let fields = entry["fields"].as_object().unwrap();
        for field in layout {
            let (offset, size) = (
                field["offset"].as_u64().unwrap() as usize,
                field["size"].as_u64().unwrap() as usize,
            );
            assert_eq!(
                fields[field["name"].as_str().unwrap()].as_u64().unwrap(),
                record::read(bytes, offset, size),
                "slot {slot} {}",
                field["name"]
            );
        }
        let time = record::read(bytes, 0, 8);
        let check_ok = entry["checkStored"] == entry["checkComputed"];
        let is_record = time == BASE + slot as u64 && check_ok && time != 0;
        assert_eq!(
            entry["isRecordOfSecond"].as_bool().unwrap(),
            is_record,
            "slot {slot}"
        );
        let flags_of = record::read(bytes, 12, 2) as u16;
        seen[0] |= time == 0;
        seen[1] |= time != 0 && !check_ok;
        seen[2] |= is_record && flags_of & flags::FIRST != 0;
        seen[3] |= is_record && flags_of & flags::CLOCK_BACK != 0;
    }
    assert_eq!(
        seen, [true; 4],
        "an empty slot, a wrong check, a first record, a clock-back record"
    );

    // range.json: each answer has the shape its header says, and each record in it a right check
    let range = read_json("range.json");
    let cases = range["cases"].as_array().unwrap();
    assert!(cases.len() >= 3);
    let mut empty_buckets = 0;
    for case in cases {
        let answer = unhex(case["answerHex"].as_str().unwrap());
        let buckets = case["buckets"].as_u64().unwrap() as usize;
        assert_eq!(answer.len(), 16 + buckets * 1160);
        assert_eq!(record::read(&answer, 0, 8), case["start"].as_u64().unwrap());
        assert_eq!(
            record::read(&answer, 8, 4),
            case["bucketSeconds"].as_u64().unwrap()
        );
        assert_eq!(record::read(&answer, 12, 4), buckets as u64);
        for i in 0..buckets {
            let at = 16 + i * 1160;
            let count = record::read(&answer, at, 4);
            assert_eq!(count, case["recordsPerBucket"][i].as_u64().unwrap());
            for n in 0..3 {
                let r: &[u8; RECORD_SIZE] = answer[at + 8 + n * 384..at + 8 + (n + 1) * 384]
                    .try_into()
                    .unwrap();
                if count == 0 {
                    assert!(r.iter().all(|b| *b == 0));
                } else {
                    assert!(is_valid(r));
                    assert_eq!(
                        record::time_of(r),
                        case["start"].as_u64().unwrap()
                            + i as u64 * case["bucketSeconds"].as_u64().unwrap()
                    );
                }
            }
            empty_buckets += (count == 0) as u32;
        }
    }
    assert!(empty_buckets >= 2);

    // resize.json: each new ring holds what the rule keeps of the old one, where it says
    let resize = read_json("resize.json");
    let old_records: Vec<&[u8]> = file[4096..]
        .chunks_exact(384)
        .enumerate()
        .filter(|(slot, r)| {
            let time = record::read(r, 0, 8);
            time != 0 && time % 16 == *slot as u64 && is_valid((*r).try_into().unwrap())
        })
        .map(|(_, r)| r)
        .collect();
    let newest = old_records
        .iter()
        .map(|r| record::read(r, 0, 8))
        .max()
        .unwrap();
    assert_eq!(newest, BASE + 13);
    let cases = resize["cases"].as_array().unwrap();
    assert!(cases.len() >= 2);
    for case in cases {
        let capacity = case["capacity"].as_u64().unwrap();
        let new = std::fs::read(dir.join(case["file"].as_str().unwrap())).unwrap();
        assert_eq!(new.len() as u64, 4096 + capacity * 384);
        assert_eq!(ring::header_capacity(&new[..4096]), Ok(capacity as u32));
        assert!(
            new[..16] == file[..16] && new[20..4096] == file[20..4096],
            "the old header but for the capacity"
        );
        let mut expected = vec![0u8; new.len() - 4096];
        let mut listed = Vec::new();
        for r in &old_records {
            let time = record::read(r, 0, 8);
            if newest - time < capacity {
                let slot = (time % capacity) as usize;
                expected[slot * 384..(slot + 1) * 384].copy_from_slice(r);
                listed.push(json!([slot, time]));
            }
        }
        assert!(new[4096..] == expected[..], "{}", case["file"]);
        listed.sort_by_key(|v| v[0].as_u64());
        assert_eq!(case["slots"], Value::Array(listed.clone()));
        assert_eq!(case["kept"].as_u64().unwrap(), listed.len() as u64);
    }
    assert_eq!(cases[0]["kept"], json!(6));
    assert_eq!(cases[1]["kept"], json!(11));

    // frames.json: one of each type, each with its type in the first byte
    let frames = read_json("frames.json");
    let mut types = Vec::new();
    for entry in frames["frames"].as_array().unwrap() {
        let bytes = unhex(entry["hex"].as_str().unwrap());
        assert_eq!(bytes[0] as u64, entry["type"].as_u64().unwrap());
        types.push(bytes[0]);
        match bytes[0] {
            1 => assert!(bytes.len() == 385 && is_valid(bytes[1..].try_into().unwrap())),
            2 => assert_eq!(bytes.len() as u64, 5 + 384 * record::read(&bytes, 1, 4)),
            3 => {
                let listed = entry["segments"].as_array().unwrap();
                assert_eq!(record::read(&bytes, 5, 4) as usize, listed.len());
                for (i, s) in listed.iter().enumerate() {
                    let flags = s["flags"].as_u64().unwrap();
                    let freed = s["freedBytes"].as_u64().unwrap();
                    assert_eq!(
                        record::read(&bytes, 9 + 8 * i, 4),
                        (flags & 63) | (freed / 64) << 6
                    );
                    assert_eq!(
                        record::read(&bytes, 13 + 8 * i, 4),
                        s["ageSeconds"].as_u64().unwrap()
                    );
                }
            }
            4 => assert_eq!(&bytes[1..], entry["text"].as_str().unwrap().as_bytes()),
            other => panic!("type {other}"),
        }
    }
    for wanted in 1..=4u8 {
        assert!(types.contains(&wanted));
    }
}
