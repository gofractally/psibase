//! The queries of the market in the future price of disk
//! (`diskmarket+1`; `../../INTERFACE.md`).
//!
//! - `market`, `quote`, `pairQuote`, `series`, `settlements`, `params`:
//!   public.
//! - `position(account)`, `history(account)`, and the account's figures
//!   in `fundQuote` and `withdrawQuote`: for the account's own session
//!   on this service's host, and nobody else. Another app reads them
//!   through this app's plugin.
//!
//! A decimal has a twin ending `Units`: the whole number, as digits.
#![allow(non_snake_case)]

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// The most rows one page of the history holds.
pub const MAX_PAGE: usize = 100;
/// The most points of the chart one query gives.
pub const MAX_POINTS: usize = 500;
/// The most of an account's events its cost is folded from.
pub const MAX_COST_EVENTS: usize = 1000;
/// The span of `fees30d`, in seconds.
pub const FEE_SPAN: u32 = 30 * 86_400;

/// `units` of something with `places` decimal places, as a person reads it.
pub fn decimal(units: u64, places: u8) -> String {
    if places == 0 {
        return units.to_string();
    }
    let scale = 10u64.pow(places as u32);
    format!("{}.{:0width$}", units / scale, units % scale, width = places as usize)
}

#[psibase::service(name = "diskmarket+1")]
mod service {
    use crate::{decimal, FEE_SPAN, MAX_COST_EVENTS, MAX_PAGE, MAX_POINTS};
    use async_graphql::connection::{Connection, Edge};
    use async_graphql::*;
    use disk_market::tables::{MarketTable, Params, ParamsTable, PeriodTable, PositionTable, SettlementTable};
    use disk_market_core::cost::{self, kind, Cost, Move};
    use disk_market_core::{self as core, Holding, Rules, Terms, UNIT};
    use psibase::services::http_server;
    use psibase::services::tokens::Wrapper as Tokens;
    use psibase::services::virtual_server::{DiskIndex, Wrapper as VServer};
    use psibase::*;
    use serde_json::Value;

    const MARKET: AccountNumber = disk_market::MARKET;
    /// The decimal places of an amount of claims.
    const CLAIM_PLACES: u8 = 6;

    /// What is public of the billing token: what it takes to show an amount.
    #[derive(SimpleObject, Clone, Default)]
    struct TokenFacts {
        id: u32,
        precision: u8,
        /// The token's symbol; empty if it has none.
        symbol: String,
    }

    /// Everything a query reads first.
    struct State {
        params: Params,
        rules: Rules,
        period: core::Period,
        market: core::Market,
        token: TokenFacts,
        index: DiskIndex,
        block: u32,
        time: u32,
    }

