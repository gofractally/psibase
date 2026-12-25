//! What `ex` hands to its index service `ex+2` (`actions.md` section 5:
//! events 1 and 3 are "also handed to the index service"): one record per
//! action that traded or changed a pool, as an index request
//! (`psibase::index_event`). The index service keeps the tape, the
//! candles and the pool's points from them; `ex` itself stores none.
//!
//! THE SENDER'S OWN LINE (the person's history). No row of `ex` names a
//! taker, and an order's row is gone once it is paid out, so what a person
//! did is told to the index service in the record their own action hands
//! over: `sender`, `line` and `order`. A take, and a placing that traded,
//! ride the record the action hands anyway; so do an entry into a pool
//! (the market's creation is its first) and an exit from it, with what
//! was pooled ([`Pooled`]). A claim, or a cancel, that PAID PROCEEDS hands
//! one record for it (kind [`PAID`] where the action changed nothing else
//! the index keeps). Nothing is handed for a maker's fill (no fill knows
//! its makers), for a placing that only rests, or for a cancel that paid
//! no proceeds.
//!
//! WHO IS NAMED WHERE. The five public events and the tape name nobody,
//! as before. This record names the sender of the action that hands it,
//! whom the block already names as that action's sender. It is read by the
//! index service's own writer and by nothing else; what the writer keeps
//! of it under the sender's account is answered to that account alone
//! (`ex+1`, `me.history`).

use psibase::AccountNumber;

/// The index service's account.
pub const SERVICE: AccountNumber = AccountNumber::new(psibase::account_raw!("ex+2"));

/// The index thread the requests name (one of `psibase::INDEX_THREADS`).
pub const THREAD: u32 = 2;

/// The most gas the indexing of one record may use: what `ex` states with
/// the record (`indexEvent`). (Who is billed for it: CONTRACT-NOTES, "A
/// person's own lines". The node sums what a transaction states; on this
/// head no service reads the sum.)
///
/// MEASURED (build/runs/gas2.txt, by bisection on the two tests named;
/// last on 2026-12-20 at the merge with head 9a13cbc66c, with the writer
/// as it is), with the record of 91 bytes and the sender's own line
/// (`ex+2`: the head read, one line row put, the head put).
/// The worst record is recorded at 707,031 gas and lost at 706,250. It is
/// a trade that starts a new candle and a new point in all six intervals
/// with all twelve lists full: 16 rows written and 12 removed, the ring's
/// 8 KB row read and put back with one record changed, the taker's line
/// over their oldest (the test of the bounds,
/// `only_the_newest_trades_candles_and_points_are_kept`). The other dear
/// record, a market's first trade, which packs its ring row whole, with
/// its six lists of points full, and is the taker's first line, is
/// recorded at 655,781 and lost at 654,765
/// (`a_markets_first_trade_makes_its_ring_when_its_points_are_full`).
/// (On 2026-12-19, when `ex+2` still wrote a head row of its own a record
/// and the ring's record had its fee, the two were 722,500 and 662,890;
/// before the line, 678,750 and 615,078.) The work is a fixed
/// number of rows of fixed size: nothing a record holds (amounts, the
/// market, the time), nothing the ring holds and nothing the sender holds
/// adds to it; a record only chooses between the branches, and these take
/// the dearest of each. THE RULE FOR A LIMIT: the measured worst leaves at
/// least a quarter of the limit unused. Here it leaves 29.3% (the limit
/// is the measured figure and 41%): the count is the compiled code's, so a
/// new compiler or library moves it, and the two tests fail if it ever
/// passes the limit.
///
/// SINCE THE POOL LINES (2026-12-20; the figures above are measured with
/// them) an entry and an exit write the sender's line too (the same three
/// steps a take's record makes), and their record is 109 bytes: the
/// branches a record chooses between are the same, and the dearest is
/// still a trade with its sender's line. (An entry's or an exit's own
/// record was not bisected by itself.)
pub const GAS: u64 = 1_000_000;

