mod common;

use common::{bytes_of, id_of, time_of, Host, Prepared, APP, MAIN};
use explorer_client_plugin::chain::{FORK_RECHECK, SEED};
use explorer_client_plugin::service::{blocks_request, Range};
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};

const RECENT: &str = include_str!("../../ui/src/queries/recent.graphql");
const BLOCKS: &str = include_str!("../../ui/src/queries/blocks.graphql");
const BLOCK: &str = include_str!("../../ui/src/queries/block.graphql");
const CONSENSUS_CHANGES: &str = include_str!("../../ui/src/queries/consensusChanges.graphql");
const TIME_GAPS: &str = include_str!("../../ui/src/queries/timeGaps.graphql");
const MERKLE_EVENT_BLOCKS: &str = include_str!("../../ui/src/queries/merkleEventBlocks.graphql");

const HOUR_MS: u64 = 3_600_000;

fn numbers(recent: &Value) -> Vec<u64> {
    recent["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["blockNum"].as_u64().unwrap())
        .collect()
}

fn newest() -> String {
    blocks_request(&Range {
        last: Some(SEED),
        ..Range::default()
    })
}

fn after(number: u32) -> String {
    blocks_request(&Range {
        gt: Some(number),
        first: Some(explorer_client_plugin::api::live::WINDOW),
        ..Range::default()
    })
}

#[test]
fn a_visitor_is_shown_the_newest_blocks_and_each_new_block_as_the_node_says_it() {
    let mut host = Host::start("", 10);
    let recent = Prepared::new(RECENT);
    assert!(host.reads.is_empty());
    let page = host.open(recent.request("{}"));
    let item = host.item(page);
    assert_eq!((item.block, item.pending, item.followed), (11, false, true));
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(said["read"], json!(true));
    assert_eq!(said["failure"], json!(""));
    assert_eq!(numbers(&said), (2..=11).collect::<Vec<u64>>());
    let last = &said["blocks"][9];
    assert_eq!(bytes_of(&last["id"]), id_of(11, MAIN));
    assert_eq!(bytes_of(&last["previous"]), id_of(10, MAIN));
    assert_eq!(last["time"], json!(time_of(11)));
    assert_eq!(last["producer"], json!("bob"));
    assert_eq!(last["size"], json!(311));
    assert_eq!(host.reads, [newest(), after(11)]);
    assert_eq!(host.floors, [0, 11]);

    assert_eq!(host.next_block(), 12);
    let item = host.item(page);
    assert_eq!((item.block, item.followed), (12, true));
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(numbers(&said), (2..=12).collect::<Vec<u64>>());
    assert_eq!(host.reads[2..], [after(11)]);
    assert_eq!(host.floors[2..], [12]);

    broker::advance(HOUR_MS);
    broker::tick();
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 3);
    assert_eq!(host.heads.len(), 1);
}

#[test]
fn a_block_that_another_took_the_place_of_is_said_as_a_fork() {
    let mut host = Host::start("alice", 10);
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    host.items(page);
    let before = host.reads.len();

    host.replace_from(10, 0xB0);
    host.grow(1, 0xB0);
    broker::set_now(77_000);
    host.say_head();
    let item = host.item(page);
    assert_eq!(item.block, 12);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(numbers(&said), (2..=12).collect::<Vec<u64>>());
    assert_eq!(bytes_of(&said["blocks"][7]["id"]), id_of(9, MAIN));
    assert_eq!(bytes_of(&said["blocks"][8]["id"]), id_of(10, 0xB0));
    assert_eq!(bytes_of(&said["blocks"][9]["id"]), id_of(11, 0xB0));
    let forks = said["forks"].as_array().unwrap();
    assert_eq!(forks.len(), 2);
    assert_eq!(forks[0]["blockNum"], json!(11));
    assert_eq!(forks[1]["blockNum"], json!(10));
    assert_eq!(forks[0]["seenAt"].to_string().trim_matches('"'), "77000");
    assert_eq!(bytes_of(&forks[0]["abandoned"][0]["id"]), id_of(11, MAIN));
    assert_eq!(forks[0]["abandoned"][0]["producer"], json!("bob"));
    assert_eq!(bytes_of(&forks[0]["adopted"]["id"]), id_of(11, 0xB0));
    assert_eq!(forks[0]["adopted"]["producer"], json!("carol"));
    assert_eq!(
        host.reads[before..],
        [
            after(11),
            blocks_request(&Range {
                le: Some(11),
                last: Some(FORK_RECHECK.min(10)),
                ..Range::default()
            }),
        ]
    );
}

