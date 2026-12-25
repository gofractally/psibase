//! The query the nft app's page ships (`ui/src/queries/mine.graphql`,
//! prepared when the page is built) and what the plugin answers it: the
//! request's bytes and the answers of played sessions are kept as files
//! beside the page's tests (`ui/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`). Bytes stay bytes from the plugin to the
//! view.
//!
//! No node and no broker: a host is played here (`common`).

mod common;

use common::{some_nfts, Host, Prepared, VIEW};
use psibase_client_plugin::live::Live;
use serde_json::json;

const MINE: &str = include_str!("../../ui/src/queries/mine.graphql");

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

/// What one played session answers the page: in an instance of the plugin
/// of its own (a thread of its own).
fn session(play: fn(&Prepared) -> Vec<Live>) -> Vec<Live> {
    std::thread::spawn(move || play(&Prepared::new(MINE)))
        .join()
        .expect("the session")
}

/// What alice has in the answers kept for the page: `some_nfts`, and one
/// NFT more WHOSE ISSUER IS NOT WHO OFFERS IT, so that the page's tests can
/// tell the two apart: 11, which alice made and gave to bob, and which bob
/// now offers back to her.
fn alices_nfts(host: &mut Host) {
    some_nfts(host);
    let node = &mut host.node;
    node.mint(11, "alice");
    node.credit(11, "bob");
    node.debit(11);
    node.credit(11, "alice");
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    let mine = Prepared::new(MINE);
    kept("mine.request", &mine.request());

    // Nobody is signed in: the field fails, in the plugin's word for it.
    let items = session(|mine| {
        let mut host = Host::start_as("");
        let page = host.open("nft", VIEW, mine.request());
        vec![host.item(page)]
    });
    let answer = mine.read(&items[0].answer);
    assert_eq!(answer["data"], json!({ "mine": null }), "{answer}");
    assert_eq!(answer["errors"][0]["message"], "not-signed-in");
    kept("mine.nobody.answer", &items[0].answer);

    // An account with nothing (the one NFT there is, is carol's).
    let items = session(|mine| {
        let mut host = Host::start();
        host.node.mint(2, "carol");
        let page = host.open("nft", VIEW, mine.request());
        vec![host.item(page)]
    });
    assert_eq!(
        mine.read(&items[0].answer),
        json!({"data": {"mine": {"account": "alice", "owned": [], "incoming": [], "autoAccept": [], "more": false}}})
    );
    kept("mine.empty.answer", &items[0].answer);

    // alice with `alices_nfts`: her own 3 and 5 (5 on offer to bob), 8 that
    // carol made; 9, which bob made and offers her, and 11, which she made
    // and bob offers her; carol's NFTs accepted at once. Then she gives 3
    // to carol, with a memo: it shows at once,
    // MARKED BESIDE THE ANSWER as not confirmed; and the chain's word of it
    // is the same answer, no longer marked.
    let items = session(|mine| {
        let mut host = Host::start();
        alices_nfts(&mut host);
        let page = host.open("nft", VIEW, mine.request());
        let first = host.item(page);
        host.hold_transactions = true;
        let give = psio::to_pssz(&(3u32, "carol".to_string(), "for you".to_string()));
        host.view("give", give);
        let shown = host.item(page);
        host.chain(|node| node.transfer(3, "carol"));
        let said = host.item(page);
        vec![first, shown, said]
    });
    let (first, shown, said) = (&items[0], &items[1], &items[2]);
    assert_eq!(
        (first.block, first.pending, first.followed),
        (40, false, true)
    );
    assert_eq!(
        mine.read(&first.answer),
        json!({"data": {"mine": {
            "account": "alice",
            "owned": [
                {"id": 3, "issuer": "alice", "offeredTo": ""},
                {"id": 5, "issuer": "alice", "offeredTo": "bob"},
                {"id": 8, "issuer": "carol", "offeredTo": ""},
            ],
            "incoming": [
                {"id": 9, "issuer": "bob", "from": "bob"},
                {"id": 11, "issuer": "alice", "from": "bob"},
            ],
            "autoAccept": ["carol"],
            "more": false,
        }}})
    );
    kept("mine.answer", &first.answer);
    assert_eq!((shown.pending, shown.followed), (true, true));
    assert_eq!(
        mine.read(&shown.answer)["data"]["mine"]["owned"],
        json!([
            {"id": 3, "issuer": "alice", "offeredTo": "carol"},
            {"id": 5, "issuer": "alice", "offeredTo": "bob"},
            {"id": 8, "issuer": "carol", "offeredTo": ""},
        ])
    );
    kept("mine.given.answer", &shown.answer);
    // (The mark is not in the answer's bytes: the confirmed answer is the
    // same bytes, said without it.)
    assert_eq!((said.pending, said.followed), (false, true));
    assert_eq!(said.answer, shown.answer);

    // A service that cut a list says so (`more`). The service cuts at 1000
    // of each list; the one played here is set to cut at 2, so that what is
    // kept is short: alice's 3 and 5 are listed, and 8 is not (the two
    // offers to her are both there).
    let items = session(|mine| {
        let mut host = Host::start();
        alices_nfts(&mut host);
        host.node.most = 2;
        let page = host.open("nft", VIEW, mine.request());
        vec![host.item(page)]
    });
    let answer = mine.read(&items[0].answer);
    assert_eq!(answer["data"]["mine"]["more"], json!(true), "{answer}");
    assert_eq!(
        answer["data"]["mine"]["owned"],
        json!([
            {"id": 3, "issuer": "alice", "offeredTo": ""},
            {"id": 5, "issuer": "alice", "offeredTo": "bob"},
        ])
    );
    assert_eq!(
        answer["data"]["mine"]["incoming"],
        json!([
            {"id": 9, "issuer": "bob", "from": "bob"},
            {"id": 11, "issuer": "alice", "from": "bob"},
        ])
    );
    kept("mine.more.answer", &items[0].answer);
}
