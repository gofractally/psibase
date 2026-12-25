//! The plugin reads the nft service's events BY THE SERVICE'S OWN
//! DECLARATION (`nft_core::ui::NftUi`): each of the six, packed by the
//! declaration's own packing and sent as the node sends it to a
//! subscriber, is read back as the same event (`events::decode`); another
//! service's event, an event past the declared ones and bytes that are not
//! the declared record are no event of this service.

mod common;

use common::{account, sent, sent_by};
use nft_client_plugin::events::decode;
use nft_core::ui::NftUi;
use psibase::UiEvents;
use psio::pssz::BoundedString;

#[test]
fn every_declared_event_is_read_from_the_bytes_a_subscriber_is_sent() {
    let nft = 7u32;
    let (issuer, alice, bob) = (account("carol"), account("alice"), account("bob"));
    let service = account("nft");
    let memo = |text: &str| BoundedString(text.to_string());
    let all = [
        NftUi::Minted { nft, issuer },
        NftUi::Burned {
            nft,
            issuer,
            owner: alice,
        },
        NftUi::Offered {
            nft,
            issuer,
            creditor: alice,
            debitor: bob,
            memo: memo("for you"),
        },
        NftUi::Accepted {
            nft,
            issuer,
            creditor: alice,
            debitor: bob,
            memo: memo(""),
        },
        NftUi::TakenBack {
            nft,
            issuer,
            creditor: alice,
            debitor: bob,
            // (The longest memo there is.)
            memo: memo(&"m".repeat(nft_core::MAX_MEMO_BYTES)),
        },
        NftUi::AutoDebitSet {
            account: alice,
            issuer,
            autodebit: true,
        },
        NftUi::AutoDebitSet {
            account: alice,
            issuer,
            autodebit: false,
        },
    ];
    let mut bits = std::collections::BTreeSet::new();
    for event in all {
        bits.insert(event.ui_event_bit());
        let body = sent(&event);
        assert_eq!(decode(&body, service), Some(event.clone()), "{event:?}");
        // Another service's event that looks the same is not this service's.
        assert_eq!(decode(&sent_by("tokens", &event), service), None);
        // Bytes that end before the record's fixed part does are no event.
        // (A memo is the END of its record, and as long as what is left of
        // the data: bytes that end inside it are the same event with a
        // shorter memo, by the declaration. The picture keeps no memo.)
        let memo = match &event {
            NftUi::Offered { memo, .. }
            | NftUi::Accepted { memo, .. }
            | NftUi::TakenBack { memo, .. } => memo.0.len(),
            _ => 0,
        };
        let short = &body[..body.len() - memo - 1];
        assert_eq!(decode(short, service), None, "{event:?}");
    }
    // All six of the declared events were read here; a seventh is none.
    assert_eq!(bits.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
    let minted = NftUi::Minted { nft, issuer };
    let mut seventh = sent(&minted);
    assert_eq!(seventh[10], 1 << 0, "the byte of the event's number");
    seventh[10] = 1 << 6;
    assert_eq!(decode(&seventh, service), None);
    // And bytes that are no body at all.
    assert_eq!(decode(&[1, 2, 3], service), None);
    assert_eq!(decode(&[], service), None);
}
