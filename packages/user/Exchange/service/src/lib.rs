//! Native Psibase exchange on the `tokens` ledger. A user's trading
//! balance is the address `{exchange, <user>, 16}`; what a book has
//! committed is `{exchange, exchange, 17, <market>}` (see `custody` and
//! `DESIGN-TOKENS.md`). Every movement the exchange makes is one
//! `tokens.transfer` between the two.
#![allow(non_snake_case)]
pub mod candles;
pub mod custody;
pub mod ledger;
pub mod math;
pub mod outbox;
pub mod stops;
pub mod tables;
// Actual-chain fixtures require the WASI tester; pure math tests also run on host.
#[cfg(all(test, target_family = "wasm"))]
mod tests;
pub mod trades;

#[psibase::service(name = "exchange", tables = "tables::tables")]
pub mod service {
    use crate::{
        custody::{not_held, state_of, FUNDS_TERMS, KIND_FUNDS},
        ledger::{give, take, take_to_exit, token_intact as token_solvent},
        math::*,
        tables::tables::*,
    };
    use exchange_core::events::activity as kinds;
    use psibase::{services::tokens::Wrapper as Tokens, *};
    const MAX_LOAN_PRICES: usize = 64;
    pub(crate) fn now() -> u64 {
        crate::outbox::now()
    }
    pub(crate) fn priority(high: bool, p: u64) -> u64 {
        assert!(p > 0 && p <= MAX_PRICE, "price range");
        if high {
            MAX_PRICE - p
        } else {
            p
        }
    }
    pub(crate) fn next() -> u64 {
        let t = ConfigTable::read_write();
        let mut c = t.get_index_pk().get(&()).expect("initialize exchange");
        let id = c.next;
        c.next = c.next.checked_add(1).expect("generation exhaustion");
        t.put(&c).unwrap();
        id
    }
    fn market(id: u64) -> Market {
        let m = MarketTable::read()
            .get_index_pk()
            .get(&id)
            .expect("unknown market");
        assert!(
            m.margin_enabled.is_some(),
            "legacy market requires explicit escrow migration"
        );
        m
    }
    fn save(m: &Market) {
        check(m);
        MarketTable::read_write().put(m).unwrap();
        crate::outbox::market(m);
    }
    // What a book has committed is cached per (market, token) in
    // EscrowTable and held in the ledger at `book_of(market)`. The two
    // differ only if the token's issuer recalled from the escrow. The
    // check is PER TOKEN (after origin/exchange-solvent-routing, John
    // Williamson): committing new funds needs the whole book intact;
    // paying out needs only the token paid to be intact, so the side of a
    // book an issuer did not touch can still be withdrawn. `take` and
    // `give` (crate::ledger) add up what the action owes and note which
    // of the two it needs; the checks and the transfers are made once, at
    // the action's end (`finish`). The check sees a change made from
    // OUTSIDE only; it cannot see an error of the exchange's own accounts
    // (see crate::ledger's text: nothing here sums them to the total).
    pub(crate) fn require_book(m: &Market) {
        crate::ledger::require_book(m.id);
    }
    /// The last thing every action does: the ledger checks and transfers
    /// it owes, then the events of what it changed.
    fn finish() {
        let (moved, held) = crate::ledger::settle();
        for (owner, market, token, kept, short) in held {
            let base = MarketTable::read()
                .get_index_pk()
                .get(&market)
                .is_some_and(|m| m.base == token);
            crate::outbox::did(
                owner,
                kinds::PAYOUT_HELD,
                market,
                base,
                0,
                kept,
                short,
                token as u64,
            );
        }
        crate::outbox::flush(moved);
    }
    /// The exchange comes to hold a token: it accepts it (a trustee holds
    /// only a token whose issuer's terms it accepted; where the issuer
    /// chooses its holders this fails in the issuer's words until it
    /// approved the exchange) and offers trading balances in it, so that a
    /// user's own deposit opens `{exchange, user, 16}`. Any token that is
    /// not cancelled: what its issuer may do to it is the risk of those
    /// who trade it. Done once per token: the exchange keeps a row saying
    /// so. WHAT IT COSTS THE EXCHANGE: nothing. The three rows it writes
    /// (the exchange's empty balance and its offer in the token ledger,
    /// this row) are written in the caller's transaction and never
    /// again, an empty balance gives its issuer nothing to take or
    /// freeze, and no later action reads or pays anything for a token
    /// nobody trades.
    fn list_token(token: u32) -> psibase::services::tokens::TokenRow {
        let t = Tokens::call().getToken(token).expect("unknown token");
        if let Some(why) = not_held(&t) {
            abort_message(why);
        }
        if OfferedTable::read().get_index_pk().get(&token).is_none() {
            Tokens::call().accept(token);
            Tokens::call().setOffer(token, KIND_FUNDS, Some(FUNDS_TERMS));
            OfferedTable::read_write().put(&Offered { token }).unwrap();
        }
        t
    }
    // Margin and lending are had in every market: those who lend and
    // borrow a token know what its issuer may do to it. What happens to
    // them if it does is the recourse rule (`ledger`).
    fn credit_assets(m: &Market) {
        assert!(
            m.margin_enabled == Some(true),
            "this market takes no credit"
        );
    }
    fn loan_rows(m: u64, long: bool) -> Vec<LoanBook> {
        LoanBookTable::read()
            .get_index_pk()
            .range((m, long, 0)..=(m, long, u64::MAX))
            .collect()
    }
    fn head(m: u64, long: bool) -> Option<Loan> {
        let r = LoanBookTable::read()
            .get_index_pk()
            .range((m, long, 0)..=(m, long, u64::MAX))
            .next()?;
        LoanTable::read().get_index_pk().get(&r.generation)
    }
    fn book_head(m: u64, bid: bool) -> Option<Pool> {
        let r = BookTable::read()
            .get_index_pk()
            .range((m, bid, 0)..=(m, bid, u64::MAX))
            .next()?;
        PoolTable::read().get_index_pk().get(&r.generation)
    }
    fn check(m: &Market) {
        assert!(
            m.x > 0 && m.y > 0 && m.k.get() > 0 && m.lp_supply > 0,
            "positive relay"
        );
        amount(m.x as u128);
        amount(m.y as u128);
        assert!(m.x as u128 * m.y as u128 >= m.k.get(), "protected product");
        let mut count = 0;
        for long in [true, false] {
            let mut u = if long { m.x } else { m.y };
            let mut face = 0;
            let mut total_c = 0;
            for r in loan_rows(m.id, long) {
                count += 1;
                assert!(count <= MAX_LOAN_PRICES, "credit price capacity");
                let g = LoanTable::read().get_index_pk().get(&r.generation).unwrap();
                assert!(g.active && g.units > 0, "active loan index");
                let c = mul(g.units, g.collateral_unit);
                let d = mul(g.units, g.face_unit);
                total_c = add(total_c, c);
                face = add(face, d);
                u = u.max(trigger(m.k.get(), long, g.price, m.base_lot, m.quote_tick));
                assert!(
                    recovery(m.k.get(), u, c) >= d,
                    "liquidation schedule undercovered"
                );
                u = add(u, c);
            }
            assert_eq!(
                face,
                if long { m.debt_quote } else { m.debt_base },
                "vault debt mismatch"
            );
        }
        for (f, d, s) in [
            (m.vault_base, m.debt_base, m.lending_base),
            (m.vault_quote, m.debt_quote, m.lending_quote),
        ] {
            add(f, d);
            assert!(d == 0 || s > 0, "unowned credit");
        }
    }
    fn due(m: &Market, long: bool) -> bool {
        head(m.id, long)
            .map(|g| {
                now() >= m.maturity
                    || (if long { m.x } else { m.y })
                        >= trigger(m.k.get(), long, g.price, m.base_lot, m.quote_tick)
            })
            .unwrap_or(false)
    }
    fn pending(m: &Market) -> bool {
        due(m, true) || due(m, false)
    }
    fn relay_swap(m: &mut Market, sell: bool, n: u64) -> u64 {
        let (u, v, out) = if sell {
            relay(m.k.get(), m.x, m.y, n)
        } else {
            relay(m.k.get(), m.y, m.x, n)
        };
        if sell {
            m.x = u;
            m.y = v
        } else {
            m.y = u;
            m.x = v
        }
        out
    }
    pub(crate) fn put_loan(g: &Loan) {
        LoanTable::read_write().put(g).unwrap();
        let table = LoanBookTable::read_write();
        let key = (g.market, g.long, priority(g.long, g.price));
        if g.active && g.units > 0 {
            table
                .put(&LoanBook {
                    market: g.market,
                    long: g.long,
                    priority: key.2,
                    generation: g.generation,
                })
                .unwrap();
        } else {
            table.erase(&key);
        }
    }
    fn close_head(m: &mut Market, long: bool) {
        assert!(due(m, long), "no due cohort");
        let mut g = head(m.id, long).unwrap();
        let c = mul(g.units, g.collateral_unit);
        let d = mul(g.units, g.face_unit);
        let out = relay_swap(m, long, c);
        assert!(out >= d, "liquidation certificate failed");
        if long {
            m.vault_quote = add(m.vault_quote, d);
            m.debt_quote -= d;
        } else {
            m.vault_base = add(m.vault_base, d);
            m.debt_base -= d;
        }
        g.active = false;
        g.original_units = g.units;
        g.original_surplus = out - d;
        g.surplus = out - d;
        put_loan(&g);
        crate::outbox::liquidated(m.id, long, g.price, c, d, out - d, g.original_units);
        crate::candles::record(m.id, long, c, out, now());
    }
    fn claim_loan(user: AccountNumber, m: &Market, long: bool, p: u64) -> u64 {
        let table = BorrowerTable::read_write();
        let key = (user, m.id, long, p);
        let Some(pos) = table.get_index_pk().get(&key) else {
            return 0;
        };
        let mut g = LoanTable::read()
            .get_index_pk()
            .get(&pos.generation)
            .unwrap();
        if g.active {
            return 0;
        }
        let paid = amount(exchange_core::claims::loan_claim(
            pos.units,
            g.original_surplus,
            g.original_units,
        ) as u128);
        g.units -= pos.units;
        g.surplus -= paid;
        give(user, m.id, if long { m.quote } else { m.base }, paid);
        if g.units == 0 { /* dust retained as non-withdrawable protocol reserve */ }
        LoanTable::read_write().put(&g).unwrap();
        table.erase(&key);
        crate::outbox::loan(&pos, true);
        crate::outbox::did(user, kinds::LOAN_CLAIMED, m.id, long, p, 0, paid, pos.units);
        paid
    }
    fn pool_save(p: &mut Pool) {
        let m = market(p.market);
        let lot = if p.bid {
            mul(p.price, m.quote_tick)
        } else {
            m.base_lot
        };
        p.active = p.active && p.shares > 0 && p.outgoing >= lot;
        PoolTable::read_write().put(p).unwrap();
        crate::outbox::level(p);
        let b = BookTable::read_write();
        let key = (p.market, p.bid, priority(p.bid, p.price));
        let existing = b.get_index_pk().get(&key);
        if existing
            .as_ref()
            .map(|r| r.generation != p.id)
            .unwrap_or(false)
        {
            return;
        }
        if p.active {
            if existing.is_none() {
                crate::stops::admit_book(m.id);
            }
            b.put(&Book {
                market: p.market,
                bid: p.bid,
                priority: key.2,
                generation: p.id,
            })
            .unwrap();
        } else {
            b.erase(&key);
        }
    }
    fn cancel_own(user: AccountNumber, m: &Market, bid: bool, p: u64) -> (u64, u64) {
        let table = MakerTable::read_write();
        let key = (user, m.id, bid, p);
        let pos = table
            .get_index_pk()
            .get(&key)
            .expect("no order at this price");
        let mut pool = PoolTable::read()
            .get_index_pk()
            .get(&pos.generation)
            .unwrap();
        // (exchange-core: the same functions an owner's client computes with.)
        let earned =
            exchange_core::claims::earned_scaled(pos.shares, pool.index.get(), pos.debt.get())
                .expect("order accounting");
        let paid = amount(earned / Q);
        let refund = amount(
            exchange_core::claims::remaining(pos.shares, pool.outgoing, pool.shares) as u128,
        );
        pool.outgoing -= refund;
        pool.incoming -= paid;
        pool.shares -= pos.shares;
        pool.dust = (pool.dust.get() + earned % Q).into();
        table.erase(&key);
        crate::outbox::order(&pos, true);
        crate::outbox::did(
            user,
            kinds::ORDER_CANCELLED,
            m.id,
            bid,
            p,
            refund,
            paid,
            pos.generation,
        );
        give(user, m.id, if bid { m.quote } else { m.base }, refund);
        give(user, m.id, if bid { m.base } else { m.quote }, paid);
        if pool.shares == 0 {
            pool.dust = (pool.incoming as u128 * Q).into();
        }
        pool_save(&mut pool);
        (refund, paid)
    }
    fn fill(m: &Market, user: AccountNumber, pool: &mut Pool, lots: u64) -> (u64, u64) {
        let (inlot, outlot) = if pool.bid {
            (m.base_lot, mul(pool.price, m.quote_tick))
        } else {
            (mul(pool.price, m.quote_tick), m.base_lot)
        };
        let input = mul(lots, inlot);
        let output = mul(lots, outlot);
        assert!(lots > 0 && output <= pool.outgoing, "fill volume");
        let scaled = input as u128 * Q;
        pool.index = (pool
            .index
            .get()
            .checked_add(scaled / pool.shares as u128)
            .expect("index overflow"))
        .into();
        assert!(
            pool.index.get() < (1_u128 << 80),
            "generation index limit; cancel and reopen"
        );
        pool.dust = (pool.dust.get() + scaled % pool.shares as u128).into();
        pool.incoming = add(pool.incoming, input);
        pool.outgoing -= output;
        pool_save(pool);
        give(user, m.id, if pool.bid { m.quote } else { m.base }, output);
        (input, output)
    }
    fn route(
        m: &mut Market,
        user: AccountNumber,
        sell: bool,
        amount_in: u64,
        min_out: u64,
        budget: u32,
        limit_price: Option<u64>,
        refund_unused: bool,
    ) -> (u64, u64, u32) {
        assert!(
            amount_in > 0 && budget > 0 && budget <= 256,
            "trade amount/event budget"
        );
        amount(amount_in as u128);
        take(user, m.id, if sell { m.base } else { m.quote }, amount_in);
        let (mut used, mut out, mut events) = (0, 0, 0);
        while events < budget {
            if pending(m) {
                let long = due(m, true);
                close_head(m, long);
                events += 1;
                continue;
            }
            if used == amount_in {
                break;
            }
            let mut barrier = MAX;
            let u = if sell { m.x } else { m.y };
            if let Some(mut p) = book_head(m.id, sell).filter(|p| {
                limit_price
                    .map(|lim| if sell { p.price >= lim } else { p.price <= lim })
                    .unwrap_or(true)
            }) {
                let h = book_trigger(m.k.get(), sell, p.price, m.base_lot, m.quote_tick);
                let (inlot, outlot) = if sell {
                    (m.base_lot, mul(p.price, m.quote_tick))
                } else {
                    (mul(p.price, m.quote_tick), m.base_lot)
                };
                let capacity = crate::stops::maker_input_capacity(&p);
                if capacity < inlot {
                    p.active = false;
                    pool_save(&mut p);
                    events += 1;
                    continue;
                }
                if u >= h && amount_in - used >= inlot {
                    let n = ((amount_in - used) / inlot)
                        .min(p.outgoing / outlot)
                        .min(capacity / inlot);
                    let (a, b) = fill(m, user, &mut p, n);
                    used += a;
                    out = add(out, b);
                    events += 1;
                    continue;
                }
                if amount_in - used >= inlot {
                    barrier = h;
                }
            }
            if let Some(g) = head(m.id, sell) {
                barrier = barrier.min(trigger(m.k.get(), sell, g.price, m.base_lot, m.quote_tick));
            }
            if let Some(lim) = limit_price {
                let h = book_trigger(m.k.get(), sell, lim, m.base_lot, m.quote_tick);
                if u >= h {
                    break;
                }
                barrier = barrier.min(h);
            }
            if barrier == MAX && u == MAX {
                break;
            }
            assert!(barrier > u, "router boundary");
            let step = (amount_in - used).min(barrier - u);
            let (nu, nv, received) = if sell {
                relay(m.k.get(), m.x, m.y, step)
            } else {
                relay(m.k.get(), m.y, m.x, step)
            };
            if let Some(lim) = limit_price {
                let priced = lim as u128 * m.quote_tick as u128;
                let good = if sell {
                    received as u128 * m.base_lot as u128 >= step as u128 * priced
                } else {
                    received as u128 * priced >= step as u128 * m.base_lot as u128
                };
                if !good {
                    break;
                }
            }
            if sell {
                m.x = nu;
                m.y = nv
            } else {
                m.y = nu;
                m.x = nv
            }
            give(user, m.id, if sell { m.quote } else { m.base }, received);
            used += step;
            out = add(out, received);
            events += 1;
        }
        if refund_unused {
            give(
                user,
                m.id,
                if sell { m.base } else { m.quote },
                amount_in - used,
            );
        }
        assert!(out >= min_out, "minimum output");
        if used > 0 {
            crate::outbox::traded(m.id, sell, used, out);
            crate::candles::record(m.id, sell, used, out, now());
        }
        (used, out, events)
    }

