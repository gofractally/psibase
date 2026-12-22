//! WHAT AN ACCOUNT NAME COSTS. Whole-number arithmetic only, with no
//! access to a chain: a service that sells names and a page that quotes
//! them get the same price to the last unit.
//!
//! THE RULE IN SHORT (the owner's, 2026-12-21). What this crate marks
//! "(mine)" is the author's working-out and not the owner's word; each is
//! a field of [`Settings`], a default, or one named function.
//!
//! - NAMES ARE SOLD IN BANDS, BY LENGTH. Every length under the shared
//!   length is a band of its own; names of the shared length and of more
//!   letters are one band ([`Rule::shared_from`]). A band has its own
//!   period, target and opening price ([`BandSettings`]), and nothing
//!   ties one band's price to another's.
//! - EACH PERIOD (a week) A BAND AIMS TO SELL ITS TARGET. At the period's
//!   end the price is corrected by what sold against the target, up or
//!   down, more the further apart they are, and the next period begins.
//! - A BAND THAT REACHES 1.25 TIMES ITS TARGET BEFORE THE PERIOD IS OVER
//!   is corrected at once, by its rate so far projected to the period's
//!   end, and a new period begins there. So a flood of buyers is met
//!   within the names it takes to reach the trigger, and anything slower
//!   by measured weekly changes.
//! - NO PRICE IS BELOW ITS BAND'S LOWEST: the base for the shared band,
//!   and for a band of L letters under the shared length S, `(S - L)^2`
//!   times the base ([`Settings::base`]). That holds at every quote, not
//!   only where a price is corrected.
//! - A NAME'S OWN LETTERS ADD 0 TO 100% to its band's standing price. The
//!   measure is the bits the account-name coder's model takes for the
//!   name, for each letter: a likely name takes few, a name of rare
//!   letters many. Between the most and the fewest among the names that
//!   share the price that is the name's likeliness, 0 to 1; it is raised
//!   to the power 3, so only a very likely name adds much. In the shared
//!   band a longer name's letters count for less. A single letter adds
//!   nothing.
//! - OTHER CHARGES ARE SET BY NAMES: "as much as a name of N letters",
//!   at a stated place in that band ([`band_price`], [`Place`]). THE
//!   LEAST GIFT OF AN INVITE is 4 times what an average name of the
//!   shared band costs now ([`gift_least`]).
//!
//! ONE WAY TO A PRICE. [`quote`] says what a name costs at a time,
//! [`buy`] sells it for no more than the buyer agreed to, [`band_price`]
//! is what a name at a stated place in a band costs, and [`gift_least`]
//! is the least an invite gives; they are one code path. Nothing else in
//! this crate gives a price, and nobody is to assemble one from its
//! parts. Each checks the settings itself.
//!
//! ERRORS, NOT PRICES. Settings that cannot be used, a row or a time that
//! cannot be worked with, a spelling that is not an account name and a
//! price past [`PRICE_MOST`] are each an [`Error`], with one fixed text
//! ([`Error::text`]). No function panics, clamps or answers with a
//! stand-in number for any argument.
//!
//! ROUNDING, stated once: every division and the root of a correction
//! round down, and a band's lowest price is applied last. So with what a
//! name's letters add: every step of it rounds down.
//!
//! WHAT IS TAKEN AS A NAME. This crate judges no name. It prices any
//! spelling the account-name coder accepts (`psibase_names::is_account_name`:
//! 1 to 24 letters of `a-z`, `0-9` and the hyphen, no hyphen first, last
//! or twice together) and answers [`Error::Name`] for any other, a
//! sub-account's spelling among them. Which of those names may be bought
//! is the Accounts service's rule, made before the call: `x-` names are
//! priced here like any other. A name whose number is a hash (its
//! letters do not pack into an account number) has a spelling of at most
//! 24 letters like every name, and is priced by the same formula in the
//! band of its length.
//!
//! NO SCHEDULE, NO PRICE. A chain on which no fee schedule has been set
//! charges nothing for a name; that is the service's state (it holds no
//! settings and no band's row, and does not call this crate), not a
//! setting here, where a price of 0 is not valid.
//!
//! Amounts are in the smallest unit of the token names are paid in;
//! times are in seconds. A fraction is a whole number times 2^32 ("Q32").
//!
//! The same rule, written independently, is the model
//! `tools/gen-name-price-vectors.py`; it writes
//! `doc/consensus/vectors/name-price.json`, which this crate's tests
//! read.

/// `?`, where a `const fn` cannot have it.
macro_rules! tri {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(error) => return Err(error),
        }
    };
}