/// The most gas the indexing of a record of kind [`PAID`] may use: a
/// record handed for the sender's line alone (a claim, a cancel or a
/// `cancelAll` that paid proceeds and changed nothing the index keeps of
/// the market). Its work is the market's row read and put, the sender's
/// head read, one line row put, the head put: no tape, no candle, no
/// point.
///
/// MEASURED (build/runs/gas2.txt; last on 2026-12-20 at the merge with
/// head 9a13cbc66c, with the writer as it is): a person's first line
/// (their head is made) is recorded at 85,156 and lost at 85,000
/// (`a_payout_alone_writes_a_persons_first_line`); every line of a person
/// up to one over their oldest (149 payouts) is recorded at 85,625 and
/// lost at 85,468 (`a_payout_alone_writes_a_line_over_a_persons_oldest`).
/// (On 2026-12-19, when `ex+2` still wrote a head row of its own a
/// record, the two were 100,156 and 100,625, and the limit was set by
/// them.) By the rule of [`GAS`]: the measured worst leaves 38.8% of this
/// limit unused (the limit is the measured figure and 63%). The two tests
/// fail if a rebuild ever passes it.
pub const GAS_PAID: u64 = 140_000;

/// The most gas the indexing of a record of kind [`COVER`] may use: a
/// forced cover's row for the tape. Its work is the market's row read and
/// put, and the ring's row read, one record of it overwritten in place,
/// and put: no candle, no point, no line.
///
/// MEASURED (2026-12-23, by halving the limit under the two tape plays of
/// `tests/vectors-2`): the worst is a cover's record that MAKES the
/// market's ring, the first row of a tape: recorded at 210,937 and lost
/// at 208,984 (`tape-first-row-a-cover`). A cover's record into a ring
/// that is there is recorded at 125,000 (`tape-a-cover-after-a-trade`;
/// not halved further). By the rule of [`GAS`]: the measured worst leaves
/// 29.7% of this limit unused (the limit is the measured figure and 42%).
/// The two plays fail if a rebuild ever passes it ("the tape of market 1
/// is answered []").
pub const GAS_COVER: u64 = 300_000;

pub const TRADED: u8 = 0;
pub const POOL: u8 = 1;
/// Nothing the index keeps of a market changed: the record is handed for
/// the sender's line alone (proceeds paid by a claim or a cancel).
pub const PAID: u8 = 2;
/// A FORCED COVER'S ROW FOR THE TAPE (event 13; the model's
/// `tape::Row::of_cover`): `side`, `traded_base`, `traded_quote`, `px`,
/// `seq` and `time` are the row's (the time is the cover's own: inside the
/// gap for a cover interest made due). The index keeps the tape's row of
/// it and NOTHING ELSE: the market's last price, the candles, the day's
/// figures and the pool's points are a trade's and a pool change's, as
/// they were. `fee`, `base`, `quote` and `shares` are 0, and it carries
/// no line: a cover is nobody's own action. One record for each cover
/// that has a row; a cover one of whose amounts is 0 has none.
pub const COVER: u8 = 3;

/// `Record.line`: the action leaves no line of the sender's.
pub const LINE_NONE: u8 = 0;
/// The sender traded as the taker (a take, or a placing that traded): the
/// record's `side`, `traded_base`, `traded_quote`, `fee`, `px` and `seq`
/// are the line's; `order` is the order the placing left resting, 0: none.
pub const LINE_TOOK: u8 = 1;
/// Proceeds were paid to the sender (a claim, a cancel, a `cancelAll`):
/// `traded_base` and `traded_quote` are the proceeds paid, of each token
/// (what an order bought or sold for, never what a cancel gives back
/// unfilled); `order` is the one order, 0: the orders of a `cancelAll`,
/// summed.
pub const LINE_PAID: u8 = 2;
/// The sender ENTERED the market's pool (`enterPool`, `enterInProportion`;
/// `createMarket`, which is the pool's first entry): `pooled` is what was
/// paid into the pool for the shares, of each token. Where the entry
/// converted, the record is the conversion's trade ([`TRADED`]) and
/// `traded_base`, `traded_quote`, `fee`, `px` and `seq` are that trade's.
pub const LINE_ENTERED: u8 = 3;
/// The sender LEFT the market's pool (`exitPool`): `pooled` is what the
/// shares were paid out of the pool, of each token.
pub const LINE_EXITED: u8 = 4;

