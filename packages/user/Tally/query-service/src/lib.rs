#[psibase::service(name = "tally+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::*;
    use psibase::services::http_server;
    use psibase::services::token_types::{Decimal, Precision, Quantity};
    use psibase::services::tokens::{Kind, Proxies, Tag, TokenRow, TokenSettings, Wrapper as Tokens};
    use psibase::*;
    use serde::Deserialize;
    use serde_aux::field_attributes::deserialize_number_from_string;
    use std::collections::HashSet;
    use tally::math::{try_swap_in, try_swap_out};
    use tally::path_find::{FxEdge, FxPricing, LineEdge, OutputTarget, PathQuote, RoutingEdge};
    use tally::route::{Settlement, QUOTE_TTL};
    use tally::split;
    use tally::tables::{
        Asset, AssetTable, BookAuth, BookAuthTab, CashQuote, CashQuoteTab, ClaimOffer,
        ClaimOfferTab, Connection, FxOffer, FxOfferTab, Line, Pair, PairTable, PayAuth, PayAuthTab,
        PayRequest, RequestTab, RouteKey, RouteKeyTable, RoutingPolicy, RoutingPolicyTab,
        TallyInvite, TallyInviteTable, TallyRelay, TallyRelayTable, TokenRelay, TokenRelayTable,
        VaultTokenTab, GLOBAL, PPM_SCALE, RATE_SCALE,
    };

    /// Ends of the account range, for a prefix scan on a key that starts with one.
    const FIRST_ACCOUNT: AccountNumber = AccountNumber::new(0);
    const LAST_ACCOUNT: AccountNumber = AccountNumber::new(u64::MAX);

    fn time_sec(t: TimePointSec) -> i64 {
        t.ticks()
    }

    fn now_seconds() -> i64 {
        i64::from(services::transact::Wrapper::call().currentBlock().time.ticks())
    }

    fn asset_precision(id: u16) -> Precision {
        Asset::get(id).map(|a| a.precision).unwrap()
    }

    #[derive(SimpleObject, Clone)]
    struct AssetView {
        id: u16,
        /// GraphQL `AccountNumber` scalar (string on the wire).
        symbol: AccountNumber,
        precision: u8,
        description: String,
    }

    impl From<Asset> for AssetView {
        fn from(a: Asset) -> Self {
            Self {
                id: a.id,
                symbol: a.symbol,
                precision: a.precision.value(),
                description: a.description.to_string(),
            }
        }
    }

    #[derive(SimpleObject)]
    struct CreditLineView {
        creditor: AccountNumber,
        debtor: AccountNumber,
        assetId: u16,
        limit: Decimal,
        depleteOnDebit: bool,
        /// What the debtor owes the creditor for this directed pair/asset.
        exposure: Decimal,
        /// Budget left on a depleting line. Revolving lines ignore it but
        /// preserve an existing budget. 0 on a reverse-claim-only row.
        remaining: Decimal,
        /// What the debtor can draw now: the reverse claim plus the line's
        /// headroom.
        capacity: Decimal,
        /// What the creditor already owes the debtor, included in `capacity`.
        /// A draw unwinds it first and needs no line for that part.
        reverseClaim: Decimal,
        /// False when this row is a reverse-claim-only path edge.
        isLine: bool,
    }

    impl CreditLineView {
        fn from_line(
            creditor: AccountNumber,
            debtor: AccountNumber,
            asset_id: u16,
            line: Line,
        ) -> Self {
            let p = asset_precision(asset_id);
            let connection = Connection::get_live(creditor, debtor, asset_id);
            Self {
                creditor,
                debtor,
                assetId: asset_id,
                limit: Decimal::new(line.limit, p),
                depleteOnDebit: line.deplete_on_debit,
                exposure: Decimal::new(connection.forward(), p),
                remaining: Decimal::new(line.remaining, p),
                capacity: Decimal::new(connection.capacity().into(), p),
                reverseClaim: Decimal::new(connection.reverse(), p),
                isLine: true,
            }
        }
    }

    /// Lines on a `Pair` row: `(creditor, debtor, asset_id, line)`. The low side's line
    /// comes first.
    fn pair_lines(row: &Pair) -> Vec<(AccountNumber, AccountNumber, u16, Line)> {
        let mut lines = Vec::new();
        if let Some(line) = row.low_line {
            lines.push((row.low, row.high, row.asset_id, line));
        }
        if let Some(line) = row.high_line {
            lines.push((row.high, row.low, row.asset_id, line));
        }
        lines
    }

    /// The owed direction of a `Pair` row: `(creditor, debtor, amount)`.
    fn pair_owed(row: &Pair) -> Option<(AccountNumber, AccountNumber, u64)> {
        match row.balance {
            0 => None,
            b if b > 0 => Some((row.low, row.high, b.unsigned_abs())),
            b => Some((row.high, row.low, b.unsigned_abs())),
        }
    }

    /// `a` and `b` have any row between them: a line either way or a debt, in
    /// any asset. An immediate neighbour in the network.
    fn are_neighbours(a: AccountNumber, b: AccountNumber) -> bool {
        let (low, high) = if a.value <= b.value { (a, b) } else { (b, a) };
        PairTable::with_service(tally::SERVICE)
            .get_index_pk()
            .range((low, high, 0)..=(low, high, u16::MAX))
            .next()
            .is_some()
    }

    /// Only the owner and their immediate neighbours can see a token pool.
    fn pool_visible(user: AccountNumber, owner: AccountNumber) -> bool {
        user == owner || are_neighbours(user, owner)
    }

    fn pool_tokens(relay: &TokenRelay) -> u64 {
        // The Tokens tables are not ours to read, so ask Tally.
        tally::Wrapper::call()
            .tok_pair_bal(relay.owner, relay.asset_id, relay.token_id)
            .value
    }

    fn relay_view(r: TokenRelay) -> Result<TokenRelayView> {
        let tokens = pool_tokens(&r);
        Ok(TokenRelayView {
            owner: r.owner,
            assetId: r.asset_id,
            tokenId: r.token_id,
            reserveTally: Decimal::new(r.reserve_tally, asset_precision(r.asset_id)),
            tokenReserve: Decimal::new(Quantity::new(tokens), token_precision(r.token_id)?),
            feePpm: r.fee_ppm,
        })
    }

    /// Limit expensive path searches independently of direct pool pricing.
    const MAX_SWAP_POOLS: usize = 4;

    fn tokens_out(relay: &TokenRelay, held: u64, tally: u64) -> Option<u64> {
        try_swap_out(relay.reserve_tally.value, held, tally, relay.fee_ppm)
    }

    /// Direct, routed and split sales all start with the same net claim.
    fn sale_pool(relay: &TokenRelay, held: u64) -> split::Pool {
        let fee = TokenRelay::live_forward(relay.owner, relay.asset_id)
            .map(|f| split::Fee {
                fixed: f.fee_fixed.value,
                ppm: f.fee_ppm,
            })
            .unwrap_or_default();
        split::Pool {
            owner: relay.owner,
            reserve_in: held,
            reserve_out: relay.reserve_tally.value,
            swap_fee_ppm: relay.fee_ppm,
            fee,
        }
    }

    /// What `relay` pays or takes for `amount` (raw), with the owner's global
    /// forward applied. `tokens_in` false: `amount` is Tally and tokens come
    /// out. True: `amount` is tokens and Tally comes out.
    fn pool_quote(relay: &TokenRelay, amount: u64, tokens_in: bool) -> Option<TokenSwapQuoteView> {
        let tokens = pool_tokens(relay);
        if tokens_in {
            let tally_out = try_swap_out(tokens, relay.reserve_tally.value, amount, relay.fee_ppm)?;
            let owed = TokenRelay::try_owed_after_forward(
                relay.owner,
                relay.asset_id,
                Quantity::new(tally_out),
            )?;
            Some(TokenSwapQuoteView {
                tally: tally_out.to_string(),
                tokens: amount.to_string(),
                owed: owed.value.to_string(),
            })
        } else {
            let out = tokens_out(relay, tokens, amount)?;
            let owed = TokenRelay::try_owed_with_forward(
                relay.owner,
                relay.asset_id,
                Quantity::new(amount),
            )?;
            Some(TokenSwapQuoteView {
                tally: amount.to_string(),
                tokens: out.to_string(),
                owed: owed.value.to_string(),
            })
        }
    }

    #[derive(Clone, Copy)]
    enum RouteAmount {
        Send(u64),
        Receive(OutputTarget),
    }

    /// Search a path from `from` to `to` and seal it. `user` is the caller:
    /// the payer or the payee. The quote behind `quotePath` and pool buys.
    #[allow(clippy::too_many_arguments)]
    fn seal_route(
        user: AccountNumber,
        from: AccountNumber,
        to: AccountNumber,
        amount: RouteAmount,
        fromAsset: u16,
        toAsset: Option<u16>,
        max_hops: u8,
        first_hop: Option<AccountNumber>,
        last_hop: Option<AccountNumber>,
    ) -> Result<RouteQuote> {
        let mut graph = build_path_graph(&[from, to], max_hops);
        let for_payer = user != from;
        if for_payer {
            limit_first_hops_to_payer_consent(&mut graph.lines, from, to);
        }
        limit_path_endpoints(&mut graph.lines, from, to, toAsset, first_hop, last_hop);
        let found = graph.single(from, to, amount, fromAsset, toAsset, max_hops);
        let Some(quote) = found else {
            return Err(async_graphql::Error::new(if for_payer {
                "no path the payer has agreed to: it must start at the payee, an account the payer has a line to or owes, or an account that owes the payer"
            } else {
                "no path"
            }));
        };
        let min_return = match amount {
            RouteAmount::Send(_) => quote.amount_out,
            RouteAmount::Receive(target) => target.minimum(),
        };
        seal_quote(&quote, from, to, fromAsset, min_return, graph.now)
    }

    /// Every row with `account` on either side.
    fn pairs_involving(account: AccountNumber) -> Vec<Pair> {
        pairs_up_to(account, usize::MAX)
    }

    fn pairs_up_to(account: AccountNumber, limit: usize) -> Vec<Pair> {
        let table = PairTable::with_service(tally::SERVICE);
        let span = (account, FIRST_ACCOUNT, 0)..=(account, LAST_ACCOUNT, u16::MAX);
        table
            .get_index_pk()
            .range(span.clone())
            .chain(table.get_index_by_high().range(span))
            .take(limit)
            .collect()
    }

    #[derive(SimpleObject)]
    struct ObligationView {
        creditor: AccountNumber,
        debtor: AccountNumber,
        assetId: u16,
        /// What the debtor owes the creditor (human decimal for the asset).
        amount: Decimal,
    }

    impl ObligationView {
        fn from_pair(row: &Pair) -> Option<Self> {
            let (creditor, debtor, owed) = pair_owed(row)?;
            Some(Self {
                creditor,
                debtor,
                assetId: row.asset_id,
                amount: Decimal::new(owed.into(), asset_precision(row.asset_id)),
            })
        }
    }

    #[derive(SimpleObject)]
    struct NettingSetting {
        assetId: u16,
        counterparty: AccountNumber,
        isGlobal: bool,
        allowed: bool,
    }

    #[derive(SimpleObject)]
    struct SettlementOpportunity {
        assetId: u16,
        /// The reduction on each debt, in human units.
        amount: Decimal,
        settlement: String,
        expiresAt: i64,
    }

    /// Widest path from the caller back to a distinct logical copy of itself.
    /// A pair has only one net debt direction, so a return takes at least three edges.
    fn best_settlement(account: AccountNumber, asset_id: u16) -> Result<Option<Settlement>> {
        use std::cmp::Reverse;
        use std::collections::{BTreeMap, BTreeSet};

        // Count rows across both indexes before filtering by asset. One extra
        // row distinguishes an exhausted budget from a complete search.
        let mut accounts_left = Settlement::MAX_DEBTS;
        let mut rows_left = 8_192usize;
        let mut expand = |account| -> Result<Vec<Pair>> {
            let limit = || async_graphql::Error::new("settlement search limit reached");
            accounts_left = accounts_left.checked_sub(1).ok_or_else(limit)?;
            let rows = pairs_up_to(account, rows_left + 1);
            rows_left = rows_left.checked_sub(rows.len()).ok_or_else(limit)?;
            Ok(rows)
        };
        let first = expand(account)?;
        if !first.iter().any(|row| {
            row.asset_id == asset_id
                && pair_owed(row).is_some_and(|(creditor, debtor, _)| {
                    creditor == account && RoutingPolicy::can_net(debtor, account, asset_id)
                })
        }) {
            return Ok(None);
        }

        // One frontier entry per account. Widths can only decrease along a path,
        // so a popped account is final. Lower account numbers break width ties.
        let mut frontier = BTreeSet::new();
        let mut best = BTreeMap::<u64, (u64, AccountNumber, u64)>::new();
        let mut rows = first;
        let mut current = account;
        let mut width = u64::MAX;
        loop {
            for row in rows {
                if row.asset_id != asset_id {
                    continue;
                }
                let Some((creditor, debtor, owed)) = pair_owed(&row) else {
                    continue;
                };
                if debtor != current || creditor == GLOBAL || creditor == debtor {
                    continue;
                }
                let candidate = width.min(owed);
                let id = creditor.value;
                let previous = best.get(&id).map_or(0, |entry| entry.0);
                if candidate <= previous || !RoutingPolicy::can_net(debtor, creditor, asset_id) {
                    continue;
                }
                frontier.remove(&(previous, Reverse(id)));
                frontier.insert((candidate, Reverse(id)));
                best.insert(id, (candidate, debtor, owed));
            }
            let Some((next_width, Reverse(id))) = frontier.pop_last() else {
                return Ok(None);
            };
            current = AccountNumber::new(id);
            if current == account {
                break;
            }
            width = next_width;
            rows = expand(current)?;
        }

        // Only the winning path needs materializing. Record full balances for
        // stale-quote checks, including the closing edge back to the caller.
        let mut debts = Vec::new();
        loop {
            let (_, debtor, owed) = best.remove(&current.value).expect("settlement predecessor");
            debts.push((debtor, owed));
            if debtor == account {
                break;
            }
            current = debtor;
        }
        debts.reverse();
        Ok(Some(Settlement {
            debts,
            asset_id,
            expires_at: now_seconds() + QUOTE_TTL,
        }))
    }

    #[derive(SimpleObject)]
    struct ForwardOfferView {
        poster: AccountNumber,
        /// `0` / empty when global.
        nextHop: AccountNumber,
        assetId: u16,
        feeFixed: Decimal,
        feePpm: u32,
        expiresAt: i64,
        isGlobal: bool,
        allowUnknown: bool,
    }

    impl ForwardOfferView {
        fn from_policy(policy: RoutingPolicy) -> Option<Self> {
            let offer = policy.forwarding?;
            Some(Self {
                poster: policy.account,
                nextHop: policy.counterparty,
                assetId: policy.asset_id,
                feeFixed: Decimal::new(offer.fee_fixed, asset_precision(policy.asset_id)),
                feePpm: offer.fee_ppm,
                expiresAt: time_sec(offer.expires_at),
                isGlobal: policy.counterparty == GLOBAL,
                allowUnknown: offer.allow_unknown,
            })
        }
    }

    #[derive(SimpleObject)]
    struct ClaimOfferView {
        poster: AccountNumber,
        /// `0` / empty when global.
        debtor: AccountNumber,
        assetId: u16,
        /// `1` buy, `2` sell.
        side: u8,
        feeFixed: Decimal,
        feePpm: i32,
        /// Face still available.
        remaining: Decimal,
        expiresAt: i64,
        isGlobal: bool,
        isBuy: bool,
        isSell: bool,
    }

    impl From<ClaimOffer> for ClaimOfferView {
        fn from(p: ClaimOffer) -> Self {
            Self {
                poster: p.poster,
                debtor: p.debtor,
                assetId: p.asset_id,
                side: p.side,
                feeFixed: Decimal::new(p.fee_fixed, asset_precision(p.asset_id)),
                feePpm: p.fee_ppm,
                remaining: Decimal::new(p.remaining, asset_precision(p.asset_id)),
                expiresAt: time_sec(p.expires_at),
                isGlobal: p.is_global(),
                isBuy: p.side == ClaimOffer::BUY,
                isSell: p.is_sell(),
            }
        }
    }

    #[derive(SimpleObject)]
    struct FxOfferView {
        poster: AccountNumber,
        fromAsset: u16,
        toAsset: u16,
        /// True when the quote applies to debt the poster is owed.
        posterIsCreditor: bool,
        /// Fixed fee in **from** asset units (human decimal).
        feeFixed: Decimal,
        /// Chain `fx_rate` (RATE_SCALE fixed-point), not an asset amount.
        fxRate: String,
        /// From-asset still accepted (human decimal).
        remaining: Decimal,
        expiresAt: i64,
        /// Creditor side only: settles debt already owed, never opens a trade.
        rebookOnly: bool,
    }

    impl From<FxOffer> for FxOfferView {
        fn from(p: FxOffer) -> Self {
            Self {
                poster: p.poster,
                fromAsset: p.from_asset,
                toAsset: p.to_asset,
                posterIsCreditor: p.poster_is_creditor,
                feeFixed: Decimal::new(p.fee_fixed, asset_precision(p.from_asset)),
                fxRate: p.fx_rate.to_string(),
                remaining: Decimal::new(p.remaining, asset_precision(p.from_asset)),
                expiresAt: time_sec(p.expires_at),
                rebookOnly: p.rebook_only,
            }
        }
    }

    fn token_row(token_id: u32) -> Result<TokenRow> {
        Tokens::call()
            .getToken(token_id)
            .ok_or_else(|| async_graphql::Error::new("unknown token"))
    }

    fn checked_precision(token: &TokenRow) -> Result<Precision> {
        Precision::new(token.precision)
            .map_err(|_| async_graphql::Error::new("invalid token precision"))
    }

    fn token_precision(token_id: u32) -> Result<Precision> {
        checked_precision(&token_row(token_id)?)
    }

    fn pending_tokens(token: &TokenRow, account: AccountNumber) -> Result<Quantity> {
        if token.proxies.has(Proxies::READ) {
            return Err(async_graphql::Error::new(
                "pending transfers are not indexed for tokens with issuer-proxied reads",
            ));
        }
        // Seek just before WAITING, then sum every transfer tag for this beneficiary.
        let mut after = r_tokens::HeldKey {
            token_id: token.id,
            beneficiary: account,
            kind: Kind::NONE,
            tag: Tag(u64::MAX),
        };
        let mut total = 0u64;
        loop {
            let page = r_tokens::Wrapper::call().heldBy(tally::SERVICE, Some(after.clone()), 100);
            for row in page.rows {
                if row.token_id != token.id
                    || row.beneficiary != account
                    || row.kind != Kind::WAITING
                {
                    return Ok(Quantity::new(total));
                }
                total = total
                    .checked_add(row.amount)
                    .ok_or_else(|| async_graphql::Error::new("pending token balance overflow"))?;
                after.kind = row.kind;
                after.tag = row.tag;
            }
            if !page.more {
                return Ok(Quantity::new(total));
            }
        }
    }

    #[derive(SimpleObject)]
    struct TallyRelayView {
        owner: AccountNumber,
        assetLo: u16,
        assetHi: u16,
        reserveLo: Decimal,
        reserveHi: Decimal,
        /// Pool fee on the input in either direction, in parts per million.
        feePpm: u32,
    }

    impl TallyRelayView {
        fn from_row(r: TallyRelay) -> Self {
            Self {
                owner: r.owner,
                assetLo: r.asset_lo,
                assetHi: r.asset_hi,
                reserveLo: Decimal::new(r.reserve_lo, asset_precision(r.asset_lo)),
                reserveHi: Decimal::new(r.reserve_hi, asset_precision(r.asset_hi)),
                feePpm: r.fee_ppm,
            }
        }
    }

    #[derive(SimpleObject)]
    struct TokenRelayView {
        owner: AccountNumber,
        assetId: u16,
        tokenId: u32,
        reserveTally: Decimal,
        tokenReserve: Decimal,
        /// Pool fee on the input in either direction, in parts per million.
        feePpm: u32,
    }

    #[derive(SimpleObject)]
    struct TokenSwapPairView {
        assetId: u16,
        tokenId: u32,
    }

    #[derive(SimpleObject)]
    struct TokenSwapLegView {
        owner: AccountNumber,
        tokens: String,
        /// Net Tally after the pool and forwarding fees, before cancelling debt.
        owed: String,
    }

    /// A token swap ready to sign. All amounts are raw units.
    #[derive(SimpleObject)]
    struct TokenSwapPlanView {
        sell: bool,
        /// Sealed route for `path_cash` or `tok_sell_path`. Null for direct sales.
        route: Option<String>,
        hopCount: u8,
        /// Buying: the IOU drawn on you. Selling: the tokens you send.
        amountIn: String,
        /// Buying: the IOU you owe, including any direct forward.
        /// Selling: the total net Tally you receive.
        owed: String,
        /// Buying: tokens you receive. Selling: tokens you send.
        tokens: String,
        /// Only for a single direct sale, to sign `tok_relay_in`.
        owner: Option<AccountNumber>,
        /// Only for `tok_split_in`. Owners are for signing, not display.
        legs: Vec<TokenSwapLegView>,
    }

    fn token_sale_plan(
        user: AccountNumber,
        asset_id: u16,
        amount: u64,
        pools: &[(TokenRelay, u64)],
        max_hops: u8,
        max_pools: usize,
    ) -> Result<TokenSwapPlanView> {
        enum Sale {
            Direct(AccountNumber),
            Routed(RouteQuote),
            Split(split::Plan),
        }

        let mut best: Option<(u64, Sale)> = None;
        let mut netted = 0;
        let mut candidates = Vec::new();
        let mut routed = Vec::new();
        for (r, held) in pools {
            let pool = sale_pool(r, *held);
            let claim = pool.owed(amount);
            let connection = Connection::get_live(user, r.owner, r.asset_id);
            if r.asset_id == asset_id && are_neighbours(user, r.owner) {
                let room = i64::MAX as u64 - connection.forward().value;
                // A signed single sale is a deposit. Only automatic splits
                // require capacity, and a partial fill need not fit the whole sale.
                let reverse = connection.reverse().value;
                let capacity = connection.capacity().min(room);
                if max_pools > 1 && capacity > 0 {
                    candidates.extend(pool.candidate(capacity, reverse));
                }
                if let Some(out) = claim.filter(|&out| out <= room) {
                    let unwind = out.min(reverse);
                    if best
                        .as_ref()
                        .map_or(true, |b| (out, unwind) > (b.0, netted))
                    {
                        best = Some((out, Sale::Direct(r.owner)));
                        netted = unwind;
                    }
                }
            } else if r.asset_id != asset_id || max_hops >= 3 {
                // A same-asset return needs a middleman. Don't spend a path
                // search on a first draw the sale cannot actually fund.
                routed.extend(claim.and_then(|out| sale_first_hop(&connection, out)));
            }
        }

        // Try same-asset routes first. Even those can convert through another
        // asset, so the initial claim is not an upper bound on their return.
        routed.sort_by_key(|hop| (hop.asset_id != asset_id, std::cmp::Reverse(hop.capacity)));
        let mut first_error = None;
        for first in routed.into_iter().take(MAX_SWAP_POOLS) {
            match seal_token_sell_route(first, asset_id, max_hops) {
                Ok(route) => {
                    let out = route.amountOut.parse::<u64>().unwrap_or(0);
                    if out > 0 && best.as_ref().map_or(true, |b| out > b.0) {
                        best = Some((out, Sale::Routed(route)));
                    }
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        // A split must improve on the final return, not just the pool's face value.
        if let Some(plan) = split::best(candidates, amount, max_pools) {
            if best.as_ref().map_or(true, |b| plan.owed > b.0) {
                best = Some((plan.owed, Sale::Split(plan)));
            }
        }
        let (owed, sale) = best.ok_or_else(|| {
            first_error
                .unwrap_or_else(|| async_graphql::Error::new("no pool can fill that many tokens"))
        })?;
        let mut plan = TokenSwapPlanView {
            sell: true,
            route: None,
            hopCount: 0,
            amountIn: amount.to_string(),
            owed: owed.to_string(),
            tokens: amount.to_string(),
            owner: None,
            legs: Vec::new(),
        };
        match sale {
            Sale::Direct(owner) => plan.owner = Some(owner),
            Sale::Routed(route) => {
                plan.route = Some(route.route);
                plan.hopCount = route.hopCount;
            }
            Sale::Split(split) => {
                plan.legs = split
                    .legs
                    .into_iter()
                    .map(|leg| TokenSwapLegView {
                        owner: leg.owner,
                        tokens: leg.amount_in.to_string(),
                        owed: leg.owed.to_string(),
                    })
                    .collect();
            }
        }
        Ok(plan)
    }

    /// What a token pool does with an amount, all in raw units.
    #[derive(SimpleObject)]
    struct TokenSwapQuoteView {
        /// Buying tokens: the Tally input including the pool fee. Selling:
        /// the Tally the curve pays out, before the owner's forward.
        tally: String,
        /// Buying: tokens you receive. Selling: tokens you send.
        tokens: String,
        /// Buying: the Tally you owe, after the owner's global forward. Only
        /// a direct swap pays that forward. Selling: the Tally the owner owes
        /// you, after it.
        owed: String,
    }

    #[derive(SimpleObject)]
    struct CashQuoteView {
        poster: AccountNumber,
        assetId: u16,
        tokenId: u32,
        /// True: Tally → tokens (`cash_out`). False: tokens → Tally (`cash_in`).
        isOut: bool,
        /// Tally units for out, token units for in.
        feeFixed: Decimal,
        fxRate: String,
        /// Taker input still available. Same units as `feeFixed`.
        remaining: Decimal,
        expiresAt: i64,
    }

    impl CashQuoteView {
        fn from_row(p: CashQuote) -> Result<Self> {
            let prec = if p.is_out {
                asset_precision(p.asset_id)
            } else {
                token_precision(p.token_id)?
            };
            Ok(Self {
                poster: p.poster,
                assetId: p.asset_id,
                tokenId: p.token_id,
                isOut: p.is_out,
                feeFixed: Decimal::new(p.fee_fixed, prec),
                fxRate: p.fx_rate.to_string(),
                remaining: Decimal::new(p.remaining, prec),
                expiresAt: time_sec(p.expires_at),
            })
        }
    }

    #[derive(SimpleObject)]
    struct CashVaultView {
        poster: AccountNumber,
        tokenId: u32,
        balance: Decimal,
    }

    #[derive(SimpleObject, Clone)]
    struct ConstantsView {
        ppmScale: u32,
        rateScale: String,
    }

    struct RoutingGraph {
        lines: Vec<LineEdge>,
        routing: Vec<RoutingEdge>,
        fx: Vec<FxEdge>,
        now: i64,
    }

    impl RoutingGraph {
        fn single(
            &self,
            from: AccountNumber,
            to: AccountNumber,
            amount: RouteAmount,
            from_asset: u16,
            to_asset: Option<u16>,
            max_hops: u8,
        ) -> Option<PathQuote> {
            match amount {
                RouteAmount::Receive(target) => tally::path_find::find_tally_path_exact_out(
                    &self.lines,
                    &self.routing,
                    &self.fx,
                    from,
                    to,
                    target,
                    from_asset,
                    to_asset,
                    max_hops,
                    self.now,
                ),
                RouteAmount::Send(raw) => tally::path_find::find_tally_path(
                    &self.lines,
                    &self.routing,
                    &self.fx,
                    from,
                    to,
                    raw,
                    from_asset,
                    to_asset,
                    max_hops,
                    self.now,
                ),
            }
        }
    }

    /// History row from `history.tally.activity` (amounts already human decimals).
    #[derive(Deserialize, SimpleObject)]
    struct ActivityEvent {
        account: AccountNumber,
        counterparty: AccountNumber,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        asset_id: u16,
        kind: String,
        amount: Decimal,
        netted: Decimal,
        #[serde(deserialize_with = "deserialize_number_from_string")]
        other_asset_id: u16,
        actor: AccountNumber,
        #[serde(default, deserialize_with = "deserialize_number_from_string")]
        request_id: u32,
        #[serde(default)]
        memo: String,
    }

    #[derive(SimpleObject)]
    struct PayRequestView {
        id: u32,
        groupId: Option<u32>,
        kind: u8,
        poster: AccountNumber,
        counterparty: AccountNumber,
        assetId: u16,
        amount: Decimal,
        remaining: Decimal,
        memo: String,
        expiresAt: i64,
        createdAt: i64,
        notify: bool,
        settleVia: Option<AccountNumber>,
        refId: Option<String>,
    }

    #[derive(SimpleObject)]
    struct PayAuthView {
        id: u32,
        payer: AccountNumber,
        payee: AccountNumber,
        assetId: u16,
        amount: Decimal,
        maxSpend: Decimal,
        periodSeconds: u32,
        nextDue: i64,
        endsAt: i64,
    }

    impl From<PayAuth> for PayAuthView {
        fn from(row: PayAuth) -> Self {
            let p = asset_precision(row.asset_id);
            Self {
                id: row.id,
                payer: row.payer,
                payee: row.payee,
                assetId: row.asset_id,
                amount: Decimal::new(row.amount, p),
                maxSpend: Decimal::new(row.max_spend, p),
                periodSeconds: row.period_seconds,
                nextDue: time_sec(row.next_due),
                endsAt: time_sec(row.ends_at),
            }
        }
    }

    impl From<PayRequest> for PayRequestView {
        fn from(r: PayRequest) -> Self {
            let p = asset_precision(r.asset_id);
            Self {
                id: r.id,
                groupId: tally::tables::GroupInvoiceTable::with_service(tally::SERVICE)
                    .get_index_pk()
                    .get(&r.id)
                    .map(|link| link.group_id),
                kind: r.kind,
                poster: r.poster,
                counterparty: r.counterparty,
                assetId: r.asset_id,
                amount: Decimal::new(r.amount, p),
                remaining: Decimal::new(r.remaining, p),
                memo: r.memo.to_string(),
                expiresAt: time_sec(r.expires_at),
                createdAt: time_sec(r.created_at),
                notify: r.notify,
                settleVia: (r.settle_via != GLOBAL).then_some(r.settle_via),
                refId: (r.ref_id != 0).then(|| r.ref_id.to_string()),
            }
        }
    }

    #[derive(SimpleObject)]
    struct InviteView {
        id: u32,
        inviter: AccountNumber,
        assetId: u16,
        limit: Decimal,
        depleteOnDebit: bool,
        createdAt: i64,
        /// Invite-service expiry (`0` if the invite record is gone).
        expiry: i64,
        /// First claimee; null until then.
        claimedBy: Option<AccountNumber>,
        /// What the inviter will owe the claimee, booked at the claim. 0 when
        /// the invite carries only a line.
        deposit: Decimal,
    }

    #[derive(SimpleObject)]
    struct BookAuthView {
        debtor: AccountNumber,
        creditor: AccountNumber,
        assetId: u16,
        remaining: Decimal,
        expiresAt: i64,
    }

    impl From<BookAuth> for BookAuthView {
        fn from(row: BookAuth) -> Self {
            Self {
                debtor: row.debtor,
                creditor: row.creditor,
                assetId: row.asset_id,
                remaining: Decimal::new(row.remaining, asset_precision(row.asset_id)),
                expiresAt: time_sec(row.expires_at),
            }
        }
    }

    impl InviteView {
        fn from_row(row: TallyInvite) -> Self {
            let p = asset_precision(row.asset_id);
            let expiry = psibase::services::invite::Wrapper::call().getExpDate(row.id);
            Self {
                id: row.id,
                inviter: row.inviter,
                assetId: row.asset_id,
                limit: Decimal::new(row.limit, p),
                depleteOnDebit: row.deplete_on_debit,
                createdAt: time_sec(row.created_at),
                expiry: time_sec(expiry),
                claimedBy: row.claimed_by,
                deposit: Decimal::new(row.deposit.unwrap_or_default(), p),
            }
        }
    }

    #[derive(SimpleObject)]
    struct GroupSummary {
        id: u32,
        name: String,
        owner: AccountNumber,
        members: Vec<String>,
        expenseCount: u32,
        finalized: bool,
        cancelled: bool,
    }

    #[derive(SimpleObject)]
    struct ExpenseView {
        author: AccountNumber,
        payer: AccountNumber,
        memo: String,
        assetId: u16,
        shares: Vec<String>,
    }

    #[derive(SimpleObject)]
    struct GroupPayment {
        debtor: String,
        creditor: String,
        assetId: u16,
        amount: String,
        /// Only the two invoice parties see its id and live balance.
        invoiceId: Option<u32>,
        remaining: Option<String>,
    }

    #[derive(SimpleObject)]
    struct ExpenseGroupView {
        id: u32,
        name: String,
        owner: AccountNumber,
        members: Vec<String>,
        seats: Vec<GroupSeatView>,
        revision: u32,
        settlements: Vec<GroupPayment>,
        finalized: bool,
        cancelled: bool,
        expenses: Vec<ExpenseView>,
        payments: Vec<GroupPayment>,
    }

    #[derive(SimpleObject)]
    struct GroupSeatView {
        index: u32,
        label: String,
        inviteId: Option<u32>,
        expiry: i64,
        claimed: bool,
    }

    #[derive(SimpleObject)]
    struct GroupInviteView {
        groupId: u32,
        index: u32,
        name: String,
        inviter: AccountNumber,
        expiry: i64,
        claimed: bool,
    }

    fn member_names(
        group: &tally::tables::ExpenseGroup,
        seats: &[tally::tables::GroupSeat],
    ) -> Vec<String> {
        let mut names: Vec<_> = group.members.iter().map(ToString::to_string).collect();
        for seat in seats {
            let i = seat.index as usize;
            if group.members[i].value == 0 {
                names[i] = format!("{} (pending #{})", seat.label.to_string(), i + 1);
            }
        }
        names
    }

    fn link_expiry(id: u32) -> i64 {
        time_sec(psibase::services::invite::Wrapper::call().getExpDate(id))
    }

    #[derive(Default)]
    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        /// The signed-in caller, from the http-server session. Private
        /// relationship data and quotes need one.
        fn user(&self) -> Result<AccountNumber, async_graphql::Error> {
            self.user
                .ok_or_else(|| async_graphql::Error::new("sign in to read your private network"))
        }

        /// Fail unless the caller is `who`.
        fn require(&self, who: AccountNumber, what: &str) -> Result<(), async_graphql::Error> {
            if self.user()? != who {
                return Err(async_graphql::Error::new(format!(
                    "you can only read your own {what}"
                )));
            }
            Ok(())
        }
    }

    #[Object]
    impl Query {
        /// Fixed scales used by Tally rate math.
        async fn constants(&self) -> ConstantsView {
            ConstantsView {
                ppmScale: PPM_SCALE,
                rateScale: RATE_SCALE.to_string(),
            }
        }

        /// Newest memberships first. Pass the last id as `before` for the next page.
        async fn expenseGroups(&self, before: Option<u32>) -> Result<Vec<GroupSummary>> {
            let me = self.user()?;
            let groups = tally::tables::ExpenseGroupTable::with_service(tally::SERVICE);
            let memberships = tally::tables::GroupMemberTable::with_service(tally::SERVICE);
            Ok(memberships
                .get_index_pk()
                .range((me, 0)..(me, before.unwrap_or(u32::MAX)))
                .rev()
                .take(20)
                .filter_map(|m| groups.get_index_pk().get(&m.group_id))
                .map(|g| GroupSummary {
                    id: g.id,
                    name: g.name.to_string(),
                    owner: g.owner,
                    finalized: g.finalized(),
                    cancelled: g.cancelled,
                    members: member_names(&g, &tally::tables::GroupSeat::for_group(g.id)),
                    expenseCount: g.expenses.len() as u32,
                })
                .collect())
        }

        /// Public preview deliberately excludes seat labels, member names and expenses.
        async fn groupInvite(&self, id: u32) -> Option<GroupInviteView> {
            let link = tally::tables::GroupLinkTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&id)?;
            let group = tally::tables::ExpenseGroupTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&link.group_id)?;
            if group.cancelled || group.finalized() {
                return None;
            }
            Some(GroupInviteView {
                groupId: group.id,
                index: link.index,
                name: group.name.to_string(),
                inviter: group.owner,
                expiry: link_expiry(id),
                claimed: group.members[link.index as usize].value != 0,
            })
        }

        /// Expense shares and net payment amounts are raw integer strings.
        async fn expenseGroup(&self, id: u32) -> Result<Option<ExpenseGroupView>> {
            let me = self.user()?;
            let Some(group) = tally::tables::ExpenseGroupTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&id)
                .filter(|g| me.value != 0 && g.members.contains(&me))
            else {
                return Ok(None);
            };
            let seats = tally::tables::GroupSeat::for_group(id);
            let members = member_names(&group, &seats);
            let seats = seats
                .into_iter()
                .map(|s| GroupSeatView {
                    index: s.index,
                    label: s.label.to_string(),
                    inviteId: s.invite_id.filter(|_| me == group.owner),
                    expiry: s.invite_id.map(link_expiry).unwrap_or(0),
                    claimed: group.members[s.index as usize].value != 0,
                })
                .collect();
            let transfers = group.settlements();
            let payments = group
                .plan_with(&transfers)
                .into_iter()
                .enumerate()
                .map(|(i, (asset, debtor, creditor, amount))| {
                    let invoiceId = group.invoice_ids.get(i).copied().filter(|&id| {
                        id != 0 && (group.members[debtor] == me || group.members[creditor] == me)
                    });
                    let remaining = invoiceId
                        .and_then(PayRequest::get)
                        .map(|r| r.remaining.value.to_string());
                    GroupPayment {
                        debtor: members[debtor].clone(),
                        creditor: members[creditor].clone(),
                        assetId: asset,
                        amount: amount.to_string(),
                        invoiceId,
                        remaining,
                    }
                })
                .collect();
            Ok(Some(ExpenseGroupView {
                id,
                name: group.name.to_string(),
                owner: group.owner,
                revision: group.revision,
                finalized: group.finalized(),
                cancelled: group.cancelled,
                members,
                seats,
                settlements: transfers
                    .into_iter()
                    .map(|t| GroupPayment {
                        debtor: t.debtor.to_string(),
                        creditor: t.creditor.to_string(),
                        assetId: t.asset_id,
                        amount: t.amount.to_string(),
                        invoiceId: None,
                        remaining: None,
                    })
                    .collect(),
                payments,
                expenses: group
                    .expenses
                    .into_iter()
                    .map(|e| ExpenseView {
                        author: e.author,
                        payer: e.payer,
                        memo: e.memo.to_string(),
                        assetId: e.asset_id,
                        shares: e.shares.iter().map(|s| s.value.to_string()).collect(),
                    })
                    .collect(),
            }))
        }

        /// All registered assets.
        async fn assets(&self) -> Vec<AssetView> {
            AssetTable::with_service(tally::SERVICE)
                .get_index_pk()
                .iter()
                .map(AssetView::from)
                .collect()
        }

        async fn asset(&self, id: u16) -> Option<AssetView> {
            Asset::get(id).map(AssetView::from)
        }

        async fn assetBySymbol(&self, symbol: AccountNumber) -> Option<AssetView> {
            Asset::get_by_symbol(symbol).map(AssetView::from)
        }

        /// Credit-line invite posted by `inviter`.
        async fn invite(&self, id: u32) -> Option<InviteView> {
            TallyInviteTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&id)
                .map(InviteView::from_row)
        }

        /// Invites created by `inviter`, newest id last. Only the inviter may list them.
        async fn invites(&self, inviter: AccountNumber) -> Result<Vec<InviteView>> {
            self.require(inviter, "invites")?;
            Ok(TallyInviteTable::with_service(tally::SERVICE)
                .get_index_by_inviter()
                .range((inviter, 0)..=(inviter, u32::MAX))
                .map(InviteView::from_row)
                .collect())
        }

        /// Book-auths where `account` is debtor (granted) and/or creditor
        /// (received). Only rows the caller is a party to are returned.
        async fn bookAuths(
            &self,
            account: AccountNumber,
            asDebtor: Option<bool>,
            asCreditor: Option<bool>,
        ) -> Result<Vec<BookAuthView>> {
            let me = self.user()?;
            let want_debtor = asDebtor.unwrap_or(true);
            let want_creditor = asCreditor.unwrap_or(true);
            // The caller's grants by primary key, the ones to them by creditor.
            let table = BookAuthTab::with_service(tally::SERVICE);
            let span = (me, FIRST_ACCOUNT, 0)..=(me, LAST_ACCOUNT, u16::MAX);
            let mut rows: Vec<BookAuth> = table.get_index_pk().range(span.clone()).collect();
            rows.extend(table.get_index_by_creditor().range(span));
            rows.sort_by_key(|a| (a.debtor.value, a.creditor.value, a.asset_id));
            rows.dedup_by_key(|a| (a.debtor.value, a.creditor.value, a.asset_id));
            Ok(rows
                .into_iter()
                .filter(|a| {
                    (want_debtor && a.debtor == account) || (want_creditor && a.creditor == account)
                })
                .map(BookAuthView::from)
                .collect())
        }

        /// Credit lines where `account` is creditor and/or debtor. Only lines
        /// the caller is a party to are returned: ask about someone else and
        /// you see the lines between you. `limit` / `exposure` are human
        /// decimals for the line's asset.
        async fn creditLines(
            &self,
            account: AccountNumber,
            asCreditor: Option<bool>,
            asDebtor: Option<bool>,
        ) -> Result<Vec<CreditLineView>> {
            let me = self.user()?;
            let want_creditor = asCreditor.unwrap_or(true);
            let want_debtor = asDebtor.unwrap_or(true);
            Ok(pairs_involving(account)
                .iter()
                .flat_map(pair_lines)
                .filter(|(creditor, debtor, _, _)| *creditor == me || *debtor == me)
                .filter(|(creditor, debtor, _, _)| {
                    (want_creditor && *creditor == account) || (want_debtor && *debtor == account)
                })
                .map(|(creditor, debtor, asset_id, line)| {
                    CreditLineView::from_line(creditor, debtor, asset_id, line)
                })
                .collect())
        }

        /// Obligations where `account` is creditor and/or debtor: one per pair
        /// row with a balance, in the owed direction. Only obligations the
        /// caller is a party to are returned. `amount` is a human decimal for
        /// the obligation's asset.
        async fn obligations(
            &self,
            account: AccountNumber,
            asCreditor: Option<bool>,
            asDebtor: Option<bool>,
        ) -> Result<Vec<ObligationView>> {
            let me = self.user()?;
            let want_creditor = asCreditor.unwrap_or(true);
            let want_debtor = asDebtor.unwrap_or(true);
            Ok(pairs_involving(account)
                .iter()
                .filter_map(ObligationView::from_pair)
                .filter(|o| o.creditor == me || o.debtor == me)
                .filter(|o| {
                    (want_creditor && o.creditor == account) || (want_debtor && o.debtor == account)
                })
                .collect())
        }

        /// Pair exposure: what `debtor` owes `creditor` in `assetId`.
        /// Human decimal for that asset. The caller must be one of the two.
        async fn exposure(
            &self,
            creditor: AccountNumber,
            debtor: AccountNumber,
            assetId: u16,
        ) -> Result<Decimal> {
            let me = self.user()?;
            if me != creditor && me != debtor {
                return Err(async_graphql::Error::new(
                    "you can only read an exposure you are a party to",
                ));
            }
            Ok(Decimal::new(
                Pair::exposure(creditor, debtor, assetId),
                asset_precision(assetId),
            ))
        }

        /// Only the caller's explicit currency defaults and per-person exceptions.
        async fn nettingSettings(&self) -> Result<Vec<NettingSetting>> {
            let me = self.user()?;
            Ok(RoutingPolicyTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((me, FIRST_ACCOUNT, 0)..=(me, LAST_ACCOUNT, u16::MAX))
                .filter_map(|p| {
                    Some(NettingSetting {
                        assetId: p.asset_id,
                        counterparty: p.counterparty,
                        isGlobal: p.counterparty == GLOBAL,
                        allowed: p.netting?,
                    })
                })
                .collect())
        }

        /// Largest permitted circular cancellation for the caller, if any.
        /// The other participants and individual balances stay inside the seal.
        async fn settlementOpportunities(
            &self,
            assetId: u16,
        ) -> Result<Vec<SettlementOpportunity>> {
            let Some(circle) = best_settlement(self.user()?, assetId)? else {
                return Ok(Vec::new());
            };
            let settlement = circle
                .seal(&routing_key()?, &random_bytes())
                .map_err(async_graphql::Error::new)?;
            Ok(vec![SettlementOpportunity {
                assetId,
                amount: Decimal::new(circle.amount().into(), asset_precision(assetId)),
                settlement,
                expiresAt: circle.expires_at,
            }])
        }

        /// Path-forward offers posted by `poster` (global + specific next
        /// hops). Routing fees are private: only the poster may read them.
        async fn forwardOffers(&self, poster: AccountNumber) -> Result<Vec<ForwardOfferView>> {
            self.require(poster, "forwarding offers")?;
            Ok(RoutingPolicyTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((poster, FIRST_ACCOUNT, 0)..=(poster, LAST_ACCOUNT, u16::MAX))
                .filter_map(ForwardOfferView::from_policy)
                .collect())
        }

        /// Claim offers posted by `poster` (buy and sell, global + specific).
        async fn claimOffers(&self, poster: AccountNumber) -> Vec<ClaimOfferView> {
            ClaimOfferTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((poster, FIRST_ACCOUNT, 0, 0)..=(poster, LAST_ACCOUNT, u16::MAX, u8::MAX))
                .map(ClaimOfferView::from)
                .collect()
        }

        /// Requests where `account` is poster and/or named counterparty. Only
        /// requests the caller posted or is named on are returned. Open
        /// invoices (`counterparty` 0) appear only for the poster.
        async fn requests(
            &self,
            account: AccountNumber,
            asPoster: Option<bool>,
            asCounterparty: Option<bool>,
            openOnly: Option<bool>,
        ) -> Result<Vec<PayRequestView>> {
            let me = self.user()?;
            let want_poster = asPoster.unwrap_or(true);
            let want_counter = asCounterparty.unwrap_or(true);
            let open_only = openOnly.unwrap_or(false);
            // What the caller posted, plus what names them. Id order, no repeats.
            let table = RequestTab::with_service(tally::SERVICE);
            let span = (me, 0)..=(me, u32::MAX);
            let mut rows: Vec<PayRequest> =
                table.get_index_by_poster().range(span.clone()).collect();
            rows.extend(table.get_index_by_counterparty().range(span));
            rows.sort_by_key(|r| r.id);
            rows.dedup_by_key(|r| r.id);
            Ok(rows
                .into_iter()
                .filter(|r| {
                    (want_poster && r.poster == account)
                        || (want_counter && r.counterparty == account)
                })
                .filter(|r| !open_only || r.remaining.value > 0)
                .map(PayRequestView::from)
                .collect())
        }

        /// One request by id. The poster and the named counterparty can read
        /// it. An open invoice (`counterparty` 0) can be read by any signed-in
        /// caller, because its link is how it is paid.
        async fn request(&self, id: u32) -> Result<Option<PayRequestView>> {
            let me = self.user()?;
            Ok(PayRequest::get(id)
                .filter(|r| r.poster == me || r.counterparty == me || r.counterparty.value == 0)
                .map(PayRequestView::from))
        }

        /// One open request by `(poster, refId)`. Same visibility rules as `request`.
        async fn requestByRef(
            &self,
            poster: AccountNumber,
            refId: String,
        ) -> Result<Option<PayRequestView>> {
            let me = self.user()?;
            let ref_id = refId
                .parse::<u64>()
                .ok()
                .filter(|&n| n != 0)
                .ok_or_else(|| async_graphql::Error::new("refId must be a positive integer"))?;
            Ok(PayRequest::get_by_ref(poster, ref_id)
                .filter(|r| r.poster == me || r.counterparty == me || r.counterparty.value == 0)
                .filter(|r| r.remaining.value > 0 && r.is_live())
                .map(PayRequestView::from))
        }

        /// Repeating payments where `account` is the payer or the payee.
        /// Only series the caller is a party to are returned.
        async fn payAuths(&self, account: AccountNumber) -> Result<Vec<PayAuthView>> {
            let me = self.user()?;
            // Series the caller pays plus series that pay them. Id order, no repeats.
            let table = PayAuthTab::with_service(tally::SERVICE);
            let span = (me, 0)..=(me, u32::MAX);
            let mut rows: Vec<PayAuth> = table.get_index_by_payer().range(span.clone()).collect();
            rows.extend(table.get_index_by_payee().range(span));
            rows.sort_by_key(|row| row.id);
            rows.dedup_by_key(|row| row.id);
            Ok(rows
                .into_iter()
                .filter(|row| row.payer == account || row.payee == account)
                .map(PayAuthView::from)
                .collect())
        }

        /// Tokens precision (for cash-quote rates).
        async fn tokenPrecision(&self, tokenId: u32) -> Result<u8> {
            Ok(token_precision(tokenId)?.value())
        }

        /// Cash quotes (Tally asset ↔ token) posted by `poster`. Like
        /// `fxOffers`, there is no way to list every account's quotes: you ask
        /// about one account. Without `poster` the answer is empty.
        async fn cashQuotes(&self, poster: Option<AccountNumber>) -> Result<Vec<CashQuoteView>> {
            let Some(who) = poster else {
                return Ok(Vec::new());
            };
            CashQuoteTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((who, 0, 0, false)..=(who, u16::MAX, u32::MAX, true))
                .map(CashQuoteView::from_row)
                .collect()
        }

        /// Tokens in Tally's `{poster}/{token_id}` sub-account (cash window).
        /// The tokens a poster has used come from Tally's own index, and each
        /// balance is asked of Tally: the Tokens tables are not ours to read.
        async fn cashVault(&self, poster: AccountNumber) -> Result<Vec<CashVaultView>> {
            VaultTokenTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((poster, 0)..=(poster, u32::MAX))
                .filter_map(|v| {
                    let balance = tally::Wrapper::call().csh_vault_bal(poster, v.token_id);
                    if balance.value == 0 {
                        return None;
                    }
                    Some(token_precision(v.token_id).map(|precision| CashVaultView {
                        poster,
                        tokenId: v.token_id,
                        balance: Decimal::new(balance, precision),
                    }))
                })
                .collect()
        }

        /// Tokens in `account`'s own wallet, for funding a pool or the vault.
        /// Read through the Tokens service, which owns them. Only the account
        /// itself may ask.
        async fn walletBalance(&self, account: AccountNumber, tokenId: u32) -> Result<Decimal> {
            self.require(account, "your wallet balance")?;
            let token = token_row(tokenId)?;
            // Tokens authorizes the service caller, not the HTTP session. Only
            // tokens+1 can use readAs on behalf of a signed-in wallet owner.
            let caller = get_service();
            if account != caller
                && account != caller.base()
                && !(token.issuer == caller && token.flags.has(TokenSettings::ISSUER_SEES_ALL))
            {
                return Err(async_graphql::Error::new(
                    "read your wallet balance through the Tokens plugin",
                ));
            }
            let balance = Tokens::call().getBalance(tokenId, account);
            Ok(Decimal::new(balance, checked_precision(&token)?))
        }

        /// Tokens Tally has credited to `account` that have not been debited
        /// into `account`'s wallet yet. Read through the Tokens service; only
        /// the account itself may ask.
        async fn pendingTokenBalance(
            &self,
            account: AccountNumber,
            tokenId: u32,
        ) -> Result<Decimal> {
            self.require(account, "your pending token balance")?;
            let token = token_row(tokenId)?;
            let balance = pending_tokens(&token, account)?;
            Ok(Decimal::new(balance, checked_precision(&token)?))
        }

        /// FX quotes posted by `poster` (middle man / claim holder). Without
        /// `poster` the answer is empty.
        async fn fxOffers(&self, poster: Option<AccountNumber>) -> Vec<FxOfferView> {
            let Some(who) = poster else {
                return Vec::new();
            };
            FxOfferTab::with_service(tally::SERVICE)
                .get_index_pk()
                .range((who, 0, 0, false)..=(who, u16::MAX, u16::MAX, true))
                .map(FxOfferView::from)
                .collect()
        }

        /// Whether a routing key exists. Without one no route can be sealed or opened.
        async fn routingReady(&self) -> bool {
            routing_key().is_ok()
        }

        /// Search a path and seal it. The hops are not in this result.
        ///
        /// `amount` is a decimal string. Exact-out requires the payee to receive
        /// that amount exactly, skipping routes that round past it. Otherwise
        /// it is what the payer sends. Caller must be the payer or the payee.
        /// Optional `firstHop` pins hop 0; optional `lastHop` pins the final debtor into `to`.
        #[allow(clippy::too_many_arguments)]
        async fn quotePath(
            &self,
            from: AccountNumber,
            to: AccountNumber,
            amount: String,
            fromAsset: u16,
            toAsset: Option<u16>,
            maxHops: Option<u8>,
            exactOut: Option<bool>,
            firstHop: Option<AccountNumber>,
            lastHop: Option<AccountNumber>,
        ) -> Result<RouteQuote> {
            let user = self.user()?;
            if user != from && user != to {
                return Err(async_graphql::Error::new(
                    "sign in as the payer or the payee to quote a path",
                ));
            }
            if from == to && toAsset == Some(fromAsset) {
                return Err(async_graphql::Error::new(
                    "from and to are the same account",
                ));
            }
            let exact_out = exactOut.unwrap_or(false);
            let amount_asset = if exact_out {
                toAsset.unwrap_or(fromAsset)
            } else {
                fromAsset
            };
            let amount_raw = Quantity::from_str(&amount, asset_precision(amount_asset))
                .map_err(|_| async_graphql::Error::new("amount is not a valid decimal"))?
                .value;
            if amount_raw == 0 {
                return Err(async_graphql::Error::new("amount must be positive"));
            }
            if exact_out && toAsset.is_none() {
                return Err(async_graphql::Error::new(
                    "exact-out quote requires toAsset",
                ));
            }
            let max_hops = maxHops.unwrap_or(6).clamp(1, 12);
            let amount = if exact_out {
                RouteAmount::Receive(OutputTarget::Exact(amount_raw))
            } else {
                RouteAmount::Send(amount_raw)
            };
            seal_route(
                user, from, to, amount, fromAsset, toAsset, max_hops, firstHop, lastHop,
            )
        }

        /// Private transfer preview. Amount is raw input, or raw destination
        /// units when exactOut. Only the signed-in payer can simulate their book.
        /// Optional `firstHop` pins hop 0; optional `lastHop` pins the final debtor into `to`.
        #[allow(clippy::too_many_arguments)]
        async fn quotePayment(
            &self,
            to: AccountNumber,
            amount: String,
            fromAsset: u16,
            toAsset: u16,
            maxHops: Option<u8>,
            exactOut: Option<bool>,
            firstHop: Option<AccountNumber>,
            lastHop: Option<AccountNumber>,
        ) -> Result<PaymentQuote> {
            let payer = self.user()?;
            if payer == to {
                return Err(async_graphql::Error::new(
                    "from and to are the same account",
                ));
            }
            let raw = amount
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    async_graphql::Error::new("amount must be a positive raw integer")
                })?;
            let exact = exactOut.unwrap_or(false);
            let target = if exact {
                RouteAmount::Receive(OutputTarget::Exact(raw))
            } else {
                RouteAmount::Send(raw)
            };
            let depth = maxHops.unwrap_or(6).clamp(1, 12);
            let mut graph = build_path_graph(&[payer, to], depth);
            limit_path_endpoints(&mut graph.lines, payer, to, Some(toAsset), firstHop, lastHop);
            let paths = match graph.single(payer, to, target, fromAsset, Some(toAsset), depth) {
                Some(path) => vec![path],
                None => tally::path_find::find_payment_split(
                    &graph.lines,
                    &graph.routing,
                    &graph.fx,
                    payer,
                    to,
                    raw,
                    fromAsset,
                    toAsset,
                    depth,
                    graph.now,
                    exact,
                )
                .ok_or_else(|| async_graphql::Error::new("no path or split payment available"))?,
            };
            let mut amount_in = 0u64;
            let mut amount_out = 0u64;
            let mut legs = Vec::with_capacity(paths.len());
            for path in &paths {
                amount_in = amount_in
                    .checked_add(path.amount_in)
                    .ok_or_else(|| async_graphql::Error::new("payment input overflow"))?;
                amount_out = amount_out
                    .checked_add(path.amount_out)
                    .ok_or_else(|| async_graphql::Error::new("payment output overflow"))?;
                legs.push(seal_quote(
                    path,
                    payer,
                    to,
                    fromAsset,
                    path.amount_out,
                    graph.now,
                )?);
            }
            Ok(PaymentQuote {
                amountIn: amount_in.to_string(),
                amountOut: amount_out.to_string(),
                minReturn: amount_out.to_string(),
                expiresAt: graph.now + QUOTE_TTL,
                legs,
                simulation: simulate_payment(payer, fromAsset, &paths, amount_in)?,
            })
        }

        /// Sell an exact decimal amount of one IOU for another as the signed-in
        /// user. A single route or a split, with no intermediary identities.
        async fn quoteSwap(
            &self,
            amount: String,
            fromAsset: u16,
            toAsset: u16,
            maxHops: Option<u8>,
        ) -> Result<SwapQuote> {
            let user = self.user()?;
            if fromAsset == toAsset {
                return Err(async_graphql::Error::new("swap requires different assets"));
            }
            let from = Asset::get(fromAsset)
                .ok_or_else(|| async_graphql::Error::new("unknown input asset"))?;
            let amount_in = Quantity::from_str(&amount, from.precision)
                .map_err(|_| async_graphql::Error::new("amount is not a valid decimal"))?
                .value;
            if amount_in == 0 {
                return Err(async_graphql::Error::new("amount must be positive"));
            }
            let max_hops = maxHops.unwrap_or(6).clamp(1, 12);
            let RoutingGraph {
                lines,
                routing,
                fx,
                now,
            } = build_path_graph(&[user], max_hops);
            let plan = tally::path_find::find_tally_swap(
                &lines, &routing, &fx, user, amount_in, fromAsset, toAsset, max_hops, now,
            )
            .ok_or_else(|| async_graphql::Error::new("no path"))?;
            let legs = plan
                .legs
                .iter()
                .map(|leg| seal_quote(leg, user, user, fromAsset, leg.amount_out, now))
                .collect::<Result<Vec<_>>>()?;
            Ok(SwapQuote {
                amountIn: amount_in.to_string(),
                amountOut: plan.amount_out.to_string(),
                minReturn: plan.amount_out.to_string(),
                expiresAt: legs[0].expiresAt,
                legs,
            })
        }

        /// Quote selling `amount` raw tokens into `owner`'s pool for `assetId`,
        /// then routing the proceeds back to yourself in `toAsset`: tokens for
        /// an IOU the pool does not pay in, through relays and FX offers.
        /// Submit the route with `tok_sell_path`.
        ///
        /// The search counts the claim the sale will book on `owner` as if it
        /// already existed, and the route must start by spending it.
        async fn quoteTokenSell(
            &self,
            owner: AccountNumber,
            assetId: u16,
            tokenId: u32,
            amount: String,
            toAsset: u16,
            maxHops: Option<u8>,
        ) -> Result<TokenSellQuote> {
            let user = self.user()?;
            if owner == user {
                return Err(async_graphql::Error::new("cannot swap with self"));
            }
            if toAsset == assetId {
                return Err(async_graphql::Error::new(
                    "the pool already pays in that asset: use tok_relay_in",
                ));
            }
            let tokens: u64 = amount
                .trim()
                .parse()
                .map_err(|_| async_graphql::Error::new("amount must be a whole raw number"))?;
            if tokens == 0 {
                return Err(async_graphql::Error::new("amount must be positive"));
            }
            let relay = TokenRelayTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&(owner, assetId, tokenId))
                .ok_or_else(|| async_graphql::Error::new("that pool does not exist"))?;
            let claim = sale_pool(&relay, pool_tokens(&relay))
                .owed(tokens)
                .ok_or_else(|| async_graphql::Error::new("the pool cannot fill that amount"))?;

            let max_hops = maxHops.unwrap_or(6).clamp(2, 12);
            let sale = Connection::get_live(user, owner, assetId);
            let first = sale_first_hop(&sale, claim).ok_or_else(|| {
                async_graphql::Error::new("no path from that pool's asset to yours")
            })?;
            let route = seal_token_sell_route(first, toAsset, max_hops)?;
            Ok(TokenSellQuote {
                tokens: tokens.to_string(),
                claim: claim.to_string(),
                route,
            })
        }

        /// What `owner`'s token pool for `assetId` and `tokenId` pays or takes
        /// for `amount` (raw units), with the owner's global forward applied.
        /// `tokensIn` false: `amount` is Tally and tokens come out. True:
        /// `amount` is tokens and Tally comes out. Signed in only, like a path
        /// quote: the forward fee shows up in the result.
        async fn tokenSwapQuote(
            &self,
            owner: AccountNumber,
            assetId: u16,
            tokenId: u32,
            amount: String,
            tokensIn: bool,
        ) -> Result<TokenSwapQuoteView> {
            let user = self.user()?;
            let amount: u64 = amount
                .trim()
                .parse()
                .map_err(|_| async_graphql::Error::new("amount must be a whole raw number"))?;
            if amount == 0 {
                return Err(async_graphql::Error::new("amount must be positive"));
            }
            // A pool you cannot see does not exist, as far as you can tell.
            let missing = || async_graphql::Error::new("that pool does not exist");
            if !pool_visible(user, owner) {
                return Err(missing());
            }
            let relay = TokenRelayTable::with_service(tally::SERVICE)
                .get_index_pk()
                .get(&(owner, assetId, tokenId))
                .ok_or_else(missing)?;
            pool_quote(&relay, amount, tokensIn)
                .ok_or_else(|| async_graphql::Error::new("the pool cannot fill that amount"))
        }

        /// A swap between `assetId` and `tokenId`, priced and ready to sign.
        /// The UI does not display owners. They are not secret from the client:
        /// a buy's route names its payee, and direct sales name each owner.
        ///
        /// `sell` false buys tokens with the IOU: when `exactOut` is false
        /// (default), `amount` is the IOU in human decimals; when `exactOut` is
        /// true, `amount` is the exact token amount to buy (with a 1% curve
        /// slippage margin). The plan carries a sealed route to the pool for
        /// `pathCash`. Any pool you can reach through the network will do,
        /// including cross-asset pools reached through FX.
        /// `sell` true sells tokens from your wallet: `amount` is tokens.
        /// Neighbour pools in the same asset use direct `tok_relay_in`; other
        /// reachable pools route the proceeds back via `tok_sell_path`.
        /// `maxPools` defaults to 1. Opt in to 2–4 direct pools to receive
        /// `tok_split_in` legs when the split pays more after fees.
        async fn tokenSwapPlan(
            &self,
            assetId: u16,
            tokenId: u32,
            amount: String,
            sell: bool,
            maxHops: Option<u8>,
            exactOut: Option<bool>,
            maxPools: Option<u8>,
        ) -> Result<TokenSwapPlanView> {
            let user = self.user()?;
            let exact_out = !sell && exactOut.unwrap_or(false);
            let precision = if sell || exact_out {
                token_precision(tokenId)?
            } else {
                asset_precision(assetId)
            };
            let amount_raw = Quantity::from_str(amount.trim(), precision)
                .map_err(|_| async_graphql::Error::new("amount is not a valid decimal"))?
                .value;
            if amount_raw == 0 {
                return Err(async_graphql::Error::new("amount must be positive"));
            }
            let pools: Vec<(TokenRelay, u64)> = TokenRelayTable::with_service(tally::SERVICE)
                .get_index_pk()
                .iter()
                .filter(|r| r.token_id == tokenId && r.owner != user)
                .map(|r| {
                    let held = pool_tokens(&r);
                    (r, held)
                })
                .filter(|(r, held)| r.reserve_tally.value > 0 && *held > 0)
                .collect();
            if pools.is_empty() {
                return Err(async_graphql::Error::new(
                    "no pool you can reach swaps this IOU for that token",
                ));
            }

            if sell {
                return token_sale_plan(
                    user,
                    assetId,
                    amount_raw,
                    &pools,
                    maxHops.unwrap_or(6).clamp(2, 12),
                    usize::from(maxPools.unwrap_or(1)).clamp(1, split::MAX_LEGS),
                );
            }

            let max_hops = maxHops.unwrap_or(6).clamp(1, 12);
            if exact_out {
                // Exact tokens out: find the pool whose sealed route costs the
                // least `assetId` to deliver at least `amount_raw` tokens.
                let mut candidates: Vec<(&TokenRelay, u64)> = pools
                    .iter()
                    .filter_map(|(r, held)| {
                        let exact =
                            try_swap_in(r.reserve_tally.value, *held, amount_raw, r.fee_ppm)?;
                        // 1% curve buffer so minor pool movement before signing still fills.
                        let buffered = exact.checked_add(exact / 100)?;
                        tokens_out(r, *held, buffered)?;
                        Some((r, buffered))
                    })
                    .collect();
                if candidates.is_empty() {
                    return Err(async_graphql::Error::new("no pool holds that many tokens"));
                }
                // Try same-asset pools first (cheapest first), then cross-asset pools (deepest first).
                candidates.sort_by_key(|(r, tally_needed)| (r.asset_id != assetId, *tally_needed));
                let mut first_error: Option<async_graphql::Error> = None;
                let best = candidates
                    .into_iter()
                    .take(MAX_SWAP_POOLS)
                    .filter_map(|(r, tally_needed)| {
                        let route = match seal_route(
                            user,
                            user,
                            r.owner,
                            RouteAmount::Receive(OutputTarget::AtLeast(tally_needed)),
                            assetId,
                            Some(r.asset_id),
                            max_hops,
                            None,
                            None,
                        ) {
                            Ok(route) => route,
                            Err(e) => {
                                first_error.get_or_insert(e);
                                return None;
                            }
                        };
                        let amount_in: u64 = route.amountIn.parse().ok()?;
                        let direct = route.hopCount <= 1;
                        let owed = if direct {
                            TokenRelay::try_owed_with_forward(
                                r.owner,
                                r.asset_id,
                                Quantity::new(amount_in),
                            )?
                            .value
                        } else {
                            amount_in
                        };
                        Some((route, owed))
                    })
                    .min_by_key(|(_, owed)| *owed);
                let (route, owed) = best.ok_or_else(|| {
                    first_error.unwrap_or_else(|| {
                        async_graphql::Error::new("no pool can fill that many tokens")
                    })
                })?;
                return Ok(TokenSwapPlanView {
                    sell: false,
                    hopCount: route.hopCount,
                    amountIn: route.amountIn,
                    route: Some(route.route),
                    owed: owed.to_string(),
                    tokens: amount_raw.to_string(),
                    owner: None,
                    legs: Vec::new(),
                });
            }

            // Exact-in buy: price same-asset pools that look best on their
            // curves (falling back to cross-asset pools if needed), then route.
            let same_asset_pools: Vec<&(TokenRelay, u64)> = pools
                .iter()
                .filter(|(r, _)| r.asset_id == assetId)
                .collect();
            let mut ranked: Vec<&(TokenRelay, u64)> = if !same_asset_pools.is_empty() {
                same_asset_pools
            } else {
                pools.iter().collect()
            };
            ranked.sort_by_key(|(r, held)| {
                std::cmp::Reverse(tokens_out(r, *held, amount_raw).unwrap_or(0))
            });
            // The first pool's routing error is the one to report when none
            // can be reached, as `quotePath` would.
            let mut first_error: Option<async_graphql::Error> = None;
            let best = ranked
                .into_iter()
                .take(MAX_SWAP_POOLS)
                .filter_map(|(r, held)| {
                    let route = match seal_route(
                        user,
                        user,
                        r.owner,
                        RouteAmount::Send(amount_raw),
                        assetId,
                        Some(r.asset_id),
                        max_hops,
                        None,
                        None,
                    ) {
                        Ok(route) => route,
                        Err(e) => {
                            first_error.get_or_insert(e);
                            return None;
                        }
                    };
                    // A one-hop path hands the pool exactly what you send. A
                    // longer one hands it what is left after fees.
                    let direct = route.hopCount <= 1;
                    let tally_in: u64 = if direct {
                        route.amountIn.parse().ok()?
                    } else {
                        route.amountOut.parse().ok()?
                    };
                    let tokens = tokens_out(r, *held, tally_in)?;
                    // Only a direct swap pays the owner's forward on top.
                    let owed = if direct {
                        TokenRelay::try_owed_with_forward(
                            r.owner,
                            r.asset_id,
                            Quantity::new(tally_in),
                        )?
                        .value
                    } else {
                        amount_raw
                    };
                    Some((route, owed, tokens))
                })
                .max_by_key(|(_, owed, tokens)| (*tokens, std::cmp::Reverse(*owed)));
            let (route, owed, tokens) = best.ok_or_else(|| {
                first_error
                    .unwrap_or_else(|| async_graphql::Error::new("no pool can fill that amount"))
            })?;
            Ok(TokenSwapPlanView {
                sell: false,
                hopCount: route.hopCount,
                amountIn: route.amountIn,
                route: Some(route.route),
                owed: owed.to_string(),
                tokens: tokens.to_string(),
                owner: None,
                legs: Vec::new(),
            })
        }

        /// Constant-product Tally relays. Omit `owner` for every relay.
        async fn tallyRelays(&self, owner: Option<AccountNumber>) -> Vec<TallyRelayView> {
            let table = TallyRelayTable::with_service(tally::SERVICE);
            let rows: Vec<TallyRelay> = match owner {
                Some(o) => table
                    .get_index_pk()
                    .range((o, 0, 0)..=(o, u16::MAX, u16::MAX))
                    .collect(),
                None => table.get_index_pk().iter().collect(),
            };
            rows.into_iter().map(TallyRelayView::from_row).collect()
        }

        /// Tally↔token pools you can see: your own, and your immediate
        /// neighbours' (anyone you have a line with either way, or a debt
        /// with, in any asset). Pools are not listed to the rest of the
        /// network; buying from them goes through `tokenSwapPlan`. Omit
        /// `owner` for all of them.
        /// `tokenReserve` is the pair sub-account `{owner}/{asset}/{token}`.
        async fn tokenRelays(&self, owner: Option<AccountNumber>) -> Result<Vec<TokenRelayView>> {
            let user = self.user()?;
            let table = TokenRelayTable::with_service(tally::SERVICE);
            let rows: Vec<TokenRelay> = match owner {
                Some(o) => table
                    .get_index_pk()
                    .range((o, 0, 0)..=(o, u16::MAX, u32::MAX))
                    .collect(),
                None => table.get_index_pk().iter().collect(),
            };
            rows.into_iter()
                .filter(|r| pool_visible(user, r.owner))
                .map(relay_view)
                .collect()
        }

        /// The IOU and token pairs some pool swaps, to offer on the swap page.
        /// No owners and no counts: `tokenSwapPlan` picks the pool.
        async fn tokenSwapPairs(&self) -> Result<Vec<TokenSwapPairView>> {
            self.user()?;
            let mut pairs: Vec<(u16, u32)> = TokenRelayTable::with_service(tally::SERVICE)
                .get_index_pk()
                .iter()
                .map(|r| (r.asset_id, r.token_id))
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            Ok(pairs
                .into_iter()
                .map(|(assetId, tokenId)| TokenSwapPairView { assetId, tokenId })
                .collect())
        }

        /// Activity history for `account`. Omit `counterparty` / `assetId` for
        /// the full feed (inbox). `last` is Relay-style (chronological page).
        /// Amounts are human decimals.
        async fn activity(
            &self,
            account: AccountNumber,
            counterparty: Option<AccountNumber>,
            assetId: Option<u16>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<ActivityEvent>> {
            // Your history only. Another account's feed names who it paid.
            self.require(account, "activity")?;
            // `?` params are bound as TEXT. asset_id is an integer column, so
            // `asset_id = ?` with "1" matches nothing; interpolate like Tokens.
            let mut cond = "account = ?".to_string();
            let mut params = vec![account.to_string()];
            if let Some(who) = counterparty {
                cond.push_str(" AND counterparty = ?");
                params.push(who.to_string());
            }
            if let Some(id) = assetId {
                cond.push_str(&format!(" AND (asset_id = {id} OR other_asset_id = {id})"));
            }
            let default_last = if counterparty.is_some() && assetId.is_some() {
                50
            } else {
                200
            };
            EventQuery::new("history.tally.activity")
                .condition_with_params(cond, params)
                .first(first)
                .last(last.or_else(|| first.is_none().then_some(default_last)))
                .before(before)
                .after(after)
                .query()
        }
    }

    #[derive(SimpleObject)]
    struct PaymentQuote {
        amountIn: String,
        amountOut: String,
        minReturn: String,
        expiresAt: i64,
        legs: Vec<RouteQuote>,
        simulation: PaymentSimulation,
    }

    /// Payer-wide raw spend-asset totals, without identifying first hops.
    #[derive(SimpleObject)]
    struct PaymentSimulation {
        claimsBefore: String,
        claimsAfter: String,
        debtBefore: String,
        debtAfter: String,
        availableBefore: String,
        availableAfter: String,
        unwound: String,
        newDebt: String,
    }

    fn simulate_payment(
        payer: AccountNumber,
        asset: u16,
        paths: &[PathQuote],
        send: u64,
    ) -> Result<PaymentSimulation> {
        // The sender cannot recur inside a payment. Group first draws so a
        // shared reverse claim is only unwound once across all legs.
        let mut draws = std::collections::HashMap::<AccountNumber, u64>::new();
        for path in paths {
            let first = &path.hops[0];
            *draws.entry(first.account).or_default() += first.amount;
        }
        let (mut claims, mut debt, mut available, mut unwound) = (0u128, 0u128, 0u128, 0u128);
        for row in pairs_involving(payer)
            .iter()
            .filter(|r| r.asset_id == asset)
        {
            let conn = Connection::from_pair(row, payer);
            let reverse = conn.reverse().value;
            claims += u128::from(reverse);
            debt += u128::from(conn.forward().value);
            available += u128::from(reverse) + u128::from(conn.line_headroom());
            if let Some(draw) = draws.remove(&conn.creditor) {
                if draw > conn.capacity() {
                    return Err(async_graphql::Error::new("insufficient payment capacity"));
                }
                unwound += u128::from(draw.min(reverse));
            }
        }
        if !draws.is_empty() {
            return Err(async_graphql::Error::new("no path"));
        }
        let new_debt = u128::from(send) - unwound;
        Ok(PaymentSimulation {
            claimsBefore: claims.to_string(),
            claimsAfter: (claims - unwound).to_string(),
            debtBefore: debt.to_string(),
            debtAfter: (debt + new_debt).to_string(),
            availableBefore: available.to_string(),
            availableAfter: (available - u128::from(send)).to_string(),
            unwound: unwound.to_string(),
            newDebt: new_debt.to_string(),
        })
    }

    /// Aggregate raw amounts and the independently sealed routes to submit together.
    #[derive(SimpleObject)]
    struct SwapQuote {
        amountIn: String,
        amountOut: String,
        minReturn: String,
        expiresAt: i64,
        legs: Vec<RouteQuote>,
    }

    #[derive(SimpleObject)]
    struct RouteQuote {
        /// Sealed hop list. Submit this to `path_pay` / `pay_inv` / `run_pay_auth`.
        route: String,
        /// Raw units the payer is drawn for.
        amountIn: String,
        /// Raw units the payee receives.
        amountOut: String,
        /// Raw units to pass as `min_return`.
        minReturn: String,
        expiresAt: i64,
        /// How many hops were sealed. The blob itself does not reveal this.
        hopCount: u8,
    }

    /// A token sale routed onward. `route` pays `claim` from the pool owner
    /// back to the seller in the asset they asked for.
    #[derive(SimpleObject)]
    struct TokenSellQuote {
        /// Raw tokens sold.
        tokens: String,
        /// Raw units of the pool's asset the sale books, after the owner's forward.
        claim: String,
        route: RouteQuote,
    }

    /// Simulate the deposit and restrict the first draw to exactly its proceeds.
    /// Any debt cancelled by the deposit must be drawn again on the owner's
    /// line, restoring the previous exposure and spending that much budget.
    fn sale_first_hop(sale: &Connection, claim: u64) -> Option<LineEdge> {
        if claim > i64::MAX as u64 - sale.forward().value {
            return None;
        }
        let debt = sale.reverse().value;
        let redraw = debt.min(claim);
        if redraw > 0 {
            let line = Pair::line(sale.debtor, sale.creditor, sale.asset_id)?;
            if debt > line.limit.value || (line.deplete_on_debit && redraw > line.remaining.value) {
                return None;
            }
        }
        Some(LineEdge {
            creditor: sale.debtor,
            debtor: sale.creditor,
            asset_id: sale.asset_id,
            capacity: claim,
            reverse_claim: claim - redraw,
            exposure: debt - redraw,
            is_line: false,
        })
    }

    /// Spend the token sale's proceeds on a route back to the seller.
    fn seal_token_sell_route(first: LineEdge, to_asset: u16, max_hops: u8) -> Result<RouteQuote> {
        let (user, owner) = (first.debtor, first.creditor);
        let (pool_asset, claim) = (first.asset_id, first.capacity);
        // The sale creates the first claim, so expand its owner even without a prior line.
        let RoutingGraph {
            mut lines,
            routing,
            fx,
            now,
        } = build_path_graph(&[user, owner], max_hops);
        for edge in &mut lines {
            // Disable other starts without losing the line as evidence of
            // consent for a later hop back to the seller.
            if edge.debtor == user && edge.asset_id == pool_asset {
                edge.capacity = 0;
            } else {
                edge.capacity = edge.capacity.min(i64::MAX as u64 - edge.exposure);
            }
        }
        lines.push(first);
        let quote = tally::path_find::find_tally_path_sell(
            &lines,
            &routing,
            &fx,
            user,
            user,
            claim,
            pool_asset,
            Some(to_asset),
            max_hops,
            now,
        )
        .filter(|q| q.hops.first().map(|h| h.account) == Some(owner))
        .ok_or_else(|| {
            async_graphql::Error::new(if to_asset == pool_asset {
                "no path"
            } else {
                "no path from that pool's asset to yours"
            })
        })?;
        seal_quote(&quote, user, user, pool_asset, quote.amount_out, now)
    }

    fn routing_key() -> Result<RouteKey> {
        RouteKeyTable::with_service(tally::SERVICE)
            .get_index_pk()
            .get(&0)
            .ok_or_else(|| {
                async_graphql::Error::new("routing key is not set; the operator must run deploy.sh")
            })
    }

    fn random_bytes<const N: usize>() -> [u8; N] {
        let mut bytes = [0; N];
        unsafe {
            psibase::native_raw::getRandom(bytes.as_mut_ptr(), bytes.len());
        }
        bytes
    }

    /// Seal a found path into a route `path_pay`, `path_cash` or
    /// `tok_sell_path` can open.
    fn seal_quote(
        quote: &tally::path_find::PathQuote,
        from: AccountNumber,
        to: AccountNumber,
        from_asset: u16,
        min_return: u64,
        now: i64,
    ) -> Result<RouteQuote> {
        let key = routing_key()?;
        let hops = &quote.hops;
        let last_asset = hops.last().map(|h| h.asset_id).unwrap_or(from_asset);
        let amount_out = quote.amount_out;
        let expires_at = now + QUOTE_TTL;
        let terms = tally::route::RouteTerms {
            epoch: key.epoch,
            payer: from,
            payee: to,
            from_asset,
            to_asset: last_asset,
            amount_in: quote.amount_in,
            amount_out,
            expires_at,
        };
        let route = tally::route::seal(&key.secret, terms, hops, &random_bytes())
            .map_err(async_graphql::Error::new)?;
        Ok(RouteQuote {
            route,
            amountIn: quote.amount_in.to_string(),
            amountOut: amount_out.to_string(),
            minReturn: min_return.to_string(),
            expiresAt: expires_at,
            hopCount: hops.len() as u8,
        })
    }

    /// Expand each debtor once using both pair indexes. A posted line already
    /// includes its reverse claim; only a missing line needs an unwind-only edge.
    fn reachable_lines(
        seeds: &[AccountNumber],
        max_hops: u8,
    ) -> (Vec<LineEdge>, Vec<AccountNumber>) {
        let mut seen = HashSet::new();
        let mut accounts: Vec<_> = seeds.iter().copied().filter(|a| seen.insert(*a)).collect();
        let mut lines = Vec::new();
        let mut unwind = Vec::new();
        let mut start = 0;
        for _ in 0..max_hops {
            let end = accounts.len();
            if start == end {
                break;
            }
            let line_start = lines.len();
            let unwind_start = unwind.len();
            for i in start..end {
                let debtor = accounts[i];
                for row in pairs_involving(debtor) {
                    let conn = Connection::from_pair(&row, debtor);
                    let is_line = conn.line().is_some();
                    if !is_line && conn.reverse().value == 0 {
                        continue;
                    }
                    // Keep zero-limit lines: they establish consent in other assets.
                    let edge = LineEdge {
                        creditor: conn.creditor,
                        debtor,
                        asset_id: row.asset_id,
                        capacity: conn.capacity(),
                        reverse_claim: conn.reverse().value,
                        exposure: conn.forward().value,
                        is_line,
                    };
                    if seen.insert(conn.creditor) {
                        accounts.push(conn.creditor);
                    }
                    if is_line {
                        lines.push(edge);
                    } else {
                        unwind.push(edge);
                    }
                }
            }
            // Preserve primary-key order within each depth for equal-price paths.
            let key = |e: &LineEdge| {
                let (c, d) = (e.creditor.value, e.debtor.value);
                (c.min(d), c.max(d), e.asset_id, c)
            };
            lines[line_start..].sort_unstable_by_key(key);
            unwind[unwind_start..].sort_unstable_by_key(key);
            start = end;
        }
        lines.extend(unwind);
        accounts.sort_unstable_by_key(|a| a.value);
        (lines, accounts)
    }

    fn build_path_graph(seeds: &[AccountNumber], max_hops: u8) -> RoutingGraph {
        let (lines, accounts) = reachable_lines(seeds, max_hops);
        let now = now_seconds();
        let policies = RoutingPolicyTab::with_service(tally::SERVICE);
        let relays = TallyRelayTable::with_service(tally::SERVICE);
        let orders = FxOfferTab::with_service(tally::SERVICE);
        let mut routing = Vec::new();
        let mut fx = Vec::new();
        let mut relay_pairs = HashSet::new();
        for &owner in &accounts {
            for policy in policies
                .get_index_pk()
                .range((owner, FIRST_ACCOUNT, 0)..=(owner, LAST_ACCOUNT, u16::MAX))
            {
                let Some(offer) = policy.forwarding else {
                    continue;
                };
                if !tally::tables::live_at(offer.expires_at, now) {
                    continue;
                }
                routing.push(RoutingEdge {
                    creditor: policy.counterparty,
                    debtor: owner,
                    asset_id: policy.asset_id,
                    hop_fee_fixed: offer.fee_fixed.value,
                    hop_fee_ppm: offer.fee_ppm,
                    expires_at: time_sec(offer.expires_at),
                    allow_unknown: offer.allow_unknown,
                });
            }
            for pool in relays
                .get_index_pk()
                .range((owner, 0, 0)..=(owner, u16::MAX, u16::MAX))
            {
                relay_pairs.insert((owner, pool.asset_lo, pool.asset_hi));
                for (from_asset, to_asset, input, output) in [
                    (
                        pool.asset_lo,
                        pool.asset_hi,
                        pool.reserve_lo,
                        pool.reserve_hi,
                    ),
                    (
                        pool.asset_hi,
                        pool.asset_lo,
                        pool.reserve_hi,
                        pool.reserve_lo,
                    ),
                ] {
                    fx.push(FxEdge {
                        poster: owner,
                        from_asset,
                        to_asset,
                        pricing: FxPricing::Relay {
                            reserve_in: input.value,
                            reserve_out: output.value,
                            fee_ppm: pool.fee_ppm,
                        },
                    });
                }
            }
        }
        for poster in accounts {
            for order in orders
                .get_index_pk()
                .range((poster, 0, 0, false)..=(poster, u16::MAX, u16::MAX, true))
            {
                let (from, to) = (order.from_asset, order.to_asset);
                if !order.poster_is_creditor
                    || order.rebook_only
                    || !tally::tables::live_at(order.expires_at, now)
                    || relay_pairs.contains(&(poster, from.min(to), from.max(to)))
                {
                    continue;
                }
                fx.push(FxEdge {
                    poster,
                    from_asset: from,
                    to_asset: to,
                    pricing: FxPricing::Order {
                        fee_fixed: order.fee_fixed.value,
                        rate: order.fx_rate,
                        remaining: order.remaining.value,
                        expires_at: time_sec(order.expires_at),
                    },
                });
            }
        }
        RoutingGraph {
            lines,
            routing,
            fx,
            now,
        }
    }

    /// Where the chain lets a payee-run payment start: the payee, an account
    /// the payer lined in any asset (even at 0), or an account that owes the
    /// payer, where the draw only unwinds the claim. Any other first
    /// hop can still use what that account already owes the payer, and no more.
    fn limit_first_hops_to_payer_consent(
        lines: &mut [LineEdge],
        payer: AccountNumber,
        payee: AccountNumber,
    ) {
        // Same rule as `Connection::knows`: a line in any asset. A debt is not
        // consent.
        let mut lined = HashSet::new();
        for row in pairs_involving(payer) {
            for (creditor, debtor, _, _) in pair_lines(&row) {
                if creditor == payer {
                    lined.insert(debtor);
                }
            }
        }
        for edge in lines.iter_mut() {
            if edge.debtor == payer && edge.creditor != payee && !lined.contains(&edge.creditor) {
                // Unwind only: the same shape as a reverse-claim-only edge.
                edge.capacity = edge.reverse_claim;
                edge.is_line = false;
            }
        }
    }

    /// Constrain the first creditor drawn by `from` and/or the final debtor
    /// drawing on `to` in the destination asset. The payee may be an intermediate
    /// in another asset. Zeroing capacity preserves `is_line` for consent checks.
    fn limit_path_endpoints(
        lines: &mut [LineEdge],
        from: AccountNumber,
        to: AccountNumber,
        to_asset: Option<u16>,
        first_hop: Option<AccountNumber>,
        last_hop: Option<AccountNumber>,
    ) {
        for edge in lines.iter_mut() {
            if let Some(fh) = first_hop {
                if edge.debtor == from && edge.creditor != fh {
                    edge.capacity = 0;
                }
            }
            if let Some(lh) = last_hop {
                if edge.creditor == to
                    && to_asset.is_none_or(|asset| edge.asset_id == asset)
                    && edge.debtor != lh
                {
                    edge.capacity = 0;
                }
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn last_hop_only_restricts_arrivals_in_the_destination_asset() {
        let payer = AccountNumber::new(1);
        let payee = AccountNumber::new(2);
        let via = AccountNumber::new(3);
        let arrival = |debtor, asset_id| LineEdge {
            creditor: payee,
            debtor,
            asset_id,
            capacity: 100,
            reverse_claim: 0,
            exposure: 0,
            is_line: true,
        };
        let mut lines = [arrival(payer, 1), arrival(payer, 2), arrival(via, 2)];
        limit_path_endpoints(&mut lines, payer, payee, Some(2), None, Some(via));
        assert_eq!(lines.each_ref().map(|edge| edge.capacity), [100, 0, 100]);

        // Without a destination asset, either asset could be the final draw.
        limit_path_endpoints(&mut lines, payer, payee, None, None, Some(via));
        assert_eq!(lines.each_ref().map(|edge| edge.capacity), [0, 0, 100]);
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );
        // A different host or a proxied request carries another app's session.
        let user = user.filter(|_| {
            if r_tokens::came_through_another_app(&request) {
                return false;
            }
            let root = http_server::Wrapper::call().rootHost(request.host.clone());
            request.host.eq_ignore_ascii_case(&format!(
                "{}.{}",
                tally::SERVICE,
                root.to_string_lossy()
            ))
        });
        serve_graphql(&request, Query { user })
            .or_else(|| serve_graphiql(&request))
            .or_else(|| psibase::serve_site(&request, "site"))
    }
}