    #[action]
    fn init() {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "service initialization authority"
        );
        if ConfigTable::read().get_index_pk().get(&()).is_none() {
            ConfigTable::read_write().put(&Config { next: 1 }).unwrap();
        }
        // An account's history is read by its `owner` column (1), and
        // within one market by (owner, market) (2). Asking for an index
        // that is there changes nothing, so this may be run again: a
        // service that was installed before `activity` existed asks by
        // running `init` once more.
        let events = psibase::services::events::Wrapper::call();
        let activity = psibase::MethodNumber::from("activity");
        events.addIndex(
            psibase::services::events::EventDb::HistoryEvent,
            Wrapper::SERVICE,
            activity,
            1,
        );
        events.addCompositeIndex(
            psibase::services::events::EventDb::HistoryEvent,
            Wrapper::SERVICE,
            activity,
            1,
            2,
        );
    }
    /// Makes the exchange take deposits of a token: it accepts the token
    /// and offers trading balances in it in the token ledger. Anybody may
    /// call it, and it must be called before the first deposit of a token
    /// (a deposit opens `{exchange, user, 16}` under the offer). `create`
    /// does the same for its two tokens. A token the exchange does not
    /// hold (cancelled, or answered for by its issuer's service) is refused.
    #[action]
    fn offer(token: u32) {
        if OfferedTable::read().get_index_pk().get(&token).is_none() {
            list_token(token);
        }
    }
    /// The sender takes what a book owes it in a token and can pay now
    /// (`ledger::collect`): what was kept because the row or the sender's
    /// trading balance was frozen, or because the token's issuer's service
    /// answers for its transfers and the payment is made apart; and what
    /// was written down, once the row holds everything again. Answers what
    /// was paid. Refused while nothing can be paid.
    #[action]
    fn collect(market: u64, token: u32) -> u64 {
        let user = get_sender();
        let m = self::market(market);
        let (paid, short) = crate::ledger::collect(user, market, token);
        crate::outbox::did(
            user,
            kinds::PAYOUT_COLLECTED,
            market,
            m.base == token,
            0,
            0,
            paid,
            token as u64,
        );
        if short > 0 {
            crate::outbox::did(
                user,
                kinds::PAYOUT_HELD,
                market,
                m.base == token,
                0,
                0,
                short,
                token as u64,
            );
        }
        crate::outbox::flush(vec![(user, token, -(paid as i128))]);
        paid
    }
    /// Reads again what a market's two tokens are (firm, proxied,
    /// cancelled) and keeps it with the book. Anybody may send it. It is
    /// how a CANCELLATION is taken note of: until then an action that
    /// would pay the cancelled token is refused by the ledger; after it,
    /// what is owed in that token is written down and the other token is
    /// paid. (A token is cancelled for good, and firm for good.)
    #[action]
    fn assess(market: u64) {
        let m = self::market(market);
        for token in [m.base, m.quote] {
            let state = state_of(Tokens::call().getToken(token).as_ref());
            let table = EscrowTable::read_write();
            let mut row = table
                .get_index_pk()
                .get(&(market, token))
                .unwrap_or(Escrow {
                    market,
                    token,
                    balance: 0,
                    short: 0,
                    state,
                });
            if row.state != state {
                row.state = state;
                table.put(&row).unwrap();
            }
        }
    }
    fn do_create(
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        base_lot: u64,
        quote_tick: u64,
    ) -> u64 {
        assert!(
            base != quote && base_lot > 0 && quote_tick > 0,
            "market parameters"
        );
        assert!(
            base_amount >= base_lot && quote_amount >= quote_tick,
            "initial market depth"
        );
        amount(base_amount as u128);
        amount(quote_amount as u128);
        amount(base_lot as u128);
        amount(quote_tick as u128);
        let owner = get_sender();
        let id = next();
        // Both tokens are taken up, and what each is (firm, proxied) is
        // kept with the book, so that no action need ask again.
        for tid in [base, quote] {
            let state = state_of(Some(&list_token(tid)));
            EscrowTable::read_write()
                .put(&Escrow {
                    market: id,
                    token: tid,
                    balance: 0,
                    short: 0,
                    state,
                })
                .unwrap();
        }
        let margin_enabled = Some(true);
        take(owner, id, base, base_amount);
        take(owner, id, quote, quote_amount);
        crate::outbox::did(
            owner,
            kinds::MARKET_CREATED,
            id,
            false,
            0,
            base_amount,
            quote_amount,
            0,
        );
        let k = base_amount as u128 * quote_amount as u128;
        let shares = sqrt(k);
        assert!(shares > 1, "initial liquidity too small");
        let m = Market {
            id,
            base,
            quote,
            base_lot,
            quote_tick,
            x: base_amount,
            y: quote_amount,
            k: k.into(),
            lp_supply: shares,
            vault_base: 0,
            vault_quote: 0,
            debt_base: 0,
            debt_quote: 0,
            lending_base: 0,
            lending_quote: 0,
            maturity: now() + 30 * 86400,
            margin_enabled,
        };
        save(&m);
        crate::outbox::created(&m);
        let own = Liquidity {
            owner,
            market: id,
            shares: shares - 1,
        };
        LiquidityTable::read_write().put(&own).unwrap();
        crate::outbox::liquidity(&own);
        // One permanently locked share preserves a nonempty relay while every
        // actual LP can redeem their entire owned position after credit clears.
        LiquidityTable::read_write()
            .put(&Liquidity {
                owner: AccountNumber::new(0),
                market: id,
                shares: 1,
            })
            .unwrap();
        id
    }
    fn do_trade(
        market: u64,
        sell_base: bool,
        amount: u64,
        min_output: u64,
        max_events: u32,
    ) -> (u64, u64, u32) {
        let mut m = self::market(market);
        if crate::stops::armed(market) {
            assert!(
                amount > 0 && max_events > 0 && max_events <= 256,
                "trade amount/event budget"
            );
            crate::math::amount(amount as u128);
            let result = crate::stops::execute(
                &mut m,
                get_sender(),
                Some(crate::stops::Seed {
                    sell: sell_base,
                    input: amount,
                    limit: None,
                    min_output,
                    max_events,
                }),
                true,
            );
            save(&m);
            crate::outbox::did(
                get_sender(),
                kinds::TRADE,
                market,
                sell_base,
                0,
                result.0,
                result.1,
                0,
            );
            return result;
        }
        let result = route(
            &mut m,
            get_sender(),
            sell_base,
            amount,
            min_output,
            max_events,
            None,
            true,
        );
        save(&m);
        crate::outbox::did(
            get_sender(),
            kinds::TRADE,
            market,
            sell_base,
            0,
            result.0,
            result.1,
            0,
        );
        result
    }
    fn do_limit(market: u64, bid: bool, price: u64, amount: u64) -> u64 {
        assert!(amount > 0, "positive order");
        crate::math::amount(amount as u128);
        let mut m = self::market(market);
        priority(bid, price);
        let mut remaining = amount;
        mul(price, m.quote_tick);
        let crossing_relay = (if bid { m.y } else { m.x })
            < book_trigger(m.k.get(), !bid, price, m.base_lot, m.quote_tick);
        let crossing_book = book_head(market, !bid)
            .map(|p| {
                if bid {
                    price >= p.price
                } else {
                    price <= p.price
                }
            })
            .unwrap_or(false);
        let already_funded = crossing_relay || crossing_book;
        if already_funded {
            let (used, out, _) = if crate::stops::armed(market) {
                crate::stops::execute(
                    &mut m,
                    get_sender(),
                    Some(crate::stops::Seed {
                        sell: !bid,
                        input: amount,
                        limit: Some(price),
                        min_output: 0,
                        max_events: 1024,
                    }),
                    false,
                )
            } else {
                route(
                    &mut m,
                    get_sender(),
                    !bid,
                    amount,
                    0,
                    256,
                    Some(price),
                    false,
                )
            };
            remaining -= used;
            save(&m);
            // What crossed on the way in is the sender's execution as a
            // taker, within its limit.
            crate::outbox::did(
                get_sender(),
                kinds::TRADE,
                market,
                !bid,
                price,
                used,
                out,
                0,
            );
        }
        let lot = if bid {
            mul(price, m.quote_tick)
        } else {
            m.base_lot
        };
        if remaining < lot {
            if already_funded {
                give(
                    get_sender(),
                    m.id,
                    if bid { m.quote } else { m.base },
                    remaining,
                );
            } else {
                panic!("order smaller than execution lot");
            }
            return 0;
        }
        if already_funded {
            let crosses_relay = (if bid { m.y } else { m.x })
                < book_trigger(m.k.get(), !bid, price, m.base_lot, m.quote_tick);
            let crosses_book = book_head(market, !bid)
                .map(|p| {
                    if bid {
                        price >= p.price
                    } else {
                        price <= p.price
                    }
                })
                .unwrap_or(false);
            if crosses_relay || crosses_book {
                // An opposite cascade or terminal output/precision bound can
                // change the final book after this seed's valid partial fill.
                // Return its unspent principal rather than post a crossing
                // order or retry an unbounded sequence of auctions.
                give(
                    get_sender(),
                    m.id,
                    if bid { m.quote } else { m.base },
                    remaining,
                );
                return 0;
            }
        }
        post_limit(market, bid, price, remaining, already_funded)
    }
    fn post_limit(market: u64, bid: bool, price: u64, amount: u64, already_funded: bool) -> u64 {
        let m = self::market(market);
        priority(bid, price);
        assert!(amount > 0, "positive order");
        let qprice = mul(price, m.quote_tick);
        assert!(
            (if bid { m.y } else { m.x })
                >= book_trigger(m.k.get(), !bid, price, m.base_lot, m.quote_tick),
            "limit event budget exhausted before reaching price"
        );
        if let Some(other) = book_head(m.id, !bid) {
            assert!(
                if bid {
                    price < other.price
                } else {
                    price > other.price
                },
                "crossing limit order: trade first"
            );
        }
        let user = get_sender();
        let key = (user, market, bid, price);
        if let Some(old) = MakerTable::read().get_index_pk().get(&key) {
            if !PoolTable::read()
                .get_index_pk()
                .get(&old.generation)
                .unwrap()
                .active
            {
                cancel_own(user, &m, bid, price);
            }
        }
        let bkey = (market, bid, priority(bid, price));
        let mut pool = if let Some(b) = BookTable::read().get_index_pk().get(&bkey) {
            PoolTable::read().get_index_pk().get(&b.generation).unwrap()
        } else {
            assert!(
                amount >= if bid { qprice } else { m.base_lot },
                "order smaller than execution lot"
            );
            Pool {
                id: next(),
                market,
                bid,
                price,
                outgoing: 0,
                incoming: 0,
                shares: 0,
                index: 0_u128.into(),
                dust: 0_u128.into(),
                active: true,
            }
        };
        let shares = if pool.shares == 0 {
            amount
        } else {
            crate::math::amount(amount as u128 * pool.shares as u128 / pool.outgoing as u128)
        };
        assert!(shares > 0, "order share precision");
        let mut pos = MakerTable::read()
            .get_index_pk()
            .get(&key)
            .unwrap_or(Maker {
                owner: user,
                market,
                bid,
                price,
                generation: pool.id,
                shares: 0,
                debt: 0_u128.into(),
            });
        assert_eq!(pos.generation, pool.id, "old generation");
        if !already_funded {
            take(user, m.id, if bid { m.quote } else { m.base }, amount);
        }
        pos.shares = add(pos.shares, shares);
        pos.debt = (pos
            .debt
            .get()
            .checked_add(shares as u128 * pool.index.get())
            .unwrap())
        .into();
        pool.shares = add(pool.shares, shares);
        pool.outgoing = add(pool.outgoing, amount);
        MakerTable::read_write().put(&pos).unwrap();
        crate::outbox::order(&pos, false);
        crate::outbox::did(
            user,
            kinds::ORDER_PLACED,
            m.id,
            bid,
            price,
            amount,
            0,
            pool.id,
        );
        pool_save(&mut pool);
        shares
    }
    fn do_cancel(market: u64, bid: bool, price: u64) -> (u64, u64) {
        cancel_own(get_sender(), &self::market(market), bid, price)
    }
    fn do_settle(market: u64, bid: bool, price: u64) -> u64 {
        let m = self::market(market);
        let key = (get_sender(), market, bid, price);
        let mut pos = MakerTable::read()
            .get_index_pk()
            .get(&key)
            .expect("no position");
        let mut pool = PoolTable::read()
            .get_index_pk()
            .get(&pos.generation)
            .unwrap();
        let paid = amount(
            exchange_core::claims::proceeds(pos.shares, pool.index.get(), pos.debt.get())
                .expect("order accounting") as u128,
        );
        pos.debt = (pos.debt.get() + paid as u128 * Q).into();
        pool.incoming -= paid;
        MakerTable::read_write().put(&pos).unwrap();
        crate::outbox::order(&pos, false);
        crate::outbox::did(
            get_sender(),
            kinds::ORDER_PROCEEDS,
            m.id,
            bid,
            price,
            0,
            paid,
            pos.generation,
        );
        PoolTable::read_write().put(&pool).unwrap();
        give(get_sender(), m.id, if bid { m.base } else { m.quote }, paid);
        paid
    }
    fn do_lend(market: u64, base: bool, amount: u64) -> u64 {
        let mut m = self::market(market);
        credit_assets(&m);
        let (f, d, s) = if base {
            (m.vault_base, m.debt_base, m.lending_base)
        } else {
            (m.vault_quote, m.debt_quote, m.lending_quote)
        };
        let n = if s == 0 {
            amount
        } else {
            crate::math::amount(amount as u128 * s as u128 / add(f, d) as u128)
        };
        assert!(amount > 0 && n > 0, "positive lending shares");
        take(
            get_sender(),
            m.id,
            if base { m.base } else { m.quote },
            amount,
        );
        if base {
            m.vault_base = add(f, amount);
            m.lending_base = add(s, n);
        } else {
            m.vault_quote = add(f, amount);
            m.lending_quote = add(s, n);
        }
        let key = (get_sender(), market, base);
        let mut pos = LenderTable::read()
            .get_index_pk()
            .get(&key)
            .unwrap_or(Lender {
                owner: get_sender(),
                market,
                base,
                shares: 0,
            });
        pos.shares = add(pos.shares, n);
        LenderTable::read_write().put(&pos).unwrap();
        crate::outbox::lender(&pos);
        crate::outbox::did(get_sender(), kinds::LENT, m.id, base, 0, amount, 0, n);
        save(&m);
        n
    }
    fn do_unlend(market: u64, base: bool, shares: u64) -> u64 {
        let mut m = self::market(market);
        let key = (get_sender(), market, base);
        let mut pos = LenderTable::read()
            .get_index_pk()
            .get(&key)
            .expect("no lending position");
        assert!(shares > 0 && shares <= pos.shares, "lender shares");
        let (f, d, s) = if base {
            (m.vault_base, m.debt_base, m.lending_base)
        } else {
            (m.vault_quote, m.debt_quote, m.lending_quote)
        };
        let n = amount(shares as u128 * add(f, d) as u128 / s as u128);
        assert!(
            n <= f,
            "lending cash committed; wait for repayment/maturity"
        );
        pos.shares -= shares;
        if base {
            m.vault_base -= n;
            m.lending_base -= shares;
        } else {
            m.vault_quote -= n;
            m.lending_quote -= shares;
        }
        // A position that is finished is retired: its row goes, and the
        // event says so (`gone`).
        if pos.shares == 0 {
            LenderTable::read_write().erase(&key);
        } else {
            LenderTable::read_write().put(&pos).unwrap();
        }
        crate::outbox::lender(&pos);
        crate::outbox::did(get_sender(), kinds::UNLENT, m.id, base, 0, 0, n, shares);
        give(get_sender(), m.id, if base { m.base } else { m.quote }, n);
        save(&m);
        n
    }
    fn do_borrow(market: u64, long: bool, price: u64, units: u64) -> u64 {
        let mut m = self::market(market);
        credit_assets(&m);
        assert!(
            units > 0 && !pending(&m) && now() < m.maturity,
            "credit unavailable or due cohorts"
        );
        assert!(
            (if long { m.x } else { m.y })
                < trigger(m.k.get(), long, price, m.base_lot, m.quote_tick),
            "loan trigger must be beyond current price"
        );
        let user = get_sender();
        claim_loan(user, &m, long, price);
        let (c, f) = if long {
            (mul(2, m.base_lot), mul(price, m.quote_tick))
        } else {
            (mul(2, mul(price, m.quote_tick)), m.base_lot)
        };
        let collateral = mul(units, c);
        let debt = mul(units, f);
        let fee = ceil(f as u128, 100) as u64;
        assert!(fee < f, "loan advance precision");
        let advance = mul(units, f - fee);
        let repay_asset = if long { m.quote } else { m.base };
        take(user, m.id, if long { m.base } else { m.quote }, collateral);
        if long {
            assert!(advance <= m.vault_quote, "insufficient lending cash");
            m.vault_quote -= advance;
            m.debt_quote = add(m.debt_quote, debt);
        } else {
            assert!(advance <= m.vault_base, "insufficient lending cash");
            m.vault_base -= advance;
            m.debt_base = add(m.debt_base, debt);
        }
        let k = (market, long, priority(long, price));
        let mut g = if let Some(b) = LoanBookTable::read().get_index_pk().get(&k) {
            LoanTable::read().get_index_pk().get(&b.generation).unwrap()
        } else {
            Loan {
                generation: next(),
                market,
                long,
                price,
                units: 0,
                collateral_unit: c,
                face_unit: f,
                active: true,
                original_units: 0,
                original_surplus: 0,
                surplus: 0,
            }
        };
        g.units = add(g.units, units);
        let key = (user, market, long, price);
        let mut pos = BorrowerTable::read()
            .get_index_pk()
            .get(&key)
            .unwrap_or(Borrower {
                owner: user,
                market,
                long,
                price,
                generation: g.generation,
                units: 0,
            });
        assert_eq!(pos.generation, g.generation, "old loan generation");
        pos.units = add(pos.units, units);
        BorrowerTable::read_write().put(&pos).unwrap();
        crate::outbox::loan(&pos, false);
        crate::outbox::did(
            user,
            kinds::BORROWED,
            m.id,
            long,
            price,
            collateral,
            advance,
            units,
        );
        put_loan(&g);
        save(&m);
        give(user, m.id, repay_asset, advance);
        advance
    }
    fn do_repay(market: u64, long: bool, price: u64, units: u64) -> u64 {
        let mut m = self::market(market);
        let key = (get_sender(), market, long, price);
        let t = BorrowerTable::read_write();
        let mut pos = t.get_index_pk().get(&key).expect("no loan");
        let mut g = LoanTable::read()
            .get_index_pk()
            .get(&pos.generation)
            .unwrap();
        assert!(
            g.active && units > 0 && units <= pos.units,
            "repay active units"
        );
        let d = mul(units, g.face_unit);
        let c = mul(units, g.collateral_unit);
        // (A repayment closes a position: it is taken whatever state the
        // book is in, where every other commitment is refused.)
        take_to_exit(get_sender(), m.id, if long { m.quote } else { m.base }, d);
        if long {
            m.vault_quote = add(m.vault_quote, d);
            m.debt_quote -= d;
        } else {
            m.vault_base = add(m.vault_base, d);
            m.debt_base -= d;
        }
        pos.units -= units;
        g.units -= units;
        g.active = g.units > 0;
        if pos.units == 0 {
            t.erase(&key);
        } else {
            t.put(&pos).unwrap();
        }
        crate::outbox::loan(&pos, pos.units == 0);
        crate::outbox::did(get_sender(), kinds::REPAID, m.id, long, price, d, c, units);
        put_loan(&g);
        give(get_sender(), m.id, if long { m.base } else { m.quote }, c);
        save(&m);
        c
    }
    fn do_claim(market: u64, long: bool, price: u64) -> u64 {
        claim_loan(get_sender(), &self::market(market), long, price)
    }
    fn do_liquidate(market: u64, max_events: u32) -> u32 {
        assert!(max_events <= 256, "event budget");
        let mut m = self::market(market);
        require_book(&m);
        if max_events > 0 && crate::stops::armed(market) {
            let before = loan_rows(market, true).len() + loan_rows(market, false).len();
            crate::stops::execute(&mut m, get_sender(), None, true);
            let after = loan_rows(market, true).len() + loan_rows(market, false).len();
            save(&m);
            return (before - after) as u32;
        }
        let mut n = 0;
        while n < max_events && pending(&m) {
            let long = due(&m, true);
            close_head(&mut m, long);
            n += 1;
        }
        save(&m);
        n
    }
    fn do_addliq(market: u64, shares: u64) -> (u64, u64) {
        let mut m = self::market(market);
        assert!(shares > 0, "positive shares");
        let s = add(m.lp_supply, shares);
        let dx = amount(ceil(shares as u128 * m.x as u128, m.lp_supply as u128));
        let dy = amount(ceil(shares as u128 * m.y as u128, m.lp_supply as u128));
        take(get_sender(), m.id, m.base, dx);
        take(get_sender(), m.id, m.quote, dy);
        m.x = add(m.x, dx);
        m.y = add(m.y, dy);
        m.k = (m.x as u128 * m.y as u128).into();
        m.lp_supply = s;
        let key = (get_sender(), market);
        let mut pos = LiquidityTable::read()
            .get_index_pk()
            .get(&key)
            .unwrap_or(Liquidity {
                owner: get_sender(),
                market,
                shares: 0,
            });
        pos.shares = add(pos.shares, shares);
        LiquidityTable::read_write().put(&pos).unwrap();
        crate::outbox::liquidity(&pos);
        crate::outbox::did(
            get_sender(),
            kinds::LIQUIDITY_ADDED,
            m.id,
            false,
            0,
            dx,
            dy,
            shares,
        );
        if crate::stops::armed(market) {
            crate::stops::execute(&mut m, get_sender(), None, true);
        }
        save(&m);
        (dx, dy)
    }
    fn do_remliq(market: u64, shares: u64) -> (u64, u64) {
        assert_ne!(
            get_sender(),
            AccountNumber::new(0),
            "locked protocol liquidity"
        );
        let mut m = self::market(market);
        let key = (get_sender(), market);
        let mut pos = LiquidityTable::read()
            .get_index_pk()
            .get(&key)
            .expect("no relay shares");
        assert!(
            shares > 0 && shares <= pos.shares && shares < m.lp_supply,
            "keep positive relay supply"
        );
        // Liquidity leaves whatever state the book is in: each token is
        // paid as the recourse rule pays any claim (its part of a row that
        // holds less; kept while frozen).
        let whole = token_solvent(m.id, m.base) && token_solvent(m.id, m.quote);
        let s = m.lp_supply - shares;
        let dx = amount(shares as u128 * m.x as u128 / m.lp_supply as u128);
        let dy = amount(shares as u128 * m.y as u128 / m.lp_supply as u128);
        m.x -= dx;
        m.y -= dy;
        m.k = (m.x as u128 * m.y as u128).into();
        m.lp_supply = s;
        pos.shares -= shares;
        // Retired when finished, as a lender's row is.
        if pos.shares == 0 {
            LiquidityTable::read_write().erase(&key);
        } else {
            LiquidityTable::read_write().put(&pos).unwrap();
        }
        crate::outbox::liquidity(&pos);
        if whole && crate::stops::armed(market) {
            crate::stops::execute(&mut m, get_sender(), None, true);
        }
        save(&m);
        let (out_x, out_y) = (dx, dy);
        give(get_sender(), m.id, m.base, out_x);
        give(get_sender(), m.id, m.quote, out_y);
        crate::outbox::did(
            get_sender(),
            kinds::LIQUIDITY_REMOVED,
            m.id,
            false,
            0,
            out_x,
            out_y,
            shares,
        );
        (out_x, out_y)
    }
    fn do_renew(market: u64) {
        let mut m = self::market(market);
        assert!(
            m.debt_base == 0 && m.debt_quote == 0,
            "close credit before renewal"
        );
        m.maturity = now() + 30 * 86400;
        save(&m);
    }
    fn do_stop(market: u64, sell_base: bool, trigger: u64, amount: u64) -> u64 {
        let m = self::market(market);
        priority(sell_base, trigger);
        crate::math::amount(amount as u128);
        assert!(amount > 0, "positive stop input");
        assert!(!pending(&m), "process due margin before arming stops");
        assert!(
            (if sell_base { m.x } else { m.y })
                < crate::math::trigger(m.k.get(), sell_base, trigger, m.base_lot, m.quote_tick),
            "stop trigger already reached"
        );
        assert!(
            crate::stops::book_count(market) <= crate::stops::MAX_BOOKS,
            "reduce ordinary book before enabling stops"
        );
        let rows: Vec<_> = StopBookTable::read()
            .get_index_pk()
            .range((market, false, 0)..=(market, true, u64::MAX))
            .take(crate::stops::MAX_STOPS + 1)
            .collect();
        assert!(rows.len() <= crate::stops::MAX_STOPS, "stop price capacity");
        let key = (market, sell_base, priority(sell_base, trigger));
        let existing = StopBookTable::read().get_index_pk().get(&key);
        assert!(
            existing.is_some() || rows.len() < crate::stops::MAX_STOPS,
            "stop price capacity"
        );
        if existing.is_none() {
            assert!(
                amount
                    >= if sell_base {
                        m.base_lot
                    } else {
                        mul(trigger, m.quote_tick)
                    },
                "new stop price requires one execution lot"
            );
        }
        let mut total = amount;
        for row in &rows {
            if row.sell_base == sell_base {
                total = add(
                    total,
                    StopPoolTable::read()
                        .get_index_pk()
                        .get(&row.generation)
                        .unwrap()
                        .input,
                );
            }
        }
        let _ = total;
        let mut pool = existing
            .map(|r| {
                StopPoolTable::read()
                    .get_index_pk()
                    .get(&r.generation)
                    .unwrap()
            })
            .unwrap_or_else(|| StopPool {
                id: next(),
                market,
                sell_base,
                trigger,
                input: 0,
                shares: 0,
                batch: None,
            });
        let owner = get_sender();
        let old_position = StopPositionTable::read()
            .get_index_pk()
            .get(&(owner, pool.id));
        assert!(
            old_position.is_some()
                || amount
                    >= if sell_base {
                        m.base_lot
                    } else {
                        mul(trigger, m.quote_tick)
                    },
            "new stop position requires one execution lot"
        );
        let mut pos = old_position.unwrap_or(StopPosition {
            owner,
            generation: pool.id,
            shares: 0,
        });
        take(
            owner,
            market,
            if sell_base { m.base } else { m.quote },
            amount,
        );
        pool.input = add(pool.input, amount);
        pool.shares = add(pool.shares, amount);
        pos.shares = add(pos.shares, amount);
        StopPositionTable::read_write().put(&pos).unwrap();
        crate::outbox::stop(&pos, &pool, false);
        crate::outbox::did(
            owner,
            kinds::STOP_PLACED,
            market,
            sell_base,
            trigger,
            amount,
            0,
            pool.id,
        );
        StopPoolTable::read_write().put(&pool).unwrap();
        StopBookTable::read_write()
            .put(&StopBook {
                market,
                sell_base,
                priority: key.2,
                generation: pool.id,
            })
            .unwrap();
        pool.id
    }
    fn settle_stop(generation: u64, cancel: bool) -> (u64, u64) {
        let owner = get_sender();
        let pos = StopPositionTable::read()
            .get_index_pk()
            .get(&(owner, generation))
            .expect("no own stop position");
        let mut pool = StopPoolTable::read()
            .get_index_pk()
            .get(&generation)
            .expect("unknown stop generation");
        let m = self::market(pool.market);
        let (refund, output) = if let Some(id) = pool.batch {
            let mut b = StopBatchTable::read().get_index_pk().get(&id).unwrap();
            assert!(
                b.input_total > 0 && pos.shares <= b.shares_remaining,
                "stop claim shares"
            );
            let refund = crate::math::amount(
                pos.shares as u128 * b.refund_total as u128 / b.input_total as u128,
            );
            let output = crate::math::amount(
                pos.shares as u128 * b.output_total as u128 / b.input_total as u128,
            );
            b.shares_remaining -= pos.shares;
            b.refund_remaining = b
                .refund_remaining
                .checked_sub(refund)
                .expect("stop refund backing");
            b.output_remaining = b
                .output_remaining
                .checked_sub(output)
                .expect("stop output backing");
            StopBatchTable::read_write().put(&b).unwrap();
            (refund, output)
        } else {
            assert!(cancel, "stop has not triggered");
            assert_eq!(pool.input, pool.shares, "armed stop principal");
            pool.input -= pos.shares;
            if pool.input == 0 {
                StopBookTable::read_write().erase(&(
                    pool.market,
                    pool.sell_base,
                    priority(pool.sell_base, pool.trigger),
                ));
            }
            (pos.shares, 0)
        };
        pool.shares -= pos.shares;
        StopPoolTable::read_write().put(&pool).unwrap();
        StopPositionTable::read_write().erase(&(owner, generation));
        crate::outbox::stop(&pos, &pool, true);
        // A stop that triggered: what it spent and what that bought. One
        // that did not: what comes back.
        if pool.batch.is_some() {
            crate::outbox::did(
                owner,
                kinds::STOP_CLAIMED,
                m.id,
                pool.sell_base,
                pool.trigger,
                pos.shares - refund,
                output,
                generation,
            );
        } else {
            crate::outbox::did(
                owner,
                kinds::STOP_CANCELLED,
                m.id,
                pool.sell_base,
                pool.trigger,
                refund,
                0,
                generation,
            );
        }
        give(
            owner,
            m.id,
            if pool.sell_base { m.base } else { m.quote },
            refund,
        );
        give(
            owner,
            m.id,
            if pool.sell_base { m.quote } else { m.base },
            output,
        );
        (refund, output)
    }
    fn do_cancelstop(generation: u64) -> (u64, u64) {
        settle_stop(generation, true)
    }
    fn do_claimstop(generation: u64) -> (u64, u64) {
        settle_stop(generation, false)
    }
    fn do_process(market: u64) -> u32 {
        let mut m = self::market(market);
        require_book(&m);
        // Permissionless bounded lifecycle repair also works without stops.
        // It never spends an owner's principal or accrued proceeds.
        let mut repaired = 0;
        for bid in [true, false] {
            while repaired < crate::stops::MAX_BOOKS as u32 {
                let Some(mut p) = book_head(market, bid) else {
                    break;
                };
                let inlot = if bid {
                    m.base_lot
                } else {
                    mul(p.price, m.quote_tick)
                };
                if crate::stops::maker_input_capacity(&p) >= inlot {
                    break;
                }
                p.active = false;
                pool_save(&mut p);
                repaired += 1;
            }
        }
        let count = if crate::stops::armed(market) {
            crate::stops::execute(&mut m, get_sender(), None, true).2
        } else {
            let mut n = 0;
            while pending(&m) {
                assert!(n < MAX_LOAN_PRICES as u32, "credit price capacity");
                let long = due(&m, true);
                close_head(&mut m, long);
                n += 1;
            }
            n
        };
        save(&m);
        count + repaired
    }
    // Every action that can move funds or change what a view shows is its
    // body (`do_<name>`) and then `finish`.
    #[action]
    fn create(
        base: u32,
        quote: u32,
        base_amount: u64,
        quote_amount: u64,
        base_lot: u64,
        quote_tick: u64,
    ) -> u64 {
        let result = do_create(base, quote, base_amount, quote_amount, base_lot, quote_tick);
        finish();
        result
    }
    #[action]
    fn trade(
        market: u64,
        sell_base: bool,
        amount: u64,
        min_output: u64,
        max_events: u32,
    ) -> (u64, u64, u32) {
        let result = do_trade(market, sell_base, amount, min_output, max_events);
        finish();
        result
    }
    #[action]
    fn limit(market: u64, bid: bool, price: u64, amount: u64) -> u64 {
        let result = do_limit(market, bid, price, amount);
        finish();
        result
    }
    #[action]
    fn cancel(market: u64, bid: bool, price: u64) -> (u64, u64) {
        let result = do_cancel(market, bid, price);
        finish();
        result
    }
    #[action]
    fn settle(market: u64, bid: bool, price: u64) -> u64 {
        let result = do_settle(market, bid, price);
        finish();
        result
    }
    #[action]
    fn lend(market: u64, base: bool, amount: u64) -> u64 {
        let result = do_lend(market, base, amount);
        finish();
        result
    }
    #[action]
    fn unlend(market: u64, base: bool, shares: u64) -> u64 {
        let result = do_unlend(market, base, shares);
        finish();
        result
    }
    #[action]
    fn borrow(market: u64, long: bool, price: u64, units: u64) -> u64 {
        let result = do_borrow(market, long, price, units);
        finish();
        result
    }
    #[action]
    fn repay(market: u64, long: bool, price: u64, units: u64) -> u64 {
        let result = do_repay(market, long, price, units);
        finish();
        result
    }
    #[action]
    fn claim(market: u64, long: bool, price: u64) -> u64 {
        let result = do_claim(market, long, price);
        finish();
        result
    }
    #[action]
    fn liquidate(market: u64, max_events: u32) -> u32 {
        let result = do_liquidate(market, max_events);
        finish();
        result
    }
    #[action]
    fn addliq(market: u64, shares: u64) -> (u64, u64) {
        let result = do_addliq(market, shares);
        finish();
        result
    }
    #[action]
    fn remliq(market: u64, shares: u64) -> (u64, u64) {
        let result = do_remliq(market, shares);
        finish();
        result
    }
    #[action]
    fn renew(market: u64) {
        let result = do_renew(market);
        finish();
        result
    }
    #[action]
    fn stop(market: u64, sell_base: bool, trigger: u64, amount: u64) -> u64 {
        let result = do_stop(market, sell_base, trigger, amount);
        finish();
        result
    }
    #[action]
    fn cancelstop(generation: u64) -> (u64, u64) {
        let result = do_cancelstop(generation);
        finish();
        result
    }
    #[action]
    fn claimstop(generation: u64) -> (u64, u64) {
        let result = do_claimstop(generation);
        finish();
        result
    }
    #[action]
    fn process(market: u64) -> u32 {
        let result = do_process(market);
        finish();
        result
    }
    // WHAT A CLIENT FOLLOWS. Each of these has its audience as its first
    // argument, which is what makes the node send it; they are gathered
    // while an action runs and emitted once at its end (crate::outbox).
    // None that everybody is sent names an account. Each is of fixed size
    // or carries ONE bounded list (an event's arguments are at most 2,040
    // bytes; a record of bounded size cannot later be given a member of
    // unbounded size: a new fact is a new event).

    /// A market's relay, vaults and term after an action that changed
    /// them: at most one an action. `time`: the block's, seconds since 1970.
    #[event(history, public)]
    pub fn marketChanged(
        who: Audience,
        market: u64,
        x: u64,
        y: u64,
        k_lo: u64,
        k_hi: u64,
        lp_supply: u64,
        vault_base: u64,
        vault_quote: u64,
        debt_base: u64,
        debt_quote: u64,
        lending_base: u64,
        lending_quote: u64,
        maturity: u64,
        time: u64,
    ) {
    }
    /// A new market, with what never changes about it.
    #[event(history, public)]
    pub fn marketCreated(
        who: Audience,
        market: u64,
        base: u32,
        quote: u32,
        base_lot: u64,
        quote_tick: u64,
        margin_enabled: bool,
    ) {
    }
    /// The levels of a book an action touched, each once, as they are
    /// after it: at most 36 a record, more records for more levels. A
    /// level carries its makers' shares and its proceeds index, from which
    /// each maker computes what its own order still offers and has earned
    /// (exchange-core): a fill writes no maker's row and tells no maker.
    #[event(history, public)]
    pub fn levelsChanged(who: Audience, market: u64, levels: Vec<exchange_core::events::Level>) {}
    /// A taker's execution, whole: what it gave and got. Not who.
    #[event(history, public)]
    pub fn traded(who: Audience, market: u64, sell_base: bool, input: u64, output: u64, time: u64) {
    }
    /// A loan cohort was liquidated: all `units` of it at once. Not whose.
    /// A borrower of the cohort then claims `surplus * its units / units`.
    #[event(history, public)]
    pub fn liquidated(
        who: Audience,
        market: u64,
        long: bool,
        price: u64,
        collateral: u64,
        debt: u64,
        surplus: u64,
        units: u64,
        time: u64,
    ) {
    }
    /// The stops of one side that triggered together executed as a batch.
    #[event(history, public)]
    pub fn stoptraded(
        who: Audience,
        market: u64,
        sell_base: bool,
        input: u64,
        output: u64,
        batch: u64,
        margin_first: bool,
        work_steps: u64,
        time: u64,
    ) {
    }
    /// A stop generation triggered into a batch: a position of it now
    /// claims `refund_total` and `output_total` times its shares over
    /// `input_total`. (Which stops are armed is told to nobody.)
    #[event(history, public)]
    pub fn stopBatch(
        who: Audience,
        market: u64,
        generation: u64,
        batch: u64,
        input_total: u64,
        output_total: u64,
        refund_total: u64,
    ) {
    }
    /// One of an account's own position rows was written, or erased
    /// (`gone`): to that account alone. `kind` is one of
    /// `exchange_core::events::position`, which says what `side`, `key`,
    /// `a`, `b` and `generation` are for each.
    #[event(history)]
    pub fn positionChanged(
        who: Audience,
        kind: u8,
        market: u64,
        side: bool,
        key: u64,
        a: u64,
        b_lo: u64,
        b_hi: u64,
        generation: u64,
        gone: bool,
    ) {
    }
    /// What an action of the exchange moved between an account's trading
    /// balance and a book, net per token: to that account alone. (A
    /// deposit or a withdrawal is the account's own transfer in the token
    /// ledger: the exchange is not told of it and says nothing of it.)
    #[event(history)]
    pub fn fundsMoved(who: Audience, moves: Vec<exchange_core::events::FundsMove>) {}
    /// THE RECORD of what an account did at the exchange, one row a thing
    /// done: to that account alone, and stored with the account as a
    /// column of its own (`owner`), which is what its history is read by
    /// (the indexes `init` asks for). `kind` is one of
    /// `exchange_core::events::activity`, which says what `side`, `price`,
    /// `amount`, `other` and `item` are for each. `time`: the block's,
    /// seconds since 1970. A fill of a resting order writes no maker's row
    /// and so has no record of its own: a maker's fills are in the record
    /// of the proceeds it collects (ORDER_PROCEEDS, ORDER_CANCELLED), at
    /// the order's price. Whose loan a liquidation closed is likewise
    /// told when the borrower claims (LOAN_CLAIMED).
    #[event(history)]
    pub fn activity(
        who: Audience,
        owner: AccountNumber,
        market: u64,
        kind: u8,
        side: bool,
        price: u64,
        amount: u64,
        other: u64,
        item: u64,
        time: u64,
    ) {
    }
    /// Stored, streamed to nobody: what a stop auction cost.
    #[event(history, public)]
    fn auctionwork(market: u64, work_steps: u64, stops: u32, margins: u32, margin_first: bool) {}
    #[event(history, public)]
    fn candle5s(market: u64, candle: CurrentCandle) {}
    #[event(history, public)]
    fn candle15s(market: u64, candle: CurrentCandle) {}
    #[event(history, public)]
    fn candle1m(market: u64, candle: CurrentCandle) {}
    #[event(history, public)]
    fn candle1h(market: u64, candle: CurrentCandle) {}
    #[event(history, public)]
    fn candle1d(market: u64, candle: CurrentCandle) {}
}
