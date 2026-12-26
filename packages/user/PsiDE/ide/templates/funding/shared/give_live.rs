use psio::GraphqlObject;

/// Public campaign with a human-readable account name.
#[derive(Clone, Default, GraphqlObject)]
pub struct Campaign {
    pub id: u32,
    pub owner: String,
    pub title: String,
    pub goal: u64,
    pub raised: u64,
    pub closed: bool,
}

#[derive(Clone, Default, GraphqlObject)]
pub struct Receipt {
    pub id: u32,
    pub campaign: u32,
    pub donor: String,
    pub amount: u64,
}

use std::{cell::Cell, rc::Rc};

/// Capture the selection through the schema's own resolvers. Never parse query text.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Filter {
    pub before: u32,
    pub mine: bool,
    pub id: u32,
}

#[derive(Clone, Default)]
pub struct Selection {
    pub filter: Cell<Option<Filter>>,
    pub campaigns: Cell<bool>,
    pub receipts: Cell<bool>,
    pub story: Cell<Option<u32>>,
    pub conflict: Cell<bool>,
}

#[derive(Clone, Default)]
pub struct Desk {
    pub user: String,
    pub precision: u8,
    pub campaigns: Vec<Campaign>,
    pub receipts: Vec<Receipt>,
    pub selection: Rc<Selection>,
}
#[psio::graphql_object]
impl Desk {
    fn user(&self) -> String {
        self.user.clone()
    }
    fn precision(&self) -> u8 {
        self.precision
    }
    fn campaigns(&self) -> Vec<Campaign> {
        self.selection.campaigns.set(true);
        self.campaigns.clone()
    }
    fn receipts(&self) -> Vec<Receipt> {
        self.selection.receipts.set(true);
        self.receipts.clone()
    }
}

#[derive(Default)]
pub struct Root(pub Desk, pub Option<String>);
#[psio::graphql_object(name = "Query")]
impl Root {
    /// A single live window. Use separate subscriptions for independent cursors.
    fn desk(&self, before: Option<u32>, mine: Option<bool>, id: Option<u32>) -> Desk {
        let filter = Filter {
            before: before.unwrap_or(0),
            mine: mine.unwrap_or(false),
            id: id.unwrap_or(0),
        };
        let selection = &self.0.selection;
        if selection
            .filter
            .replace(Some(filter))
            .is_some_and(|old| old != filter)
        {
            selection.conflict.set(true);
        }
        self.0.clone()
    }
    /// Immutable public text. Subscribe separately so changing amounts never resend it.
    fn story(&self, id: u32) -> Option<String> {
        let selection = &self.0.selection;
        if selection
            .story
            .replace(Some(id))
            .is_some_and(|old| old != id)
        {
            selection.conflict.set(true);
        }
        self.1.clone()
    }
}
