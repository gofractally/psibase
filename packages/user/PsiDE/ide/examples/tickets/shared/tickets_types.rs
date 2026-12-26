//! Public read contract, UI event values and the admission protocol.
//! These are views of the ledger. The service alone owns stored row layouts.
use psibase::AccountNumber;

#[path = "tickets_read.rs"]
pub mod query;

/// Service account that issues tickets and enforces their admission rules.
pub const TICKETS: AccountNumber = AccountNumber::new(psibase::account_raw!("tickets"));
/// Only claims assigned to this verifier can authorize admission.
pub const VERIFY_TKT: AccountNumber = AccountNumber::new(psibase::account_raw!("verify-tkt"));
pub const MAX_TITLE: usize = 120;
pub const MAX_VENUE: usize = 240;
pub const MAX_ZONE: usize = 64;
pub const MAX_BROCHURE: usize = 7168;
pub const MAX_PRICES: usize = 8;
pub const LIFE: u32 = 60;
pub const CLOCK_MARGIN: u32 = 5;

// At most 64 fixed bytes plus the event DTO's bound, including eight quotes.
pub const MAX_UI_DATA: usize = 64 + 640;
const _: () = assert!(MAX_UI_DATA <= 2048);
const _: () = assert!(MAX_TITLE + MAX_VENUE + MAX_ZONE + MAX_PRICES * 12 + 16 <= 640);

/// One purchase option. The quantity is in this token's smallest units.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Price {
    /// Token service ID.
    pub token: u32,
    /// Whole number of base units.
    pub amount: u64,
}

/// Public event facts and the complete set of interchangeable offers.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 640)]
pub struct Event {
    /// Stable event number.
    pub id: u64,
    /// Account responsible for the event, its proceeds and its ushers.
    pub organizer: AccountNumber,
    /// Event name.
    pub title: String,
    /// Venue and address.
    pub venue: String,
    /// Display time zone. Times in the protocol are UTC.
    pub zone: String,
    /// Entry begins at this Unix second.
    pub starts: u32,
    /// Entry and sales close at this Unix second.
    pub ends: u32,
    /// Sales open at this Unix second.
    pub sale: u32,
    /// Maximum number of primary issues across all prices.
    pub capacity: u32,
    /// Number issued, independent of transfers, use and destruction.
    pub issued: u32,
    /// Version of the terms and matching immutable brochure.
    pub revision: u64,
    /// A buyer chooses exactly one.
    pub prices: Vec<Price>,
}

/// Owner's view of an issued ticket, also available to its intended recipient.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 128)]
pub struct Ticket {
    /// NFT number.
    pub id: u32,
    /// Event number.
    pub event: u64,
    /// Issue number within the event.
    pub serial: u32,
    /// Current NFT owner.
    pub owner: AccountNumber,
    /// Exact outstanding NFT recipient if any.
    pub offered: Option<AccountNumber>,
    /// Admission revision. Monotone across transfers, withdrawals and device changes.
    pub revision: u64,
    /// SHA-256 of the canonical compressed admission key, empty until prepared.
    pub key: Vec<u8>,
    /// Digest of the current ticket identity and binding, empty when unbound.
    pub context: Vec<u8>,
    /// Unix time of admission, zero before use.
    pub used: u32,
}

/// One public secondary sale of an individual NFT.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 128)]
pub struct Listing {
    /// NFT number.
    pub id: u32,
    /// Event number.
    pub event: u64,
    /// Seller and recipient of the sale proceeds.
    pub seller: AccountNumber,
    /// Version that must match the buyer's quote.
    pub revision: u64,
    /// A buyer chooses one price.
    pub prices: Vec<Price>,
}

/// One organizer appointment, visible only to its two parties.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Usher {
    /// Event number.
    pub event: u64,
    /// Account authorized to check in guests.
    pub account: AccountNumber,
}

/// Organizer's count of admissions.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Stats {
    /// Event number.
    pub event: u64,
    /// Tickets already admitted.
    pub admitted: u32,
}

/// Information an assigned usher needs to reconstruct a statement.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Scan {
    /// Event number.
    pub event: u64,
    /// NFT number.
    pub id: u32,
    /// Current admission revision.
    pub revision: u64,
    /// Current public key digest, empty when unbound.
    pub key: Vec<u8>,
    /// Current ticket digest without the holder identity.
    pub context: Vec<u8>,
    /// Unix time of admission, zero before use.
    pub used: u32,
    /// Prepared, unspent and unencumbered. Time is checked in the action.
    pub eligible: bool,
}

/// Private confirmation of the winning scanner and transaction block.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Receipt {
    /// Event number.
    pub event: u64,
    /// NFT number.
    pub id: u32,
    /// Account that admitted the ticket.
    pub usher: AccountNumber,
    /// Scanner-generated attempt identifier.
    pub scan: u64,
    /// Unix time of admission.
    pub used: u32,
    /// Chain block containing the winning check-in.
    pub block: u32,
}

/// Bounded initial selections for the public and signed-in views.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Desk {
    /// Published events.
    pub events: Vec<Event>,
    /// Tickets held by or offered to the viewer.
    pub tickets: Vec<Ticket>,
    /// Public secondary offers.
    pub listings: Vec<Listing>,
    /// Events where the viewer is an usher. Organizers query roster for their teams.
    pub ushers: Vec<Usher>,
    /// Admission totals visible to the organizer.
    pub stats: Vec<Stats>,
}