    impl State {
        fn read() -> State {
            let params = ParamsTable::with_service(MARKET).get_index_pk().get(&()).unwrap_or_default();
            let p = PeriodTable::with_service(MARKET).get_index_pk().get(&()).unwrap_or_default();
            let m = MarketTable::with_service(MARKET).get_index_pk().get(&()).unwrap_or_default();
            let token = if p.token == 0 {
                TokenFacts::default()
            } else {
                Tokens::call().getToken(p.token).map_or(TokenFacts { id: p.token, ..TokenFacts::default() }, |t| TokenFacts {
                    id: p.token,
                    precision: t.precision,
                    symbol: if t.symbol.value == 0 { String::new() } else { t.symbol.to_string() },
                })
            };
            let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
            let head = kv_get::<StatusRow, _>(&native, &status_key()).ok().flatten().and_then(|status| status.head);
            let (block, time) = head.map_or((0, 0), |h| (h.header.blockNum, h.header.time.floor::<psibase::psio::time::Seconds>().ticks() as u32));
            State {
                rules: params.rules(),
                index: VServer::call_to(params.vserver).get_disk_index(),
                params,
                period: core::Period { number: p.number, start_block: p.start_block, end_block: p.end_block, k: p.k, index_start: p.index_start },
                market: core::Market { pairs: m.pairs, pool_tokens: m.pool_tokens, pool_long: m.pool_long, pool_short: m.pool_short, shares: m.shares, subsidy_shares: m.subsidy_shares, owed: m.owed, fees: m.fees },
                token,
                block,
                time,
            }
        }
        /// The cap: the period's, or what the first period's would be.
        fn k(&self) -> u64 {
            if self.period.number == 0 {
                self.rules.cap(self.index.index)
            } else {
                self.period.k
            }
        }
        fn price(&self) -> u64 {
            self.market.price_or(self.index.index, self.k())
        }
        fn short_price(&self) -> u64 {
            self.k().saturating_sub(self.price())
        }
        fn tokens(&self, units: u64) -> String {
            decimal(units, self.token.precision)
        }
        /// An account's holding as stored, and as it is once brought
        /// through the settlements it has not been through: (stored,
        /// brought, the payment that brings, settlements passed).
        fn holding(&self, account: AccountNumber) -> (Holding, u64, u32) {
            let row = PositionTable::with_service(MARKET).get_index_pk().get(&account);
            let mut h = row.map_or(Holding { period: self.period.number, ..Holding::default() }, |p| Holding { long: p.long, short: p.short, shares: p.shares, period: p.period });
            let (mut paid, mut passed) = (0u64, 0u32);
            let settlements = SettlementTable::with_service(MARKET);
            while h.period < self.period.number && (h.long > 0 || h.short > 0) {
                let Some(s) = settlements.get_index_pk().get(&h.period) else { break };
                let terms = Terms::of(&core::Settlement { period: s.period, block: s.block, time: s.time, index: s.index, k: s.k, k_next: s.k_next });
                paid = paid.saturating_add(terms.long_paid(h.long)).saturating_add(terms.short_paid(h.short));
                h.long = terms.kept(h.long);
                h.short = terms.kept(h.short);
                h.period += 1;
                passed += 1;
            }
            h.period = self.period.number;
            (h, paid, passed)
        }
    }

    fn claims(units: u64) -> String {
        decimal(units, CLAIM_PLACES)
    }

    fn digits(text: &str, what: &str) -> async_graphql::Result<u64> {
        text.trim().parse().map_err(|_| async_graphql::Error::new(format!("{what}: digits, a whole number of the smallest unit")))
    }

    /// The service's stored events, as the events service's rows.
    fn rows(query: String, params: Vec<String>) -> async_graphql::Result<Vec<Value>> {
        let json = psibase::services::r_events::Wrapper::call().sqlQuery(query, params.into_iter().map(Into::into).collect());
        serde_json::from_slice(&json).map_err(|_| async_graphql::Error::new("the stored events could not be read"))
    }

    fn number(row: &Value, field: &str) -> u64 {
        let value = &row[field];
        value.as_u64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(0)
    }

    #[derive(SimpleObject)]
    struct MarketView {
        /// The market has its first period: somebody has acted.
        started: bool,
        token: TokenFacts,
        /// The head block this was read at.
        block: u32,
        /// The price of disk averaged over `vserver`'s window, per MB.
        index: String,
        index_units: String,
        /// The price of disk now, per MB.
        spot: String,
        spot_units: String,
        index_window_blocks: u32,
        /// The highest price the market can express in this period, per MB.
        cap: String,
        cap_units: String,
        period: u32,
        period_start: u32,
        /// The period's last block.
        period_end: u32,
        blocks_left: u32,
        /// The period is over and nobody has acted since: the next action settles it.
        settlement_due: bool,
        /// The pool's price of the claim that gains when disk gets dearer (LONG), per MB.
        long_price: String,
        long_price_units: String,
        /// The price that follows for the claim that gains when disk gets cheaper (SHORT): the cap less it.
        short_price: String,
        short_price_units: String,
        pairs: String,
        pairs_units: String,
        /// LONG held outside the pool.
        open_long: String,
        open_long_units: String,
        open_short: String,
        open_short_units: String,
        pool_tokens: String,
        pool_tokens_units: String,
        pool_long: String,
        pool_long_units: String,
        pool_short: String,
        pool_short_units: String,
        /// The pool's size: its tokens and its claims at its own price.
        pool_value: String,
        pool_value_units: String,
        /// All shares of the pool, as digits.
        shares: String,
        /// What 1,000,000 share units are worth.
        share_value: String,
        share_value_units: String,
        subsidy_shares: String,
        subsidy_holder: AccountNumber,
        /// Fees the pool has kept since the start.
        fees_earned: String,
        fees_earned_units: String,
        /// Fees the pool kept in the last 30 days: `feesEarned` less what
        /// it stood at in the newest stored `marked` event that is 30
        /// days old or older (all of it while the market is younger).
        #[graphql(name = "fees30d")]
        fees_30d: String,
        #[graphql(name = "fees30dUnits")]
        fees_30d_units: String,
        /// Settlement payments holders have not collected.
        owed: String,
        owed_units: String,
        fee_ppm: u32,
        pair_fee_ppm: u32,
    }

