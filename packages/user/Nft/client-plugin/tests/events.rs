//! The plugin's own reader of the nft service's events (`events::decode`)
//! is held to THE SERVICE'S OWN BYTES: each event the service can emit
//! (`nft::events::Event`, linked here for the test only), packed by the
//! service and sent as the node sends it to a subscriber, reads as the
//! same change. When the service's events change shape, this is the test
//! that says the plugin's reader has to follow.

mod common;

use common::{number, sent, sent_by};
use nft::events::Event as Emitted;
use nft_client_plugin::events::{decode, Event};

#[test]
fn every_event_of_the_service_reads_from_the_services_own_bytes() {
    let (nft, alice, bob) = (7u32, number("alice"), number("bob"));
    let moved = |memo: &str| (nft, alice, bob, memo.to_string());
    let all = [
        (
            Emitted::Minted { nft, issuer: alice },
            Event::Minted { nft, issuer: alice },
        ),
        (
            Emitted::Burned { nft, owner: alice },
            Event::Burned { nft, owner: alice },
        ),
        {
            let (nft, creditor, debitor, memo) = moved("for you");
            (
                Emitted::Offered {
                    nft,
                    creditor,
                    debitor,
                    memo,
                },
                Event::Offered {
                    nft,
                    creditor,
                    debitor,
                },
            )
        },
        {
            let (nft, creditor, debitor, memo) = moved("");
            (
                Emitted::Accepted {
                    nft,
                    creditor,
                    debitor,
                    memo,
                },
                Event::Accepted {
                    nft,
                    creditor,
                    debitor,
                },
            )
        },
        {
            let (nft, creditor, debitor, memo) = moved("no");
            (
                Emitted::TakenBack {
                    nft,
                    creditor,
                    debitor,
                    memo,
                },
                Event::TakenBack {
                    nft,
                    creditor,
                    debitor,
                },
            )
        },
    ]
    .into_iter()
    .chain([Some(true), Some(false), None].map(|setting| {
        (
            Emitted::AutoAcceptSet {
                account: alice,
                setting,
            },
            Event::AutoAcceptSet {
                account: alice,
                setting,
            },
        )
    }));
    let mut indexes = std::collections::BTreeSet::new();
    for (emitted, read) in all {
        indexes.insert(emitted.index());
        let body = sent(&emitted);
        assert_eq!(decode(&body, number("nft")), Some(read), "{emitted:?}");
        // Another service's event that looks the same is not this service's.
        assert_eq!(decode(&sent_by("tokens", &emitted), number("nft")), None);
        // Bytes that end early, or go on, are no event.
        assert_eq!(decode(&body[..body.len() - 1], number("nft")), None);
        assert_eq!(decode(&[&body[..], &[0]].concat(), number("nft")), None);
    }
    // All six of the service's events were read here; a seventh is none.
    assert_eq!(indexes.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
    let mut seventh = sent(&Emitted::Minted { nft, issuer: alice });
    seventh[10] = 1 << 6;
    assert_eq!(decode(&seventh, number("nft")), None);
}
