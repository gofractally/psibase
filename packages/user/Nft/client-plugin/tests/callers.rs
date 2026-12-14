//! Who is answered the NFTs offered to the user or by them (`offers`):
//! this app's own view. Nobody else, and for nobody else is the node
//! asked. No node and no broker: the host is played here.

use nft_client_plugin::__dispatcher as plugin;
use nft_client_plugin::api::Offer;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Connection, Page};

const ANSWER: &str = r#"{"data":{"userPending":{"edges":[{"node":{"nftId":9,"credit":{"creditor":"symbol","debitor":"alice"}},"cursor":"AAAB"}],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}}}"#;

/// `offers` asked by `from` on a chain a view of `origin` started: the
/// answer or the refusal, and how often the node was asked.
fn offers(origin: &str, from: &str, request: u64) -> (Result<Vec<u8>, String>, usize) {
    let envelope = Envelope {
        instance: rt::instance(),
        request,
        from: from.to_string(),
        origin: Some(origin.to_string()),
        method: "offers".to_string(),
        body: psio::to_pssz(&(Page::first(10),)),
        ..Envelope::default()
    };
    rt::deliver(envelope, plugin);
    let mut queries = 0;
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                };
                return (answer, queries);
            }
            if envelope.to == HOST && envelope.method == "query" {
                queries += 1;
                broker::reply(
                    plugin,
                    envelope.request,
                    OK,
                    psio::to_pssz(&ANSWER.as_bytes().to_vec()),
                );
            }
        }
    }
    panic!("the plugin never answered");
}

fn start() {
    broker::reset();
    broker::login(plugin, "alice", "nft", "c0ffee");
    broker::sent();
}

#[test]
fn the_nft_apps_own_view_is_answered() {
    start();
    let (answer, queries) = offers("nft", "nft/view", 1);
    let page: Connection<Offer> = psio::from_pssz(&answer.expect("answered")).unwrap();
    assert_eq!(page.edges.len(), 1);
    assert!(
        page.edges[0].node.id == 9
            && page.edges[0].node.incoming
            && page.edges[0].node.creditor == "symbol"
    );
    assert_eq!(queries, 1);
}

#[test]
fn any_other_caller_is_refused_in_words_and_the_node_is_not_asked() {
    start();
    for (n, (origin, from)) in [
        ("shop", "shop"),
        ("nft", "shop"),
        ("tokens", "tokens"),
        ("symbol", "symbol"),
        ("", HOST),
        ("www", "www"),
    ]
    .into_iter()
    .enumerate()
    {
        let (answer, queries) = offers(origin, from, 1 + n as u64);
        let words = answer.expect_err("refused");
        assert!(
            words.contains(from)
                && words.contains("may not read the NFTs offered to you or by you"),
            "{origin} {from}: {words}"
        );
        assert_eq!(queries, 0, "{origin} {from}");
    }
}