#[test]
fn where_the_service_cuts_a_page_short_the_rest_is_read_in_further_pages() {
    let mut host = Host::start("", 10);
    host.cut = 4;
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    let item = host.item(page);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(numbers(&said), (2..=11).collect::<Vec<u64>>());
    let older = |below: u32, held: u32| {
        blocks_request(&Range {
            lt: Some(below),
            last: Some(SEED - held),
            ..Range::default()
        })
    };
    assert_eq!(host.reads, [newest(), older(8, 4), after(11), older(4, 8)]);

    host.grow(9, MAIN);
    host.say_head();
    let item = host.item(page);
    assert_eq!(item.block, 20);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(numbers(&said), (2..=20).collect::<Vec<u64>>());
    assert_eq!(host.reads[4..], [after(11), after(15), after(19)]);
}

#[test]
fn a_read_that_fails_is_said_and_made_again_at_the_next_block_and_not_before() {
    let mut host = Host::start("", 10);
    host.failing = Some("host: the node is not answering".to_string());
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    let item = host.item(page);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(said["read"], json!(false));
    assert_eq!(said["failure"], json!("the node is not answering"));
    assert_eq!(numbers(&said), Vec::<u64>::new());
    assert_eq!(host.reads, [newest(), newest()]);

    broker::advance(HOUR_MS);
    broker::tick();
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 2);

    host.failing = None;
    host.next_block();
    let item = host.item(page);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(said["read"], json!(true));
    assert_eq!(said["failure"], json!(""));
    assert_eq!(numbers(&said), (2..=12).collect::<Vec<u64>>());
    assert_eq!(host.reads[2..], [newest()]);
}

#[test]
fn a_read_that_failed_is_made_again_when_a_live_query_is_opened() {
    let mut host = Host::start("", 10);
    host.failing = Some("host: the node is not answering".to_string());
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    host.items(page);
    assert_eq!(host.reads.len(), 2);
    host.withdraw(page);

    host.failing = None;
    let again = host.open(recent.request("{}"));
    let item = host.item(again);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(said["failure"], json!(""));
    assert_eq!(numbers(&said), (2..=11).collect::<Vec<u64>>());
    assert_eq!(host.reads[2..], [newest()]);
}

#[test]
fn nothing_is_read_while_no_live_query_is_open() {
    let mut host = Host::start("", 10);
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    host.items(page);
    let before = host.reads.len();
    host.withdraw(page);

    host.next_block();
    host.next_block();
    assert_eq!(host.reads.len(), before);

    let again = host.open(recent.request("{}"));
    let item = host.item(again);
    assert_eq!(item.block, 13);
    let said = recent.read(&item.answer)["data"]["recent"].clone();
    assert_eq!(numbers(&said), (2..=13).collect::<Vec<u64>>());
    assert_eq!(host.reads[before..], [after(11)]);
    assert_eq!(host.heads.len(), 1);
}

#[test]
fn a_head_stream_that_ends_is_asked_for_again_and_the_answer_says_it_is_not_followed() {
    let mut host = Host::start("", 10);
    let recent = Prepared::new(RECENT);
    let page = host.open(recent.request("{}"));
    assert!(host.item(page).followed);

    host.silent = true;
    host.end_head("lost: the connection to the node was lost");
    assert!(!host.item(page).followed);
    assert_eq!(host.heads.len(), 2);

    host.grow(1, MAIN);
    host.say_head();
    let item = host.item(page);
    assert_eq!((item.block, item.followed), (12, true));
}

#[test]
fn only_explorers_own_page_is_answered() {
    let mut host = Host::start("alice", 10);
    let recent = Prepared::new(RECENT);
    let other = host.send(
        "tokens",
        "tokens/view",
        "live",
        psio::to_pssz(&(recent.request("{}"),)),
    );
    assert_eq!(
        host.refusal(other).as_deref(),
        Some("This is for Explorer's own page.")
    );
    let plugin = host.send(
        APP,
        "tokens",
        "read",
        psio::to_pssz(&(recent.request("{}"),)),
    );
    assert_eq!(
        host.refusal(plugin).as_deref(),
        Some("This is for Explorer's own page.")
    );
    assert!(host.reads.is_empty());
    assert!(host.heads.is_empty());
}

