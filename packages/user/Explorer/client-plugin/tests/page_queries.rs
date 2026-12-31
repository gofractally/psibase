mod common;

use common::{Host, Prepared, MAIN};
use psibase_client_plugin::rt::testing as broker;

const RECENT: &str = include_str!("../../ui/src/queries/recent.graphql");
const BLOCKS: &str = include_str!("../../ui/src/queries/blocks.graphql");
const BLOCK: &str = include_str!("../../ui/src/queries/block.graphql");
const CONSENSUS_CHANGES: &str = include_str!("../../ui/src/queries/consensusChanges.graphql");
const TIME_GAPS: &str = include_str!("../../ui/src/queries/timeGaps.graphql");
const MERKLE_EVENT_BLOCKS: &str = include_str!("../../ui/src/queries/merkleEventBlocks.graphql");

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    let mut host = Host::start("", 10);
    host.say_walks();
    host.walks.insert("block", common::whole(6));
    let recent = Prepared::new(RECENT);
    let blocks = Prepared::new(BLOCKS);
    let block = Prepared::new(BLOCK);
    let changes = Prepared::new(CONSENSUS_CHANGES);
    let gaps = Prepared::new(TIME_GAPS);
    let rooted = Prepared::new(MERKLE_EVENT_BLOCKS);
    let walk = r#"{"before": 12, "maxBlocks": 5000}"#;

    kept("recent.request", &recent.request("{}"));
    kept("blocks.request", &blocks.request(r#"{"lt": 8, "last": 3}"#));
    kept("block.request", &block.request(r#"{"blockNum": 6}"#));
    kept("consensusChanges.request", &changes.request(walk));
    kept("timeGaps.request", &gaps.request(walk));
    kept("merkleEventBlocks.request", &rooted.request(walk));

    let page = host.open(recent.request("{}"));
    let items = host.items(page);
    kept("recent.unread.answer", &items[0].answer);
    kept("recent.answer", &items.last().unwrap().answer);

    host.next_block();
    kept("recent.next.answer", &host.item(page).answer);

    host.replace_from(11, 0xB0);
    host.grow(1, 0xB0);
    broker::set_now(1_700_000_060_000);
    host.say_head();
    kept("recent.fork.answer", &host.item(page).answer);

    host.failing = Some("host: the node is not answering".to_string());
    host.grow(1, 0xB0);
    host.say_head();
    kept("recent.failed.answer", &host.item(page).answer);
    host.failing = None;

    kept(
        "blocks.answer",
        &host
            .read(blocks.request(r#"{"lt": 8, "last": 3}"#))
            .unwrap(),
    );
    kept(
        "block.answer",
        &host.read(block.request(r#"{"blockNum": 6}"#)).unwrap(),
    );
    kept(
        "block.none.answer",
        &host.read(block.request(r#"{"blockNum": 999}"#)).unwrap(),
    );
    kept(
        "consensusChanges.answer",
        &host.read(changes.request(walk)).unwrap(),
    );
    kept("timeGaps.answer", &host.read(gaps.request(walk)).unwrap());
    kept(
        "merkleEventBlocks.answer",
        &host.read(rooted.request(walk)).unwrap(),
    );
    assert_eq!(host.chain.last().unwrap().id, common::id_of(14, 0xB0));
    assert_eq!(host.chain[0].id, common::id_of(2, MAIN));
}
