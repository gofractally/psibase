//! What a live query of psi's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built, sends the prepared bytes, and reads each answer with
//! the reader made for that query. What each type and field is, is
//! published as text beside the bytes, `schema.graphql`, written from the
//! `///` lines here and of the plugin's resolvers.
//!
//! EVERY FIELD SAYS WHERE ITS VALUE COMES FROM: the service (what its
//! query service answers and its UI events keep current), DERIVED (worked
//! out by the plugin from what the service says), or THE WALLET (asked of
//! the tokens app's plugin, live).
//!
//! NO FIELD DEPENDS ON WHEN IT IS ASKED. The plugin reads no clock for a
//! query, and reads nothing because time passed. Where an answer is of a
//! time (which closing is open, what a budget line is due) the asker says
//! the time it means (`open(at)`, `Line.due(at)`), and the answer is of
//! that time whenever it is given: a view asks again with a later time
//! when its own clock has passed what it was told (`closesAt`, `endsAt`).
//!
//! All amounts are whole numbers of the token's smallest unit.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most closings one `pools(from, to)` spans, the most days one
/// `days(from, to)`, the most maturities one `bonds(maturities)`. More is
/// that field's failure, not a shorter answer.
pub const MAX_CLOSINGS: u32 = 12;
pub const MAX_DAYS: u32 = 31;
pub const MAX_BONDS: usize = 64;

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// What psi runs by. From the service, but `terms`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Config {
    /// The token of psi.
    pub token: u32,
    /// The token the daily pool takes; 0: there is no btc pool yet.
    pub btc: u32,
    /// Closing `n` is at `anchor + n * period` seconds since 1970.
    pub anchor: u32,
    /// The seconds from one closing to the next.
    pub period: u32,
    /// The seconds of a day: day `n` is from `n * day`.
    pub day: u32,
    /// The bonds each pool sells of its own. (What a pool before it did
    /// not sell comes on top: `Pool.bonds` says all of it.)
    pub for_sale: u64,
    /// The psi each day's btc pool sells of its own. (`Day.psi` says all
    /// of it, with what rolled over.)
    pub btc_rate: u64,
    /// The decimal places of psi and of every bond.
    pub precision: u8,
    /// The decimal places of btc; 0 while there is no btc pool.
    pub btc_precision: u8,
    /// The terms sold at each closing, in moons. Derived (fixed).
    pub terms: Vec<u8>,
}

/// Psi's totals, in the smallest unit of psi (`btc`: of btc). From the
/// service, but `owed` and `minted`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Totals {
    /// The psi held to pay from before any is issued.
    pub reserves: u64,
    /// The bonds of every pool that took a payment.
    pub sold: u64,
    /// The bonds redeemed.
    pub redeemed: u64,
    /// The bonds not yet redeemed: `sold` less `redeemed`. Derived.
    pub owed: u64,
    /// The psi paid to budget lines.
    pub paid_lines: u64,
    /// The psi paid to those who paid btc.
    pub paid_btc: u64,
    /// Of what was paid out, the part newly issued: for the budget lines.
    pub minted_lines: u64,
    /// The same, for redemptions.
    pub minted_redeem: u64,
    /// The same, for btc.
    pub minted_btc: u64,
    /// All that was newly issued: the three together. Derived.
    pub minted: u64,
    /// The btc the day pools took in.
    pub btc: u64,
}