    #[derive(SimpleObject, Default)]
    struct Quote {
        possible: bool,
        /// Why not, in words.
        reason: String,
        units: String,
        /// What the account pays (buying) or receives (selling).
        tokens: String,
        tokens_units: String,
        /// The pool's fee, within it.
        fee: String,
        fee_units: String,
        /// SHORT only: the collateral of the pairs made or unmade.
        collateral: String,
        collateral_units: String,
        /// `tokens` per MB.
        average_price: String,
        average_price_units: String,
        price_before: String,
        price_before_units: String,
        price_after: String,
        price_after_units: String,
        short_price_before: String,
        short_price_before_units: String,
        short_price_after: String,
        short_price_after_units: String,
    }

    #[derive(SimpleObject, Default)]
    struct PairQuote {
        tokens: String,
        tokens_units: String,
        fee: String,
        fee_units: String,
    }

    #[derive(SimpleObject, Default)]
    struct FundQuote {
        possible: bool,
        reason: String,
        /// The shares the amount gives.
        shares: String,
        pairs_made: String,
        pairs_made_units: String,
        /// The account's shares.
        shares_before: String,
        shares_after: String,
        all_shares: String,
        all_shares_after: String,
        /// The account's part of the pool, in ppm.
        part_before_ppm: u32,
        part_after_ppm: u32,
        value_before: String,
        value_before_units: String,
        value_after: String,
        value_after_units: String,
    }

    #[derive(SimpleObject, Default)]
    struct WithdrawQuote {
        possible: bool,
        reason: String,
        tokens: String,
        tokens_units: String,
        long_in_kind: String,
        long_in_kind_units: String,
        short_in_kind: String,
        short_in_kind_units: String,
        /// What comes in kind, at the pool's price.
        in_kind_value: String,
        in_kind_value_units: String,
        shares_after: String,
        part_after_ppm: u32,
        value_after: String,
        value_after_units: String,
    }

    #[derive(SimpleObject, Default)]
    struct Claim {
        units: String,
        units_units: String,
        /// What they cost, per MB.
        average_cost: String,
        average_cost_units: String,
        cost: String,
        cost_units: String,
        /// At the pool's price.
        value: String,
        value_units: String,
        value_at_index: String,
        value_at_index_units: String,
        /// `value` less `cost`; the sign is `gainNegative`.
        gain: String,
        gain_units: String,
        gain_negative: bool,
    }

    #[derive(SimpleObject, Default)]
    struct PositionView {
        /// What the service holds for the account, to spend here or take out.
        funds: String,
        funds_units: String,
        long: Claim,
        short: Claim,
        shares: String,
        part_ppm: u32,
        share_value: String,
        share_value_units: String,
        share_cost: String,
        share_cost_units: String,
        period: u32,
        /// Settlements the stored holding has not been through. The
        /// figures are as if it had.
        unsettled: u32,
        /// What `roll` would pay the account now.
        settlement_payment: String,
        settlement_payment_units: String,
        /// False: the account has more history than was read, and the costs are of the part read.
        cost_known: bool,
    }

    #[derive(SimpleObject)]
    struct Point {
        time: u32,
        block: u32,
        period: u32,
        index: String,
        index_units: String,
        cap: String,
        cap_units: String,
        long_price: String,
        long_price_units: String,
        short_price: String,
        short_price_units: String,
        pool_tokens_units: String,
        pool_long_units: String,
        pool_short_units: String,
        pool_value_units: String,
        pairs_units: String,
        shares: String,
        fees_units: String,
    }

