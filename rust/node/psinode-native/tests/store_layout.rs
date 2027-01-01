//! The bytes of a store (identity `psibase.psitri.big.manifest.v2`): two
//! blocks written through the node's interface, then the store read through
//! the storage interface alone. The keys are asserted in hex; the C++ twin is
//! the case "the store has the v2 layout" of `PsitriDatabaseTests.cpp`
//! (`psibase/storageLayout.hpp` is `psinode_storage::layout`).

mod common;
use common::*;
use psibase::{BlockInfo, Checksum256, DbId, PendingConsensus, StatusRow, WasmConfigRow};
use psinode_native::db::*;
use psinode_storage::layout::{self, BlockPart};
use psinode_storage::{DatabaseConfig, OpenMode, ReadSession, SharedRoot, IDENTITY, IDENTITY_KEY};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn block_id(number: u32) -> Checksum256 {
    let mut id = [0xab; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id.into()
}
/// Every key of a tree in order, with its value (empty for a linked tree).
fn rows(session: &ReadSession, root: &SharedRoot) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut rows = Vec::new();
    let (mut key, mut value) = (Vec::new(), Vec::new());
    let mut from = Vec::new();
    while session
        .get_greater_equal(root, &from, 0, Some(&mut key), Some(&mut value), None)
        .unwrap()
    {
        rows.push((key.clone(), value.clone()));
        from.clone_from(&key);
        from.push(0);
    }
    rows
}
fn keys(session: &ReadSession, root: &SharedRoot) -> Vec<String> {
    rows(session, root)
        .iter()
        .map(|(key, _)| hex(key))
        .collect()
}
fn status(id: Checksum256, previous: Checksum256, next: bool) -> StatusRow {
    let mut head = BlockInfo::default();
    head.header.previous = previous;
    head.header.blockNum = u32::from_be_bytes(id[..4].try_into().unwrap());
    head.blockId = id;
    let mut status = StatusRow {
        debug: None,
        chainId: [0; 32].into(),
        current: Default::default(),
        head: Some(head),
        consensus: Default::default(),
    };
    if next {
        status.consensus.next = Some(PendingConsensus {
            consensus: Default::default(),
            blockNum: 2,
        });
    }
    status
}

#[test]
fn the_store_has_the_v2_layout() {
    let scratch = Scratch::new("v2-layout");
    let dir = scratch.join("node");
    let two = block_id(2);
    let top_keys = written(&dir);

    // ---- opened again: the same head, the same cache ----
    let shared = SharedDatabase::open(
        &dir,
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::ReadWrite,
    )
    .unwrap();
    let writer = shared.create_writer();
    assert_eq!(shared.get_head().block_id(), Some(&two));
    assert_eq!(keys(&writer, &writer.get_top_root().unwrap()), top_keys);
    assert_eq!(
        rows(&writer, &writer.get_head_cache().unwrap()),
        rows(&writer, &part_of(&writer, &two))
    );
    let db = Database::new(shared.clone(), shared.get_head());
    let _read = db.start_read().unwrap();
    assert_eq!(
        scan(&db, DbId::Service),
        [(b"s".to_vec(), b"service 2".to_vec())]
    );
    assert_eq!(
        db.kv_get_raw(DbId::NativeSubjective, b"b")
            .unwrap()
            .as_deref(),
        Some(&b"native subjective"[..])
    );
}

