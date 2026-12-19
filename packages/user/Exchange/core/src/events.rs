//! The records the exchange's events carry, and the numbers that name the
//! kinds of position. An event's other arguments are plain integers (see
//! the service's declarations).

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// One price of one side of a book, as it is after an action: what all its
/// makers offer together, and the two figures from which each maker
/// computes its own position (`claims::remaining`, `claims::proceeds`).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Level {
    pub bid: bool,
    /// In ticks.
    pub price: u64,
    /// The level's number. A price that empties and is posted at again is
    /// a new level with a new number.
    pub generation: u64,
    /// What the level still offers: quote for a bid, base for an ask.
    pub outgoing: u64,
    /// The shares of all its makers.
    pub shares: u64,
    /// The proceeds index per share, scaled by 2^40, in two halves.
    pub index_lo: u64,
    pub index_hi: u64,
    /// False once it no longer takes fills (emptied, or retired): it has
    /// left the book, and its makers settle or cancel what is theirs.
    pub active: bool,
}

impl Level {
    pub fn index(&self) -> u128 {
        self.index_lo as u128 | ((self.index_hi as u128) << 64)
    }
}

/// The most levels one `levelsChanged` event carries (an event's
/// arguments are at most 2,040 bytes; a level is 50).
pub const MAX_LEVELS: usize = 36;

/// What the exchange moved between an account's trading balance and a
/// book in one action, in one token, net: one of the two is zero.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct FundsMove {
    pub token: u32,
    /// Paid into the trading balance.
    pub added: u64,
    /// Committed out of it.
    pub taken: u64,
}

/// The kinds of position `positionChanged` tells of.
pub mod position {
    /// A limit order: `side` bid, `key` its price, `a` its shares, `b` its
    /// debt, `generation` the level's number.
    pub const ORDER: u8 = 0;
    /// Units of a loan cohort: `side` long, `key` its price, `a` the
    /// units, `generation` the cohort's number.
    pub const LOAN: u8 = 1;
    /// Lending shares: `side` true for the base token's vault, `a` the shares.
    pub const LENDER: u8 = 2;
    /// Relay shares: `a` the shares.
    pub const LIQUIDITY: u8 = 3;
    /// A stop: `side` true where it sells base, `key` and `generation` the
    /// stop's number, `a` its shares (its input while it is armed).
    pub const STOP: u8 = 4;
}

/// The kinds of thing `activity` records: one row of an account's history.
/// Amounts are in the smallest unit of the token named; a price is in
/// ticks. "Base" and "quote" are the market's two tokens.
pub mod activity {
    /// An execution as a taker (a market order, or what a limit order
    /// crossed on its way in): `side` true where base was sold, `amount`
    /// what was given (base for a sale, quote for a purchase), `other`
    /// what was got, `price` the order's limit (0: none).
    pub const TRADE: u8 = 1;
    /// A limit order came to rest: `side` bid, `price`, `amount` what it
    /// offers (quote for a bid, base for an ask), `item` its level's number.
    pub const ORDER_PLACED: u8 = 2;
    /// A resting order was taken back: `side` bid, `price`, `amount` what
    /// was unfilled and returned, `other` the proceeds of its fills paid
    /// with it (base for a bid, quote for an ask).
    pub const ORDER_CANCELLED: u8 = 3;
    /// The proceeds of a resting order's fills were collected: `side` bid,
    /// `price`, `other` what was paid (base for a bid, quote for an ask).
    /// This is a maker's record of its fills, all at `price`.
    pub const ORDER_PROCEEDS: u8 = 4;
    /// A stop was armed: `side` true where it sells base, `price` its
    /// trigger, `amount` its input, `item` its number.
    pub const STOP_PLACED: u8 = 5;
    /// An armed stop was taken back: `amount` what was returned.
    pub const STOP_CANCELLED: u8 = 6;
    /// A triggered stop was claimed: `amount` what it spent, `other` what
    /// that bought (the rest of its input came back with it).
    pub const STOP_CLAIMED: u8 = 7;
    /// Lent to a vault: `side` true for the base token's, `amount` what
    /// was lent, `item` the shares got.
    pub const LENT: u8 = 8;
    /// Taken back from a vault: `other` what was paid, `item` the shares given.
    pub const UNLENT: u8 = 9;
    /// A loan: `side` long, `price` where it is liquidated, `amount` the
    /// collateral pledged, `other` what was advanced, `item` the units.
    pub const BORROWED: u8 = 10;
    /// A loan repaid: `amount` the debt paid, `other` the collateral
    /// returned, `item` the units.
    pub const REPAID: u8 = 11;
    /// A liquidated loan's surplus claimed: `other` what was paid, `item`
    /// the units that were liquidated.
    pub const LOAN_CLAIMED: u8 = 12;
    /// Liquidity added to the relay: `amount` base and `other` quote paid
    /// in, `item` the shares got.
    pub const LIQUIDITY_ADDED: u8 = 13;
    /// Liquidity removed: `amount` base and `other` quote paid out, `item`
    /// the shares given.
    pub const LIQUIDITY_REMOVED: u8 = 14;
    /// A market was made: `amount` base and `other` quote put in its relay.
    pub const MARKET_CREATED: u8 = 15;
    /// A payout that could not be made when it fell due was written down
    /// as owed (the token's issuer took from or froze the funds, or
    /// cancelled the token; the action's other payout was made): `side`
    /// true where the token is the market's base, `amount` what is owed,
    /// `item` the token's number.
    pub const PAYOUT_HELD: u8 = 16;
    /// What was owed was paid (`collect`): `side`, `item` as above,
    /// `other` what was paid.
    pub const PAYOUT_COLLECTED: u8 = 17;
}

