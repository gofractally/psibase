//! The exchange's queries (`service.schema`), on `ex+1`.
//!
//! Two roots, so that a request is wholly one or the other:
//!
//! - `public { ... }`: the same answer for every caller. NOTHING UNDER IT
//!   READS WHO IS ASKING.
//! - `me(user) { ... }`: answered only when the request's user is `user`.
//!
//! Everything is read from `ex`'s own tables and, for amounts held, from
//! the token service's rows, asked as a sub-account of the trustee
//! (`tokens.getEscrow`, which answers the trustee's sub-accounts).
//! `quote` and `entry` run the service's own rules (`ex::rules`) over a
//! world that reads the chain and writes to memory: there is one
//! arithmetic, the action's.
//!
//! MARGIN'S FORCED COVERS, WHAT IS READ BACK (the model's four reads; the
//! arithmetic is `ex::cover`'s, which is the action's):
//! - `me.margin`: a position BROUGHT TO DATE against its group's record,
//!   true whatever covers its group has had since its row was written;
//! - `me.coverLine(market)`: the forced-cover price and time;
//! - `public.payable(market, token)`: what the pool's row can pay out;
//! - `public.quote`: the order's own action run on a copy that is never
//!   written out, the covers it makes first among it;
//! - `me.coverLineAfter(market, action)`: the forced-cover line the
//!   person would have after an action of their own, or that it would
//!   collect only and for how many (no line), or its refusal: the
//!   action run AS THE SERVICE'S ACTION RUNS IT (`ex::cover::take`,
//!   `place_limit`, `moved`, `settled`), as that account, on a copy that
//!   is never written out.
//!
//! `trades`, `candles`, `poolPoints` and a market's `last`, `prevClose`,
//! `day` are read from the index service `ex+2`.
//!
//! `me.transfers` is the token service's own range read of the pair (the
//! exchange, the person): `transfersIn(ex, token?, counterparty = user,
//! before, limit)` of `tokens+1`, which answers a party's own services
//! (`ex+1` is one of `ex`'s). Nothing is filtered or walked here: the
//! pair's transfers are the token service's to find by its index, and what
//! it says is passed on. IT ANSWERS FROM THE PAIR'S CHAIN, which holds only
//! the transfers of rows opened with `Terms::LINKS`; a pair with no chain
//! is answered an empty page. `ex` opens its rows without the bit today,
//! so on a chain `me.transfers` answers no row (`service/CONTRACT-NOTES.md`,
//! LINKS: open).
//!
//! THE APP'S PAGES: a request that is no query is a file of the folder
//! `site` of this app's files in Files (`ipfs`): the page, the client
//! plugin (`/client/client-plugin.wasm`) and the terminal view
//! (`/cli/cli.wasm`), which the package carries (../service/Cargo.toml,
//! `site-store`).

mod reader;

/// ONE RECORD of the token service's `transfersIn` as `me.transfers` gives
/// it (service.schema `TokenTransfer`): every figure as recorded; an
/// address as its four parts (trustee, beneficiary, kind, tag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRow {
    pub seq: u64,
    /// The block's time in seconds: the seq's high half.
    pub time: u32,
    pub token_id: u32,
    pub from: (psibase::AccountNumber, psibase::AccountNumber, u8, u64),
    pub to: (psibase::AccountNumber, psibase::AccountNumber, u8, u64),
    pub amount: u64,
    pub flags: u8,
    pub by: psibase::AccountNumber,
    pub memo: String,
    /// The record's data (pjson) as JSON text by the tree's own writer;
    /// empty where the transfer carried none, or bytes that are no pjson.
    pub data: String,
}

pub fn transfer_row(r: &r_tokens::TransferRecord) -> TransferRow {
    let address =
        |a: &psibase::services::tokens::Address| (a.trustee, a.beneficiary, a.kind.0, a.tag.0);
    TransferRow {
        seq: r.seq.0,
        time: (r.seq.0 >> 32) as u32,
        token_id: r.token_id,
        from: address(&r.from),
        to: address(&r.to),
        amount: r.amount,
        flags: r.flags.0,
        by: r.by,
        memo: r.memo.clone(),
        data: if r.data.is_empty() {
            String::new()
        } else {
            psio::pjson_json::to_json(&r.data).unwrap_or_default()
        },
    }
}

/// The header the node puts on a request it hands on from another app's
/// host, naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// The folder of the app's files that holds its pages.
pub const SITE_FOLDER: &str = "site";

/// The most rows of one page, and the rows when `first` is not given.
pub const MAX_ROWS: usize = 100;

pub fn page_size(first: Option<i32>) -> usize {
    first.map_or(MAX_ROWS, |n| (n.max(0) as usize).min(MAX_ROWS))
}