#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketsUi {
    /// Complete sale terms at publication.
    #[bit(0)]
    Event { event: crate::Event },
    /// Current holding or offer for its parties.
    #[bit(1)]
    Ticket { ticket: crate::Ticket },
    /// The old owner or a former recipient no longer sees this ticket.
    #[bit(2)]
    Lost { id: u32 },
    /// Current public resale terms.
    #[bit(3)]
    Listing { listing: crate::Listing },
    /// A public listing was withdrawn, fulfilled or invalidated.
    #[bit(4)]
    Unlisted { id: u32 },
    /// Roster change visible to the organizer and this usher.
    #[bit(5)]
    Assigned { usher: Usher, active: bool },
    /// Organizer's new admission count.
    #[bit(6)]
    Stats { stats: crate::Stats },
    /// The winning usher's receipt.
    #[bit(7)]
    Admitted { receipt: Receipt },
    /// Opaque invalidation for a previously read gate context. Access is checked on read.
    #[bit(8)]
    Changed { id: u32 },
    /// New absolute issuance count for an existing event and terms revision.
    #[bit(9)]
    Issued {
        event: u64,
        revision: u64,
        issued: u32,
    },
}

/// Context is a SHA-256 digest of fixed-width PSSZ fields in this exact order.
pub fn context(
    chain: [u8; 32],
    event: u64,
    id: u32,
    holder: AccountNumber,
    revision: u64,
    key: [u8; 32],
) -> [u8; 32] {
    let mut data = [0; 100];
    data[..32].copy_from_slice(&chain);
    data[32..40].copy_from_slice(&TICKETS.value.to_le_bytes());
    data[40..48].copy_from_slice(&event.to_le_bytes());
    data[48..52].copy_from_slice(&id.to_le_bytes());
    data[52..60].copy_from_slice(&holder.value.to_le_bytes());
    data[60..68].copy_from_slice(&revision.to_le_bytes());
    data[68..].copy_from_slice(&key);
    psibase::sha256(&data)
}

/// The v1 holder signs the raw 52-byte message with P-256/SHA-256. The
/// scanner and verifier use this digest directly, without another hash.
pub fn statement(context: [u8; 32], issued: u32) -> [u8; 32] {
    let mut data = [0; 52];
    data[..16].copy_from_slice(b"tickets/admit/v1");
    data[16..48].copy_from_slice(&context);
    data[48..].copy_from_slice(&issued.to_le_bytes());
    psibase::sha256(&data)
}

/// Five seconds of clock tolerance, then a strict 60-second cutoff.
pub fn fresh(now: u32, issued: u32) -> bool {
    u64::from(now) + u64::from(CLOCK_MARGIN) >= u64::from(issued)
        && u64::from(now) < u64::from(issued) + u64::from(LIFE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::UiEvents;

    #[test]
    fn browser_bytes_and_expiry_boundaries() {
        let t = 1_800_000_059_u32;
        let chain = [0x11; 32];
        let holder = AccountNumber::new(123);
        let key = [0x33; 32];
        let bytes = [
            &chain[..],
            &TICKETS.value.to_le_bytes(),
            &1u64.to_le_bytes(),
            &7u32.to_le_bytes(),
            &123u64.to_le_bytes(),
            &2u64.to_le_bytes(),
            &key,
        ]
        .concat();
        let ctx = context(chain, 1, 7, holder, 2, key);
        assert_eq!(ctx, psibase::sha256(&bytes));
        assert_ne!(ctx, context(chain, 1, 7, holder, 3, key));
        assert_ne!(ctx, context([0; 32], 1, 7, holder, 2, key));
        assert_ne!(ctx, context(chain, 2, 7, holder, 2, key));
        assert_ne!(ctx, context(chain, 1, 7, holder, 2, [0; 32]));
        let message = [&b"tickets/admit/v1"[..], &ctx, &t.to_le_bytes()].concat();
        assert_eq!(message.len(), 52);
        assert_eq!(statement(ctx, t), psibase::sha256(&message));
        assert!(!fresh(t - 6, t));
        assert!(fresh(t - 5, t));
        assert!(fresh(t + 59, t));
        assert!(!fresh(t + 60, t));
        assert!(fresh(u32::MAX, u32::MAX));
        assert!(!fresh(0, u32::MAX));
    }

    #[test]
    fn issuance_is_a_fixed_size_record_in_both_ledgers() {
        let event = 0x0102_0304_0506_0708u64;
        let revision = 0x1020_3040_5060_7080u64;
        let issued = 0x0102_0304u32;
        let update = TicketsUi::Issued {
            event,
            revision,
            issued,
        };
        let bytes = update.clone().into_data();
        assert_eq!(update.ui_event_bit(), 9);
        assert_eq!(bytes.len(), 21);
        assert_eq!(bytes, psio::to_pssz(&(event, revision, issued)));
        assert_eq!(TicketsUi::decode(1 << 9, &bytes), Some(update));
        assert!(TicketsUi::decode(1 << 9, &bytes[..20]).is_none());
    }

    #[test]
    fn largest_published_event_fits() {
        let event = Event {
            title: "t".repeat(MAX_TITLE),
            venue: "v".repeat(MAX_VENUE),
            zone: "z".repeat(MAX_ZONE),
            prices: vec![
                Price {
                    token: 1,
                    amount: u64::MAX
                };
                MAX_PRICES
            ],
            ..Default::default()
        };
        let msg = TicketsUi::Event { event };
        let bytes = msg.into_data();
        assert!(bytes.len() <= MAX_UI_DATA);
        println!("largest event {} bytes", bytes.len());
    }
}
