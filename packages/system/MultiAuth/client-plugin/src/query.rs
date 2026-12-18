//! The plugin's live schema (`auth_multi_client_api::live`), answered
//! from the plugin's picture and from nothing else: a resolver never
//! waits and asks nobody. (Whoever runs the query has the picture read
//! first: `evaluate` in the crate's root.)

use crate::api::live::{self, Group, Offer};
use crate::picture;
use std::cell::Cell;

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            pending: Cell::new(false),
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The shared accounts the signed-in person is a member of, by name:
    /// each with its members, how many approvals it needs and its open
    /// proposals with who approved. It fails with `not-signed-in` if
    /// nobody is signed in.
    fn shared(&self) -> Result<Vec<Group>, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        let (groups, pending) = picture::groups(&self.user);
        if pending {
            self.pending.set(true);
        }
        Ok(groups)
    }

    /// The membership of shared accounts offered to the signed-in person
    /// and not accepted yet, by the account's name: who offered, the
    /// members that have accepted and the approvals it needs. The person
    /// is a member of none of them. It fails with `not-signed-in` if
    /// nobody is signed in.
    fn offers(&self) -> Result<Vec<Offer>, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        let (offers, pending) = picture::offers(&self.user);
        if pending {
            self.pending.set(true);
        }
        Ok(offers)
    }

    /// The names of the shared accounts the signed-in person is making
    /// here that the chain has not yet said. Empty if nobody is signed in.
    fn creating(&self) -> Vec<String> {
        let names = picture::creating(&self.user);
        if !names.is_empty() {
            self.pending.set(true);
        }
        names
    }

    /// Whether changes made elsewhere arrive by themselves. False: the
    /// answer is as of when it was read, and is read again only when a
    /// query is opened.
    fn followed(&self) -> bool {
        picture::followed()
    }
}