#[psibase::service(name = "ex+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::reader::Reader;
    use crate::{page_size, MAX_ROWS};
    use async_graphql::connection::{Connection, Edge};
    use async_graphql::*;
    use async_graphql::{Error, Result};
    use core::cell::RefCell;
    use ex::math::{self, ASK, BID};
    use ex::rules::{self, paid_row, Act, OrderIn, World};
    use ex::tables::*;
    use ex::trial::Trial;
    use psibase::services::http_server;
    use psibase::services::tokens::{Address, Seq, Wrapper as Tokens};
    use psibase::*;

    const EX: AccountNumber = ex::Wrapper::SERVICE;

    /// A table of the index service `ex+2`, read where its index thread
    /// keeps it: the thread's own database, which the `db` service opens
    /// read only for the other accounts of the same app.
    fn indexed<R: TableRecord, T: Table<R>>() -> T {
        let db = DbId::events(ex::index::THREAD).expect("an index thread");
        let prefix = psio::to_key(&(ex::index::SERVICE, T::TABLE_INDEX));
        // Asked of the `db` service by name: the library's own open sends
        // only the chain's databases there and asks the node itself for an
        // index thread's, which the node gives a privileged service only
        // (CONTRACT-NOTES, "ex+2").
        let handle = psibase::services::db::Wrapper::call().open(db, prefix, KvMode::Read as u8);
        T::from_handle(KvHandle::import(handle))
    }

    /// The head block's time, in seconds.
    fn now() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
            .map_or(0, |status| status.current.time.ticks())
    }

    fn seconds(interval: Interval) -> u32 {
        ex_index::INTERVALS[interval as usize]
    }

    fn px(p: ex::Px) -> Px {
        Px {
            m: p.m,
            x: p.x as i32,
        }
    }

    fn candle_of(c: &ex_index::tables::CandleRow) -> Candle {
        Candle {
            start: c.start,
            open: px(c.open),
            high: px(c.high),
            low: px(c.low),
            close: px(c.close),
            base: c.base,
            quote: c.quote,
            trades: c.trades as i32,
        }
    }

    fn trade_of(market: u32, t: &ex_index::tape::TapeTrade) -> Trade {
        Trade {
            seq: t.seq,
            market,
            side: side_of(t.side.side()),
            base: t.base,
            quote: t.quote,
            px: px(t.px.into()),
            time: t.time,
            cover: t.side.cover(),
        }
    }

    /// A market's tape: the ONE row `ex+2` keeps of it, a ring
    /// (`ex_index::tape`, actions.md list (16)); none before the market's
    /// first trade. `trades` reads that one row by its key, 8,174 bytes
    /// under 15 of key, and nothing else of the tape.
    fn tape_of(market: u32) -> Option<ex_index::tables::TapeRow> {
        indexed::<_, ex_index::tables::TapeTable>()
            .get_index_pk()
            .get(&market)
    }

    /// How many rows of a list of at most `most` were asked for.
    fn last_of(last: Option<i32>, most: usize) -> usize {
        last.map_or(most, |n| (n.max(0) as usize).min(most))
    }
    const NOT_A_CURSOR: &str = "not a cursor of this list";

    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum Side {
        Buy,
        Sell,
    }
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum OrderKind {
        Standard,
        PostOnly,
        Lend,
    }
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum Mode {
        Spot,
        Margin,
    }

    /// 60, 300, 900, 3600, 14400, 86400 seconds.
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum Interval {
        M1,
        M5,
        M15,
        H1,
        H4,
        D1,
    }

    /// A pool over one interval, kept by `ex+2`.
    #[derive(SimpleObject)]
    struct PoolPoint {
        start: u32,
        base: u64,
        quote: u64,
        shares: u64,
        fee_base: u64,
        fee_quote: u64,
    }

    /// STAGE 2 (always empty in stage 1).
    #[derive(SimpleObject)]
    struct RatePoint {
        start: u32,
        token: u32,
        rate_ppm: u32,
        borrowed: u64,
        lendable: u64,
    }

    fn side_of(wire: u8) -> Side {
        if wire == 0 {
            Side::Buy
        } else {
            Side::Sell
        }
    }
    /// The kind as placed, whatever the row keeps for a margin order
    /// (the model's `placed_kind`).
    fn kind_of(wire: u8) -> OrderKind {
        match ex::margin::placed_kind(wire).0 {
            0 => OrderKind::Standard,
            1 => OrderKind::PostOnly,
            _ => OrderKind::Lend,
        }
    }

    #[derive(SimpleObject, Clone, Copy)]
    struct Price {
        m: i32,
        x: i32,
    }
    fn price(p: math::Price) -> Price {
        Price {
            m: p.m as i32,
            x: p.x as i32,
        }
    }

    /// A price reached (list 14): `m * 2^x` quote atoms per base atom,
    /// `2^31 <= m < 2^32`.
    #[derive(SimpleObject, Clone, Copy)]
    struct Px {
        m: u32,
        x: i32,
    }

    #[derive(SimpleObject, Clone, Copy)]
    struct Ratio {
        quote: u64,
        base: u64,
    }
    #[derive(InputObject)]
    struct RatioInput {
        quote: u64,
        base: u64,
    }
    #[derive(SimpleObject, Clone, Copy, Default)]
    struct Pair {
        base: u64,
        quote: u64,
    }
    fn pair(p: (u64, u64)) -> Pair {
        Pair {
            base: p.0,
            quote: p.1,
        }
    }

    #[derive(SimpleObject)]
    struct Config {
        grid_bits: i32,
        max_levels: i32,
        /// The least a take may hand over, in atoms of the token it pays
        /// with: `max(1, minTake)`, and never more than one whole token.
        min_take: u64,
        /// STAGE 2: false.
        margin_open: bool,
        /// The parts open (rule 20), and the parts this build has.
        open: u32,
        built: u32,
        /// The figures a new market starts with (rule 21, market 0).
        defaults: Params,
    }

    /// A market's figures (`MarginParams`), every one by its name.
    #[derive(SimpleObject)]
    struct Params {
        speed_ppm: u32,
        slow_window: u32,
        exit_rate_ppm: u32,
        exit_day: u32,
        exit_gap_cap: u32,
        exit_generations_max: u32,
        surcharge_cap_ppm: u32,
        deviation_floor_ppm: u32,
        open_margin_ppm: u32,
        maint_margin_ppm: u32,
        penalty_ppm: u32,
        debt_limit_ppm: u32,
        step_cap_ppm: u32,
        steps_max: u32,
        min_borrow: u32,
        rate_period: u32,
        rate_gain_ppm: u32,
        rate_max_step_ppm: u32,
        rate_target_ppm: u32,
        rate_floor_ppm: u32,
        rate_ceiling_ppm: u32,
        rate_initial_ppm: u32,
        rate_catchup_max: u32,
        cover_min: u32,
        chase_window: u32,
        sweep: u32,
        rounding_atoms: u32,
        rounding_debt: u32,
        collect_most: u32,
    }

    fn params_of(p: &ex::MarginParams) -> Params {
        Params {
            speed_ppm: p.speedPpm,
            slow_window: p.slowWindow,
            exit_rate_ppm: p.exitRatePpm,
            exit_day: p.exitDay,
            exit_gap_cap: p.exitGapCap,
            exit_generations_max: p.exitGenerationsMax,
            surcharge_cap_ppm: p.surchargeCapPpm,
            deviation_floor_ppm: p.deviationFloorPpm,
            open_margin_ppm: p.openMarginPpm,
            maint_margin_ppm: p.maintMarginPpm,
            penalty_ppm: p.penaltyPpm,
            debt_limit_ppm: p.debtLimitPpm,
            step_cap_ppm: p.stepCapPpm,
            steps_max: p.stepsMax,
            min_borrow: p.minBorrow,
            rate_period: p.ratePeriod,
            rate_gain_ppm: p.rateGainPpm,
            rate_max_step_ppm: p.rateMaxStepPpm,
            rate_target_ppm: p.rateTargetPpm,
            rate_floor_ppm: p.rateFloorPpm,
            rate_ceiling_ppm: p.rateCeilingPpm,
            rate_initial_ppm: p.rateInitialPpm,
            rate_catchup_max: p.rateCatchupMax,
            cover_min: p.coverMin,
            chase_window: p.chaseWindow,
            sweep: p.sweep,
            rounding_atoms: p.roundingAtoms,
            rounding_debt: p.roundingDebt,
            collect_most: p.collectMost,
        }
    }

    /// A market's clock as its last clock step left it (the row), and what
    /// follows from it: one deviation, and the two limits of the pool as it
    /// stands (0 and 0 while the protections are closed). The numbers that
    /// have a sign or more than 64 bits are decimal digits.
    #[derive(SimpleObject)]
    struct Clock {
        time: u32,
        slow: String,
        variance: String,
        sample: String,
        sum: String,
        deviation: u64,
        /// The pool's base reserve at which a sell's pool leg stops.
        sell_limit: u64,
        /// The pool's quote reserve at which a buy's pool leg stops.
        buy_limit: u64,
    }

    /// A market's surcharge pots: what pool legs away from the average
    /// paid above the market's fee. Counted in a share's worth.
    #[derive(SimpleObject)]
    struct Pot {
        base: u64,
        quote: u64,
    }

    #[derive(SimpleObject)]
    struct Pool {
        base: u64,
        quote: u64,
        fee_base: u64,
        fee_quote: u64,
        shares: u64,
        /// The kept product every pool leg is priced from (`PoolRow.k`): a
        /// number of up to 128 bits, as text.
        product: String,
        per_share_base: Ratio,
        per_share_quote: Ratio,
    }

    /// A token's debt row of a market (`ex`'s `DebtRow`, whole, as event
    /// 11 says it). The five 128-bit figures are decimal digits.
    #[derive(SimpleObject)]
    struct Debt {
        token: u32,
        sd: String,
        shares: String,
        rate: String,
        rate_time: u32,
        time: u32,
        earned: String,
        residual: String,
        steps: u32,
    }

    /// What the person owes in one market: `ex`'s `PositionRow` BROUGHT TO
    /// DATE against its group's record (the model's read `position`), so
    /// that it is true whatever forced covers its group has had since the
    /// row was written. `units`, `answers`: decimal digits. `units` "0":
    /// its group was covered whole and nothing is owed; the row stays
    /// until its margin row has handed over what `owes` says.
    #[derive(SimpleObject)]
    struct Position {
        market: u32,
        token: u32,
        units: String,
        step: i32,
        principal: u64,
        cost: u64,
        /// The collateral a unit that a forced cover in part wrote on the
        /// group the loan is filed with, decimal digits of 256 bits; "0":
        /// none wrote one (the figure is the ladder's own of `step`), or
        /// the group was covered whole.
        ratio: String,
        /// What of the person's margin row of the market stays the
        /// position's: its counted collateral; after a whole cover, its
        /// part of what the cover left, which is then free.
        keeps: u64,
        /// What that margin row has yet to hand the pool's row for the
        /// covers of its group: handed over at the person's next act in
        /// the market, or by anybody's action that collects.
        owes: u64,
        /// The units of its group it answers for: `units`; after a whole
        /// cover, what it stood at when the cover was made.
        answers: String,
        /// The forced covers of its group since its row was last written
        /// (0: none, and the four figures after it are 0); the tape's
        /// number and the time of the last of them; and the person's part
        /// of what they bought back (`repaid`) and of their charge, atoms
        /// of the token owed and of the collateral.
        covers: u32,
        seq: u64,
        time: u32,
        repaid: u64,
        charge: u64,
    }

    /// What the pool's row of one token can pay out (the model's read
    /// `payable`), atoms.
    #[derive(SimpleObject)]
    struct Payable {
        /// What the row holds.
        holds: u64,
        /// The most one action can have it pay right now: what it holds
        /// after the hand-overs one action may make. An action that needs
        /// more of the row is refused.
        now: u64,
        /// What it holds once every covered borrower has handed over and
        /// the orders are paid. A payment over this the pool cannot make
        /// whoever hands over: the rest is lent.
        once_all: u64,
    }

    /// The forced-cover price and time of a position (the model's read
    /// `coverLine`). The prices are of the SLOW AVERAGE (event 8), never
    /// of the pool's own price: a cover is due when the average passes
    /// `at`, falling for one who owes quote, rising for one who owes base.
    #[derive(SimpleObject)]
    struct CoverLine {
        /// The token owed.
        token: u32,
        /// The price at which some collateral is sold, as the two reserves
        /// of a pool of the market's kept product standing at it:
        /// `quote / base`.
        at: Pair,
        /// The same a day on, the rate standing and nothing else moving.
        in_a_day: Pair,
        /// When interest alone makes the cover due, the average, the pool
        /// and the rate standing: chain time. 0: not within a year.
        due_at: u32,
    }

    /// `coverLineAfter`'s action, a market order: `take`'s own arguments
    /// (the market is the read's).
    #[derive(InputObject)]
    struct TakeAction {
        #[graphql(default_with = "Mode::Spot")]
        mode: Mode,
        side: Side,
        amount: u64,
        worst_price: RatioInput,
        at_least: u64,
    }

    /// `coverLineAfter`'s action, a limit order: `placeLimit`'s own order
    /// (the market is the read's).
    #[derive(InputObject)]
    struct PlaceAction {
        #[graphql(default_with = "Mode::Spot")]
        mode: Mode,
        side: Side,
        amount: u64,
        limit: RatioInput,
        #[graphql(default_with = "OrderKind::Standard")]
        kind: OrderKind,
    }

    /// Which way a move goes. `TO_MARGIN`: from the person's spot row into
    /// their margin row of the market. `FROM_MARGIN`: out of the margin
    /// row to the spot row (`toSpot`). A withdrawal is that move and then
    /// the person's own transfer out of the spot row, which no line
    /// depends on: a page names `FROM_MARGIN` for a move back to spot and
    /// for a withdrawal alike.
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum MoveKind {
        ToMargin,
        FromMargin,
    }

    /// `coverLineAfter`'s action, a move of `amount` of `token` into or
    /// out of the person's margin row of the market.
    #[derive(InputObject)]
    struct MoveAction {
        kind: MoveKind,
        token: u32,
        amount: u64,
    }

    /// `coverLineAfter`'s action, the cancel of an order.
    #[derive(InputObject)]
    struct CancelAction {
        order: u64,
    }

    /// The action `coverLineAfter` tries: EXACTLY ONE of the four.
    #[derive(OneofObject)]
    enum OwnAction {
        Take(TakeAction),
        Place(PlaceAction),
        Move(MoveAction),
        Cancel(CancelAction),
    }

    /// What `coverLineAfter` answers, ONE of three: the action's refusal,
    /// in the action's own words, and then no line; or that the action
    /// WOULD COLLECT ONLY (`collects`: at the most one action may collect
    /// it would be accepted as a collection only, handing over for this
    /// many covered positions now, at least one, and doing nothing else of
    /// what was asked), and then no line either: none is the line after
    /// what was asked; or the line the person would have after it (none,
    /// with the two others none: nothing would be owed).
    #[derive(SimpleObject)]
    struct LineAfter {
        refused: Option<String>,
        collects: Option<u32>,
        line: Option<CoverLine>,
    }

    fn line_of(l: ex::cover::CoverLine) -> CoverLine {
        CoverLine {
            token: l.token,
            at: Pair {
                base: l.at.base,
                quote: l.at.quote,
            },
            in_a_day: Pair {
                base: l.in_a_day.base,
                quote: l.in_a_day.quote,
            },
            due_at: l.due_at,
        }
    }

    /// A no-chase row of a market (part 3). `top`, `low`: decimal digits
    /// of signed 64 bits.
    #[derive(SimpleObject)]
    struct Chase {
        token: u32,
        top: String,
        low: String,
        since: u32,
    }

    #[derive(SimpleObject)]
    #[graphql(complex)]
    struct Market {
        id: u32,
        base: u32,
        quote: u32,
        base_precision: i32,
        /// The quote token's precision as the market keeps it (a buy's least
        /// take is held to one whole quote token).
        quote_precision: i32,
        fee_ppm: u32,
        share_token: u32,
        /// The two names the market's maker gave; empty: none.
        base_name: String,
        quote_name: String,
        side_pool_of: Option<u32>,
        pool: Pool,
        /// The newest trade's (quote, base); null: no trade yet.
        last: Option<Px>,
        /// The price of the last trade before today 00:00 UTC.
        prev_close: Option<Px>,
        /// Today's candle; null: no trade today.
        day: Option<Candle>,
        best_bid: Option<Price>,
        best_ask: Option<Price>,
        minimum_at_bid: Option<u64>,
        minimum_at_ask: Option<u64>,
        /// Each of the three by the market's own key.
        clock: Option<Clock>,
        surcharge_pot: Pot,
        params: Params,
    }

    #[ComplexObject]
    impl Market {
        /// The market's no-chase rows, the base token's first: two rows
        /// of `ex` read by their keys (market, token), and only where this
        /// field is asked. A row whose window has ended is answered like
        /// any other (the reader tests `since + chaseWindow`).
        async fn chase(&self) -> Vec<Chase> {
            let rows = ChaseTable::with_service(EX);
            [self.base, self.quote]
                .iter()
                .filter_map(|token| rows.get_index_pk().get(&(self.id, *token)))
                .map(|c| Chase {
                    token: c.token,
                    top: c.top.to_string(),
                    low: c.low.to_string(),
                    since: c.since,
                })
                .collect()
        }

        /// The market's debt rows, the base token's first: one for each
        /// of its two tokens that has one. Two rows of `ex` read by their
        /// keys (market, token), and only where this field is asked.
        async fn debts(&self) -> Vec<Debt> {
            let rows = DebtTable::with_service(EX);
            [self.base, self.quote]
                .iter()
                .filter_map(|token| rows.get_index_pk().get(&(self.id, *token)))
                .map(|d| Debt {
                    token: d.token,
                    sd: d.sd.to_string(),
                    shares: d.shares.to_string(),
                    rate: d.rate.to_string(),
                    rate_time: d.rate_time,
                    time: d.time,
                    earned: d.earned.to_string(),
                    residual: d.residual.to_string(),
                    steps: d.steps,
                })
                .collect()
        }
    }

    #[derive(SimpleObject)]
    struct Level {
        side: Side,
        price: Price,
        generation: i32,
        remaining: u64,
        /// U128: decimal digits.
        shares: String,
        acc: String,
    }

    /// A record of a market's ring (list (16)): event 3 without
    /// `poolBase` and `levels`, which are in the event only.
    #[derive(SimpleObject)]
    struct Trade {
        seq: u64,
        market: u32,
        side: Side,
        base: u64,
        quote: u64,
        px: Px,
        time: u32,
        /// The row is a forced cover's (event 13): `side` BUY, one who
        /// owed the base was made to buy it; SELL, one who owed the quote
        /// had base sold; `px` is the cover's own average price, its fee
        /// in it. False: a trade (event 3).
        cover: bool,
    }
    /// What a line of the person's own history is.
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum LineKind {
        /// The person traded as the taker.
        Took,
        /// Proceeds of the person's orders were paid to them.
        Paid,
        /// The person entered the market's pool.
        Entered,
        /// The person left the market's pool.
        Exited,
        /// A margin placing of the person's traded nothing and borrowed.
        Borrowed,
        /// The person moved funds into or out of a margin account.
        Moved,
    }
    /// Where a move went.
    #[derive(Enum, Copy, Clone, Eq, PartialEq)]
    enum Destination {
        Margin,
        Spot,
    }
    /// One line of the person's own history: `ex+2`'s row of the account
    /// (`ex_index::person`). `n`: the line's number, from 0, over every
    /// line of the account ever written (the cursor of `me.history`). TOOK: `seq`, `side`, `base`,
    /// `quote`, `fee` and `px` are the trade's own (as on the tape);
    /// `order` is the order the placing left resting. PAID: `base` and
    /// `quote` are the proceeds paid, of each token; `order` is the one
    /// order paid, none: the orders of a `cancelAll`, summed. ENTERED,
    /// EXITED: `base` and `quote` are what was paid into the pool for the
    /// shares, or out of it for them. The tokens are the market's.
    /// BORROWED: `side` and `order` are the resting order's, `borrowed`
    /// what it borrowed; `base`, `quote`, `fee` 0. MOVED: `base` or `quote`
    /// is the atoms moved, under the token moved; `to` says where to.
    /// `mode`: MARGIN where the action paid from or into the person's
    /// margin account, or moved funds. `borrowed`, `repaid`: the action's
    /// transfers that were a loan, and those that paid one back, summed;
    /// `interest`: the part of `repaid` that was interest; `loanToken`:
    /// the token those three are atoms of, null: neither borrowed nor paid
    /// back. (`ex::index::Loan`.)
    #[derive(SimpleObject)]
    struct HistoryLine {
        n: u64,
        kind: LineKind,
        time: u32,
        market: u32,
        base_token: u32,
        quote_token: u32,
        side: Side,
        base: u64,
        quote: u64,
        fee: u64,
        px: Px,
        order: Option<u64>,
        seq: u64,
        mode: Mode,
        borrowed: u64,
        repaid: u64,
        interest: u64,
        loan_token: Option<u32>,
        to: Option<Destination>,
    }
    /// A market's records for the index service: handed over by `ex`, and
    /// indexed by `ex+2`. Both are read as of the block the query is
    /// answered at: equal unless a record was lost.
    #[derive(SimpleObject)]
    struct Indexed {
        handed: u64,
        done: u64,
    }
    #[derive(SimpleObject)]
    struct Candle {
        start: u32,
        open: Px,
        high: Px,
        low: Px,
        close: Px,
        base: u64,
        quote: u64,
        trades: i32,
    }

    #[derive(SimpleObject)]
    struct Order {
        id: u64,
        market: u32,
        side: Side,
        /// The kind as placed.
        kind: OrderKind,
        /// MARGIN: the order pays from and into the owner's margin account.
        mode: Mode,
        price: Price,
        generation: i32,
        shares: String,
        /// The level's figure when the order joined or was last paid.
        acc0: String,
        remaining: u64,
        claimable: u64,
        /// What a claim left unpaid on the order (covered borrowers being
        /// behind): the next claim pays it first.
        unpaid: u64,
        open: bool,
    }

    #[derive(SimpleObject, Default)]
    struct Quote {
        base: u64,
        quote: u64,
        fee: u64,
        at_most: u64,
        levels: i32,
        rests_at: Option<Price>,
        rests: u64,
        returned: u64,
        minimum: u64,
        reach: Option<Price>,
        refused: Option<String>,
        /// The part of `fee` that is the pool's protection (the
        /// surcharge: what the trade pays above the market's fee, kept in
        /// the market's pot), in the token the fee is paid in.
        surcharge: u64,
        /// The least a market order on this side must hand over, its fee
        /// with it, in atoms of the token it pays with (actions.md rule 9:
        /// the configuration's figure, held to one whole token).
        least_take: u64,
    }

    #[derive(SimpleObject)]
    struct Entry {
        shares: u64,
        sold: Pair,
        bought: Pair,
        fee: u64,
        paid_in: Pair,
        returned: Pair,
        price_before: Ratio,
        price_after: Ratio,
        levels: i32,
        whole: bool,
        refused: Option<String>,
    }

    #[derive(SimpleObject)]
    struct Audit {
        summed: Pair,
        unclaimed: Pair,
        held: Pair,
        levels_checked: i32,
        level_faults: i32,
        complete: bool,
        next: Option<String>,
    }

    /// A row of the token service by its four parts (service.schema `Address`).
    #[derive(SimpleObject)]
    #[graphql(name = "Address")]
    struct TransferAddress {
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: i32,
        tag: String,
    }
    /// service.schema `TokenTransfer`: a record of the token service's
    /// `transfersIn`, as it is. `time` is the seq's high half; `data` is the
    /// record's pjson as JSON text (empty: the transfer carried none).
    #[derive(SimpleObject)]
    struct TokenTransfer {
        seq: u64,
        time: u32,
        token_id: u32,
        from: TransferAddress,
        to: TransferAddress,
        amount: u64,
        flags: i32,
        by: AccountNumber,
        memo: String,
        data: String,
    }
    #[derive(SimpleObject)]
    struct TransferPage {
        rows: Vec<TokenTransfer>,
        up_to: u64,
        more: bool,
    }
    impl TokenTransfer {
        fn of(r: crate::TransferRow) -> TokenTransfer {
            let address =
                |(trustee, beneficiary, kind, tag): (AccountNumber, AccountNumber, u8, u64)| {
                    TransferAddress {
                        trustee,
                        beneficiary,
                        kind: kind as i32,
                        tag: tag.to_string(),
                    }
                };
            TokenTransfer {
                seq: r.seq,
                time: r.time,
                token_id: r.token_id,
                from: address(r.from),
                to: address(r.to),
                amount: r.amount,
                flags: r.flags as i32,
                by: r.by,
                memo: r.memo,
                data: r.data,
            }
        }
    }

    #[derive(InputObject)]
    struct OrderInput {
        market: u32,
        #[graphql(default_with = "Mode::Spot")]
        mode: Mode,
        side: Side,
        amount: u64,
        limit: RatioInput,
        #[graphql(default_with = "OrderKind::Standard")]
        kind: OrderKind,
    }

    /// What a row of the token service holds, asked as the trustee's sub-account.
    fn held(token: u32, at: Address) -> psibase::services::tokens::Escrow {
        Tokens::call().getEscrow(token, at)
    }

    fn config() -> ex::tables::ConfigRow {
        Reader::new().config()
    }

    fn best(market: u32, side: u8) -> Option<math::Price> {
        Reader::new().best(market, side).map(math::Price::from_rank)
    }

    fn market_of(m: &MarketRow) -> Market {
        let p = PoolTable::with_service(EX)
            .get_index_pk()
            .get(&m.id)
            .expect("a market has a pool");
        let tokens = TokenTable::with_service(EX);
        let share_of = |t: u32| {
            tokens
                .get_index_pk()
                .get(&t)
                .map(|r| r.share_of)
                .filter(|s| *s != 0)
        };
        let (bid, ask) = (best(m.id, BID), best(m.id, ASK));
        // What the index service keeps of the market: one row, and today's candle.
        let kept = indexed::<_, ex_index::tables::MarketTable>()
            .get_index_pk()
            .get(&m.id)
            .filter(|k| k.last_time != 0);
        let today = now() / ex_index::DAY;
        let traded_today = kept
            .as_ref()
            .is_some_and(|k| k.last_time / ex_index::DAY == today);
        let prev_close = kept.as_ref().and_then(|k| {
            if traded_today {
                (k.prev.m != 0).then_some(px(k.prev))
            } else {
                Some(px(k.last))
            }
        });
        let day = indexed::<_, ex_index::tables::CandleTable>()
            .get_index_pk()
            .get(&(m.id, ex_index::DAY, today * ex_index::DAY))
            .map(|c| candle_of(&c));
        // The protections' rows of the market, each by its key.
        let mut world = Reader::new();
        let figures = ex::two::params_of(&mut world, m.id);
        let open = world.config2().open;
        let pot = ex::two::pot_of(&mut world, m.id);
        let clock = world.clock(m.id).map(|c| {
            let limits = ex::two::limits(open, p.k, &c, &figures);
            Clock {
                time: c.time,
                slow: c.slow.to_string(),
                variance: c.variance.to_string(),
                sample: c.sample.to_string(),
                sum: c.sum.to_string(),
                deviation: ex::two::one_deviation(&c, &figures),
                sell_limit: limits[0],
                buy_limit: limits[1],
            }
        });
        Market {
            id: m.id,
            base: m.base,
            quote: m.quote,
            base_precision: m.bp as i32,
            quote_precision: m.qp as i32,
            fee_ppm: m.fee_ppm,
            share_token: m.share_token,
            base_name: m.base_name.clone().map_or(String::new(), |n| n.0),
            quote_name: m.quote_name.clone().map_or(String::new(), |n| n.0),
            side_pool_of: share_of(m.base).or_else(|| share_of(m.quote)),
            pool: Pool {
                base: p.x,
                quote: p.y,
                fee_base: p.fx,
                fee_quote: p.fy,
                shares: p.t,
                product: p.k.to_string(),
                // A share's worth: reserve, fee pot and surcharge pot.
                per_share_base: Ratio {
                    quote: p.x.saturating_add(p.fx).saturating_add(pot.base),
                    base: p.t,
                },
                per_share_quote: Ratio {
                    quote: p.y.saturating_add(p.fy).saturating_add(pot.quote),
                    base: p.t,
                },
            },
            clock,
            surcharge_pot: Pot {
                base: pot.base,
                quote: pot.quote,
            },
            params: params_of(&figures),
            last: kept.as_ref().map(|k| px(k.last)),
            prev_close,
            day,
            best_bid: bid.map(price),
            best_ask: ask.map(price),
            minimum_at_bid: bid.map(|b| math::minb(m.bp, b)),
            minimum_at_ask: ask.map(|a| math::minb(m.bp, a)),
        }
    }

    /// The occupied levels of a side, best first, from after `after`.
    fn levels(market: u32, side: u8, after: Option<u32>, limit: usize) -> Vec<BookRow> {
        let table = BookTable::with_service(EX);
        let index = table.get_index_pk();
        if side == BID {
            let top = after.map_or(u32::MAX, |r| r.wrapping_sub(1));
            if after == Some(0) {
                return Vec::new();
            }
            index
                .range((market, side, 0)..=(market, side, top))
                .rev()
                .take(limit)
                .collect()
        } else {
            let Some(bottom) = after.map_or(Some(0), |r| r.checked_add(1)) else {
                return Vec::new();
            };
            index
                .range((market, side, bottom)..=(market, side, u32::MAX))
                .take(limit)
                .collect()
        }
    }

    /// The price of the `max_levels`-th occupied level of the book a
    /// taker of `side` trades with; nothing where fewer hold orders.
    fn reach_of(market: u32, side: u8) -> Option<Price> {
        let n = config().max_levels as usize;
        let book = if side == math::BUY { ASK } else { BID };
        let rows = levels(market, book, None, n);
        (n > 0 && rows.len() == n).then(|| price(math::Price::from_rank(rows[n - 1].rank)))
    }

    fn order_of(o: &OrderRow) -> Option<Order> {
        let g = GenTable::with_service(EX)
            .get_index_pk()
            .get(&(o.market, o.side, o.rank, o.g))?;
        // SHOWN = PAID: "to collect" is what a claim pays the order now.
        let (remaining, claimable) = rules::order_pays(o, &g).ok()?;
        Some(Order {
            id: o.id,
            market: o.market,
            side: side_of(o.side),
            kind: kind_of(o.kind),
            mode: if ex::margin::placed_kind(o.kind).1 {
                Mode::Margin
            } else {
                Mode::Spot
            },
            price: price(math::Price::from_rank(o.rank)),
            generation: o.g as i32,
            shares: o.s.to_string(),
            acc0: o.acc0.to_string(),
            remaining,
            claimable,
            unpaid: o.unpaid,
            open: g.open,
        })
    }

    fn cursor<T: core::str::FromStr>(after: &Option<String>) -> Result<Option<T>> {
        match after {
            Some(text) => text.parse().map(Some).map_err(|_| Error::new(NOT_A_CURSOR)),
            None => Ok(None),
        }
    }

    /// The root. Each of its two fields is a root of its own.
    #[derive(Default)]
    pub struct Query {
        pub user: Option<AccountNumber>,
    }

    /// What everybody is told. NOTHING HERE READS THE CALLER.
    struct Public;

    /// What one account is told of itself.
    struct Me {
        user: AccountNumber,
    }

    #[Object]
    impl Query {
        async fn public(&self) -> Public {
            Public
        }

        async fn me(&self, user: AccountNumber) -> Result<Me> {
            if self.user != Some(user) {
                return Err(Error::new(format!(
                    "permission denied: this is answered to '{user}' only, signed in to ex"
                )));
            }
            Ok(Me { user })
        }
    }

    #[Object]
    impl Public {
        async fn config(&self) -> Config {
            Config {
                grid_bits: math::GRID_BITS as i32,
                max_levels: config().max_levels as i32,
                min_take: config().min_take,
                margin_open: Reader::new().config2().open & ex::two::part::MARGIN != 0,
                open: Reader::new().config2().open,
                built: ex::two::part::BUILT,
                defaults: params_of(&Reader::new().config2().defaults),
            }
        }

        async fn market(&self, id: u32) -> Option<Market> {
            MarketTable::with_service(EX)
                .get_index_pk()
                .get(&id)
                .map(|m| market_of(&m))
        }

        /// The markets, by id.
        async fn markets(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Market>> {
            let size = page_size(first);
            let from = cursor::<u32>(&after)?.map_or(Some(0), |id| id.checked_add(1));
            let mut rows: Vec<MarketRow> = match from {
                Some(from) => MarketTable::with_service(EX)
                    .get_index_pk()
                    .range(from..=u32::MAX)
                    .take(size + 1)
                    .collect(),
                None => Vec::new(),
            };
            let more = rows.len() > size;
            rows.truncate(size);
            let mut connection = Connection::new(after.is_some(), more);
            connection.edges.extend(
                rows.iter()
                    .map(|m| Edge::new(m.id.to_string(), market_of(m))),
            );
            Ok(connection)
        }

        /// Markets with these two tokens, either order: one per fee, by
        /// fee, from the pair index. A cursor is the fee.
        async fn markets_of(
            &self,
            a: u32,
            b: u32,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Market>> {
            let size = page_size(first);
            let (lo, hi) = (a.min(b), a.max(b));
            let from = cursor::<u32>(&after)?.map_or(Some(0), |fee| fee.checked_add(1));
            let mut rows: Vec<MarketRow> = match from {
                Some(from) => MarketTable::with_service(EX)
                    .get_index::<(u32, u32, u32)>(1)
                    .range((lo, hi, from)..=(lo, hi, u32::MAX))
                    .take(size + 1)
                    .collect(),
                None => Vec::new(),
            };
            let more = rows.len() > size;
            rows.truncate(size);
            let mut connection = Connection::new(after.is_some(), more);
            connection.edges.extend(
                rows.iter()
                    .map(|m| Edge::new(m.fee_ppm.to_string(), market_of(m))),
            );
            Ok(connection)
        }

        /// Markets one of whose tokens is `market`'s share token, by id,
        /// from the two indexes (base, market) and (quote, market). A
        /// cursor is the market's id.
        async fn side_pools_of(
            &self,
            market: u32,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Market>> {
            let size = page_size(first);
            let table = MarketTable::with_service(EX);
            let mut connection = Connection::new(after.is_some(), false);
            let Some(m) = table.get_index_pk().get(&market) else {
                return Ok(connection);
            };
            let Some(from) = cursor::<u32>(&after)?.map_or(Some(0), |id| id.checked_add(1)) else {
                return Ok(connection);
            };
            let t = m.share_token;
            let mut rows: Vec<MarketRow> = table
                .get_index::<(u32, u32)>(2)
                .range((t, from)..=(t, u32::MAX))
                .take(size + 1)
                .collect();
            rows.extend(
                table
                    .get_index::<(u32, u32)>(3)
                    .range((t, from)..=(t, u32::MAX))
                    .take(size + 1),
            );
            rows.sort_by_key(|m| m.id);
            connection.has_next_page = rows.len() > size;
            rows.truncate(size);
            connection.edges.extend(
                rows.iter()
                    .map(|m| Edge::new(m.id.to_string(), market_of(m))),
            );
            Ok(connection)
        }

        /// A side's levels, best first: the open generations with
        /// something left. A cursor is the level's rank.
        async fn book(
            &self,
            market: u32,
            side: Side,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Level>> {
            let size = page_size(first);
            let wire = side as u8;
            let mut rows = levels(market, wire, cursor::<u32>(&after)?, size + 1);
            let more = rows.len() > size;
            rows.truncate(size);
            let (heads, gens) = (LevelTable::with_service(EX), GenTable::with_service(EX));
            let mut connection = Connection::new(after.is_some(), more);
            for row in rows {
                let Some(head) = heads.get_index_pk().get(&(market, wire, row.rank)) else {
                    continue;
                };
                let Some(g) = gens.get_index_pk().get(&(market, wire, row.rank, head.g)) else {
                    continue;
                };
                if !g.open || g.r == 0 {
                    continue;
                }
                connection.edges.push(Edge::new(
                    row.rank.to_string(),
                    Level {
                        side,
                        price: price(math::Price::from_rank(row.rank)),
                        generation: g.g as i32,
                        remaining: g.r,
                        shares: g.s.to_string(),
                        acc: g.acc.to_string(),
                    },
                ));
            }
            Ok(connection)
        }

        /// Whether the index service has every record of a market: both
        /// counts are one row read each.
        async fn indexed(&self, market: u32) -> Indexed {
            Indexed {
                handed: PoolTable::with_service(EX)
                    .get_index_pk()
                    .get(&market)
                    .map_or(0, |p| p.handed),
                done: indexed::<_, ex_index::tables::MarketTable>()
                    .get_index_pk()
                    .get(&market)
                    .map_or(0, |m| m.records),
            }
        }

        /// A pool's points of one interval, newest first, at most 500.
        async fn pool_points(
            &self,
            market: u32,
            interval: Interval,
            last: Option<i32>,
            before: Option<u32>,
        ) -> Vec<PoolPoint> {
            let Some(top) = before.map_or(Some(u32::MAX), |b| b.checked_sub(1)) else {
                return Vec::new();
            };
            let iv = seconds(interval);
            indexed::<_, ex_index::tables::PointTable>()
                .get_index_pk()
                .range((market, iv, 0)..=(market, iv, top))
                .rev()
                .take(last_of(last, 500))
                .map(|p| PoolPoint {
                    start: p.start,
                    base: p.base,
                    quote: p.quote,
                    shares: p.shares,
                    fee_base: p.fee_base,
                    fee_quote: p.fee_quote,
                })
                .collect()
        }

        /// STAGE 2: always empty.
        async fn rate_points(
            &self,
            market: u32,
            token: u32,
            interval: Interval,
            last: Option<i32>,
            before: Option<u32>,
        ) -> Vec<RatePoint> {
            let _ = (market, token, interval, last, before);
            Vec::new()
        }

        /// The tape, newest first, at most 100 of the ring; `before`: a
        /// seq, for the page of older ones (empty once it is older than
        /// the ring's oldest). ONE row read: the market's ring.
        async fn trades(&self, market: u32, last: Option<i32>, before: Option<u64>) -> Vec<Trade> {
            let Some(tape) = tape_of(market) else {
                return Vec::new();
            };
            tape.page(before, last_of(last, MAX_ROWS))
                .iter()
                .map(|t| trade_of(market, t))
                .collect()
        }

        /// A market's candles of one interval, newest first, at most 500.
        async fn candles(
            &self,
            market: u32,
            interval: Interval,
            last: Option<i32>,
            before: Option<u32>,
        ) -> Vec<Candle> {
            let Some(top) = before.map_or(Some(u32::MAX), |b| b.checked_sub(1)) else {
                return Vec::new();
            };
            let iv = seconds(interval);
            indexed::<_, ex_index::tables::CandleTable>()
                .get_index_pk()
                .range((market, iv, 0)..=(market, iv, top))
                .rev()
                .take(last_of(last, 500))
                .map(|c| candle_of(&c))
                .collect()
        }

        /// How much of `token` the pool's row of `market` can pay out
        /// (`ex::cover::payable`): `holds`, what one action can have it
        /// pay right now, and what it holds once every covered borrower
        /// has handed over. None: no such market. Every row is read by
        /// its key: at most `collectMost` positions, each with its group's
        /// record and its margin row, on a copy that is dropped.
        async fn payable(&self, market: u32, token: u32) -> Option<Payable> {
            let world = RefCell::new(Reader::new().with_funds());
            let mut trial = Trial::new(&world);
            trial.market(market)?;
            let p = ex::cover::payable(&mut trial, market, token);
            Some(Payable {
                holds: p.holds,
                now: p.now,
                once_all: p.once_all,
            })
        }

        /// What an order would do now: the action's own rules, the
        /// sender's funds apart (nobody's are read here). With `atLeast`:
        /// a market order (`take`); without: `placeLimit`. A margin-mode
        /// order is quoted as the trade itself, for somebody who has the
        /// funds: no loan is said (nobody's is known here), and it is
        /// refused `margin not open` only where margin is not open.
        ///
        /// THE FORCED COVERS THE ACTION MAKES FIRST ARE IN IT: the run is
        /// the action's own (`ex::cover::covered`: the market's clock step
        /// with the covers time has made due, then the covers the trade
        /// itself would make due, then the trade), on a copy that is never
        /// written out. So it costs what the action costs, less its
        /// transfers: the token service is not asked for anything.
        async fn quote(&self, order: OrderInput, at_least: Option<u64>) -> Quote {
            let o = OrderIn {
                market: order.market,
                mode: order.mode as u8,
                side: order.side as u8,
                amount: order.amount,
                limit: math::Ratio {
                    quote: order.limit.quote,
                    base: order.limit.base,
                },
                kind: order.kind as u8,
            };
            let buy = o.side == math::BUY;
            let refused = |text: &str| Quote {
                refused: Some(text.to_string()),
                ..Default::default()
            };
            // AT THE TIME OF THE BLOCK THE QUERY ANSWERS AT. NO ROW'S FUNDS
            // ARE READ: nothing a quote says depends on them. The trade is
            // quoted for somebody who has the funds and makes no transfer
            // here; a cover's prices and amounts come from the pool's and
            // the book's own figures; and what the run's hand-overs move
            // between rows is on the copy alone.
            let world = RefCell::new(Reader::at(now()));
            let mut trial = Trial::new(&world);
            let (Some(m), Some(_)) = (trial.market(o.market), trial.pool(o.market)) else {
                return refused(rules::NO_MARKET);
            };
            let bp = m.bp;
            let back = math::back(buy, o.limit);
            let mut out = Quote {
                reach: reach_of(o.market, o.side),
                minimum: back.map_or(0, |g| math::minb(bp, g)),
                least_take: math::least_take(config().min_take, if buy { m.qp } else { bp }),
                ..Default::default()
            };
            // What the order takes from the spot row: the trade and what rests.
            let paid =
                |base: u64, quote: u64, fee: u64, rests: u64, at: Option<math::Price>| -> u64 {
                    if buy {
                        let resting =
                            at.map_or(0, |g| math::quote_ceil(rests, g).unwrap_or(u64::MAX));
                        quote.saturating_add(fee).saturating_add(resting)
                    } else {
                        // (A sell pays its fee in base, beside what it sells: actions.md rule 9,
                        // "a sell `amount + fee(amount)` base".)
                        base.saturating_add(fee).saturating_add(rests)
                    }
                };
            enum Done {
                Took(rules::TakeOut),
                Placed(rules::PlaceOut),
            }
            // The order's own effect, without the sender's payment. (The
            // actions' own order: the clock step, then margin's refusal,
            // then the argument checks.)
            let dry = |w: &mut Trial<Reader>| -> rules::R<Done> {
                let mut act = Act::new(w, o.market)?;
                act.dry = true;
                act.clock_step()?;
                if o.mode != 0 {
                    act.margin_checks(o.mode)?;
                }
                let done = match at_least {
                    Some(at_least) => {
                        rules::take_checks(0, o.side, o.amount, o.limit)?;
                        Done::Took(act.take(o.side, o.amount, o.limit, at_least)?)
                    }
                    None => {
                        rules::place_checks(&OrderIn { mode: 0, ..o })?;
                        Done::Placed(act.place(&o)?)
                    }
                };
                act.done()?;
                Ok(done)
            };
            // (A dry run pays nothing, so it is never at the most one action
            // may collect, `Act::row_pays`: it is the trade, or its refusal.
            // Were it ever a collection only, that is no quote of a trade.)
            let tried = ex::cover::covered(&mut trial, o.market, ex::cover::Kind::Action, &dry);
            let tried = tried.and_then(|did| did.done().ok_or(ex::cover::COLLECTS_ONLY));
            match tried {
                Ok(Done::Took(t)) => {
                    out.base = t.base;
                    out.quote = t.quote;
                    out.fee = t.fee;
                    out.surcharge = t.surcharge;
                    out.levels = t.levels as i32;
                    out.returned = o.amount - t.base;
                    out.at_most = paid(t.base, t.quote, t.fee, 0, None);
                }
                Ok(Done::Placed(p)) => {
                    out.base = p.base;
                    out.quote = p.quote;
                    out.fee = p.fee;
                    out.surcharge = p.surcharge;
                    out.levels = p.levels as i32;
                    out.rests_at = p.rests_at.map(price);
                    out.rests = p.rested;
                    out.returned = p.returned;
                    out.at_most = paid(p.base, p.quote, p.fee, p.rested, p.rests_at);
                    if let Some(g) = p.rests_at {
                        out.minimum = math::minb(bp, g);
                    }
                }
                Err(e) => out.refused = Some(e.to_string()),
            }
            out
        }

        /// What `enterPool` would do now, funds apart.
        async fn entry(&self, market: u32, base: u64, quote: u64) -> Entry {
            let empty = Ratio { quote: 0, base: 0 };
            let refused = |text: &str, before: Ratio| Entry {
                shares: 0,
                sold: Pair::default(),
                bought: Pair::default(),
                fee: 0,
                paid_in: Pair::default(),
                returned: Pair::default(),
                price_before: before,
                price_after: before,
                levels: 0,
                whole: false,
                refused: Some(text.to_string()),
            };
            // At the time of the block the query answers at, as `quote`.
            let mut world = Reader::at(now());
            let mut act = match Act::new(&mut world, market) {
                Ok(act) => act,
                Err(e) => return refused(e, empty),
            };
            act.dry = true;
            if let Err(e) = act.clock_step() {
                return refused(e, empty);
            }
            let before = Ratio {
                quote: act.p.y,
                base: act.p.x,
            };
            if base == 0 && quote == 0 {
                return refused("zero amount", before);
            }
            match act.enter(base, quote, 0) {
                Ok(e) => Entry {
                    shares: e.shares,
                    sold: pair(e.sold),
                    bought: pair(e.bought),
                    fee: e.fee,
                    paid_in: pair(e.paid_in),
                    returned: pair(e.returned),
                    price_before: before,
                    price_after: Ratio {
                        quote: act.p.y,
                        base: act.p.x,
                    },
                    levels: e.levels as i32,
                    whole: e.whole,
                    refused: None,
                },
                Err(e) => refused(e, before),
            }
        }

        /// I3 (and I2 for the levels walked), a page of levels at a time:
        /// `first` is the most generations walked before the page ends at
        /// the end of a level. `summed` is this page's; a reader adds the
        /// pages up and compares once `complete`. A cursor is
        /// `side.rank` of the last level walked.
        async fn audit(
            &self,
            market: u32,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Audit> {
            let size = page_size(first).max(1);
            let Some(m) = MarketTable::with_service(EX).get_index_pk().get(&market) else {
                return Err(Error::new("no market"));
            };
            let p = PoolTable::with_service(EX)
                .get_index_pk()
                .get(&market)
                .expect("a market has a pool");
            let from = match &after {
                Some(text) => {
                    let (side, rank) = text
                        .split_once('.')
                        .ok_or_else(|| Error::new(NOT_A_CURSOR))?;
                    let (side, rank): (u8, u32) = (
                        side.parse().map_err(|_| Error::new(NOT_A_CURSOR))?,
                        rank.parse().map_err(|_| Error::new(NOT_A_CURSOR))?,
                    );
                    (market, side, rank, u32::MAX)
                }
                None => (market, 0, 0, 0),
            };
            let table = GenTable::with_service(EX);
            let index = table.get_index_pk();
            let mut summed = (0u64, 0u64);
            let (mut checked, mut faults, mut walked) = (0i32, 0i32, 0usize);
            // The level being walked: (side, rank, sum of remaining).
            let mut level: Option<(u8, u32, u64)> = None;
            let mut next = None;
            let check = |l: (u8, u32, u64), checked: &mut i32, faults: &mut i32| {
                let token = if l.0 == BID { m.quote } else { m.base };
                *checked += 1;
                if held(token, rules::level_row(EX, market, l.0, l.1))
                    .amount
                    .value
                    != l.2
                {
                    *faults += 1;
                }
            };
            let mut complete = true;
            for g in index.range(from..=(market, u8::MAX, u32::MAX, u32::MAX)) {
                if after.is_some() && (g.side, g.rank) == (from.1, from.2) {
                    continue;
                }
                if level.is_some_and(|l| (l.0, l.1) != (g.side, g.rank)) {
                    let l = level.take().unwrap();
                    check(l, &mut checked, &mut faults);
                    if walked >= size {
                        next = Some(format!("{}.{}", l.0, l.1));
                        complete = false;
                        break;
                    }
                }
                let l = level.get_or_insert((g.side, g.rank, 0));
                l.2 += g.r;
                // A bid generation's proceeds are base, an ask generation's quote.
                if g.side == BID {
                    summed.0 += g.due;
                } else {
                    summed.1 += g.due;
                }
                walked += 1;
            }
            if let Some(l) = level {
                check(l, &mut checked, &mut faults);
            }
            let at = paid_row(EX, market);
            Ok(Audit {
                summed: pair(summed),
                unclaimed: Pair {
                    base: p.unclaimed_base,
                    quote: p.unclaimed_quote,
                },
                held: Pair {
                    base: held(m.base, at).amount.value,
                    quote: held(m.quote, at).amount.value,
                },
                levels_checked: checked,
                level_faults: faults,
                complete,
                next,
            })
        }
    }

    #[Object]
    impl Me {
        /// The person's orders (resting, and closed ones not yet claimed
        /// away), by id; of one market or of all. A cursor is the id.
        async fn orders(
            &self,
            market: Option<u32>,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Order>> {
            let size = page_size(first);
            let from = cursor::<u64>(&after)?.map_or(Some(0), |id| id.checked_add(1));
            let table = OrderTable::with_service(EX);
            let mut rows: Vec<OrderRow> = match (from, market) {
                (None, _) => Vec::new(),
                (Some(from), Some(market)) => table
                    .get_index::<(AccountNumber, u32, u64)>(1)
                    .range((self.user, market, from)..=(self.user, market, u64::MAX))
                    .take(size + 1)
                    .collect(),
                (Some(from), None) => table
                    .get_index::<(AccountNumber, u64)>(2)
                    .range((self.user, from)..=(self.user, u64::MAX))
                    .take(size + 1)
                    .collect(),
            };
            let more = rows.len() > size;
            rows.truncate(size);
            let mut connection = Connection::new(after.is_some(), more);
            connection.edges.extend(
                rows.iter()
                    .filter_map(|o| Some(Edge::new(o.id.to_string(), order_of(o)?))),
            );
            Ok(connection)
        }

        async fn order(&self, id: u64) -> Option<Order> {
            let o = OrderTable::with_service(EX).get_index_pk().get(&id)?;
            if o.owner != self.user {
                return None;
            }
            order_of(&o)
        }

        // (The person's exchange balances are not asked here: the wallet's
        // plugin says them, live, as `heldBy` of the exchange's own rows.)

        /// The person's transfers with `ex`, newest first: ONE call of the
        /// token service's range read for the pair, by ITS index (the
        /// party's list, the token's where one is named, and the pair's
        /// links for the counterparty); no row is read here. `upTo` is its
        /// `last`, `more` its `more`: a page may be short or empty with
        /// `more` true. Its refusal ends the query in its words.
        async fn transfers(
            &self,
            before: Option<u64>,
            limit: Option<i32>,
            token: Option<u32>,
        ) -> Result<TransferPage> {
            let limit = limit.map_or(MAX_ROWS as u32, |n| n.max(0) as u32);
            let page = r_tokens::Wrapper::call().transfersIn(
                EX,
                token,
                Some(self.user),
                Seq(before.unwrap_or(0)),
                limit,
            );
            Ok(TransferPage {
                rows: page
                    .transfers
                    .iter()
                    .map(|r| TokenTransfer::of(crate::transfer_row(r)))
                    .collect(),
                up_to: page.last.0,
                more: page.more,
            })
        }

        /// What the person did that no row of `ex` keeps: their trades as
        /// the taker and the payouts of their orders, newest first, at most
        /// 100; `before`: a line's `n`, for the page of older ones (empty
        /// once it is older than the oldest line kept). Rows of `ex+2`
        /// read by their keys, THE ACCOUNT THAT ASKS: this root is answered
        /// to `user` alone and the account is no argument here, so nobody
        /// is told another's. The account's head, then the lines of the
        /// page by a range of their keys (two where the page crosses the
        /// wrap): no row is read that is not answered. Each line's tokens
        /// are its market's: one row of `ex` read by its key for each
        /// market the lines name. A query reads the index as of the block
        /// it is answered at: a line is here as of its action's own block.
        ///
        /// THE MARGIN PART of a line (`mode`, `borrowed`, `repaid`,
        /// `interest`, `loanToken`, `to`) is a row of its own in `ex+2`
        /// under the line's key: read only where one of the six is asked,
        /// by the same ranges of keys as the lines, and a row counts for
        /// the line in its slot only where it carries that line's number.
        async fn history(
            &self,
            ctx: &Context<'_>,
            last: Option<i32>,
            before: Option<u64>,
        ) -> Vec<HistoryLine> {
            let asked = ["mode", "borrowed", "repaid", "interest", "loanToken", "to"]
                .iter()
                .any(|name| ctx.look_ahead().field(name).exists());
            let loans = indexed::<_, ex_index::tables::LoanTable>().get_index_pk();
            let Some(head) = indexed::<_, ex_index::tables::PersonTable>()
                .get_index_pk()
                .get(&self.user)
            else {
                return Vec::new();
            };
            let lines = indexed::<_, ex_index::tables::LineTable>().get_index_pk();
            let markets = MarketTable::with_service(EX);
            let mut tokens = std::collections::BTreeMap::new();
            let mut page = Vec::new();
            for run in ex_index::person::page(head.written, before, last_of(last, MAX_ROWS)) {
                let rows = lines
                    .range((self.user, run.low)..=(self.user, run.high))
                    .rev()
                    .take(run.rows());
                // slot -> the margin part kept there.
                let mut parts = std::collections::BTreeMap::new();
                if asked {
                    for part in loans.range((self.user, run.low)..=(self.user, run.high)) {
                        parts.insert(part.slot, part);
                    }
                }
                for row in rows {
                    let l = row.line;
                    let n = run.line(row.slot);
                    let part = parts.get(&row.slot).filter(|p| p.n == n);
                    let (base_token, quote_token) = *tokens.entry(l.market).or_insert_with(|| {
                        markets
                            .get_index_pk()
                            .get(&l.market)
                            .map_or((0, 0), |m| (m.base, m.quote))
                    });
                    page.push(HistoryLine {
                        n: run.line(row.slot),
                        kind: match l.kind {
                            ex::index::LINE_TOOK => LineKind::Took,
                            ex::index::LINE_ENTERED => LineKind::Entered,
                            ex::index::LINE_EXITED => LineKind::Exited,
                            ex::index::LINE_BORROWED => LineKind::Borrowed,
                            ex::index::LINE_MOVED => LineKind::Moved,
                            _ => LineKind::Paid,
                        },
                        time: l.time,
                        market: l.market,
                        base_token,
                        quote_token,
                        side: side_of(l.side),
                        base: l.base,
                        quote: l.quote,
                        fee: l.fee,
                        px: px(l.px.into()),
                        order: (l.order != 0).then_some(l.order),
                        seq: l.seq,
                        mode: if part.is_some() {
                            Mode::Margin
                        } else {
                            Mode::Spot
                        },
                        borrowed: part.map_or(0, |p| p.borrowed),
                        repaid: part.map_or(0, |p| p.repaid),
                        interest: part.map_or(0, |p| p.interest),
                        loan_token: part.map(|p| p.token).filter(|t| *t != 0),
                        // (A number that names no destination is no move's: `ex::index::to`.)
                        to: ex::index::to(part.map_or(0, |p| p.to)).map(|to| match to {
                            ex::index::To::Margin => Destination::Margin,
                            ex::index::To::Spot => Destination::Spot,
                        }),
                    });
                }
            }
            page
        }

        /// What the person owes: one row for each market in which they
        /// owe, by market; no row for a margin account that only holds
        /// funds. Rows of `ex`'s positions by a range of their OWN key
        /// (account, market), the account that asks: no index is added
        /// and no row is read that is not answered. A cursor is the
        /// market's id.
        ///
        /// EACH ROW IS BROUGHT TO DATE (`ex::cover::now_of`, the
        /// hand-over's own arithmetic; nothing is written): with it one
        /// row more is read by its key, the record of the group the loan
        /// is filed with (its step's row; after a whole cover, the record
        /// that cover left: two reads then).
        async fn margin(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> Result<Connection<String, Position>> {
            let size = page_size(first);
            let from = cursor::<u32>(&after)?.map_or(Some(0), |id| id.checked_add(1));
            let mut rows: Vec<PositionRow> = match from {
                None => Vec::new(),
                Some(from) => PositionTable::with_service(EX)
                    .get_index_pk()
                    .range((self.user, from)..=(self.user, u32::MAX))
                    .take(size + 1)
                    .collect(),
            };
            let more = rows.len() > size;
            rows.truncate(size);
            let mut connection = Connection::new(after.is_some(), more);
            let mut world = Reader::new();
            for p in &rows {
                let group = ex::cover::group_of(&mut world, p).map_err(Error::new)?;
                let now = ex::cover::now_of(p, &group).map_err(Error::new)?;
                // The figure a cover in part wrote on the group.
                let ratio = match &group {
                    ex::cover::Group::Live(step) => step.ratio,
                    ex::cover::Group::Closed(_) => [0; 4],
                };
                connection.edges.push(Edge::new(
                    p.market.to_string(),
                    Position {
                        market: p.market,
                        token: now.token,
                        units: now.units.to_string(),
                        step: now.step,
                        principal: now.principal,
                        cost: now.cost,
                        ratio: ex::margin::ratio_text(&ratio),
                        keeps: now.keeps,
                        owes: now.owes,
                        answers: now.answers.to_string(),
                        covers: now.covers,
                        seq: now.seq,
                        time: now.time,
                        repaid: now.repaid,
                        charge: now.charge,
                    },
                ));
            }
            Ok(connection)
        }

        /// The forced-cover price and time of the person's position in
        /// `market` (`ex::cover::cover_line`), at the time of the block the
        /// query answers at. None: nothing is owed there (no position, or
        /// its group was covered whole). Seven rows, each read by its key:
        /// the position, its group's record, the token's debt row, the
        /// market, its pool, its clock and its parameters.
        async fn cover_line(&self, market: u32) -> Result<Option<CoverLine>> {
            let mut world = Reader::new();
            let line =
                ex::cover::cover_line(&mut world, self.user, market, now()).map_err(Error::new)?;
            Ok(line.map(line_of))
        }

        /// THE FORCED-COVER LINE THE PERSON WOULD HAVE AFTER AN ACTION OF
        /// THEIR OWN in `market`, sent now; or that the action would
        /// collect only, and for how many (`collects`, no line: it is to
        /// be sent, and sent again); or that action's refusal
        /// (`ex::cover::cover_line_after`). The action is run by the very
        /// function the service's action runs, as this account, at the
        /// time of the block the query answers at, on a copy that is never
        /// written out: its funds are read, its covers are made, nothing
        /// is sent. It costs what the action costs.
        ///
        /// WHAT A PAGE MUST KNOW: the line is of the action done at the
        /// second the query answers at. The action a person then sends
        /// lands in a later block, and `coverLine` read after it is later
        /// still (a read is answered one second after the newest block):
        /// interest runs in the seconds between, so the line shown after
        /// the action can differ from this one by that interest (at 5% a
        /// year, about one part in a thousand million of its figures a
        /// second). With no interest between, the two are the same
        /// figures.
        async fn cover_line_after(&self, market: u32, action: OwnAction) -> LineAfter {
            use ex::cover::Tried;
            let ratio = |r: &RatioInput| math::Ratio {
                quote: r.quote,
                base: r.base,
            };
            let tried = match &action {
                OwnAction::Take(t) => Tried::Take {
                    mode: t.mode as u8,
                    side: t.side as u8,
                    amount: t.amount,
                    worst: ratio(&t.worst_price),
                    at_least: t.at_least,
                },
                OwnAction::Place(p) => Tried::Place(OrderIn {
                    market,
                    mode: p.mode as u8,
                    side: p.side as u8,
                    amount: p.amount,
                    limit: ratio(&p.limit),
                    kind: p.kind as u8,
                }),
                OwnAction::Move(m) => Tried::Move {
                    which: match m.kind {
                        MoveKind::ToMargin => ex::margin::Move::ToMargin,
                        // (Tried as the move back to the spot row. A
                        // withdrawal to the wallet takes the same funds
                        // out of the margin row and is refused for the
                        // same reasons: the answer is the same.)
                        MoveKind::FromMargin => ex::margin::Move::ToSpot,
                    },
                    token: m.token,
                    amount: m.amount,
                },
                OwnAction::Cancel(c) => Tried::Cancel { order: c.order },
            };
            let world = RefCell::new(Reader::at(now()).with_funds().sent_by(self.user));
            let mut trial = Trial::new(&world);
            use ex::cover::LineAfter as After;
            let (refused, collects, line) =
                match ex::cover::cover_line_after(&mut trial, market, &tried) {
                    Ok(After::Line(line)) => (None, None, line.map(line_of)),
                    Ok(After::Collects(n)) => (None, Some(n), None),
                    Err(why) => (Some(why.to_string()), None, None),
                };
            LineAfter {
                refused,
                collects,
                line,
            }
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // A session of another host, or a request another app's page made
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches(crate::VIA_HEADER));
        let user = (!via_another_app && request.host.eq_ignore_ascii_case(&format!("{EX}.{root}")))
            .then_some(user)
            .flatten();

        None.or_else(|| serve_graphql(&request, Query { user }))
            .or_else(|| serve_graphiql(&request))
            // Everything else is a file of the site: the folder `site` of this app's files in Files, which a
            // package install switches in the transaction that sets this service's code.
            .or_else(|| serve_site(&request, crate::SITE_FOLDER))
    }
}
