//! The plugin's live schema (`nft_client_api::live`), answered from the
//! plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: what it needs and is not held
//! yet it NOTES ([`Root::selected`]) and answers empty for the moment;
//! whoever runs the query then has it read and runs the query once more.
//! Who is asking was decided before the query ran: a live query is opened
//! for this app's own view and nobody else.
//!
//! THE PICTURE HOLDS NUMBERS; AN ANSWER SAYS NAMES. What is the user's is
//! told by the user's number, and every account of an answer is written by
//! its name (`names::written`). A name the host has not given yet is noted
//! there too: whoever runs the query words it inside `names::worded_now`,
//! which asks the host for all of them together and runs the query again.

use crate::api::live::{self, Held, Mine, Offer};
use crate::names;
use crate::picture;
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
    /// and by it, and the issuers whose NFTs it accepts at once. Only the
    /// nft app's own view may select it (nobody else is answered a live
    /// query by this plugin); it fails with `not-signed-in` if nobody is
    /// signed in.
    fn mine(&self) -> Result<Mine, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.selected.set(true);
        let me = names::me();
        let Some(shown) = picture::shown(me) else {
            // (Not read yet: noted, and read before the next run.)
            return Ok(Mine {
                account: self.user.clone(),
                ..Mine::default()
            });
        };
        self.pending.set(shown.pending);
        let held = &shown.held;
        let offer = |(nft, offer): (&u32, &picture::Offer)| Offer {
            id: *nft,
            issuer: names::written(offer.issuer),
            from: names::written(offer.creditor),
            to: names::written(offer.debitor),
        };
        Ok(Mine {
            // (What the user signed in as.)
            account: self.user.clone(),
            owned: held
                .owned
                .iter()
                .map(|(nft, issuer)| Held {
                    id: *nft,
                    issuer: names::written(*issuer),
                    offered_to: held
                        .offers
                        .get(nft)
                        .filter(|offer| offer.creditor == me)
                        .map(|offer| names::written(offer.debitor))
                        .unwrap_or_default(),
                })
                .collect(),
            incoming: held
                .offers
                .iter()
                .filter(|(_, offer)| offer.debitor == me)
                .map(offer)
                .collect(),
            outgoing: held
                .offers
                .iter()
                .filter(|(_, offer)| offer.creditor == me)
                .map(offer)
                .collect(),
            // (In the order of the accounts' numbers, as the service lists them.)
            auto_accept: held
                .auto_accept
                .iter()
                .map(|issuer| names::written(*issuer))
                .collect(),
            more: held.more,
        })
    }
}
