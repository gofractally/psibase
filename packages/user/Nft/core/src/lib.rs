//! The nft service's UI events: what the service tells the accounts a
//! change concerns, as it happens. Declarations only: the service emits
//! these values and its client plugin decodes the same values; what the
//! plugin does with one is the plugin's own code.
//!
//! An NFT changes hands in two steps. Its owner OFFERS it to an account
//! (`credit`); it stays the owner's until that account ACCEPTS it
//! (`debit`), and the owner may TAKE the offer BACK until then
//! (`uncredit`). An account may say, issuer by issuer, that an NFT of
//! that issuer sent to it with `transfer` is accepted at once
//! (`setAutoDebit`); an account that has said nothing accepts nothing by
//! itself.
//!
//! Every event names the NFT's issuer, so that a reader that sees an NFT
//! for the first time knows what it is without asking.

/// The most bytes of a memo (`psibase::Memo`'s own bound).
pub const MAX_MEMO_BYTES: usize = 80;
/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;
/// The most bytes of the data of the largest event here (an offer, an
/// acceptance, a taking back), as its DECLARED type bounds it: the NFT
/// (4), three accounts (8 each), the two bytes that place the memo and
/// the memo at its longest. A test holds this number against a packed
/// event.
pub const MAX_MOVE_DATA: usize = 4 + 3 * 8 + 2 + MAX_MEMO_BYTES;
const _: () = assert!(MAX_MOVE_DATA <= MAX_EVENT_DATA);

/// THE SERVICE'S UI EVENTS.
pub mod ui {
    use crate::MAX_MEMO_BYTES;
    use psibase::AccountNumber;
    use psio::pssz::BoundedString;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum NftUi {
        /// `issuer` MINTED `nft` and owns it. To the issuer.
        #[bit(0)]
        Minted { nft: u32, issuer: AccountNumber },
        /// `nft` NO LONGER EXISTS: `owner` burned it. To the owner and to
        /// the issuer.
        #[bit(1)]
        Burned {
            nft: u32,
            issuer: AccountNumber,
            owner: AccountNumber,
        },
        /// `creditor`, who owns `nft`, OFFERED it to `debitor`. It is
        /// still the creditor's. To the two of them.
        #[bit(2)]
        Offered {
            nft: u32,
            issuer: AccountNumber,
            creditor: AccountNumber,
            debitor: AccountNumber,
            memo: BoundedString<MAX_MEMO_BYTES>,
        },
        /// `debitor` ACCEPTED `nft` and owns it now; the offer is gone. To
        /// the two of them and to the issuer, whose list of who holds its
        /// NFTs changed.
        #[bit(3)]
        Accepted {
            nft: u32,
            issuer: AccountNumber,
            creditor: AccountNumber,
            debitor: AccountNumber,
            memo: BoundedString<MAX_MEMO_BYTES>,
        },
        /// `creditor` TOOK BACK its offer of `nft` to `debitor`; the offer
        /// is gone and the NFT is the creditor's as before. To the two of
        /// them.
        #[bit(4)]
        TakenBack {
            nft: u32,
            issuer: AccountNumber,
            creditor: AccountNumber,
            debitor: AccountNumber,
            memo: BoundedString<MAX_MEMO_BYTES>,
        },
        /// `account` now accepts at once an NFT of `issuer` that is sent
        /// to it with `transfer` (`autodebit`), or no longer does. To the
        /// account.
        #[bit(5)]
        AutoDebitSet {
            account: AccountNumber,
            issuer: AccountNumber,
            autodebit: bool,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::ui::NftUi;
    use super::*;
    use psibase::{AccountNumber, UiEvents};
    use psio::pssz::BoundedString;

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    fn all() -> Vec<(u64, NftUi)> {
        let (issuer, a, b) = (account("issuer"), account("alice"), account("bob"));
        let memo = || BoundedString("m".repeat(MAX_MEMO_BYTES));
        vec![
            (0, NftUi::Minted { nft: 7, issuer }),
            (
                1,
                NftUi::Burned {
                    nft: 7,
                    issuer,
                    owner: a,
                },
            ),
            (
                2,
                NftUi::Offered {
                    nft: 7,
                    issuer,
                    creditor: a,
                    debitor: b,
                    memo: memo(),
                },
            ),
            (
                3,
                NftUi::Accepted {
                    nft: 7,
                    issuer,
                    creditor: a,
                    debitor: b,
                    memo: memo(),
                },
            ),
            (
                4,
                NftUi::TakenBack {
                    nft: 7,
                    issuer,
                    creditor: a,
                    debitor: b,
                    memo: memo(),
                },
            ),
            (
                5,
                NftUi::AutoDebitSet {
                    account: a,
                    issuer,
                    autodebit: true,
                },
            ),
        ]
    }

    /// Each event is read back from its own bytes under its own number,
    /// and under no other event's number as itself.
    #[test]
    fn an_event_is_read_back_from_its_bytes() {
        for (bit, event) in all() {
            let data = event.clone().into_data();
            assert!(
                data.len() <= MAX_MOVE_DATA,
                "{event:?}: {} bytes",
                data.len()
            );
            assert_eq!(NftUi::decode(1u64 << bit, &data), Some(event.clone()));
            for other in 0..=5u64 {
                if other != bit {
                    assert_ne!(NftUi::decode(1u64 << other, &data), Some(event.clone()));
                }
            }
        }
        // A number past the last is nobody's.
        let (_, minted) = all().remove(0);
        assert_eq!(NftUi::decode(1u64 << 6, &minted.into_data()), None);
    }

    /// The largest event is exactly as large as its declared bound says.
    #[test]
    fn the_largest_event_is_as_declared() {
        let largest = all()
            .into_iter()
            .map(|(_, event)| event.into_data().len())
            .max()
            .unwrap();
        assert_eq!(largest, MAX_MOVE_DATA);
    }

    /// A memo longer than its bound is not packed as an event.
    #[test]
    fn a_memo_over_its_bound_is_not_an_event() {
        let (issuer, a, b) = (account("issuer"), account("alice"), account("bob"));
        let long = NftUi::Offered {
            nft: 7,
            issuer,
            creditor: a,
            debitor: b,
            memo: BoundedString("m".repeat(MAX_MEMO_BYTES + 1)),
        };
        let packed = std::panic::catch_unwind(|| long.into_data());
        let refused = match packed {
            Err(_) => true,
            Ok(data) => NftUi::decode(1u64 << 2, &data).is_none(),
        };
        assert!(refused, "a memo of 81 bytes went through as an event");
    }
}