    #[derive(SimpleObject)]
    struct Entry {
        id: String,
        /// `make`, `unmake`, `buyLong`, `sellLong`, `buyShort`, `sellShort`, `fund`, `withdraw`, `longInKind`, `shortInKind`, `settledLong`, `settledShort`, `subsidy`.
        kind: String,
        /// Claim units, or shares for `fund`, `withdraw` and `subsidy`.
        units: String,
        tokens: String,
        tokens_units: String,
        fee: String,
        fee_units: String,
        price: String,
        price_units: String,
        long: String,
        long_units: String,
        short: String,
        short_units: String,
        shares: String,
        period: u32,
        block: u32,
        time: u32,
    }

    #[derive(SimpleObject)]
    struct SettlementView {
        period: u32,
        block: u32,
        /// The block's time, in seconds.
        time: u32,
        index: String,
        index_units: String,
        cap: String,
        cap_units: String,
        cap_next: String,
        cap_next_units: String,
        /// What a LONG was worth, per MB: the index, never over the cap.
        long_worth: String,
        long_worth_units: String,
        short_worth: String,
        short_worth_units: String,
        /// The part of every holding kept into the next period.
        kept_ppm: u32,
        /// Paid per MB of LONG, and of SHORT.
        long_paid: String,
        long_paid_units: String,
        short_paid: String,
        short_paid_units: String,
    }

    fn entry(s: &State, row: &Value) -> Entry {
        let k = number(row, "kind") as u8;
        let t = |field: &str| (s.tokens(number(row, field)), number(row, field).to_string());
        let c = |field: &str| (claims(number(row, field)), number(row, field).to_string());
        let (tokens, tokens_units) = t("tokens");
        let (fee, fee_units) = t("fee");
        let (price, price_units) = t("price");
        let (long, long_units) = c("long");
        let (short, short_units) = c("short");
        Entry {
            id: number(row, "rowid").max(number(row, "ROWID")).to_string(),
            kind: kind::name(k).to_string(),
            units: number(row, "units").to_string(),
            tokens,
            tokens_units,
            fee,
            fee_units,
            price,
            price_units,
            long,
            long_units,
            short,
            short_units,
            shares: number(row, "shares").to_string(),
            period: number(row, "period") as u32,
            block: number(row, "block") as u32,
            time: number(row, "time") as u32,
        }
    }

    fn part_ppm(shares: u64, all: u64) -> u32 {
        if all == 0 {
            return 0;
        }
        (shares as u128 * 1_000_000 / all as u128) as u32
    }

    struct Query {
        /// The account whose session the request carries, on this
        /// service's own host; nobody otherwise.
        user: Option<AccountNumber>,
    }

    impl Query {
        fn only(&self, user: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(user) {
                return Err(async_graphql::Error::new(format!(
                    "permission denied: this is told to '{user}' only, signed in on the market's own host. Another app reads it through the market's plugin."
                )));
            }
            Ok(())
        }
    }

    #[Object]
    impl Query {
        /// The market now.
        async fn market(&self) -> async_graphql::Result<MarketView> {
            let s = State::read();
            let (m, k) = (s.market, s.k());
            let t = |units: u64| (s.tokens(units), units.to_string());
            let c = |units: u64| (claims(units), units.to_string());
            // Fees in the last 30 days: no row is kept for it; the stored
            // `marked` events carry the running total.
            let then = s.time.saturating_sub(FEE_SPAN);
            let old = rows(format!("SELECT fees FROM \"history.diskmarket.marked\" WHERE \"time\" <= {then} ORDER BY ROWID DESC LIMIT 1"), vec![])?;
            let fees_30d = m.fees.saturating_sub(old.first().map_or(0, |row| number(row, "fees")));
            let (index, index_units) = t(s.index.index);
            let (spot, spot_units) = t(s.index.spot);
            let (cap, cap_units) = t(k);
            let (long_price, long_price_units) = t(s.price());
            let (short_price, short_price_units) = t(s.short_price());
            let (pairs, pairs_units) = c(m.pairs);
            let (open_long, open_long_units) = c(m.open_long());
            let (open_short, open_short_units) = c(m.open_short());
            let (pool_tokens, pool_tokens_units) = t(m.pool_tokens);
            let (pool_long, pool_long_units) = c(m.pool_long);
            let (pool_short, pool_short_units) = c(m.pool_short);
            let (pool_value, pool_value_units) = t(m.value(k, s.index.index));
            let (share_value, share_value_units) = t(m.share_value(1_000_000, k, s.index.index));
            let (fees_earned, fees_earned_units) = t(m.fees);
            let (fees_30d, fees_30d_units) = t(fees_30d);
            let (owed, owed_units) = t(m.owed);
            let started = s.period.number != 0;
            Ok(MarketView {
                started,
                token: s.token.clone(),
                block: s.block,
                index,
                index_units,
                spot,
                spot_units,
                index_window_blocks: s.index.window_blocks,
                cap,
                cap_units,
                period: s.period.number,
                period_start: s.period.start_block,
                period_end: s.period.end_block,
                blocks_left: s.period.end_block.saturating_sub(s.block),
                settlement_due: started && s.block >= s.period.end_block,
                long_price,
                long_price_units,
                short_price,
                short_price_units,
                pairs,
                pairs_units,
                open_long,
                open_long_units,
                open_short,
                open_short_units,
                pool_tokens,
                pool_tokens_units,
                pool_long,
                pool_long_units,
                pool_short,
                pool_short_units,
                pool_value,
                pool_value_units,
                shares: m.shares.to_string(),
                share_value,
                share_value_units,
                subsidy_shares: m.subsidy_shares.to_string(),
                subsidy_holder: s.params.subsidy_holder,
                fees_earned,
                fees_earned_units,
                fees_30d,
                fees_30d_units,
                owed,
                owed_units,
                fee_ppm: s.params.fee_ppm,
                pair_fee_ppm: s.params.pair_fee_ppm,
            })
        }

