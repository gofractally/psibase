//! THE PICTURE, AND A COMPILED QUERY (pql) ANSWERED FROM IT.
//!
//! The picture is what this plugin holds in its own memory of the name
//! market's state: the token names are sold for, the lengths on sale with
//! their prices, and the names it has come to know are taken. All of it is
//! public, so it is the same for every account. It is read once (the
//! subscription's answer) and kept current by the service's UI events
//! ([`Held::apply`]).
//!
//! A query is answered here by THE SAME DISPATCHER the query service
//! answers it with (`psio::graphql::service::answer`: compiled pql in, the
//! PSSZ of exactly what it selects out), over a root of this plugin's own
//! whose resolvers read the picture where the service's read its tables.
//!
//! THE CONTRACT IS THE SCHEMA. The root below has the fields of the query
//! service's root (`packages/user/NameMarket/query-service`), with the same
//! names, arguments and types in the same places: a compiled query names a
//! field by its place and carries a signature of the definitions it was
//! compiled for, which the dispatcher checks against these. No crate is
//! shared with the query service for it; that the two answer alike is
//! proven by the chain test (`service/src/picture_tests.rs`).
//!
//! WHAT IS HELD, field by field:
//!
//! - `saleToken`, `salePrecision`, `lengths` and every member of a length:
//!   always, once the subscription was answered.
//! - of `quote(name)`: `name`, `valid` and `tokenId` always. Every other
//!   member follows from whether an account has the name (`taken`), which
//!   is THE ACCOUNTS SERVICE'S FACT and has no event of this service's
//!   except for a name the signed-in account bought here. So it is held
//!   for a name that cannot be an account's (never taken) and for a name
//!   known to be taken (an account is never unregistered); for any other
//!   name the resolver says so ([`client_picture::miss`]) and the WHOLE
//!   query goes to the query service.
//!
//! A price also falls when a day passes without enough sales, with no
//! transaction and so no event: see the query service's head. Nothing here
//! can know of that.

use name_market::ui::NameMarketUi;
use psibase::services::accounts::{is_free_account_name, RESERVED_PREFIX};
use psibase::services::token_types::{Decimal, Precision};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The most names known to be taken that are kept (16 bytes each: 4 KiB).
/// One more is simply not kept: asking about it costs a read.
pub const MAX_TAKEN: usize = 256;

/// A length on sale, as held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnSale {
    /// The price of the moment, in the sale token's smallest unit.
    pub price: u64,
    /// The price's record in `diff-adjust`.
    pub nft_id: u32,
}

/// What is held. `None` from a read: not held, which is a miss (never
/// "there is none").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// The token names are sold for; 0: the market has named none.
    pub token: u32,
    /// Its decimal places.
    pub precision: u8,
    pub lengths: BTreeMap<u8, OnSale>,
    /// Names known to be an account's, each as its packed spelling.
    taken: BTreeSet<u128>,
}

impl Held {
    /// One event of the service, applied: it only replaces, adds and
    /// removes. An event about a length that is not held changes nothing.
    pub fn apply(&mut self, event: NameMarketUi) {
        match event {
            NameMarketUi::SaleToken {
                token_id,
                precision,
            } => {
                self.token = token_id;
                self.precision = precision;
            }
            NameMarketUi::Listed {
                length,
                price,
                nft_id,
            } => {
                self.lengths.insert(length, OnSale { price, nft_id });
            }
            NameMarketUi::Delisted { length } => {
                self.lengths.remove(&length);
            }
            NameMarketUi::Price { length, price } => {
                if let Some(row) = self.lengths.get_mut(&length) {
                    row.price = price;
                }
            }
            NameMarketUi::Registered { spelling } => self.know_taken(spelling),
        }
    }

    /// `name` is an account's: it stays one.
    pub fn taken(&mut self, name: &str) {
        if psibase::is_account_name(name) {
            self.know_taken(psibase::pack_account_name(name));
        }
    }

    fn know_taken(&mut self, spelling: u128) {
        if spelling != 0 && self.taken.len() < MAX_TAKEN {
            self.taken.insert(spelling);
        }
    }

    /// Whether an account has `name`, if that is held.
    fn is_taken(&self, name: &str) -> Option<bool> {
        if !psibase::is_account_name(name) {
            return Some(false);
        }
        self.taken
            .contains(&psibase::pack_account_name(name))
            .then_some(true)
    }

    fn decimal(&self, units: u64) -> String {
        // (A token's decimal places are a precision; the service read it
        // from the token itself.)
        match Precision::new(self.precision) {
            Ok(precision) => Decimal::new(units.into(), precision).to_string(),
            Err(_) => units.to_string(),
        }
    }
}