/// The pool of one term at one closing: `bonds` are sold for `paid`. From
/// the service, but the two times, the price, the yield and `carried`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Pool {
    pub closing: u32,
    /// The term in moons.
    pub term: u8,
    /// The psi paid in. With the person's own payment that the chain has
    /// not yet confirmed, where there is one.
    pub paid: u64,
    /// The bonds the pool sells: its own (`config.forSale`) and what
    /// rolled over into it (`carried`). A pool that takes no payment
    /// sells nothing, and these are for sale at the next closing.
    pub bonds: u64,
    /// What one bond costs as the pool stands, in the smallest unit of
    /// psi: `paid` over `bonds`, rounded down; 0 where nothing was paid
    /// in, and where a bond costs less than one such unit (`priceTiny`
    /// says which). Everyone in the pool pays it. Derived.
    pub price: u64,
    /// When the pool closes, in seconds since 1970. Derived.
    pub closes_at: u64,
    /// When its bonds mature. Derived.
    pub matures_at: u64,
    /// What a bond earns a year as the pool stands, in hundredths of a
    /// percent (1234 is 12.34%): bought at the closing for `paid` over
    /// `bonds` of a psi (the price before it is rounded), paid one psi at
    /// its maturity, compounded over a year of 365.2425 days. Nothing
    /// where nothing was paid in; 0 where the pool is full. At most
    /// 100000000 (a million percent): more is said as that, and
    /// `yearlyAtLeast` says so. Derived.
    pub yearly: Option<u64>,
    /// Of `bonds`, what rolled over into this pool: the bonds of the
    /// closings before it at which this term's pool took no payment,
    /// back to the last that did. 0: none. Derived: `bonds` less
    /// `config.forSale`.
    pub carried: u64,
    /// Something was paid in and a bond costs LESS THAN THE SMALLEST UNIT
    /// of psi, so that `price` is 0: a view says "less than the smallest
    /// unit" and not "nothing". False where `price` is the price, and
    /// where nothing was paid in. Derived.
    pub price_tiny: bool,
    /// `yearly` is the most that is said, and the bond earns AT LEAST
    /// that: a view says so. False where `yearly` is what it earns, and
    /// where there is none. Derived.
    pub yearly_at_least: bool,
}

/// What a payment into an open pool would come to as the pool stands.
/// Derived: nothing is sent, and the pool stays open to others until it
/// closes, so the price can only rise from there.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Quote {
    /// The closing the payment would be for.
    pub closing: u32,
    /// The term in moons.
    pub term: u8,
    /// The payment asked about, in the smallest unit of psi.
    pub amount: u64,
    /// What the pool can take before it is full, at one psi a bond: its
    /// `bonds` less its `paid`.
    pub room: u64,
    /// Whether the pool takes the payment: more than nothing, and no
    /// more than `room`. Where it does not, `price` and `bonds` are 0
    /// and `yearly` nothing.
    pub fits: bool,
    /// What one bond would cost with the payment in the pool, as
    /// `Pool.price` says it. Everyone in the pool pays it.
    pub price: u64,
    /// What a bond earns a year at that price, as `Pool.yearly` says it.
    pub yearly: Option<u64>,
    /// The bonds the payment would buy at that price: its share of the
    /// pool's bonds, rounded down.
    pub bonds: u64,
    /// As `Pool.priceTiny` says it, of the pool with the payment in it.
    pub price_tiny: bool,
    /// As `Pool.yearlyAtLeast` says it, of the pool with the payment in it.
    pub yearly_at_least: bool,
}

/// What a payment of btc into a day's pool would come to as the day
/// stands. Derived: nothing is sent, and the pool stays open to others
/// until the day is over, so the price can only rise from there.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct BtcQuote {
    /// The day the payment would be for.
    pub day: u32,
    /// The payment asked about, in the smallest unit of btc.
    pub amount: u64,
    /// What one psi would cost with the payment in the pool, as
    /// `Day.price` says it. Everyone in the pool pays it. 0 where the
    /// payment is nothing.
    pub price: u64,
    /// The psi the payment would buy at that price: its share of the
    /// day's psi, rounded down.
    pub psi: u64,
    /// As `Day.priceTiny` says it, of the day with the payment in it.
    pub price_tiny: bool,
}

