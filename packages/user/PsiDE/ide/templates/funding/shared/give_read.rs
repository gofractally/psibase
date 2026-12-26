//! Resolve only the fields selected in PQL. A receipts request never walks campaigns.
use crate::{Campaign, Receipt};
use std::rc::Rc;

pub trait Read {
    fn precision(&self) -> u8;
    fn campaigns(&self, before: u32, mine: bool, id: u32) -> Vec<Campaign>;
    fn receipts(&self, before: u32, mine: bool) -> Vec<Receipt>;
    fn story(&self, id: u32) -> Option<String>;
}

pub struct Query(pub Rc<dyn Read>);
pub struct Desk {
    read: Rc<dyn Read>,
    before: u32,
    mine: bool,
    id: u32,
}

#[psio::graphql_object]
impl Query {
    /// Newest first. Use the last ID as the exclusive cursor. Zero starts at the newest.
    /// Mine uses the authenticated owner or donor. ID requests a single campaign.
    fn desk(&self, before: Option<u32>, mine: Option<bool>, id: Option<u32>) -> Desk {
        Desk {
            read: self.0.clone(),
            before: before.unwrap_or(0),
            mine: mine.unwrap_or(false),
            id: id.unwrap_or(0),
        }
    }
    /// Immutable public story. Fetch once when opening a campaign.
    fn story(&self, id: u32) -> Option<String> {
        self.0.story(id)
    }
}
#[psio::graphql_object]
impl Desk {
    fn precision(&self) -> u8 {
        self.read.precision()
    }
    /// Up to 64 summaries without story bodies.
    fn campaigns(&self) -> Vec<Campaign> {
        self.read.campaigns(self.before, self.mine, self.id)
    }
    /// Up to 64 receipts, newest first.
    fn receipts(&self) -> Vec<Receipt> {
        self.read.receipts(self.before, self.mine)
    }
}