        /// What buying or selling `units` (claim units, digits) of the
        /// claim that gains when disk gets dearer (`long`) or cheaper
        /// (`short`) would take or pay now.
        async fn quote(&self, side: String, buy: bool, units: String) -> async_graphql::Result<Quote> {
            let long = match side.as_str() {
                "long" => true,
                "short" => false,
                _ => return Err(async_graphql::Error::new("side: `long` (gains when disk gets dearer) or `short` (gains when it gets cheaper)")),
            };
            let units = digits(&units, "units")?;
            let s = State::read();
            let k = s.k();
            let mut m = s.market;
            // Somebody who holds what is sold.
            let mut h = Holding { long: units, short: units, ..Holding::default() };
            let t = |n: u64| (s.tokens(n), n.to_string());
            let (price_before, price_before_units) = t(s.price());
            let (short_price_before, short_price_before_units) = t(s.short_price());
            let traded = match (long, buy) {
                (true, true) => core::buy_long(&mut m, &mut h, &s.rules, units),
                (true, false) => core::sell_long(&mut m, &mut h, &s.rules, units),
                (false, true) => core::buy_short(&mut m, &mut h, k, &s.rules, units),
                (false, false) => core::sell_short(&mut m, &mut h, k, &s.rules, units),
            };
            let base = Quote { units: units.to_string(), price_before, price_before_units, short_price_before, short_price_before_units, ..Quote::default() };
            let trade = match traded {
                Ok(trade) => trade,
                Err(reason) => return Ok(Quote { reason: reason.to_string(), ..base }),
            };
            let after = m.price_or(s.index.index, k);
            let (tokens, tokens_units) = t(trade.tokens);
            let (fee, fee_units) = t(trade.fee + trade.pair_fee);
            let (collateral, collateral_units) = t(trade.collateral);
            let (average_price, average_price_units) = t(cost::average(trade.tokens, units));
            let (price_after, price_after_units) = t(after);
            let (short_price_after, short_price_after_units) = t(k.saturating_sub(after));
            Ok(Quote {
                possible: true,
                tokens,
                tokens_units,
                fee,
                fee_units,
                collateral,
                collateral_units,
                average_price,
                average_price_units,
                price_after,
                price_after_units,
                short_price_after,
                short_price_after_units,
                ..base
            })
        }

        /// What making `units` pairs takes now (unmaking them pays the same, less the fee).
        async fn pair_quote(&self, units: String) -> async_graphql::Result<PairQuote> {
            let units = digits(&units, "units")?;
            let s = State::read();
            let mut m = s.market;
            let trade = core::make(&mut m, &mut Holding::default(), s.k(), &s.rules, units).map_err(async_graphql::Error::new)?;
            Ok(PairQuote { tokens: s.tokens(trade.tokens), tokens_units: trade.tokens.to_string(), fee: s.tokens(trade.pair_fee), fee_units: trade.pair_fee.to_string() })
        }

