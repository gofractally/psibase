use explorer_client_plugin::service::{self as texts, Range};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/texts");
const REFUSED: &str = "query { blocks(last: 1) { edges { node { transactions { id } } } } }";

fn asked() -> Vec<(&'static str, String)> {
    let page = |range: Range| texts::blocks_request(&range);
    vec![
        (
            "blocks",
            page(Range {
                last: Some(4),
                ..Range::default()
            }),
        ),
        (
            "blocksAfter",
            page(Range {
                gt: Some(2),
                first: Some(3),
                ..Range::default()
            }),
        ),
        (
            "blocksUpTo",
            page(Range {
                le: Some(4),
                last: Some(2),
                ..Range::default()
            }),
        ),
        (
            "blocksBelow",
            page(Range {
                lt: Some(4),
                last: Some(300),
                ..Range::default()
            }),
        ),
        (
            "blocksOldest",
            page(Range {
                lt: Some(3),
                last: Some(300),
                ..Range::default()
            }),
        ),
        ("block", texts::block_request(2)),
        ("blockAbsent", texts::block_request(4_000_000_000)),
        (
            "consensusChanges",
            texts::consensus_changes_request(None, Some(5000)),
        ),
        ("timeGaps", texts::time_gaps_request(None, Some(9))),
        (
            "merkleEventBlocks",
            texts::merkle_event_blocks_request(None, Some(5000)),
        ),
        ("refused", REFUSED.to_string()),
    ]
}

fn said(name: &str) -> Vec<u8> {
    let file = format!("{DIR}/{name}.json");
    std::fs::read(&file).unwrap_or_else(|_| {
        panic!("{file} (the test Explorer-plugin-texts writes it with PSIO_WRITE_FIXTURES=1)")
    })
}

fn number_in(id: &[u8]) -> u32 {
    u32::from_be_bytes(id[..4].try_into().unwrap())
}

#[test]
fn the_texts_the_service_is_asked_in_its_own_test_are_the_texts_the_plugin_sends() {
    for (name, text) in asked() {
        let file = format!("{DIR}/{name}.graphql");
        if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
            std::fs::write(&file, &text).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&file)
                .unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
            text,
            "{name}: the plugin's text changed; write the file again, then the service's answer"
        );
    }
}

#[test]
fn pages_of_the_block_log_are_read_from_the_services_own_answers() {
    let page = texts::blocks_in(&said("blocks")).unwrap();
    assert_eq!(page.blocks.len(), 4);
    assert!(page.has_previous_page);
    assert!(!page.has_next_page);
    for block in &page.blocks {
        assert_eq!(block.id.len(), 32);
        assert_eq!(number_in(&block.id), block.block_num);
        assert_eq!(number_in(&block.previous), block.block_num - 1);
        assert_eq!(block.event_merkle_root, [0u8; 32]);
        assert!(block.time > 0 && !block.producer.is_empty());
        assert!(block.size > block.header_size && block.header_size > 0);
        assert_eq!(block.commit_num, block.block_num);
    }
    for pair in page.blocks.windows(2) {
        assert_eq!(pair[1].block_num, pair[0].block_num + 1);
        assert_eq!(pair[1].previous, pair[0].id);
        assert!(pair[1].time >= pair[0].time);
    }

    let after = texts::blocks_in(&said("blocksAfter")).unwrap();
    let numbers: Vec<u32> = after.blocks.iter().map(|b| b.block_num).collect();
    assert_eq!(numbers, [3, 4, 5]);
    assert!(after.has_next_page);

    let up_to = texts::blocks_in(&said("blocksUpTo")).unwrap();
    let numbers: Vec<u32> = up_to.blocks.iter().map(|b| b.block_num).collect();
    assert_eq!(numbers, [3, 4]);

    let below = texts::blocks_in(&said("blocksBelow")).unwrap();
    let numbers: Vec<u32> = below.blocks.iter().map(|b| b.block_num).collect();
    assert_eq!(numbers, [3]);
    assert!(below.has_previous_page);

    let oldest = texts::blocks_in(&said("blocksOldest")).unwrap();
    let numbers: Vec<u32> = oldest.blocks.iter().map(|b| b.block_num).collect();
    assert_eq!(numbers, [2]);
    assert!(!oldest.has_previous_page);
    assert_eq!(below.blocks[0].previous, oldest.blocks[0].id);
    assert!(oldest.blocks[0].size > 100 * below.blocks[0].header_size);
}