/// Who an event was sent to: its first argument, as it is on the wire
/// (an account is its number).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Audience {
    pub readers: Vec<u64>,
    pub everyone: bool,
}

/// The arguments of each event, in the order the service declares them:
/// what a client unpacks. (The service's declarations are the contract;
/// a chain test packs with the one and unpacks with the other.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MarketChanged {
    pub who: Audience,
    pub market: u64,
    pub x: u64,
    pub y: u64,
    pub k_lo: u64,
    pub k_hi: u64,
    pub lp_supply: u64,
    pub vault_base: u64,
    pub vault_quote: u64,
    pub debt_base: u64,
    pub debt_quote: u64,
    pub lending_base: u64,
    pub lending_quote: u64,
    pub maturity: u64,
    pub time: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MarketCreated {
    pub who: Audience,
    pub market: u64,
    pub base: u32,
    pub quote: u32,
    pub base_lot: u64,
    pub quote_tick: u64,
    pub margin_enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct LevelsChanged {
    pub who: Audience,
    pub market: u64,
    pub levels: Vec<Level>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Traded {
    pub who: Audience,
    pub market: u64,
    pub sell_base: bool,
    pub input: u64,
    pub output: u64,
    pub time: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Liquidated {
    pub who: Audience,
    pub market: u64,
    pub long: bool,
    pub price: u64,
    pub collateral: u64,
    pub debt: u64,
    pub surplus: u64,
    pub units: u64,
    pub time: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StopTraded {
    pub who: Audience,
    pub market: u64,
    pub sell_base: bool,
    pub input: u64,
    pub output: u64,
    pub batch: u64,
    pub margin_first: bool,
    pub work_steps: u64,
    pub time: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StopBatch {
    pub who: Audience,
    pub market: u64,
    pub generation: u64,
    pub batch: u64,
    pub input_total: u64,
    pub output_total: u64,
    pub refund_total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PositionChanged {
    pub who: Audience,
    pub kind: u8,
    pub market: u64,
    pub side: bool,
    pub key: u64,
    pub a: u64,
    pub b_lo: u64,
    pub b_hi: u64,
    pub generation: u64,
    pub gone: bool,
}

impl PositionChanged {
    pub fn b(&self) -> u128 {
        self.b_lo as u128 | ((self.b_hi as u128) << 64)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FundsMoved {
    pub who: Audience,
    pub moves: Vec<FundsMove>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Activity {
    pub who: Audience,
    /// The account's number.
    pub owner: u64,
    pub market: u64,
    pub kind: u8,
    pub side: bool,
    pub price: u64,
    pub amount: u64,
    pub other: u64,
    pub item: u64,
    pub time: u64,
}

/// One of the exchange's streamed events, unpacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    MarketChanged(MarketChanged),
    MarketCreated(MarketCreated),
    LevelsChanged(LevelsChanged),
    Traded(Traded),
    Liquidated(Liquidated),
    StopTraded(StopTraded),
    StopBatch(StopBatch),
    PositionChanged(PositionChanged),
    FundsMoved(FundsMoved),
    Activity(Activity),
}

impl Event {
    /// An event by its name (letters compared without regard to case: the
    /// chain's method names keep none) and its packed arguments. `None`
    /// for an event this code does not know (a newer service's, or one of
    /// the stored ones that are streamed to nobody) or bytes that are not
    /// its arguments.
    pub fn unpack(name: &str, args: &[u8]) -> Option<Event> {
        fn of<
            T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
        >(
            args: &[u8],
        ) -> Option<T> {
            psio::from_pssz::<T>(args).ok()
        }
        Some(match name.to_ascii_lowercase().as_str() {
            "marketchanged" => Event::MarketChanged(of(args)?),
            "marketcreated" => Event::MarketCreated(of(args)?),
            "levelschanged" => Event::LevelsChanged(of(args)?),
            "traded" => Event::Traded(of(args)?),
            "liquidated" => Event::Liquidated(of(args)?),
            "stoptraded" => Event::StopTraded(of(args)?),
            "stopbatch" => Event::StopBatch(of(args)?),
            "positionchanged" => Event::PositionChanged(of(args)?),
            "fundsmoved" => Event::FundsMoved(of(args)?),
            "activity" => Event::Activity(of(args)?),
            _ => return None,
        })
    }

    pub fn audience(&self) -> &Audience {
        match self {
            Event::MarketChanged(e) => &e.who,
            Event::MarketCreated(e) => &e.who,
            Event::LevelsChanged(e) => &e.who,
            Event::Traded(e) => &e.who,
            Event::Liquidated(e) => &e.who,
            Event::StopTraded(e) => &e.who,
            Event::StopBatch(e) => &e.who,
            Event::PositionChanged(e) => &e.who,
            Event::FundsMoved(e) => &e.who,
            Event::Activity(e) => &e.who,
        }
    }
}

/// Resolve these IDs at compile time with the same PSIO model as the service.
const fn event_id(name: &'static str) -> (&'static str, u64) {
    let id = psio::compress_name::method_to_number(name);
    assert!(id != 0);
    (name, id)
}

/// The events' names as the chain numbers them (`MethodNumber`): what a
/// subscriber finds at the head of an event's data. Held equal to the
/// service's declarations by a test of the service
/// (`custody::tests::the_shared_crate_knows_the_events_numbers`).
pub const NUMBERS: [(&str, u64); 10] = [
    event_id("marketChanged"),
    event_id("marketCreated"),
    event_id("levelsChanged"),
    event_id("traded"),
    event_id("liquidated"),
    event_id("stoptraded"),
    event_id("stopBatch"),
    event_id("positionChanged"),
    event_id("fundsMoved"),
    event_id("activity"),
];

impl Event {
    /// An event as a subscriber is sent it: the body the node delivers
    /// (who emitted it, which event, its data), where the data is the
    /// event's number and then its packed arguments. `None` for another
    /// service's event, one this code does not know, or bytes that are
    /// not an event.
    pub fn from_body(service: u64, body: &[u8]) -> Option<Event> {
        fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
            Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
        }
        fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
            Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
        }
        // An extensible record: its fixed part's size, then the emitting
        // service, the event's type bits, and where its data starts.
        let head = body.get(2..2 + u16_at(body, 0)?)?;
        if u64_at(head, 0)? != service {
            return None;
        }
        let data = body.get(2 + u16_at(head, 16)?..)?;
        let number = u64_at(data, 0)?;
        let name = NUMBERS.iter().find(|(_, n)| *n == number)?.0;
        Event::unpack(name, data.get(8..)?)
    }
}