mod band;
mod fixed;
mod measure;
mod settings;

pub use band::Row;
pub use measure::{Rule, DEFAULT_RULE, LETTERS_MOST};
pub use settings::{
    BandSettings, Settings, DEFAULT_BANDS, DEFAULT_BASE, DEFAULT_GIFT_TIMES, DEFAULT_SETTINGS,
    DEFAULT_STEP, DEFAULT_TRIGGER, PRICE_MOST,
};

use band::{brought_up, sold_one};
use measure::{adds, place_adds, priced};
use settings::Band;

/// Why there is no answer. The first nine are settings that cannot be
/// used ([`Settings::check`] says which rule each is).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No name has the shared length.
    SharedFrom,
    /// The settings do not have one [`BandSettings`] for each band.
    Bands,
    /// A base price of 0.
    Base,
    /// A trigger that is not over 1.
    Trigger,
    /// A step under 1.
    Step,
    /// A least gift of 0 times a name.
    GiftTimes,
    /// A band's period of 0 seconds.
    Period,
    /// A band's target of 0 names, or one too large for its trigger.
    Target,
    /// A band's opening price under its lowest price or over
    /// [`PRICE_MOST`].
    Start,
    /// Not a spelling the account-name coder accepts.
    Name,
    /// [`band_price`]: no name has 0 letters.
    Letters,
    /// A row that holds a price over [`PRICE_MOST`].
    Row,
    /// A time before the row's period began, or past what a row holds.
    Time,
    /// A price past [`PRICE_MOST`], or a gift that 64 bits do not hold.
    Overflow,
    /// [`buy`]: the name costs `total`, more than the `most` the buyer
    /// agreed to.
    TooDear { total: u64, most: u64 },
}

impl Error {
    /// THE ERROR'S FIXED TEXT, the same in every implementation of the
    /// rule. [`Error::TooDear`] is followed by its two figures where it
    /// is written out (`Display`).
    pub const fn text(&self) -> &'static str {
        match self {
            Error::SharedFrom => "name price settings: no name has the shared length",
            Error::Bands => "name price settings: not one band for each length",
            Error::Base => "name price settings: the base price is 0",
            Error::Trigger => "name price settings: the trigger is not over 1",
            Error::Step => "name price settings: the step is under 1",
            Error::GiftTimes => "name price settings: the gift is 0 names",
            Error::Period => "name price settings: a period is 0",
            Error::Target => "name price settings: a target is 0 or too large",
            Error::Start => {
                "name price settings: an opening price is under its lowest or over the largest"
            }
            Error::Name => "not an account name",
            Error::Letters => "name price: no name has 0 letters",
            Error::Row => "name price: the row's price is over the largest",
            Error::Time => {
                "name price: the time is before the period began or past what a row holds"
            }
            Error::Overflow => "name price: over the largest price",
            Error::TooDear { .. } => "name price: costs more than agreed",
        }
    }
}

/// The text a service aborts with: [`Error::text`], and for
/// [`Error::TooDear`] `: total > most` after it.
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(self.text())?;
        match self {
            Error::TooDear { total, most } => write!(f, ": {total} > {most}"),
            _ => Ok(()),
        }
    }
}

/// What a name costs at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    /// The band the name is sold in: the number of its letters, or the
    /// shared length. The row that was given is taken to be this band's;
    /// a service checks that it is the row it read.
    pub band: u8,
    /// The band's standing price: what any name of the band costs before
    /// its letters.
    pub base: u64,
    /// What the name's own letters add to that.
    pub added: u64,
    /// WHAT THE NAME COSTS: `base + added`.
    pub total: u64,
    /// When the standing price can next change by the clock alone: the
    /// end of the band's period, in seconds. (A sale that reaches the
    /// trigger changes it sooner.)
    pub until: u64,
}

/// A PLACE IN A BAND: which of the band's names a price is asked for
/// ([`band_price`]), from the cheaper end to the dearer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The band's standing price, the letters adding nothing: the cheaper
    /// end.
    Plain,
    /// An average name: one whose likeliness is exactly 1/2, of the
    /// band's own length.
    ///
    /// (mine) The owner's words are "average bit/char compression ratio";
    /// the midpoint of the band's scale is the author's reading of them.
    /// It is this one place: a better average (the model's own expected
    /// bits a letter, for one) replaces it without touching anything
    /// else.
    Average,
    /// The most compressible name of the band, the one that adds the
    /// full 100%: twice the standing price. In this crate a highly
    /// compressible name is a LIKELY one: fewest bits a letter,
    /// likeliness 1, the dearer end.
    Most,
}