#[test]
fn one_block_is_read_from_the_services_own_answer() {
    let whole = texts::block_in(&said("block")).unwrap().expect("block 2");
    assert_eq!(whole.block.block_num, 2);
    assert_eq!(number_in(&whole.block.id), 2);
    assert_eq!(whole.block.previous, [0u8; 32]);
    assert_eq!(whole.consensus_state.len(), 32);
    assert_ne!(whole.consensus_state, [0u8; 32]);
    assert_eq!(whole.trx_hash.len(), 32);
    assert_eq!(whole.previous_delta, None);
    let announced = whole
        .new_consensus
        .expect("the first block announces the consensus");
    assert!(!announced.bft);
    assert_eq!(announced.producers.len(), 1);
    assert!(announced.wasm_config.num_execution_memories > 0);
    assert!(announced.wasm_config.vm_options.max_pages > 0);

    assert_eq!(texts::block_in(&said("blockAbsent")).unwrap(), None);
}

#[test]
fn the_changes_of_consensus_are_read_from_the_services_own_answer() {
    let found = texts::consensus_changes_in(&said("consensusChanges")).unwrap();
    assert_eq!(found.scanned.first, 2);
    assert!(!found.scanned.has_older);
    let newest = found
        .changes
        .iter()
        .find(|change| change.kind == "announced")
        .expect("an announced consensus");
    assert_eq!(number_in(&newest.id), newest.block_num);
    assert_eq!(newest.previous_term, None);
    assert_eq!(newest.consensus_state.len(), 32);
    let announced = newest.new_consensus.as_ref().expect("what was announced");
    assert!(announced.bft);
    assert_eq!(announced.producers, ["dana", "elena", "frank", "gary"]);
    for code in &announced.services {
        assert!(!code.code_num.is_empty());
        assert_eq!(code.code_hash.len(), 32);
    }
    assert!(announced.wasm_config.vm_options.max_stack_bytes > 0);
    assert!(found
        .changes
        .iter()
        .any(|change| change.kind == "activated" && change.block_num > newest.block_num));
    for pair in found.changes.windows(2) {
        assert!(pair[0].block_num >= pair[1].block_num);
    }
}

#[test]
fn the_blocks_that_came_late_are_read_from_the_services_own_answer() {
    let found = texts::time_gaps_in(&said("timeGaps")).unwrap();
    assert_eq!(
        (found.total, found.usual_interval_ms, found.longest_ms),
        (1, 1000, 3000)
    );
    assert_eq!(found.scanned.last - found.scanned.first, 8);
    assert!(found.scanned.has_older);
    let gap = &found.gaps[0];
    assert_eq!((gap.gap_ms, gap.missed_blocks), (3000, 2));
    assert_eq!(gap.time - gap.previous_time, 3);
    assert!(!gap.producer.is_empty() && !gap.previous_producer.is_empty());
    assert_eq!(gap.block_num, found.scanned.first + 4);
}

#[test]
fn the_blocks_with_merkle_events_are_read_from_the_services_own_answer() {
    let found = texts::merkle_event_blocks_in(&said("merkleEventBlocks")).unwrap();
    assert_eq!(found.blocks.len(), 1);
    let block = &found.blocks[0];
    assert_eq!(number_in(&block.id), block.block_num);
    assert_eq!(block.event_merkle_root.len(), 32);
    assert_ne!(block.event_merkle_root, [0u8; 32]);
    assert_eq!(block.block_num + 1, found.scanned.last);
    assert_eq!(found.scanned.first, 2);
}

#[test]
fn a_query_the_service_refuses_fails_with_the_services_own_words() {
    let refused = texts::blocks_in(&said("refused")).unwrap_err();
    assert!(
        refused.text().contains("transactions"),
        "{}",
        refused.text()
    );
}