/// A margin placing that traded nothing and BORROWED (`placeLimit`, mode
/// 1): `side` and `order` are the resting order's; `loan.borrowed` is what
/// it borrowed. `traded_base`, `traded_quote`, `fee`, `px` and `seq` are 0.
pub const LINE_BORROWED: u8 = 5;
/// The sender MOVED funds (`toMargin`, `toSpot`):
/// `traded_base` or `traded_quote` is the atoms moved, under the token
/// moved, the other 0; `loan.to` says where to.
pub const LINE_MOVED: u8 = 6;

/// `Loan.to`: where a move went. 0: the line is no move. (THERE IS NO
/// NUMBER 3: it said "to the sender's own balance" while one action moved
/// funds there; nothing writes it, and it is not given to another
/// destination.)
pub const TO_MARGIN: u8 = 1;
pub const TO_SPOT: u8 = 2;

/// Where a move went, as a reader of a line names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Margin,
    Spot,
}

/// THE DESTINATION A LINE'S NUMBER NAMES (`Loan.to`), for every reader of
/// a line: one place. None: 0, the line is no move; and a number that
/// names no destination.
pub fn to(number: u8) -> Option<To> {
    match number {
        TO_MARGIN => Some(To::Margin),
        TO_SPOT => Some(To::Spot),
        _ => None,
    }
}

/// THE MARGIN PART OF A LINE: there, the line's mode is MARGIN (the action
/// paid from or into the sender's margin rows, or moved funds); not there,
/// SPOT. `borrowed`: the sum of the action's transfers that were a loan,
/// atoms of the token handed over. `repaid`: the sum of its transfers that
/// paid a loan back, atoms of the token owed. `interest`: the part of
/// `repaid` that was interest: `repaid` less what the position's
/// `principal` fell by (the principal before the action, plus `borrowed`,
/// less the principal after it; never under 0). `token`: the token of the
/// loan the action borrowed or paid back, 0: neither.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct Loan {
    pub borrowed: u64,
    pub repaid: u64,
    pub interest: u64,
    pub token: u32,
    pub to: u8,
}

/// What an entry paid into a pool, or an exit was paid out of it.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct Pooled {
    pub base: u64,
    pub quote: u64,
}

/// One record. `TRADED`: a trade (event 3, but `poolBase` and `levels`,
/// which the index does not keep: list (16)) with the pool as the action
/// left it. `POOL`: a pool changed without a trade (event 1); `side`,
/// `fee` and `seq` are 0, and so are `traded_base` and `traded_quote`
/// unless `line` is [`LINE_PAID`]. `PAID`: as `POOL`, and the index keeps
/// nothing of the market from it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct Record {
    pub kind: u8,
    /// `TRADED`: the price the trade reached (event 3's `px`): the last
    /// price, and what a candle's open, high, low and close are set from.
    pub px: crate::Px,
    pub market: u32,
    pub side: u8,
    pub traded_base: u64,
    pub traded_quote: u64,
    pub fee: u64,
    pub seq: u64,
    /// The pool's rows after the action: reserve plus pot of each token
    /// (X + FX, Y + FY), and the shares T.
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    /// The block's time, seconds: what `poolChanged` and `traded` say.
    /// The index service takes every interval from this, and reads no clock.
    pub time: u32,
    /// The action's sender where it leaves a line of theirs (`line`); 0
    /// with [`LINE_NONE`].
    pub sender: AccountNumber,
    /// What the sender's line is: [`LINE_NONE`], [`LINE_TOOK`],
    /// [`LINE_PAID`], [`LINE_ENTERED`], [`LINE_EXITED`], [`LINE_BORROWED`],
    /// [`LINE_MOVED`].
    pub line: u8,
    /// The order of the line (see `line`); 0: none.
    pub order: u64,
    /// With [`LINE_ENTERED`] and [`LINE_EXITED`], and with no other line:
    /// what was pooled.
    pub pooled: Option<Pooled>,
    /// The line's margin part ([`Loan`]); none: the line's mode is SPOT.
    /// Always there with [`LINE_BORROWED`] and [`LINE_MOVED`].
    pub loan: Option<Loan>,
}