        /// What putting `amount` tokens (digits) into the pool gives, and
        /// `account`'s share before and after.
        async fn fund_quote(&self, amount: String, account: Option<AccountNumber>) -> async_graphql::Result<FundQuote> {
            let amount = digits(&amount, "amount")?;
            let s = State::read();
            let k = s.k();
            let held = match account {
                Some(account) => {
                    self.only(account)?;
                    s.holding(account).0.shares
                }
                None => 0,
            };
            let mut m = s.market;
            let before = s.market.share_value(held, k, s.index.index);
            let base = FundQuote {
                shares_before: held.to_string(),
                all_shares: s.market.shares.to_string(),
                part_before_ppm: part_ppm(held, s.market.shares),
                value_before: s.tokens(before),
                value_before_units: before.to_string(),
                ..FundQuote::default()
            };
            let funded = match core::fund(&mut m, k, s.index.index, amount) {
                Ok(funded) => funded,
                Err(reason) => return Ok(FundQuote { reason: reason.to_string(), ..base }),
            };
            let after = m.share_value(held + funded.shares, k, s.index.index);
            Ok(FundQuote {
                possible: true,
                shares: funded.shares.to_string(),
                pairs_made: claims(funded.pairs),
                pairs_made_units: funded.pairs.to_string(),
                shares_after: (held + funded.shares).to_string(),
                all_shares_after: m.shares.to_string(),
                part_after_ppm: part_ppm(held + funded.shares, m.shares),
                value_after: s.tokens(after),
                value_after_units: after.to_string(),
                ..base
            })
        }

        /// What taking `shares` (digits) of the pool out pays, and
        /// `account`'s share after.
        async fn withdraw_quote(&self, shares: String, account: Option<AccountNumber>) -> async_graphql::Result<WithdrawQuote> {
            let shares = digits(&shares, "shares")?;
            let s = State::read();
            let k = s.k();
            let held = match account {
                Some(account) => {
                    self.only(account)?;
                    Some(s.holding(account).0.shares)
                }
                None => None,
            };
            if held.is_some_and(|held| held < shares) {
                return Ok(WithdrawQuote { reason: core::NOT_HELD_SHARES.to_string(), ..WithdrawQuote::default() });
            }
            let mut m = s.market;
            let w = match core::withdraw(&mut m, k, shares) {
                Ok(w) => w,
                Err(reason) => return Ok(WithdrawQuote { reason: reason.to_string(), ..WithdrawQuote::default() }),
            };
            let price = m.price_or(s.index.index, k).min(k);
            let in_kind = core::worth(w.long, price) + core::worth(w.short, k - price);
            let left = held.map_or(0, |held| held - shares);
            let after = m.share_value(left, k, s.index.index);
            Ok(WithdrawQuote {
                possible: true,
                reason: String::new(),
                tokens: s.tokens(w.tokens),
                tokens_units: w.tokens.to_string(),
                long_in_kind: claims(w.long),
                long_in_kind_units: w.long.to_string(),
                short_in_kind: claims(w.short),
                short_in_kind_units: w.short.to_string(),
                in_kind_value: s.tokens(in_kind),
                in_kind_value_units: in_kind.to_string(),
                shares_after: left.to_string(),
                part_after_ppm: part_ppm(left, m.shares),
                value_after: s.tokens(after),
                value_after_units: after.to_string(),
            })
        }