/// Writes the two blocks and checks the store; the keys of root 0.
fn written(dir: &std::path::Path) -> Vec<String> {
    let shared = SharedDatabase::open(
        dir,
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = shared.create_writer();
    let (one, two) = (block_id(1), block_id(2));
    let (h1, h2) = (hex(&one[..]), hex(&two[..]));
    assert_eq!(
        h1,
        "00000001abababababababababababababababababababababababababababab"
    );

    // A store with no head: the identity and nothing else. No head key.
    assert_eq!(
        keys(&writer, &writer.get_top_root().unwrap()),
        [hex(IDENTITY_KEY)],
        "a new store"
    );
    assert_eq!(
        hex(IDENTITY_KEY),
        "ff707369626173652d73746f726167652d666f726d6174"
    );
    assert_eq!(IDENTITY, b"psibase.psitri.big.manifest.v2\n");
    assert_eq!(
        std::fs::read(dir.join("state").join("psibase-storage-format")).unwrap(),
        IDENTITY
    );

    // Block 1: a row of every chain database, no event index row, one
    // consensus. Stored, then made the head.
    let status_key = psio::to_key(&psibase::status_key());
    let status_1 = status(one, [0; 32].into(), false);
    let first = {
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(DbId::Service, b"s", b"service 1").unwrap();
        db.kv_put(StatusRow::DB, &psibase::status_key(), &status_1)
            .unwrap();
        db.kv_put_raw(DbId::BlockLog, b"l", b"log 1").unwrap();
        db.kv_put_raw(DbId::BlockProof, b"p", b"proof 1").unwrap();
        assert!(db.get_prev_auth_services().unwrap().is_none());
        session.write_revision(&one).unwrap()
    };
    assert_eq!(first.block_id(), Some(&one));
    // stored, and the head has not moved: still no head key
    assert_eq!(
        keys(&writer, &writer.get_top_root().unwrap()),
        [
            format!("01{h1}00"),
            format!("01{h1}01"),
            format!("01{h1}10"),
            hex(IDENTITY_KEY)
        ],
        "one block stored, no head"
    );
    shared.set_head(&writer, first.clone()).unwrap();

    // Block 2: a next consensus appears, so the outgoing auth services are
    // the previous block's; an event index row.
    let status_2 = status(two, one, true);
    let second = {
        let db = Database::new(shared.clone(), first);
        let session = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(DbId::Service, b"s", b"service 2").unwrap();
        db.kv_put_raw(DbId::WriteOnly, b"e", b"event 2").unwrap();
        db.kv_put(StatusRow::DB, &psibase::status_key(), &status_2)
            .unwrap();
        // (what BlockContext::write_revision does in the block where
        // `next` appears)
        let base = db.get_base_auth_services().unwrap();
        assert!(
            base.is_some(),
            "the previous block has auth services (the proof wasm config)"
        );
        db.set_prev_auth_services(base.as_ref()).unwrap();
        session.write_revision(&two).unwrap()
    };
    shared.set_head(&writer, second).unwrap();
    // The node-local databases
    shared
        .kv_put_subjective(&writer, DbId::Subjective, b"a", b"subjective")
        .unwrap();
    shared
        .kv_put_subjective(&writer, DbId::NativeSubjective, b"b", b"native subjective")
        .unwrap();

    // ---- root 0: the fork database ----
    let top = writer.get_top_root().unwrap();
    let top_keys = keys(&writer, &top);
    println!("root 0 (fork database):");
    for key in &top_keys {
        println!("  {key}");
    }
    assert_eq!(
        top_keys,
        [
            "00".to_string(),
            format!("01{h1}00"),
            format!("01{h1}01"),
            format!("01{h1}10"),
            format!("01{h2}00"),
            format!("01{h2}01"),
            format!("01{h2}10"),
            "ff707369626173652d73746f726167652d666f726d6174".to_string(),
        ]
    );
    assert_eq!(
        writer.get(&top, &[0x00]).unwrap().as_deref(),
        Some(&two[..]),
        "the head"
    );
    assert_eq!(
        writer.get(&top, IDENTITY_KEY).unwrap().as_deref(),
        Some(IDENTITY)
    );
    let part = |id: &Checksum256, part: BlockPart| {
        writer
            .get_tree(&top, &layout::block_part_key(id, part))
            .unwrap()
            .expect("the part is a tree")
    };

    // ---- the objective tree: a key is the DbId byte, then the key ----
    let wasm_config_key = psio::to_key(&WasmConfigRow::key(psibase::PROOF_WASM_CONFIG_TABLE));
    let (sk, wk) = (hex(&status_key), hex(&wasm_config_key));
    for (id, n, status) in [(&one, 1, &status_1), (&two, 2, &status_2)] {
        let objective = rows(&writer, &part(id, BlockPart::Objective));
        println!("block {n} objective:");
        for (key, _) in &objective {
            println!("  {}", hex(key));
        }
        assert_eq!(
            objective,
            [
                (b"\x00s".to_vec(), format!("service {n}").into_bytes()),
                ([&[0x02][..], &status_key].concat(), psio::to_pssz(status)),
                (b"\x03l".to_vec(), b"log 1".to_vec()),
                (b"\x04p".to_vec(), b"proof 1".to_vec()),
            ],
            "block {n}: objective"
        );
    }
    // (the status row's key in `native` is 000100)
    assert_eq!(
        keys(&writer, &part(&two, BlockPart::Objective)),
        ["0073", "02000100", "036c", "0470"]
    );
    assert_eq!(sk, "000100");
    assert_eq!(wk, "000600");

    // ---- the event index: its own tree, keys unchanged; always written ----
    assert_eq!(
        rows(&writer, &part(&one, BlockPart::EventIndex(0))),
        [],
        "block 1: no index"
    );
    assert_eq!(
        rows(&writer, &part(&two, BlockPart::EventIndex(0))),
        [(b"e".to_vec(), b"event 2".to_vec())]
    );

    // ---- the light tree ----
    // (the row `copy_services` writes for a consensus with no services: the
    // header's wasm configuration, all zero here)
    let of_header = psibase::BlockHeaderWasmConfig::default();
    let wasm_config = psio::to_pssz(&WasmConfigRow {
        numExecutionMemories: of_header.numExecutionMemories,
        vmOptions: of_header.vmOptions.clone(),
    });
    let light_1 = rows(&writer, &part(&one, BlockPart::Light));
    let light_2 = rows(&writer, &part(&two, BlockPart::Light));
    for (n, light) in [(1, &light_1), (2, &light_2)] {
        println!("block {n} light:");
        for (key, _) in light {
            println!("  {}", hex(key));
        }
    }
    let header = |status: &StatusRow| psio::to_pssz(&status.head.as_ref().unwrap().header);
    assert_eq!(
        light_1.iter().map(|(key, _)| hex(key)).collect::<Vec<_>>(),
        ["00000600", "02", "03"],
        "block 1: light keys"
    );
    assert_eq!(
        light_1,
        [
            (
                [&[0x00][..], &wasm_config_key].concat(),
                wasm_config.clone()
            ),
            (vec![0x02], psio::to_pssz(&status_1.consensus)),
            (vec![0x03], header(&status_1)),
        ]
    );
    assert_eq!(
        light_2.iter().map(|(key, _)| hex(key)).collect::<Vec<_>>(),
        ["00000600", "01000600", "02", "03"],
        "block 2: light keys"
    );
    assert_eq!(
        light_2,
        [
            (
                [&[0x00][..], &wasm_config_key].concat(),
                wasm_config.clone()
            ),
            // the outgoing set: the previous block's 00
            (
                [&[0x01][..], &wasm_config_key].concat(),
                wasm_config.clone()
            ),
            (vec![0x02], psio::to_pssz(&status_2.consensus)),
            (vec![0x03], header(&status_2)),
        ]
    );
    assert_ne!(light_1[1].1, light_2[2].1, "the consensus record changed");
    println!("native keys: status {sk}, proof wasm config {wk}");

    // ---- root 1: the node-local tree itself ----
    let local = rows(&writer, &writer.get_local_root());
    println!("root 1 (node-local):");
    for (key, _) in &local {
        println!("  {}", hex(key));
    }
    assert_eq!(
        local.iter().map(|(key, _)| hex(key)).collect::<Vec<_>>(),
        ["4061", "4162"]
    );
    assert_eq!(
        local,
        [
            (b"\x40a".to_vec(), b"subjective".to_vec()),
            (b"\x41b".to_vec(), b"native subjective".to_vec()),
        ]
    );

    // ---- root 3: the head cache is the head's objective tree ----
    assert_eq!(
        rows(&writer, &writer.get_head_cache().unwrap()),
        rows(&writer, &part(&two, BlockPart::Objective))
    );

    // ---- DbId 5 is the light tree's 01, without the byte ----
    {
        let db = Database::new(shared.clone(), shared.get_head());
        let _read = db.start_read().unwrap();
        assert_eq!(
            scan(&db, DbId::PrevAuthServices),
            [(wasm_config_key.clone(), wasm_config.clone())]
        );
        assert_eq!(
            scan(&db, DbId::Service),
            [(b"s".to_vec(), b"service 2".to_vec())]
        );
        assert_eq!(
            scan(&db, DbId::WriteOnly),
            [(b"e".to_vec(), b"event 2".to_vec())]
        );
        assert_eq!(scan(&db, DbId::Native).len(), 1);
        assert_eq!(
            scan(&db, DbId::BlockLog),
            [(b"l".to_vec(), b"log 1".to_vec())]
        );
    }

    top_keys
}

fn part_of(writer: &WriterPtr, id: &Checksum256) -> SharedRoot {
    writer
        .get_tree(
            &writer.get_top_root().unwrap(),
            &layout::block_part_key(id, BlockPart::Objective),
        )
        .unwrap()
        .expect("the part is a tree")
}