/// WHERE EVERY PSI IS: every psi ever issued or promised, in three parts
/// (`liquid`, `bonds`, `retired`) that make `whole`. `issued` and
/// `retired` are the token's own totals, which the wallet's plugin says;
/// the reserves and what the bonds will pay are psi's. The reserves are
/// psi's own and are in no part: what is locked in bonds is what the
/// bonds will pay, and the reserves are held to pay it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Supply {
    /// How much psi was ever issued. From the wallet's plugin.
    pub issued: u64,
    /// How much of it was retired (destroyed for good). From the
    /// wallet's plugin.
    pub retired: u64,
    /// The psi that exists: `issued` less `retired`. Derived.
    pub existing: u64,
    /// Of that, psi's own reserves (as `Totals.reserves`, and no more
    /// than exists).
    pub reserves: u64,
    /// The psi that exists and is not in the reserves: held by accounts,
    /// free to send. It includes what was paid in as fuel: nothing
    /// public says how much that is. Derived.
    pub liquid: u64,
    /// What the bonds not yet redeemed will pay (as `Totals.owed`).
    pub bonds: u64,
    /// `liquid`, `bonds` and `retired` together: every psi issued or
    /// promised. Derived.
    pub whole: u64,
}

/// The bonds that mature at one closing and are not yet redeemed: those
/// of every pool whose term ends then. `bonds` from the service; the rest
/// derived.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Due {
    /// The closing at which they mature.
    pub maturity: u32,
    /// When that is, in seconds since 1970: from then on each is
    /// redeemed for one psi. Derived.
    pub matures_at: u64,
    /// The name of their token as psi names it: `b271213`. (The token
    /// itself is made when the first of them are taken as tokens.) Derived.
    pub name: String,
    /// How many they are: so much psi falls due then.
    pub bonds: u64,
}

/// WHAT FALLS DUE AND WHEN, at a time: the bonds not yet redeemed, by
/// the closing at which they mature. `matured` and `coming` together are
/// `Totals.owed`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Maturing {
    /// The first closing after that time: what matures at it or later
    /// has not matured yet.
    pub from: u32,
    /// The bonds that had matured at that time and are not redeemed:
    /// each is paid one psi when its holder asks. Derived: what is owed
    /// less `coming`.
    pub matured: u64,
    /// The bonds that mature after that time: those of `closings`
    /// together. Derived.
    pub coming: u64,
    /// The closings after that time at which bonds mature, soonest
    /// first, with how many. A closing at which none do is not among
    /// them. At most 256.
    pub closings: Vec<Due>,
}

/// A day's btc pool: `psi` is sold for `btc`. From the service, but `ends_at`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Day {
    pub day: u32,
    /// The btc paid in. With the person's own unconfirmed payment, where
    /// there is one.
    pub btc: u64,
    /// The psi the day sells: its own (`config.btcRate`) and what rolled
    /// over into it (`carried`). A day nobody pays into sells nothing,
    /// and this is for sale the next day.
    pub psi: u64,
    /// What one psi costs as the day stands, in the smallest unit of
    /// btc: `btc` over `psi`, rounded down; 0 where nothing was paid in,
    /// and where a psi costs less than one such unit (`priceTiny` says
    /// which). Derived.
    pub price: u64,
    /// When the day is over, in seconds since 1970. Derived.
    pub ends_at: u64,
    /// Of `psi`, what rolled over into this day: the psi of the days
    /// before it on which nobody paid in, back to the last on which
    /// somebody did. 0: none. Derived: `psi` less `config.btcRate`.
    pub carried: u64,
    /// Something was paid in and a psi costs LESS THAN THE SMALLEST UNIT
    /// of btc, so that `price` is 0: a view says "less than the smallest
    /// unit" and not "nothing". Derived.
    pub price_tiny: bool,
}

/// A budget line as the service says it: its address is due `carried`
/// and `rate` a day from `since`, of which `paid_since` is paid. (A query
/// selects from the plugin's `Line`: these members and `due(at)`.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Line {
    pub id: u8,
    /// The address paid: the account that keeps the funds.
    pub trustee: String,
    /// The account they are kept for.
    pub beneficiary: String,
    /// The address's kind and tag in the token service.
    pub kind: u8,
    pub tag: u64,
    /// Psi a day; 0: the line is ended.
    pub rate: u64,
    /// From when the rate counts, in seconds since 1970.
    pub since: u32,
    /// What it was due and not paid at `since`.
    pub carried: u64,
    /// What was paid of the two since then.
    pub paid_since: u64,
    /// All the line was ever paid.
    pub paid: u64,
    /// The part of that newly issued.
    pub minted: u64,
}