        /// What `account` holds here: its funds, its claims at what they
        /// cost and what they are worth now, and its share of the pool.
        async fn position(&self, account: AccountNumber) -> async_graphql::Result<PositionView> {
            self.only(account)?;
            let s = State::read();
            let k = s.k();
            let (h, payment, unsettled) = s.holding(account);
            let funds = if s.token.id == 0 { 0 } else { Tokens::call().getEscrow(s.token.id, disk_market::funds_of(account)).amount.value };
            // The cost: the account's own events, oldest first.
            let mut events = rows(
                format!("SELECT ROWID, * FROM \"history.diskmarket.moved\" WHERE account = ? ORDER BY ROWID DESC LIMIT {}", MAX_COST_EVENTS + 1),
                vec![account.to_string()],
            )?;
            let cost_known = events.len() <= MAX_COST_EVENTS;
            events.truncate(MAX_COST_EVENTS);
            events.reverse();
            let mut paid = Cost::of(
                &events
                    .iter()
                    .map(|row| Move {
                        kind: number(row, "kind") as u8,
                        units: number(row, "units"),
                        tokens: number(row, "tokens"),
                        price: number(row, "price"),
                        long: number(row, "long"),
                        short: number(row, "short"),
                        shares: number(row, "shares"),
                    })
                    .collect::<Vec<_>>(),
            );
            // A settlement the stored holding has not been through leaves
            // the part of the cost that the part kept stands for.
            let stored = PositionTable::with_service(MARKET).get_index_pk().get(&account);
            if let Some(stored) = stored.filter(|_| unsettled > 0) {
                paid.apply(&Move { kind: kind::SETTLED_LONG, units: stored.long, long: h.long, ..Move::default() });
                paid.apply(&Move { kind: kind::SETTLED_SHORT, units: stored.short, short: h.short, ..Move::default() });
            }
            let price = s.price().min(k);
            let mark = s.index.index.min(k);
            let claim = |units: u64, cost: u64, price: u64, mark: u64| {
                let value = core::worth(units, price);
                let at_index = core::worth(units, mark);
                let gain = value.abs_diff(cost);
                Claim {
                    units: claims(units),
                    units_units: units.to_string(),
                    average_cost: s.tokens(cost::average(cost, units)),
                    average_cost_units: cost::average(cost, units).to_string(),
                    cost: s.tokens(cost),
                    cost_units: cost.to_string(),
                    value: s.tokens(value),
                    value_units: value.to_string(),
                    value_at_index: s.tokens(at_index),
                    value_at_index_units: at_index.to_string(),
                    gain: s.tokens(gain),
                    gain_units: gain.to_string(),
                    gain_negative: value < cost,
                }
            };
            let share_value = s.market.share_value(h.shares, k, s.index.index);
            Ok(PositionView {
                funds: s.tokens(funds),
                funds_units: funds.to_string(),
                long: claim(h.long, paid.long, price, mark),
                short: claim(h.short, paid.short, k - price, k - mark),
                shares: h.shares.to_string(),
                part_ppm: part_ppm(h.shares, s.market.shares),
                share_value: s.tokens(share_value),
                share_value_units: share_value.to_string(),
                share_cost: s.tokens(paid.shares),
                share_cost_units: paid.shares.to_string(),
                period: s.period.number,
                unsettled,
                settlement_payment: s.tokens(payment),
                settlement_payment_units: payment.to_string(),
                cost_known,
            })
        }

        /// The chart: the newest `first` points (at most 500), oldest
        /// first, one for each `seconds` of time (the last stored
        /// `marked` event of each; 0 for every event).
        async fn series(&self, seconds: u32, first: Option<u32>) -> async_graphql::Result<Vec<Point>> {
            let s = State::read();
            let first = first.map_or(MAX_POINTS, |n| (n as usize).min(MAX_POINTS));
            let table = "\"history.diskmarket.marked\"";
            let query = if seconds == 0 {
                format!("SELECT ROWID, * FROM {table} ORDER BY ROWID DESC LIMIT {first}")
            } else {
                format!("SELECT ROWID, * FROM {table} WHERE ROWID IN (SELECT MAX(ROWID) FROM {table} GROUP BY \"time\" / {seconds}) ORDER BY ROWID DESC LIMIT {first}")
            };
            let mut found = rows(query, vec![])?;
            found.reverse();
            Ok(found
                .iter()
                .map(|row| {
                    let n = |field: &str| number(row, field);
                    let (k, price) = (n("k"), n("price"));
                    let m = core::Market { pairs: n("pairs"), pool_tokens: n("pool_tokens"), pool_long: n("pool_long"), pool_short: n("pool_short"), shares: n("shares"), ..core::Market::default() };
                    Point {
                        time: n("time") as u32,
                        block: n("block") as u32,
                        period: n("period") as u32,
                        index: s.tokens(n("disk_index")),
                        index_units: n("disk_index").to_string(),
                        cap: s.tokens(k),
                        cap_units: k.to_string(),
                        long_price: s.tokens(price),
                        long_price_units: price.to_string(),
                        short_price: s.tokens(k.saturating_sub(price)),
                        short_price_units: k.saturating_sub(price).to_string(),
                        pool_tokens_units: m.pool_tokens.to_string(),
                        pool_long_units: m.pool_long.to_string(),
                        pool_short_units: m.pool_short.to_string(),
                        pool_value_units: m.value(k, n("disk_index")).to_string(),
                        pairs_units: m.pairs.to_string(),
                        shares: m.shares.to_string(),
                        fees_units: n("fees").to_string(),
                    }
                })
                .collect())
        }

