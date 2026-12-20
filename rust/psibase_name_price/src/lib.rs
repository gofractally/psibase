//! WHAT AN ACCOUNT NAME COSTS. Whole-number arithmetic only, with no
//! access to a chain: a service that sells names and a page that quotes
//! them get the same price to the last unit.
//!
//! THE RULE IN SHORT (the owner's, 2026-12-19).
//!
//! - NAMES ARE SOLD BY LENGTH. Every length is its own sale that never
//!   ends, with its own pace ([`Length`]); names of the rule's shared
//!   length and of more letters are one sale ([`Rule::shared_from`]).
//! - A LENGTH'S PRICE FALLS while its names sell slower than its pace and
//!   rises when they sell faster ([`settle`], [`sell`]). It changes at
//!   most once a step (ten minutes) or once a batch of names is sold, and
//!   one batch ahead of the pace multiplies it by the jump (1.2). It
//!   never falls below the lowest price. Nothing ties one length's price
//!   to another's.
//! - A NAME'S OWN LETTERS ADD 0 TO 100% to its length's price ([`adds`],
//!   [`priced`]). The measure is the bits the account-name coder's model
//!   takes for the name, for each letter ([`bits`]): a likely name takes
//!   few, a name of rare letters many. Between the most and the fewest
//!   among the names that share the price that is the name's likeliness,
//!   0 to 1 ([`likeliness`]); it is raised to the power 3, so only a very
//!   likely name adds much. In the shared length a longer name's letters
//!   count for less ([`shortness`]). A single letter adds nothing: each
//!   is one of 36, all alike.
//!
//! Amounts are in the smallest unit of the token names are paid in;
//! times are in seconds. A fraction is a whole number times 2^32 ("Q32").

mod auction;
pub mod fixed;
mod measure;

pub use auction::*;
pub use measure::*;

/// The owner's ten minutes, 100 names and 20%, and a lowest price of one
/// whole token of 4 decimal places.
pub const PROPOSED_MARKET: Market = Market {
    step: 600,
    batch_most: 100,
    jump: (6, 5),
    low: 10_000,
};

/// THE EIGHT LENGTHS AS PROPOSED, for a token of 4 decimal places:
/// `PROPOSED_LENGTHS[letters - 1]`, the last for 8 letters and more.
///
/// The paces of one to four letters are the owner's: one a month (of 30
/// days), one a week, one a day, two a day. The rest are proposed: 24,
/// 290 and 3,600 a day, and for the shared length what is left of one
/// account a second. The opening prices are an even ladder from a million
/// tokens for one letter down to one.
pub const PROPOSED_LENGTHS: [Length; 8] = [
    Length {
        names: 1,
        seconds: 30 * 86_400,
        start: 10_000_000_000,
    },
    Length {
        names: 1,
        seconds: 7 * 86_400,
        start: 1_389_500_000,
    },
    Length {
        names: 1,
        seconds: 86_400,
        start: 193_070_000,
    },
    Length {
        names: 2,
        seconds: 86_400,
        start: 26_830_000,
    },
    Length {
        names: 24,
        seconds: 86_400,
        start: 3_730_000,
    },
    Length {
        names: 290,
        seconds: 86_400,
        start: 518_000,
    },
    Length {
        names: 3_600,
        seconds: 86_400,
        start: 72_000,
    },
    Length {
        names: 82_482,
        seconds: 86_400,
        start: 10_000,
    },
];
