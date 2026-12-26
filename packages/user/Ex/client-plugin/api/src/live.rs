//! What a live query of the exchange's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin` beside
//! this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built (psio's `pql_query!`; a page: psio's `prepareArtifact`), sends the
//! prepared bytes and reads each answer with the reader made for that query.
//!
//! It is `mocks/trade/build/plugin.schema` (stage 1) as the tree's coder
//! writes a schema: names in camelCase, an enum as its word in text
//! ("BUY", "SELL", ...), an input object as plain arguments. The shapes and
//! the meaning of every field are that file's; which event keeps each field
//! current is `live.md` beside it.
//!
//! Every answer is made from what the plugin HOLDS (the picture): the one
//! read of a subscription and then the service's events, folded in. A
//! resolver never waits and asks nobody.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

pub const BUY: &str = "BUY";
pub const SELL: &str = "SELL";

macro_rules! shape {
    ($(#[$m:meta])* pub struct $name:ident { $($(#[$fm:meta])* pub $f:ident : $t:ty,)* }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject)]
        pub struct $name { $($(#[$fm])* pub $f: $t,)* }
    };
}

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of its
// type or field for whoever reads this plugin's query schema.

shape! {
    /// A printed price, the price a trade reached: m * 2^x quote atoms
    /// per base atom, 2^31 <= m < 2^32. `text`: the same as a decimal in
    /// quote units per base unit, rounded to 9 significant digits; a view
    /// rounds it to the places it shows.
    pub struct Px {
        pub m: u32,
        pub x: i32,
        pub text: String,
    }
}

shape! {
    /// A price of the market's grid: m * 2^x quote atoms per base atom,
    /// 512 <= m <= 1023. Where an order rests.
    pub struct Price {
        pub m: u32,
        pub x: i32,
    }
}

shape! {
    /// Any exact price: quote atoms per base atom as a fraction.
    pub struct Ratio {
        pub quote: u64,
        pub base: u64,
    }
}

shape! {
    /// An amount of each of a market's two tokens, in atoms.
    pub struct Pair {
        pub base: u64,
        pub quote: u64,
    }
}

shape! {
    /// The block the picture is as of. (Whether it is live is no field of
    /// the schema: it is `followed` of every answer, the library's word.
    /// False: "not live"; the picture is read again only on the person's
    /// own action or a navigation.)
    pub struct Stamp {
        pub block: u32,
    }
}

shape! {
    /// A token as the wallet names it. `name` null: not known to this app.
    pub struct TokenInfo {
        pub id: u32,
        pub name: Option<String>,
        pub precision: u32,
        pub listable: bool,
    }
}

shape! {
    /// A market's pool: the reserves the curve trades on, the fees beside
    /// them (owned by the shares), and the shares outstanding.
    pub struct Pool {
        pub base: u64,
        pub quote: u64,
        pub fee_base: u64,
        pub fee_quote: u64,
        pub shares: u64,
    }
}

shape! {
    /// One interval of trades: open, high, low, close as the price reached
    /// by the trade that set each; `base`, `quote`: the volume.
    pub struct Candle {
        pub start: u32,
        pub open: Px,
        pub high: Px,
        pub low: Px,
        pub close: Px,
        pub base: u64,
        pub quote: u64,
    }
}

shape! {
    /// A market. `bestBid`, `bestAsk` are live for the market whose book is
    /// open; in a list row they are the values of the load. `last`,
    /// `prevClose` (the last price before today 00:00 UTC) and `day`
    /// (today's candle) follow the trades.
    pub struct Market {
        pub id: u32,
        pub base: TokenInfo,
        pub quote: TokenInfo,
        pub fee_ppm: u32,
        pub share_token: u32,
        pub side_pool_of: Option<u32>,
        pub pool: Pool,
        pub best_bid: Option<Price>,
        pub best_ask: Option<Price>,
        pub last: Option<Px>,
        pub prev_close: Option<Px>,
        pub day: Option<Candle>,
        /// The short names the market's creator gave its base and its
        /// quote token, for this market: 0 to 8 characters, each a
        /// capital letter or a digit. "": none given.
        pub base_name: String,
        pub quote_name: String,
    }
}

shape! {
    /// All limit orders of one price and side. `remaining`: in the token
    /// the side offers (a bid: quote; an ask: base).
    pub struct Level {
        pub side: String,
        pub price: Price,
        pub remaining: u64,
    }
}

shape! {
    /// A row of a market's tape: a public trade, or a forced cover.
    /// `px`: the price a trade reached. `cover` (the last field): true,
    /// the row is a FORCED COVER, the exchange's own sale (`side` SELL)
    /// or purchase (BUY) of `base` to pay a loan down; its `px` is then
    /// the cover's own average price, the fee in it (`quote` over
    /// `base`), not a price the market reached, and its `time` the
    /// cover's own second. false: a trade. A cover's `seq` is its own
    /// number in the one sequence trades and covers share; it is in no
    /// candle, no volume, no last price and no day figure.
    pub struct Trade {
        pub seq: u64,
        pub side: String,
        pub base: u64,
        pub quote: u64,
        pub px: Px,
        pub time: u32,
        pub cover: bool,
    }
}

shape! {
    /// One interval of a market's pool with what the charts draw worked
    /// out: `sizeQuote` = 2 * quote (decimal digits); a share's value as
    /// exact ratios (the amount over the shares).
    pub struct PoolPoint {
        pub start: u32,
        pub base: u64,
        pub quote: u64,
        pub shares: u64,
        pub fee_base: u64,
        pub fee_quote: u64,
        pub size_quote: String,
        pub share_quote: Ratio,
        pub share_base: Ratio,
    }
}

shape! {
    /// One of the person's orders. `remaining`, `claimable`, `open` follow
    /// the public figures of its price level. `expires` and `auto` are this
    /// device's own record, not the service's: NONE, ARMED, ASK or DUE.
    /// ARMED (its cancel is sent by itself at its time) is said only
    /// while the person's switch is on (`autoPermission`): while it is
    /// off the order says ASK, and at its time its row asks.
    /// `kind`: STANDARD or POST_ONLY. `mode`: SPOT, or MARGIN (an order of
    /// the person's margin account of its market: it pays from that
    /// account and is paid into it). `cancelRepays`, `claimRepays`: of a
    /// margin order, what of the person's loan a cancel and a claim would
    /// pay back now, in atoms of the token owed (what the order gives back
    /// or pays goes to the margin account, and what that then holds of the
    /// token owed pays the loan); null: a spot order, or nothing is owed.
    pub struct Order {
        pub id: u64,
        pub market: u32,
        pub side: String,
        pub kind: String,
        pub price: Price,
        pub remaining: u64,
        pub claimable: u64,
        pub open: bool,
        pub expires: Option<u32>,
        pub auto: String,
        pub mode: String,
        pub cancel_repays: Option<u64>,
        pub claim_repays: Option<u64>,
    }
}

shape! {
    /// A stop kept on this device. Nothing of it is on the chain until it
    /// fires. `state`: ARMED, ASK, SENT, DONE, FAILED, CANCELLED or
    /// DISMISSED (sent, its result never known, and put away by the
    /// person). `here`: this device armed it and alone may fire it, by
    /// itself or at the person's press (`send_stop`). `watching`: this
    /// device has a live picture of the market and would act on it.
    ///
    /// ARMED (its take is sent by itself when its price is reached) is
    /// said of a stop of this device only while the person's switch is
    /// on (`autoPermission`). While it is off the same stop says ASK: it
    /// sends nothing by itself, and when its price is reached the
    /// person's press sends it. The switch decides at that moment, for
    /// every such stop of the device, whenever each was placed.
    ///
    /// DONE is said only where the take's own answer said done. `tx`: of
    /// a DONE stop, the transaction that did it; of a SENT stop, a
    /// transaction that is in a block AND OF WHICH NO MORE IS KNOWN (its
    /// answer was not handed; `unread`: one was handed that could not be
    /// read): a view says it was sent, never that anything was sold or
    /// bought. `collected`: of a stop that ASKS, its take was sent and the
    /// exchange accepted it AS A COLLECTION ONLY, for this many covered
    /// borrowers: nothing was sold or bought, and the person's press
    /// ([`crate::Api`]'s `send_stop`) sends it again; null otherwise.
    ///
    /// `unknown`: the stop is SENT, its take is not on its way now, and
    /// WHAT BECAME OF IT IS NOT KNOWN: it is in a block and no answer said
    /// what it did (`tx`), or no reply came to it, or the app closed while
    /// it was out. Nothing more will be heard of it and nothing sends it
    /// again: the person may put it away (`dismiss_stop`). False of a SENT
    /// stop while its take is out, and of every other stop. SAID ONLY ON
    /// THE STOP'S OWN DEVICE (`here`): on another device of the person's
    /// its take may be out on that one, so nothing is said of its result
    /// there and it is not put away there.
    pub struct Stop {
        pub id: String,
        pub market: u32,
        pub side: String,
        pub trigger: Ratio,
        pub amount: u64,
        pub worst_price: Ratio,
        pub at_least: u64,
        pub state: String,
        pub made: u32,
        pub device: String,
        pub here: bool,
        pub watching: bool,
        pub tx: Option<String>,
        pub refused: Option<String>,
        pub collected: Option<u32>,
        pub unread: bool,
        pub unknown: bool,
    }
}

shape! {
    /// The person's funds for one token. `spot`: the exchange balance.
    /// `wallet`: what is in the person's wallet, as the wallet says it
    /// (live); null: this app may not read it. `inOrders`, `claimable`:
    /// of the person's SPOT orders (a margin order's are its margin
    /// account's: `positions`).
    pub struct Balance {
        pub token: TokenInfo,
        pub wallet: Option<u64>,
        pub spot: u64,
        pub in_orders: u64,
        pub claimable: u64,
    }
}

shape! {
    /// One line of the person's history. `what`: FILL, a trade the person
    /// made as the taker (`side`; `base`, `quote`: both sides of the deal;
    /// `fee`; `avg`: its average price, quote/base; `token`, `amount`:
    /// what the person got; `order`: the order the placing left resting,
    /// if one). PAYOUT, proceeds of the person's orders paid to them
    /// (`base`, `quote`: what was paid of each token, null where nothing;
    /// `order`: the one order, null: several, summed). ENTER, EXIT: the
    /// person entered or left a market's pool (`base`, `quote`: what was
    /// paid into the pool for the shares, or out of it for them;
    /// `incoming`: false for an entry). DEPOSIT, WITHDRAW:
    /// the person's own transfer into and out of their exchange balance
    /// (`token`, `amount`, `memo`). BORROW: a margin order borrowed at its
    /// posting and did not trade (`side`, `order`; `token`, `amount`: what
    /// was borrowed). MOVE: funds moved into or out of a margin account
    /// (`token`, `amount`; `to`: MARGIN or SPOT; `incoming`: into
    /// the margin account). FORCED_COVER (margin; the exchange's doing,
    /// in an action of anybody's): the exchange sold some of the margin
    /// account's collateral and paid the loan down with it. ONE LINE FOR
    /// ALL THE FORCED COVERS OF THE LOAN SINCE ITS ACCOUNT LAST ACTED IN
    /// THE MARKET OR WAS LAST SETTLED, as the exchange itself says them,
    /// together; `time`: the last of them. `side`: SELL, base was sold
    /// (quote was owed); BUY, base was bought back with quote (base was
    /// owed). `base`, `quote`: the two amounts, the one sold and the one
    /// paid back, the charge in what was sold; `avg`: quote over base,
    /// the person's own price of it, the charge in it; `token`, `amount`:
    /// the token owed and what of the loan was paid back (not `incoming`:
    /// nothing came to the person); `fee`: THE CHARGE, in atoms of
    /// `feeToken`, which is the token SOLD (the collateral's), as the
    /// exchange takes it: nothing is converted here. THE EXCHANGE KEEPS
    /// NO LINE OF A FORCED COVER: the line is what it says of the loan
    /// while the account has yet to hand over what was sold, and what it
    /// says once, to the person alone, when that is handed over. From
    /// then on the line is held in this plugin's memory and nowhere else:
    /// a page that is loaded again after that has no line of the cover.
    /// `seq`: the line's place in the list,
    /// and what `before` takes. `final`: the line is older than an hour, or
    /// (a deposit, a withdrawal) is kept on the device. `mode`: of a line
    /// of the exchange's own, SPOT or MARGIN (the person's margin account
    /// of the market); null: a deposit, a withdrawal. Of a MARGIN line:
    /// `borrowed`, what the action borrowed, atoms of the token it handed
    /// over; `repaid`, what it paid back of the loan, atoms of the token
    /// owed, and `interest`, the part of that which was interest (the
    /// exchange's own figures); null otherwise. `loanToken`: the token
    /// of the loan the action borrowed or paid back, which those three
    /// are atoms of (one loan a market, of one token); null: neither.
    /// A forced cover's line says `repaid` and `loanToken` and no
    /// `interest` (null: the exchange says none of it). `feeToken`: the
    /// token `fee` is atoms of, on a FORCED_COVER line; null on every
    /// other line (a trade's fee is as it was).
    pub struct Entry {
        pub seq: u64,
        pub time: u32,
        pub what: String,
        pub market: Option<u32>,
        pub side: Option<String>,
        pub order: Option<u64>,
        pub token: u32,
        pub amount: u64,
        pub incoming: bool,
        pub base: Option<u64>,
        pub quote: Option<u64>,
        pub fee: Option<u64>,
        pub avg: Option<Ratio>,
        pub memo: String,
        #[graphql(name = "final")]
        pub is_final: bool,
        pub mode: Option<String>,
        pub borrowed: Option<u64>,
        pub repaid: Option<u64>,
        pub interest: Option<u64>,
        pub to: Option<String>,
        pub loan_token: Option<u32>,
        pub fee_token: Option<u32>,
    }
}

shape! {
    /// How the history that is shown stands. `behind`: when the person's
    /// trades and payouts were last read, a line may have been missing: the
    /// node answered at an earlier block than their last action's, or the
    /// exchange's index had not taken that action's record. An answer
    /// that was too early is asked for once more when a later block is
    /// heard of. A record that was not taken is not asked after: the
    /// history is read again by the person's next action, or when the
    /// person asks (`refresh`). No clock asks. `failed`: the last read
    /// of the history did not come, in the node's words; what is shown is
    /// what was held before it. Null: it came.
    pub struct HistoryState {
        pub behind: bool,
        pub failed: Option<String>,
    }
}

shape! {
    /// What an order would do now.
    pub struct Quote {
        pub base: u64,
        pub quote: u64,
        pub fee: u64,
        pub at_most: u64,
        pub levels: u32,
        pub rests_at: Option<Price>,
        pub rests: u64,
        pub returned: u64,
        pub minimum: u64,
        pub reach: Option<Price>,
        pub refused: Option<String>,
        /// The least a MARKET order on this side must hand over, its fee
        /// with it, in atoms of the token it pays with (BUY: the quote
        /// token; SELL: the base token): the service's figure, held to
        /// one whole token of that token. One that would hand over less
        /// is refused `order too small`. A limit order is not held by it
        /// (it has `minimum`).
        pub least_take: u64,
        /// What the pool's protection charges on top of the fee when the
        /// price is away from its average, in atoms of the token handed
        /// over (it is in `atMost`). 0: none.
        pub surcharge: u64,
        /// Why the order would be refused, as a kind and its figures, where
        /// the refusal is one of `Refusal`'s kinds (`refused` has the
        /// service's own text for every refusal). Null: not refused, or
        /// refused for another reason.
        pub refusal: Option<Refusal>,
        /// A MARGIN order that would be accepted: what it borrows and what
        /// the margin account is after it. Null: a SPOT order; a refused
        /// one (`refusal` has the figures); or the person's margin account
        /// is not known (nobody signed in, the wallet has not said it).
        pub margin: Option<MarginQuote>,
    }
}

shape! {
    /// WHY A MARGIN ACTION WOULD BE REFUSED NOW: the service's own test,
    /// the first that fails, run on what is pictured. `kind`:
    /// NOT_OPEN (margin is not open on this network);
    /// NOT_THIS_MARKET (a move of a token that is neither of the market's);
    /// INSUFFICIENT (a move of more than the account it leaves holds:
    /// `most` is what it holds);
    /// OWES_OTHER (the person owes the market's other token, `token`: one
    /// loan a market);
    /// BORROW_TOO_SMALL (`least`: the least loan one action may make, of
    /// `token`);
    /// UNDER_OPENING (after it the collateral would not be 1.25 times what
    /// is owed: `more`, atoms of `token`, the collateral, that would make
    /// this same order pass; `most`, the largest amount that passes, and
    /// `mostBorrow`, what that one borrows);
    /// COLLATERAL_IN_USE (taking this out, or resting it in an order,
    /// would leave less than 1.25 times what is owed: `most` passes);
    /// DEBT_LIMIT (the pool lends no more of the token: `most`,
    /// `mostBorrow`);
    /// UNDER_MAINTENANCE, RISK_GROUP_FULL (the service's further limits on
    /// a loan: `most`, `mostBorrow` where an amount passes);
    /// RISK_GROUPS_IN_USE (the loan needs more collateral than it has to
    /// stand with the loans there are: `more`, atoms of `token`, the
    /// collateral, where it is known. The other loans are nobody's to
    /// see, so of an order that is only tried here it is not known);
    /// POOL_LENT_OUT (the pool cannot pay this out now);
    /// OFF_GRID (an order's price has more digits than a price this far
    /// from the average may have: `below`, `above`, the nearest prices
    /// either side at which an order may rest now).
    /// A figure that is null: not known, or none passes.
    /// `leastOrder`: NO AMOUNT PASSES, FOR THE SMALLEST ORDER IS TOO LARGE.
    /// Of an order refused for being too large (the kinds that say a
    /// `most`), where every amount that is not too large (or none is) is
    /// under the smallest order of this kind at this price: `most` and
    /// `mostBorrow` are then null, and this is that smallest order, IN
    /// THE UNIT `most` AND THE ORDER'S `amount` ARE IN (atoms of the base
    /// token, whichever side): a limit order's minimum at its price; a
    /// market order's least, which the service measures on what the order
    /// hands over (of a buy the quote token, with the fee), said here as
    /// the amount that hands over as much. Null everywhere else: an
    /// amount passes (a `most` equal to the smallest order is said); the
    /// refusal is of a kind that says no `most`, or of a move; or the
    /// smallest order is not too large and is refused for something else
    /// (its loan would be under the least loan).
    /// It is NOT `least`, the least LOAN of BORROW_TOO_SMALL.
    pub struct Refusal {
        pub kind: String,
        pub token: Option<u32>,
        pub more: Option<u64>,
        pub most: Option<u64>,
        pub most_borrow: Option<u64>,
        pub least: Option<u64>,
        pub below: Option<Price>,
        pub above: Option<Price>,
        pub least_order: Option<u64>,
    }
}

shape! {
    /// What a margin order that would be accepted does to the person's
    /// margin account of the market. `borrows`: WHAT IT BORROWS, at the
    /// trade or AT ITS POSTING, in atoms of the token it pays with;
    /// `borrowsNow`: part of that loan is for what would wait in the book
    /// (interest runs while it waits). `uses`: what it pays with from the
    /// account's own funds. `repays`: what it pays back of the loan, atoms
    /// of the token owed. After it: `heldAfter` (the account's two
    /// balances), `owesToken` and `owesAfter` (null and 0: nothing is
    /// owed), `collateralAfter` (the balance of the other token),
    /// `interestDayAfter` (atoms of the token owed a day, at the rate now),
    /// `holdsAfter` (the collateral is 1.25 times what is owed, by the
    /// service's test). `atAfter`, `inADayAfter`: the forced-cover price
    /// after it, as `Owes.at` and `Owes.inADay` (the same function, asked
    /// of the market as this order would leave it; null: nothing is owed
    /// after it, or no price brings a cover). `levelAfter`: the margin
    /// level after it, as `Owes.level`; null: nothing is owed after it.
    pub struct MarginQuote {
        pub uses: u64,
        pub borrows: u64,
        pub borrows_now: bool,
        pub repays: u64,
        pub held_after: Pair,
        pub owes_token: Option<u32>,
        pub owes_after: u64,
        pub collateral_after: u64,
        pub interest_day_after: u64,
        pub holds_after: bool,
        pub at_after: Option<Pair>,
        pub in_a_day_after: Option<Pair>,
        pub level_after: Option<u32>,
    }
}

shape! {
    /// What moving funds into or out of a margin account would do now.
    /// `repays`: what of the loan the move pays back (funds of the token
    /// owed that come in pay it first). After it: `heldAfter`, `owesAfter`,
    /// `holdsAfter` as in `MarginQuote`. `most`: the most of this token
    /// this move can move now; null: not known. `refused`: null, the move
    /// would be accepted; else the service's own text, and `refusal` its
    /// kind and figures where it is one of `Refusal`'s (the figures after
    /// are then the account as it stands). `levelAfter`: the margin level
    /// after the move, as `Owes.level`; null: nothing is owed after it.
    pub struct MoveQuote {
        pub repays: u64,
        pub held_after: Pair,
        pub owes_after: u64,
        pub holds_after: bool,
        pub most: Option<u64>,
        pub refused: Option<String>,
        pub refusal: Option<Refusal>,
        pub level_after: Option<u32>,
    }
}

shape! {
    /// The most a margin order of one side can be now (`orderMost`), as a
    /// form asks when "Max" or a part of it is pressed. `most`: in base
    /// atoms, an amount whose order is taken as the account stands; of a
    /// market order, what the order would trade. 0: no order is taken, and
    /// `refused` says why in the service's own text (what the smallest
    /// order that is not too small a thing is refused with). `refused` is
    /// null where an order can be had.
    pub struct OrderMost {
        pub most: u64,
        pub refused: Option<String>,
    }
}

shape! {
    /// Behind "Details" only: how the service files the loan.
    pub struct OwesDetails {
        pub step: i32,
        pub units: String,
        pub counted: u64,
    }
}

shape! {
    /// WHAT A LOAN HAS WON OR LOST, at the pool's price now (its quote
    /// reserve over its base reserve), in atoms of the market's QUOTE
    /// token: `amount`, a loss where `loss` is true. It is of WHAT WAS
    /// BORROWED AND HAS TRADED, by the exchange's own record of the loan
    /// (`Owes.borrowed`, `Owes.cost`): what the borrowed funds bought, at
    /// the price now, less the loan (one who owes the quote token); what
    /// they were sold for, less what buying the loan back costs at the
    /// price now (one who owes the base token). THE INTEREST SO FAR IS
    /// COUNTED IN, as owed: `interest`, atoms of the token owed. THE FEE OF
    /// CLOSING IS NOT, nor what the closing trade would move the price.
    /// WHAT OF THE LOAN STILL WAITS IN AN ORDER HAS WON OR LOST NOTHING
    /// and is left out (what the person's waiting margin orders hold of
    /// the token owed is taken to be the loan's first). What the person's
    /// own funds bought in the same orders is not a loan and not in it.
    /// `ppm`: `amount` in millionths of the quote side of what traded
    /// (what was borrowed, or what the borrowed was sold for), rounded
    /// down; 4,294,967,295 stands for that and anything over it.
    pub struct Profit {
        pub amount: u64,
        pub loss: bool,
        pub ppm: u32,
        pub interest: u64,
    }
}

shape! {
    /// WHAT THE PERSON OWES in a market, as of `asOf` (the chain's time of
    /// the newest event heard of the market: nothing here reads a clock,
    /// and in a silent market the figures stand still). `amount`: what is
    /// owed, of `token`, the interest up to `asOf` in it. `collateral`: the
    /// margin account's balance of the other token, `collateralToken`.
    /// `ratePpm`: the rate now, a year; `interestDay`: the interest of a
    /// day at it, atoms of the token owed. `holds`: the collateral is 1.25
    /// times what is owed, by the service's test on the pool as it stands;
    /// false: only a market order that pays the loan down is accepted.
    /// `at`, `inADay`, `dueAt`: THE FORCED-COVER PRICE, the same a day on,
    /// and the chain time at which interest alone brings it. `at` is the
    /// price at which a first part of the collateral is sold to pay the
    /// loan down, said as the two reserves (atoms) of a pool of the
    /// market standing at it: the price is `quote` over `base`. Null:
    /// no price brings a cover (`dueAt` null: not in any time a clock
    /// holds). IT IS AN APPROXIMATE FIGURE, to be drawn as one ("≈"):
    /// it is a price of the market's SLOW AVERAGE (ten minutes by
    /// default), not of the last trade, so a move the average has not
    /// yet followed has not reached it; it MOVES WHEN OTHERS BORROW OR
    /// PAY BACK the same token; a forced cover in part of the group the
    /// loan stands in writes it anew; and `inADay` and `dueAt` hold the
    /// rate still, which moves each period: the day-on figure holds only
    /// if nobody touches the market in the day, no cover falls due,
    /// nobody else borrows or pays back the token and no trade moves the
    /// pool. As of `asOf`, like every figure here.
    /// `borrowed`: what was borrowed and is not paid back,
    /// no interest in it; `cost`: what that was traded for, of the other
    /// token; `entry`: the two as a price, quote over base (null: either
    /// is 0). `level`: THE MARGIN LEVEL, in millionths (1,600,000: 1.60
    /// times): the largest figure in the 1.25's place with which that
    /// same test of the service still holds, so `holds` is `level` being
    /// at or over the market's `openMarginPpm`. Rounded down; 4,294,967,295
    /// stands for that and anything over it. `near`: THE LEVEL IS NEAR
    /// WHERE A COVER IS FORCED: in the lowest third of the way from 1.00
    /// times (the cover's own test is the level's with 1.00 in the 1.25's
    /// place) up to the market's `openMarginPpm`; with 1.25, under 1.0833.
    /// `profit`: what the loan has won or lost at the pool's price now;
    /// null: nothing of it has traded yet, or the pool has no price.
    pub struct Owes {
        pub token: u32,
        pub amount: u64,
        pub collateral_token: u32,
        pub collateral: u64,
        pub rate_ppm: u32,
        pub interest_day: u64,
        pub at: Option<Pair>,
        pub in_a_day: Option<Pair>,
        pub due_at: Option<u32>,
        pub holds: bool,
        pub borrowed: u64,
        pub cost: u64,
        pub entry: Option<Ratio>,
        pub as_of: u32,
        pub details: OwesDetails,
        pub level: u32,
        pub near: bool,
        pub profit: Option<Profit>,
    }
}

shape! {
    /// The person's margin account of one market: one a market. `held`:
    /// its two balances, as the wallet says them (live), LESS WHAT A
    /// FORCED COVER SOLD OF THE COLLATERAL AND THE ACCOUNT HAS YET TO
    /// HAND OVER (the wallet's own figure has it until the person's next
    /// action in the market, or anybody's that settles it; the exchange
    /// says how much). `inOrders`, `claimable`: what the person's margin
    /// orders of the market hold and can collect. `owes`: null, nothing
    /// is owed.
    pub struct Position {
        pub market: u32,
        pub held: Pair,
        pub in_orders: Pair,
        pub claimable: Pair,
        pub owes: Option<Owes>,
    }
}

shape! {
    /// One token of a market, as borrowers see it. `borrowed`: all that is
    /// owed of it in this market, interest to `asOf` in it. `ratePpm`: the
    /// rate now, a year. `minBorrow`: the least loan one action may make.
    pub struct MarginSide {
        pub token: u32,
        pub borrowed: u64,
        pub rate_ppm: u32,
        pub min_borrow: u64,
    }
}

shape! {
    /// Margin in one market. `open`: margin is open on this network.
    /// `openMarginPpm`: the collateral a loan must have, in millionths of
    /// what is owed (1,250,000: 1.25 times); 0: not said. `base`, `quote`:
    /// null where the token has no debt row in this market (margin was
    /// never open here). `asOf`: the chain's time the figures are of.
    pub struct MarginMarket {
        pub market: u32,
        pub open: bool,
        pub open_margin_ppm: u32,
        pub base: Option<MarginSide>,
        pub quote: Option<MarginSide>,
        pub as_of: u32,
    }
}

shape! {
    /// What entering a pool would do now.
    pub struct PoolEntry {
        pub shares: u64,
        pub sold: Pair,
        pub bought: Pair,
        pub fee: u64,
        pub paid_in: Pair,
        pub returned: Pair,
        pub price_before: Ratio,
        pub price_after: Ratio,
        pub levels: u32,
        pub whole: bool,
        pub refused: Option<String>,
    }
}

shape! {
    /// `read`: the wallet's read grant for this app. `deposit`: false (the
    /// wallet tells an app nothing of a standing permission for a
    /// destination).
    pub struct Permission {
        pub read: bool,
        pub deposit: bool,
    }
}

shape! {
    /// A typed decimal price as the exact fraction, and where it would rest.
    pub struct ParsedPrice {
        pub limit: Ratio,
        pub rests_at: Price,
        pub shown: String,
    }
}

shape! {
    /// One point of a pool's curve: the price the pool would be at after
    /// `base` atoms were bought from it (negative: sold to it).
    pub struct CurvePoint {
        pub base: u64,
        pub quote: u64,
    }
}

shape! {
    /// One step of the depth chart: everything offered up to `price`,
    /// levels and the pool together, in base atoms.
    pub struct Depth {
        pub side: String,
        pub price: Price,
        pub base: u64,
        pub total: u64,
    }
}