/// What is open at a time: the closing a payment made then is for, and
/// the day that time is in. Derived, but what its pools took in.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Open {
    /// The closing a payment made at that time is for.
    pub closing: u32,
    /// When it closes, in seconds since 1970.
    pub closes_at: u64,
    /// Its pools: one for each term, in the order of `config.terms`. A
    /// pool nobody has paid into is among them, with `paid` 0.
    pub pools: Vec<Pool>,
    /// The day that time is in.
    pub day: u32,
    /// That day's btc pool, with `btc` 0 where nobody has paid in; null
    /// while there is no btc pool (`config.btc` is 0).
    pub today: Option<Day>,
}

/// The token of the bond that matures at a closing. `token` from the
/// service; the rest derived.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Bond {
    pub maturity: u32,
    pub token: u32,
    /// The token's name as psi names it: `b271213`. Derived.
    pub name: String,
    /// When it matures, in seconds since 1970. Derived.
    pub matures_at: u64,
}

/// What the person paid into a pool and has not taken. `paid` from the
/// service; the rest derived from it and the pool.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Bid {
    pub closing: u32,
    pub term: u8,
    pub paid: u64,
    /// The bonds this buys as the pool stands: the pool's bonds times
    /// `paid` over all that was paid in, rounded down. Derived.
    pub bonds: u64,
    /// When the pool closes, and when the bonds mature. Derived.
    pub closes_at: u64,
    pub matures_at: u64,
    /// The closing at which the bonds mature. Derived.
    pub maturity: u32,
}

/// What the person paid into a day's pool and has not taken its psi for.
/// `paid` from the service; the rest derived.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct BtcBid {
    pub day: u32,
    pub paid: u64,
    /// The psi this buys as the day stands: the day's psi times `paid`
    /// over all the btc paid in, rounded down. Derived.
    pub psi: u64,
    /// When the day is over. Derived.
    pub ends_at: u64,
}

/// What the person holds at psi of one token. From the wallet.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Held {
    pub token: u32,
    pub amount: u64,
}

/// A bond's tokens the person holds at psi: `amount` from the wallet,
/// `token` from the service, the rest derived.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct HeldBond {
    /// The closing at which it matures.
    pub maturity: u32,
    pub token: u32,
    /// The token's name as psi names it: `b271213`.
    pub name: String,
    /// When it matures, in seconds since 1970: from then on each is
    /// redeemed for one psi (`redeem_bonds`).
    pub matures_at: u64,
    pub amount: u64,
}

/// The signed-in person's own.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Mine {
    /// The person's account name.
    pub account: String,
    /// The payments into pools not yet taken, by closing then term: the
    /// first 64.
    pub bids: Vec<Bid>,
    /// There are more than those.
    pub more_bids: bool,
    /// The payments into day pools not yet taken, by day: the first 64.
    pub btc_bids: Vec<BtcBid>,
    /// There are more than those.
    pub more_btc_bids: bool,
    /// What the person holds at psi, by token: of psi, of btc, and of
    /// each bond (as `bonds` below says them with their maturity). Only
    /// tokens of which there is a row. Null until the wallet has
    /// answered. From the wallet.
    pub held: Option<Vec<Held>>,
    /// Why the wallet could not say, in its words; empty otherwise.
    pub held_failed: String,
    /// The bond tokens the person holds at psi, by maturity: every bond
    /// psi has made a token for and of which the person holds some there.
    /// Null until the wallet has answered. (Bond tokens moved out into
    /// the person's own balance are the wallet's to show.)
    pub bonds: Option<Vec<HeldBond>>,
    /// Psi has made tokens for more bonds than are looked at here (the
    /// first 64 by maturity): one after those is not among `bonds`.
    pub more_bonds: bool,
    /// THE PERSON IS KNOWN TO HAVE ACCEPTED PSI: the wallet said so when
    /// it was asked (the plugin's `accept`), since this plugin started.
    /// False is "not known", never "has not": the wallet says which
    /// tokens a person accepted only to an app the person gave that read,
    /// and psi asks for none.
    pub accepted: bool,
}