#[test]
fn a_page_of_the_block_log_is_read_when_it_is_asked_for() {
    let mut host = Host::start("", 10);
    let blocks = Prepared::new(BLOCKS);
    let answer = host
        .read(blocks.request(r#"{"lt": 8, "last": 3}"#))
        .unwrap();
    let said = blocks.read(&answer)["data"]["blocks"].clone();
    assert_eq!(numbers(&said), [5, 6, 7]);
    assert_eq!(said["hasPreviousPage"], json!(true));
    assert_eq!(said["hasNextPage"], json!(false));
    assert_eq!(bytes_of(&said["blocks"][0]["id"]), id_of(5, MAIN));
    assert_eq!(
        host.reads,
        [blocks_request(&Range {
            lt: Some(8),
            last: Some(3),
            ..Range::default()
        })]
    );
    assert_eq!(host.floors, [0]);
    assert!(host.heads.is_empty());

    host.failing = Some("host: the node is not answering".to_string());
    assert_eq!(
        host.read(blocks.request(r#"{"gt": 3, "first": 2}"#)),
        Err("the node is not answering".to_string())
    );
}

#[test]
fn one_block_is_read_with_its_whole_header_and_a_number_the_log_has_no_block_of_is_null() {
    let mut host = Host::start("", 10);
    host.walks.insert("block", common::whole(6));
    let block = Prepared::new(BLOCK);
    let answer = host.read(block.request(r#"{"blockNum": 6}"#)).unwrap();
    let said = block.read(&answer)["data"]["block"].clone();
    assert_eq!(said["block"]["blockNum"], json!(6));
    assert_eq!(bytes_of(&said["block"]["id"]), id_of(6, MAIN));
    assert_eq!(bytes_of(&said["consensusState"]), [7u8; 32]);
    assert_eq!(bytes_of(&said["trxHash"]), [8u8; 32]);
    assert_eq!(bytes_of(&said["previousDelta"]["id"]), [9u8; 32]);
    assert_eq!(
        said["previousDelta"]["size"].to_string().trim_matches('"'),
        "5000000000"
    );
    let consensus = &said["newConsensus"];
    assert_eq!(consensus["bft"], json!(true));
    assert_eq!(consensus["producers"], json!(["alice", "bob", "carol"]));
    assert_eq!(consensus["services"][0]["codeNum"], json!("verify-sig"));
    assert_eq!(bytes_of(&consensus["services"][0]["codeHash"]), [5u8; 32]);
    assert_eq!(consensus["wasmConfig"]["numExecutionMemories"], json!(32));
    assert_eq!(
        consensus["wasmConfig"]["vmOptions"],
        json!({"maxMutableGlobalBytes": 1024, "maxPages": 512, "maxTableElements": 8192, "maxStackBytes": 1048576})
    );
    assert_eq!(
        host.reads,
        [explorer_client_plugin::service::block_request(6)]
    );

    let answer = host.read(block.request(r#"{"blockNum": 999}"#)).unwrap();
    assert_eq!(block.read(&answer)["data"]["block"], Value::Null);
}

#[test]
fn the_walks_back_through_the_headers_are_read_when_they_are_asked_for() {
    let mut host = Host::start("", 10);
    host.say_walks();
    let walk = r#"{"before": 12, "maxBlocks": 5000}"#;

    let changes = Prepared::new(CONSENSUS_CHANGES);
    let answer = host.read(changes.request(walk)).unwrap();
    let said = changes.read(&answer)["data"]["consensusChanges"].clone();
    assert_eq!(
        said["scanned"],
        json!({"first": 2, "last": 11, "hasOlder": false})
    );
    assert_eq!(said["changes"][0]["kind"], json!("term"));
    assert_eq!(said["changes"][0]["previousTerm"], json!(1));
    assert_eq!(said["changes"][0]["newConsensus"], Value::Null);
    assert_eq!(said["changes"][1]["kind"], json!("announced"));
    assert_eq!(said["changes"][1]["previousTerm"], Value::Null);
    assert_eq!(said["changes"][1]["time"], json!(time_of(5)));
    assert_eq!(bytes_of(&said["changes"][1]["id"]), id_of(5, MAIN));
    assert_eq!(said["changes"][1]["newConsensus"]["bft"], json!(true));
    assert_eq!(
        said["changes"][1]["newConsensus"]["producers"],
        json!(["alice", "bob", "carol"])
    );

    let gaps = Prepared::new(TIME_GAPS);
    let answer = host.read(gaps.request(walk)).unwrap();
    let said = gaps.read(&answer)["data"]["timeGaps"].clone();
    assert_eq!(
        said["gaps"],
        json!([{"blockNum": 8, "time": time_of(8) + 3, "producer": "alice", "previousTime": time_of(7), "previousProducer": "bob", "gapMs": 4000, "missedBlocks": 3}])
    );
    assert_eq!(
        (&said["total"], &said["usualIntervalMs"], &said["longestMs"]),
        (&json!(1), &json!(1000), &json!(4000))
    );

    let rooted = Prepared::new(MERKLE_EVENT_BLOCKS);
    let answer = host.read(rooted.request(r#"{"maxBlocks": 5000}"#)).unwrap();
    let said = rooted.read(&answer)["data"]["merkleEventBlocks"].clone();
    assert_eq!(said["blocks"][0]["blockNum"], json!(7));
    assert_eq!(bytes_of(&said["blocks"][0]["eventMerkleRoot"]), [3u8; 32]);

    use explorer_client_plugin::service as texts;
    assert_eq!(
        host.reads,
        [
            texts::consensus_changes_request(Some(12), Some(5000)),
            texts::time_gaps_request(Some(12), Some(5000)),
            texts::merkle_event_blocks_request(None, Some(5000)),
        ]
    );
}