        /// `account`'s movements, newest first; `after` is an entry's `id`.
        async fn history(&self, account: AccountNumber, first: Option<i32>, after: Option<String>) -> async_graphql::Result<Connection<String, Entry>> {
            self.only(account)?;
            let s = State::read();
            let size = first.map_or(MAX_PAGE, |n| (n.max(0) as usize).min(MAX_PAGE));
            let before = match &after {
                Some(after) => format!(" AND ROWID < {}", after.parse::<u64>().map_err(|_| async_graphql::Error::new("not a place in the history"))?),
                None => String::new(),
            };
            let found = rows(
                format!("SELECT ROWID, * FROM \"history.diskmarket.moved\" WHERE account = ?{before} ORDER BY ROWID DESC LIMIT {}", size + 1),
                vec![account.to_string()],
            )?;
            let mut connection = Connection::new(after.is_some(), found.len() > size);
            connection.edges.extend(found.iter().take(size).map(|row| {
                let e = entry(&s, row);
                Edge::new(e.id.clone(), e)
            }));
            Ok(connection)
        }

        /// The newest settlements, newest first, at most 100.
        async fn settlements(&self, first: Option<u32>) -> Vec<SettlementView> {
            let s = State::read();
            let size = first.map_or(MAX_PAGE, |n| (n as usize).min(MAX_PAGE));
            let t = |units: u64| (s.tokens(units), units.to_string());
            SettlementTable::with_service(MARKET)
                .get_index_pk()
                .iter()
                .rev()
                .take(size)
                .map(|row| {
                    let terms = Terms::of(&core::Settlement { period: row.period, block: row.block, time: row.time, index: row.index, k: row.k, k_next: row.k_next });
                    let (index, index_units) = t(row.index);
                    let (cap, cap_units) = t(row.k);
                    let (cap_next, cap_next_units) = t(row.k_next);
                    let (long_worth, long_worth_units) = t(terms.long_worth);
                    let (short_worth, short_worth_units) = t(terms.short_worth);
                    let (long_paid, long_paid_units) = t(terms.long_paid(UNIT));
                    let (short_paid, short_paid_units) = t(terms.short_paid(UNIT));
                    SettlementView {
                        period: row.period,
                        block: row.block,
                        time: row.time,
                        index,
                        index_units,
                        cap,
                        cap_units,
                        cap_next,
                        cap_next_units,
                        long_worth,
                        long_worth_units,
                        short_worth,
                        short_worth_units,
                        kept_ppm: terms.kept_ppm() as u32,
                        long_paid,
                        long_paid_units,
                        short_paid,
                        short_paid_units,
                    }
                })
                .collect()
        }

        async fn params(&self) -> Params {
            State::read().params
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        assert_eq!(get_sender(), http_server::SERVICE, "permission denied: only 'http-server' may call serveSys");

        // Who is asking. A session counts on the market's own host only:
        // not on another account's host that reuses this server, and not
        // where the request came through another app's host (the node's
        // `/proxy/diskmarket/...`): that app's page is told what anybody is.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let own_host = format!("{MARKET}.{root}");
        let via = request.headers.iter().any(|header| header.matches(crate::VIA_HEADER));
        let user = (!via && request.host.eq_ignore_ascii_case(&own_host)).then_some(user).flatten();

        None.or_else(|| serve_graphql(&request, Query { user })).or_else(|| serve_graphiql(&request))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_amount_is_shown_in_its_tokens_places() {
        assert_eq!(super::decimal(1_234_567, 4), "123.4567");
        assert_eq!(super::decimal(5, 4), "0.0005");
        assert_eq!(super::decimal(5, 0), "5");
        assert_eq!(super::decimal(2_500_000, 6), "2.500000");
    }
}