/// THE CORE of [`quote`], [`buy`], [`band_price`] and [`gift_least`]: the
/// row of the band `band` brought up to `now`. The settings have been
/// checked.
const fn standing(
    settings: &Settings,
    band: usize,
    row: Row,
    now: u64,
) -> Result<(Band, Row), Error> {
    let numbers = tri!(settings.band(band));
    let row = tri!(brought_up(settings, &numbers, row, now));
    Ok((numbers, row))
}

/// A quote, the numbers of the name's band and the band's row brought up
/// to `now`: what [`quote`] and [`buy`] both start from.
const fn asked(
    settings: &Settings,
    row: Row,
    name: &str,
    now: u64,
) -> Result<(Quote, Band, Row), Error> {
    tri!(settings.check());
    let letters = tri!(adds(&settings.rule, name));
    // (An account name has 1 to `LETTERS_MOST` letters, so its band is one of the settings'.)
    let band = settings.rule.length_of(name.len());
    let (numbers, row) = tri!(standing(settings, band, row, now));
    let total = priced(row.price, letters);
    Ok((
        Quote {
            band: band as u8,
            base: row.price,
            added: total - row.price,
            total,
            until: row.began as u64 + numbers.period as u64,
        },
        numbers,
        row,
    ))
}

/// WHAT `name` COSTS AT `now`, and the band's row brought up to `now`.
/// `row` is the row of the name's band ([`Rule::length_of`] of its
/// letters), as last written. Nothing is written: the row that is
/// returned is what the price was worked from, for a page to show, and a
/// later `now` gives the price then if nobody buys in between.
pub const fn quote(
    settings: &Settings,
    row: Row,
    name: &str,
    now: u64,
) -> Result<(Quote, Row), Error> {
    match asked(settings, row, name, now) {
        Ok((quote, _, row)) => Ok((quote, row)),
        Err(error) => Err(error),
    }
}

/// `name` IS SOLD AT `now` for no more than `most`: what it cost, which is
/// what [`quote`] says for the same arguments, and the band's row after
/// the sale, for the service to write. [`Error::TooDear`] where it costs
/// more than `most`; then, as for every error, nothing is sold.
///
/// One name at a time: each sale may bring the early correction, so the
/// next name of the band is bought from the row this one left.
pub const fn buy(
    settings: &Settings,
    row: Row,
    name: &str,
    now: u64,
    most: u64,
) -> Result<(Quote, Row), Error> {
    let (quote, numbers, row) = tri!(asked(settings, row, name, now));
    if quote.total > most {
        return Err(Error::TooDear {
            total: quote.total,
            most,
        });
    }
    // (A row was brought up to `now`, so `now` is one a row holds.)
    let row = tri!(sold_one(settings, &numbers, row, now as u32));
    Ok((quote, row))
}

/// WHAT A NAME AT A STATED PLACE IN A BAND COSTS AT `now`: what another
/// service charges that sets a fee "as much as a name of N letters".
/// `letters` is the band: 1 to the shared length, and more is the shared
/// band; [`Error::Letters`] for 0. `row` is that band's row; it is
/// brought up to `now` as [`quote`] brings it up, the band's lowest price
/// held, and nothing is written.
///
/// The band of single letters has no letters' part (a single letter adds
/// nothing), so every place there is [`Place::Plain`].
pub const fn band_price(
    settings: &Settings,
    letters: u8,
    row: Row,
    now: u64,
    place: Place,
) -> Result<u64, Error> {
    tri!(settings.check());
    if letters == 0 {
        return Err(Error::Letters);
    }
    let band = settings.rule.length_of(letters as usize);
    let (_, row) = tri!(standing(settings, band, row, now));
    Ok(priced(row.price, place_adds(&settings.rule, place, band)))
}

/// THE LEAST AN INVITE MAY GIVE at `now`: `gift_times` times what an
/// average name of the shared band costs then ([`band_price`] of the
/// shared band at [`Place::Average`]). `shared` is the row of the shared
/// band, the cheapest. [`Error::Overflow`] where 64 bits do not hold the
/// amount.
///
/// Who refuses a smaller gift is the service's; only the figure is here.
pub const fn gift_least(settings: &Settings, shared: Row, now: u64) -> Result<u64, Error> {
    let one = tri!(band_price(
        settings,
        settings.rule.shared_from,
        shared,
        now,
        Place::Average
    ));
    match one.checked_mul(settings.gift_times as u64) {
        Some(gift) => Ok(gift),
        None => Err(Error::Overflow),
    }
}
