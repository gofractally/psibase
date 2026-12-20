//! The plugin's live schema (`nft_client_api::live`), answered from the
//! plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: what it needs and is not held
//! yet it NOTES ([`Root::selected`]) and answers empty for the moment;
//! whoever runs the query then has it read and runs the query once more.
//! Who is asking was decided before the query ran: a live query is opened
//! for this app's own view and nobody else.

use crate::api::live::{self, Held, Mine, Offer};
use crate::picture;
use psibase_client_plugin::names::AccountNumber;
use psibase_client_plugin::rt;
use std::cell::Cell;

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// Whether this run selected what the account has.
    pub selected: Cell<bool>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            selected: Cell::new(false),
            pending: Cell::new(false),
        }
    }
}

// THE `///` LINES OF THE RESOLVER BELOW ARE PUBLISHED: they are its field's
// description for whoever reads this plugin's query schema (what it is,
// who may select it, when it fails). Notes on how it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The signed-in account's NFTs: what it owns, what is on offer to it
    /// and by it, and its setting. Only the nft app's own view may select
    /// it (nobody else is answered a live query by this plugin); it fails
    /// with `not-signed-in` if nobody is signed in.
    fn mine(&self) -> Result<Mine, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.selected.set(true);
        let me = rt::user_number().value;
        let Some(shown) = picture::shown(me) else {
            // (Not read yet: noted, and read before the next run.)
            return Ok(Mine {
                account: self.user.clone(),
                ..Mine::default()
            });
        };
        self.pending.set(shown.pending);
        // (The user is called what they signed in as; anybody else by the
        // text of their number, as the service's own queries say them.)
        let name = |account: u64| match account {
            0 => String::new(),
            account if account == me => self.user.clone(),
            account => AccountNumber::new(account).text(),
        };
        let issuer = |nft: &u32| name(shown.issuers.get(nft).copied().unwrap_or(0));
        let held = &shown.held;
        let offer = |(nft, (creditor, debitor)): (&u32, &(u64, u64))| Offer {
            id: *nft,
            issuer: issuer(nft),
            from: name(*creditor),
            to: name(*debitor),
        };
        Ok(Mine {
            account: self.user.clone(),
            owned: held
                .owned
                .iter()
                .map(|nft| Held {
                    id: *nft,
                    issuer: issuer(nft),
                    offered_to: held
                        .offers
                        .get(nft)
                        .filter(|offer| offer.0 == me)
                        .map(|offer| name(offer.1))
                        .unwrap_or_default(),
                })
                .collect(),
            incoming: held
                .offers
                .iter()
                .filter(|(_, offer)| offer.1 == me)
                .map(offer)
                .collect(),
            outgoing: held
                .offers
                .iter()
                .filter(|(_, offer)| offer.0 == me)
                .map(offer)
                .collect(),
            auto_accept: held.auto_accept,
            more: held.more,
        })
    }
}
