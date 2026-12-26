//! Tickets' own views only. All fields are from the authorized service
//! snapshot and its events except names (host), token labels and precision
//! (Wallet), and the account currently signed in (broker).
use psio::GraphqlObject;
/// Exact quote enriched with Wallet's denomination.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Quote {
    /// Token protocol ID.
    pub token: u32,
    /// Number of the smallest units to pay.
    pub amount: u64,
    /// Token name from Wallet.
    pub label: String,
    /// Token decimal places from Wallet.
    pub precision: u8,
}
/// Published event information and inventory.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Event {
    /// Event ID.
    pub id: u64,
    /// Publishing account's spelling.
    pub organizer: String,
    /// Public title.
    pub title: String,
    /// Public venue and address.
    pub venue: String,
    /// Zone selected for display.
    pub zone: String,
    /// Entry opens, in Unix seconds.
    pub starts: u32,
    /// Entry closes, in Unix seconds.
    pub ends: u32,
    /// First sale, in Unix seconds.
    pub sale: u32,
    /// Maximum number of tickets.
    pub capacity: u32,
    /// Number of original issues including used stubs.
    pub issued: u32,
    /// Version of the offer.
    pub revision: u64,
    /// Each quote is a complete alternative payment.
    pub prices: Vec<Quote>,
}
/// A ticket owned by or offered to this account.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Ticket {
    /// NFT ID.
    pub id: u32,
    /// Event ID.
    pub event: u64,
    /// Number printed on this ticket.
    pub serial: u32,
    /// Current owner.
    pub owner: String,
    /// Account offered this ticket, empty if none.
    pub offered: String,
    /// Admission revision.
    pub revision: u64,
    /// SHA-256 commitment to the device's public key, or empty.
    pub key: Vec<u8>,
    /// Digest for this admission revision, or empty.
    pub context: Vec<u8>,
    /// Unix seconds of the winning admission, zero if unused.
    pub used: u32,
}
/// A public resale.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Listing {
    /// NFT ID.
    pub id: u32,
    /// Event ID.
    pub event: u64,
    /// Current seller.
    pub seller: String,
    /// Offer version.
    pub revision: u64,
    /// Each quote is an alternative payment.
    pub prices: Vec<Quote>,
}
/// Appointment visible to its organizer and usher.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Usher {
    /// Stable numeric account value for pagination.
    pub number: u64,
    /// Event ID.
    pub event: u64,
    /// Appointed account.
    pub account: String,
}
/// Organizer's admission totals.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Stats {
    /// Event ID.
    pub event: u64,
    /// Number of successful check-ins.
    pub admitted: u32,
}
/// The token's current name and decimal places from Wallet.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Token {
    /// Token ID.
    pub id: u32,
    /// Wallet label.
    pub label: String,
    /// Number of decimal places.
    pub precision: u8,
}
/// One page of the event desk. All private rows belong to the signed-in reader.
#[derive(Clone, Debug, Default, GraphqlObject)]
pub struct Desk {
    /// Account currently signed in, empty when signed out.
    pub me: String,
    /// Public event offers.
    pub events: Vec<Event>,
    /// My tickets and incoming gifts.
    pub tickets: Vec<Ticket>,
    /// Public resale offers.
    pub listings: Vec<Listing>,
    /// Events where I am an usher. Organizers use roster to see all ushers for an event.
    pub ushers: Vec<Usher>,
    /// My admission totals as an organizer.
    pub stats: Vec<Stats>,
}

pub trait Picture {
    fn roster(&self, event: u64, after: u64) -> Vec<Usher>;
    fn desk(&self, after: u64, first: u32) -> Desk;
    fn brochure(&self, id: u64, revision: u64) -> Option<String>;
    fn token(&self, id: u32) -> Option<Token>;
}

pub struct Root(pub Box<dyn Picture>);

#[psio::graphql_object(name = "Query")]
impl Root {
    /// Events and tickets, with up to 64 entries of each kind in key order.
    fn desk(&self, after: Option<u64>, first: Option<u32>) -> Desk {
        self.0.desk(after.unwrap_or(0), first.unwrap_or(64).min(64))
    }
    /// The organizer's published Markdown for one event revision.
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        self.0.brochure(id, revision)
    }
    /// Markdown for up to 32 events, missing entries remain null.
    fn brochures(&self, ids: Vec<u64>, revision: u64) -> Result<Vec<Option<String>>, String> {
        if ids.len() > 32 {
            return Err("Select at most 32 events".into());
        }
        Ok(ids
            .into_iter()
            .map(|id| self.0.brochure(id, revision))
            .collect())
    }
    /// Wallet information for a token.
    fn token(&self, id: u32) -> Option<Token> {
        self.0.token(id)
    }
    /// Wallet information for up to 32 token IDs in order, including missing entries.
    fn tokens(&self, ids: Vec<u32>) -> Result<Vec<Option<Token>>, String> {
        if ids.len() > 32 {
            return Err("Select at most 32 tokens".into());
        }
        Ok(ids.into_iter().map(|id| self.0.token(id)).collect())
    }

    /// The organizer's appointments for one event in account-number order.
    fn roster(&self, event: u64, after: Option<u64>) -> Vec<Usher> {
        self.0.roster(event, after.unwrap_or(0))
    }
}