thread_local! {
    /// What the run reads.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

fn held<R>(read: impl FnOnce(&Held) -> R) -> Option<R> {
    HELD.with(|held| held.borrow().as_ref().map(read))
}

/// A length of name on sale: the query service's `Length`.
#[derive(psio::GraphqlObject)]
pub struct Length {
    pub length: u8,
    pub price: String,
    pub price_units: u64,
    pub price_nft_id: u32,
}

/// What the market says of one name: the query service's `NameQuote`.
pub struct NameQuote {
    name: String,
}

/// What follows from whether the name is taken.
struct Said {
    taken: bool,
    free: bool,
    for_sale: bool,
    /// In the sale token's smallest unit; 0 unless for sale.
    price: u64,
}

impl NameQuote {
    /// As the service's `quote_of`, from what is held; a miss where
    /// whether the name is taken is not held.
    fn said(&self) -> Said {
        let name = self.name.as_str();
        let read = held(|held| {
            let taken = held.is_taken(name)?;
            let sold = name_market::not_sold(name).is_none() && !taken && held.token != 0;
            let length = sold
                .then(|| held.lengths.get(&(name.len() as u8)))
                .flatten();
            Some(Said {
                taken,
                free: is_free_account_name(name) && !taken,
                for_sale: length.is_some(),
                price: length.map_or(0, |length| length.price),
            })
        })
        .flatten();
        read.unwrap_or_else(|| {
            client_picture::miss();
            Said {
                taken: false,
                free: false,
                for_sale: false,
                price: 0,
            }
        })
    }
}

// The fields of a quote, in the query service's order.
#[psio::graphql_object]
impl NameQuote {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn valid(&self) -> bool {
        psibase::is_account_name(&self.name)
    }
    fn free(&self) -> bool {
        self.said().free
    }
    fn taken(&self) -> bool {
        self.said().taken
    }
    fn for_sale(&self) -> bool {
        self.said().for_sale
    }
    fn problem(&self) -> String {
        let said = self.said();
        let words = if said.taken {
            "That name is taken."
        } else if said.free || said.for_sale {
            ""
        } else if !psibase::is_account_name(&self.name) {
            "That is not a valid account name."
        } else if self.name.starts_with(RESERVED_PREFIX) {
            "Names beginning with x- are reserved."
        } else {
            "Free names have at least 4 characters and a digit. Names like this one are sold, and none of this length are on sale now."
        };
        words.to_string()
    }
    fn price(&self) -> String {
        let said = self.said();
        if said.for_sale {
            held(|held| held.decimal(said.price)).unwrap_or_default()
        } else {
            String::new()
        }
    }
    fn price_units(&self) -> u64 {
        self.said().price
    }
    fn token_id(&self) -> u32 {
        held(|held| held.token).unwrap_or_else(|| {
            client_picture::miss();
            0
        })
    }
}

/// The root. Its fields read what the run holds ([`Held`]).
pub struct Query;

// The fields, in the query service's order: a query names a field by its
// place.
#[psio::graphql_object]
impl Query {
    fn quote(&self, name: String) -> NameQuote {
        NameQuote { name }
    }

    fn lengths(&self) -> Vec<Length> {
        held(|held| {
            held.lengths
                .iter()
                .map(|(length, row)| Length {
                    length: *length,
                    price: held.decimal(row.price),
                    price_units: row.price,
                    price_nft_id: row.nft_id,
                })
                .collect()
        })
        .unwrap_or_else(|| {
            client_picture::miss();
            Vec::new()
        })
    }

    fn sale_token(&self) -> u32 {
        held(|held| held.token).unwrap_or_else(|| {
            client_picture::miss();
            0
        })
    }

    fn sale_precision(&self) -> u8 {
        held(|held| held.precision).unwrap_or_else(|| {
            client_picture::miss();
            0
        })
    }
}

/// The answer to a compiled query (`body`: a pql request, as it would be
/// posted to the service's `/pql`) from what `data` holds, which is as of
/// `block`: the bytes the service would answer; `None`: `data` does not
/// hold all the query selects. (Through `client_picture`: the dispatcher,
/// the miss, and, where the host asked for it, the word to the host of
/// what was answered.)
pub fn answer(data: &Held, body: &[u8], block: u32) -> Option<Vec<u8>> {
    HELD.with(|held| *held.borrow_mut() = Some(data.clone()));
    let out = client_picture::answer_from_picture(&Query, body, block);
    HELD.with(|held| *held.borrow_mut() = None);
    out
}
