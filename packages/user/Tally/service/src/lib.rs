mod iso4217;
/// Shared fee / FX integer math (on-chain and path search).
pub mod math;
/// Off-chain path discovery for multi-hop `path_pay` (TokenSwap-style search).
pub mod path_find;
/// One pricing walk for a path, shared by the chain and the search.
pub mod pricing;
/// Sealed route envelopes. Search stays in the query service.
pub mod route;
/// Bounded quote search across token or IOU pools of one pair.
pub mod split;
pub mod tables;

/// Optional callback interface for services that post invoices with `notify = true`.
#[psibase::service(
    name = "tally-hooks",
    actions = "hooks_actions",
    wrapper = "hooks_wrapper",
    structs = "hooks_structs",
    dispatch = false,
    pub_constant = false
)]
#[allow(non_snake_case, unused_variables)]
pub mod hooks {
    use psibase::{services::token_types::Quantity, AccountNumber};

    /// Called on the poster after updating the invoice, before final removal.
    /// Authenticate Tally as sender. `payer` funded this payment and may differ
    /// from the billed account. Rejecting the call rolls back the entire payment.
    #[action]
    fn on_inv_paid(
        request_id: u32,
        asset_id: u16,
        total_paid: Quantity,
        total_invoiced: Quantity,
        payer: AccountNumber,
        ref_id: Option<u64>,
    ) {
        unimplemented!()
    }
}

#[psibase::service(name = "tally", tables = "tables::tables")]
pub mod service {
    use crate::tables::{
        assert_account_exists, draw_path, emit_activity_row, emit_pair_activity, last_hop_debtor,
        path_required_send, pay_from_vault, run_path, run_sell_path, vault_balance, ActivityKind,
        Asset, BookAuth, CashDirection, CashQuote, ClaimOffer, ClaimSide, Connection, ForwardOffer,
        FxBound, FxExecution, FxOffer, FxSide, InitRow, InitTable, InvoiceId, Pair, PayAuth,
        PayRequest, PaymentRequirements, RequestKind, RouteKey, RouteKeyTable, RoutingPolicy, Row,
        TallyInvite, TallyRelay, TokenRelay, TokenSellLeg, GLOBAL,
    };
    use psibase::{
        services::events,
        services::token_types::{Decimal, Precision, Quantity},
        AccountNumber, EventDb, MethodNumber, TimePointSec, *,
    };

    #[action]
    fn init() {
        // History indexes (safe to re-register on re-init).
        let add_index = |method: &str, column: u8| {
            events::Wrapper::call().addIndex(
                EventDb::HistoryEvent,
                Wrapper::SERVICE,
                MethodNumber::from(method),
                column,
            );
        };
        add_index("activity", 0); // account
        add_index("activity", 1); // counterparty
        add_index("activity", 2); // asset_id
        add_index("activity", 6); // other_asset_id (path_pay / convert)

        let table = InitTable::new();
        if InitTable::read().get_index_pk().get(&()).is_none() {
            table
                .put(&InitRow {
                    next_asset_id: 1,
                    next_request_id: 1,
                    next_pay_auth_id: 1,
                })
                .unwrap();

            for &(symbol, precision, description) in crate::iso4217::SEEDED_ASSETS {
                Asset::add(
                    symbol,
                    Precision::new(precision).expect("seed precision"),
                    description.into(),
                );
            }
        }
    }

    /// Register a new asset. Anyone may call. Symbol must be unique.
    ///
    /// Returns the allocated `u16` asset id.
    #[action]
    fn add_asset(symbol: AccountNumber, precision: Precision, description: Memo) -> u16 {
        Asset::add(symbol, precision, description).id
    }

    /// Set a credit line for the sender as creditor, offering capacity to `debtor`.
    ///
    /// `debtor` must already exist as a chain account.
    /// `amount` is the `limit`: the most `debtor` may owe the sender
    /// (revolving cap), not a deposited balance. See [`Line`](crate::tables::Line).
    #[action]
    fn st_crd_lne(debtor: AccountNumber, asset_id: u16, amount: Quantity, deplete_on_debit: bool) {
        let creditor = get_sender();
        Pair::set_line(creditor, debtor, asset_id, amount, deplete_on_debit);
        emit_pair_activity(
            creditor,
            creditor,
            debtor,
            asset_id,
            ActivityKind::CreditLine,
            amount,
            0.into(),
            asset_id,
            0,
            "",
        );
    }

    /// Create a Tally invite. Caller is the inviter; `invite_id` / `invite_payload`
    /// come from `invite:plugin` `prepare-new-invite`. `num_accounts` must be 1.
    /// The first [`onInvAccept`] extends a credit line to that claimee (no-op if
    /// a line already exists, or if `amount` is 0), books `deposit` as a debt
    /// the inviter owes the claimee, and records `claimed_by`. `amount` or
    /// `deposit` must be positive. Nothing is booked until the claim, so
    /// revoking an unclaimed invite leaves nothing to undo.
    #[action]
    fn cr_invite(
        invite_id: u32,
        invite_payload: Vec<u8>,
        num_accounts: u16,
        asset_id: u16,
        amount: Quantity,
        deplete_on_debit: bool,
        deposit: Quantity,
    ) {
        TallyInvite::add(
            invite_id,
            invite_payload,
            num_accounts,
            asset_id,
            amount,
            deplete_on_debit,
            deposit,
        );
    }

    /// Delete a Tally invite. Inviter only. Refunds unused invite resources.
    #[action]
    fn rm_invite(invite_id: u32) {
        TallyInvite::get_assert(invite_id).delete();
    }

    /// Only the native invitation service can claim a financial invite or a group seat.
    #[action]
    #[allow(non_snake_case)]
    fn onInvAccept(invite_id: u32, accepter: AccountNumber) {
        assert_eq!(
            get_sender(),
            psibase::services::invite::Wrapper::SERVICE,
            "sender must be invite"
        );
        if let Some(invite) = TallyInvite::get(invite_id) {
            invite.accept(accepter);
        } else if let Some(link) = crate::tables::GroupLink::by_pk(&invite_id) {
            link.accept(accepter);
        }
    }

    /// Debtor (sender) lets `creditor` book deposits onto them in `asset_id`,
    /// up to `remaining`. Dual of a credit line: they may *write* that you
    /// owe them. `expires_at` omitted = never. Replaces any existing row for this
    /// pair/asset.
    #[action]
    fn st_bk_ath(
        creditor: AccountNumber,
        asset_id: u16,
        remaining: Quantity,
        expires_at: Option<TimePointSec>,
    ) {
        let debtor = get_sender();
        BookAuth::upsert(debtor, creditor, asset_id, remaining, expiry(expires_at));
        emit_pair_activity(
            debtor,
            debtor,
            creditor,
            asset_id,
            ActivityKind::BookAuth,
            remaining,
            0.into(),
            asset_id,
            0,
            "",
        );
    }

    /// Revoke the sender's book-auth to `creditor` in `asset_id`.
    #[action]
    fn rm_bk_ath(creditor: AccountNumber, asset_id: u16) {
        let debtor = get_sender();
        BookAuth::get_assert(debtor, creditor, asset_id).erase();
        emit_pair_activity(
            debtor,
            debtor,
            creditor,
            asset_id,
            ActivityKind::RmBookAuth,
            Quantity::new(0),
            Quantity::new(0),
            asset_id,
            0,
            "",
        );
    }

    /// Creditor (sender) books `amount` onto `debtor` under their live
    /// book-auth. Same ledger as [`deposit`], spends remaining (row stays at
    /// 0 so it can be topped up), auto-nets. Memo is stored on activity.
    #[action]
    fn book(debtor: AccountNumber, asset_id: u16, amount: Quantity, memo: Memo) {
        let creditor = get_sender();
        let netted = BookAuth::get_assert(debtor, creditor, asset_id).book(amount);
        emit_pair_activity(
            creditor,
            creditor,
            debtor,
            asset_id,
            ActivityKind::Book,
            amount,
            netted,
            asset_id,
            0,
            &memo.to_string(),
        );
    }

    /// Remove the sender's credit line to `debtor`. Limit 0 still counts as
    /// a line (consent to be a known counterparty); this erases the row.
    #[action]
    fn rm_crd_lne(debtor: AccountNumber, asset_id: u16) {
        let creditor = get_sender();
        Pair::remove_line(creditor, debtor, asset_id);
        emit_pair_activity(
            creditor,
            creditor,
            debtor,
            asset_id,
            ActivityKind::RmCreditLine,
            Quantity::new(0),
            Quantity::new(0),
            asset_id,
            0,
            "",
        );
    }

    fn account_or_global(account: Option<AccountNumber>) -> AccountNumber {
        assert!(account != Some(GLOBAL), "account must not be zero");
        account.unwrap_or(GLOBAL)
    }

    fn expiry(value: Option<TimePointSec>) -> TimePointSec {
        assert!(
            value.is_none_or(|t| t.ticks() > 0),
            "expiry must be positive"
        );
        value.unwrap_or_default()
    }

    fn request_or_none(id: Option<u32>) -> u32 {
        assert!(id != Some(0), "request id must not be zero");
        id.unwrap_or_default()
    }

    fn ref_id_or_none(id: Option<u64>) -> u64 {
        assert!(id != Some(0), "ref id must not be zero");
        id.unwrap_or_default()
    }

    /// Replace all forwarding terms. Omit next_hop for the currency default.
    #[action]
    fn set_forward(
        next_hop: Option<AccountNumber>,
        asset_id: u16,
        fee_fixed: Quantity,
        fee_ppm: u32,
        expires_at: Option<TimePointSec>,
        allow_unknown: bool,
    ) {
        ForwardOffer::upsert(
            get_sender(),
            account_or_global(next_hop),
            asset_id,
            fee_fixed,
            fee_ppm,
            expiry(expires_at),
            allow_unknown,
        );
    }

    /// Remove forwarding without changing settlement permissions.
    #[action]
    fn rm_forward(next_hop: Option<AccountNumber>, asset_id: u16) {
        ForwardOffer::remove(get_sender(), account_or_global(next_hop), asset_id);
    }

    /// Omit counterparty for the currency default, or allowed to clear a preference.
    #[action]
    fn st_netting(counterparty: Option<AccountNumber>, asset_id: u16, allowed: Option<bool>) {
        RoutingPolicy::set_netting(
            get_sender(),
            account_or_global(counterparty),
            asset_id,
            allowed,
        );
    }

    /// Omit debtor to share one face budget across all debtors on this side.
    #[action]
    fn set_claim(
        debtor: Option<AccountNumber>,
        asset_id: u16,
        side: ClaimSide,
        fee_fixed: Quantity,
        fee_ppm: i32,
        remaining: Quantity,
        expires_at: Option<TimePointSec>,
    ) {
        ClaimOffer::upsert(
            get_sender(),
            account_or_global(debtor),
            asset_id,
            side,
            fee_fixed,
            fee_ppm,
            remaining,
            expiry(expires_at),
        );
    }

    #[action]
    fn rm_claim(debtor: Option<AccountNumber>, asset_id: u16, side: ClaimSide) {
        ClaimOffer::get_assert(get_sender(), account_or_global(debtor), asset_id, side).erase();
    }

    /// Seller (sender) sells claims on `debtor` to `buyer` under the buyer's
    /// **buy** offer. Buyer becomes creditor of `debtor`; seller receives face
    /// after the offer spread. The debtor must know the buyer (a line to
    /// them in any asset). New exposure requires the buyer's credit line to the
    /// debtor and is capped by that line's capacity.
    ///
    /// `min_proceeds` is the floor the seller signs. A positive bound rejects
    /// a replaced offer that pays less. Zero does not floor.
    #[action]
    fn sell_claim(
        buyer: AccountNumber,
        debtor: AccountNumber,
        asset_id: u16,
        amount: Quantity,
        min_proceeds: Quantity,
    ) {
        let seller = get_sender();
        ClaimOffer::get_live(buyer, debtor, asset_id, ClaimSide::Buy(())).execute(
            seller,
            seller,
            buyer,
            debtor,
            amount,
            min_proceeds,
            ActivityKind::SellClaim,
        );
    }

    /// Buyer (sender) buys claims on `debtor` from `seller` under the seller's
    /// **sell** offer. Face moves as in `sell_claim`. The cost the buyer owes
    /// the seller is a 0% draw on the seller's credit line to the buyer,
    /// capped like a path hop (reverse claim + headroom). A pure unwind of a
    /// debt the seller already owes the buyer needs no line. The ask alone
    /// does not accept an unbacked IOU.
    ///
    /// `max_cost` is the cap the buyer signs on the new claim they owe the
    /// seller, and rejects a replaced offer that costs more. Zero is
    /// refused: the seller can replace their offer before this lands, so an
    /// uncapped debt is never the default.
    #[action]
    fn buy_claim(
        seller: AccountNumber,
        debtor: AccountNumber,
        asset_id: u16,
        amount: Quantity,
        max_cost: Quantity,
    ) {
        let buyer = get_sender();
        ClaimOffer::get_live(seller, debtor, asset_id, ClaimSide::Sell(())).execute(
            buyer,
            seller,
            buyer,
            debtor,
            amount,
            max_cost,
            ActivityKind::BuyClaim,
        );
    }

    /// Poster posts one side of a from→to quote.
    ///
    /// Buy: the quote applies when the poster is owed
    /// `from_asset`. The other direction is a separate post. On convert the
    /// fee is added on this side and subtracted when the poster owes the
    /// from-asset. Path pay uses only the creditor side, and subtracts the
    /// fee when sizing the next hop.
    ///
    /// `remaining` is from-asset still accepted on this side. Posting again
    /// replaces what is left. The creditor side is refused while the poster
    /// has a pool for the pair.
    ///
    /// `rebook_only` (creditor side): the offer only settles debt the taker
    /// already owes the poster. A take larger than that debt is refused, so it
    /// never opens a new trade, and path pay does not use the row. A pool for
    /// the pair may coexist with it. Posting replaces any row for the same
    /// pair and side.
    #[action]
    fn st_fx_ofr(
        from_asset: u16,
        to_asset: u16,
        side: FxSide,
        fee_fixed: Quantity,
        fx_rate: u64,
        remaining: Quantity,
        expires_at: Option<TimePointSec>,
        rebook_only: bool,
    ) {
        FxOffer::upsert(
            get_sender(),
            from_asset,
            to_asset,
            side == FxSide::Buy(()),
            fee_fixed,
            fx_rate,
            remaining,
            expiry(expires_at),
            rebook_only,
        );
    }

    /// Remove one side of a from→to quote.
    #[action]
    fn rm_fx_ofr(from_asset: u16, to_asset: u16, side: FxSide) {
        FxOffer::get_assert(get_sender(), from_asset, to_asset, side == FxSide::Buy(())).erase();
    }

    /// Post a constant-product relay between two Tally assets.
    ///
    /// Both reserves are virtual reserves, not a debt. One row prices both
    /// directions. Posting again replaces them. A path that changes asset
    /// on the sender uses this curve. It is refused while the sender has a
    /// creditor-side FX offer for the pair, in either direction.
    /// `fee_ppm` (0–999,999) comes off the input in either direction.
    /// Forwarding terms on the output are independent.
    #[action]
    fn st_relay(
        asset_a: u16,
        reserve_a: Quantity,
        asset_b: u16,
        reserve_b: Quantity,
        fee_ppm: u32,
    ) {
        TallyRelay::upsert(
            get_sender(),
            asset_a,
            reserve_a,
            asset_b,
            reserve_b,
            fee_ppm,
        );
    }

    /// Change only the sender's swap fee, retaining both live reserves.
    #[action]
    fn st_relay_fee(asset_a: u16, asset_b: u16, fee_ppm: u32) {
        TallyRelay::get(get_sender(), asset_a, asset_b)
            .expect("relay not found")
            .set_fee(fee_ppm);
    }

    /// Delete the sender's relay for this pair. Claims already drawn stay.
    #[action]
    fn rm_relay(asset_a: u16, asset_b: u16) {
        TallyRelay::get(get_sender(), asset_a, asset_b)
            .expect("relay not found")
            .erase();
    }

    /// Post a Tally↔token relay. `reserve_tally` is the virtual Tally reserve.
    /// `reserve_tokens` is pulled from shared(sender, Tally) into
    /// `{sender}/{asset_id}/{token_id}`. Each owner can post one pool per
    /// pair. To change the reserves, close the pool and post it again.
    /// `fee_ppm` (0–999,999) comes off either input.
    /// Direct swaps also pay the owner's live global forward on `asset_id`.
    /// A longer path delivering tokens does not pay that extra forward.
    #[action]
    fn st_tok_relay(
        asset_id: u16,
        token_id: u32,
        reserve_tally: Quantity,
        reserve_tokens: Quantity,
        fee_ppm: u32,
    ) {
        TokenRelay::post(
            get_sender(),
            asset_id,
            token_id,
            reserve_tally,
            reserve_tokens,
            fee_ppm,
        );
    }

    /// Change only the sender's swap fee without closing or funding the pool.
    #[action]
    fn st_tok_fee(asset_id: u16, token_id: u32, fee_ppm: u32) {
        TokenRelay::get_assert(get_sender(), asset_id, token_id).set_fee(fee_ppm);
    }

    /// Close the sender's token relay and return its entire remaining token
    /// reserve to the sender. Existing claims are unchanged.
    #[action]
    fn rm_tok_relay(asset_id: u16, token_id: u32) {
        TokenRelay::get_assert(get_sender(), asset_id, token_id).remove();
    }

    /// Draw `amount_tally` on `owner` and receive tokens from their relay.
    /// That input includes the pool fee. A live global forward on `asset_id`
    /// grosses it into the Tally the sender owes. `max_owed` is the most
    /// this call may book, before netting. Unwinding a claim counts.
    /// A replaced forward above `max_owed` fails. Zero is a cap of zero.
    #[action]
    fn tok_relay_out(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tally: Quantity,
        min_tokens: Quantity,
        max_owed: Quantity,
    ) {
        TokenRelay::relay_out(
            owner,
            get_sender(),
            asset_id,
            token_id,
            amount_tally,
            min_tokens,
            max_owed,
        );
    }

    /// Sell tokens into `owner`'s relay.
    /// The owner receives the token fee; the curve prices the rest. A live
    /// global forward is taken off the Tally owed. Tokens come from the sender's
    /// credit to Tally, so `tokens.credit` Tally `amount_tokens` first, as for
    /// `st_tok_relay`. They do not go through the cash vault.
    #[action]
    fn tok_relay_in(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        min_tally: Quantity,
    ) {
        TokenRelay::relay_in(
            owner,
            get_sender(),
            asset_id,
            token_id,
            amount_tokens,
            min_tally,
        );
    }

    /// Sell one token credit across 2–4 distinct owners of the same pair.
    /// The sender signs the total and the exact token allocation to each pool.
    /// Each leg first cancels debt to that owner, then uses the sender's line.
    /// All legs must fit live capacity and together return at least `min_tally`
    /// after pool and forwarding fees, or the entire sale fails.
    #[action]
    fn tok_split_in(
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        legs: Vec<TokenSellLeg>,
        min_tally: Quantity,
    ) {
        TokenRelay::split_in(
            get_sender(),
            asset_id,
            token_id,
            amount_tokens,
            &legs,
            min_tally,
        );
    }

    /// Post a cash quote: Tally `asset_id` ↔ Tokens `token_id`.
    ///
    /// Out: taker draws Tally, receives tokens. In: taker sends
    /// tokens, books a Tally deposit onto the poster.
    /// `fee_fixed` is in Tally units for out, token units for in.
    /// `fx_rate`: `to = (from − fee) * fx_rate / RATE_SCALE`.
    ///
    /// `fund_tokens` is added to the sender's cash vault, which an out quote
    /// pays from. The sender must `tokens.credit` Tally that amount first.
    /// Only an out quote may fund. Zero adds none, so re-posting with an
    /// amount tops the vault up. There is no standalone deposit.
    #[action]
    fn st_csh_qte(
        asset_id: u16,
        token_id: u32,
        direction: CashDirection,
        fee_fixed: Quantity,
        fx_rate: u64,
        remaining: Quantity,
        expires_at: Option<TimePointSec>,
        fund_tokens: Quantity,
    ) {
        CashQuote::upsert(
            get_sender(),
            asset_id,
            token_id,
            direction == CashDirection::Out(()),
            fee_fixed,
            fx_rate,
            remaining,
            expiry(expires_at),
            fund_tokens,
        );
    }

    /// Remove a cash quote.
    #[action]
    fn rm_csh_qte(asset_id: u16, token_id: u32, direction: CashDirection) {
        CashQuote::get_assert(
            get_sender(),
            asset_id,
            token_id,
            direction == CashDirection::Out(()),
        )
        .erase();
    }

    /// Tokens in `owner`'s cash vault. Read-only. The query service cannot
    /// read the Tokens tables, so it asks Tally, which can ask Tokens.
    #[action]
    fn csh_vault_bal(owner: AccountNumber, token_id: u32) -> Quantity {
        vault_balance(owner, token_id)
    }

    /// Tokens in the pool sub-account `{owner}/{asset_id}/{token_id}`.
    /// Read-only, for the same reason as [`csh_vault_bal`].
    #[action]
    fn tok_pair_bal(owner: AccountNumber, asset_id: u16, token_id: u32) -> Quantity {
        TokenRelay::token_reserve(owner, asset_id, token_id)
    }

    /// Return tokens from Tally's `{sender}/{token_id}` sub-account.
    #[action]
    fn csh_wd(token_id: u32, amount: Quantity) {
        assert!(amount.value > 0, "csh_wd amount must be positive");
        let owner = get_sender();
        pay_from_vault(owner, owner, token_id, amount, "csh_wd");
    }

    /// Draw `amount_tally` on `cashier`'s line; receive tokens from their vault.
    #[action]
    fn cash_out(
        cashier: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tally: Quantity,
        min_tokens: Quantity,
    ) {
        CashQuote::get_live(cashier, asset_id, token_id, true).cash_out(
            get_sender(),
            amount_tally,
            min_tokens,
        );
    }

    /// Sell tokens at `cashier`'s in quote; book a Tally deposit onto the
    /// cashier. The tokens come from the sender's credit to Tally, so
    /// `tokens.credit` Tally `amount_tokens` first. They move into the
    /// cashier's vault.
    #[action]
    fn cash_in(
        cashier: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        min_tally: Quantity,
    ) {
        CashQuote::get_live(cashier, asset_id, token_id, false).cash_in(
            get_sender(),
            amount_tokens,
            min_tally,
        );
    }

    /// Rebook an existing claim or take a posted FX order. Only a buy order
    /// can open new legs. The bound applies to the net of both slices in the
    /// destination asset, before netting against previous claims in that asset.
    #[action]
    fn take_fx(
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        execution: FxExecution,
        amount_from: Quantity,
        bound: FxBound,
    ) {
        FxOffer::take(
            get_sender(),
            poster,
            from_asset,
            to_asset,
            execution,
            amount_from,
            bound,
        );
    }

    /// Replace the routing key. Service account only. Old quotes stop opening.
    #[action]
    fn rotate_key(secret: Vec<u8>) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "only the service account can rotate the routing key"
        );
        assert_eq!(secret.len(), 32, "routing key must be 32 bytes");
        let table = RouteKeyTable::read_write();
        let epoch = table
            .get_index_pk()
            .get(&0)
            .map(|row| row.epoch.checked_add(1).expect("route epoch overflow"))
            .unwrap_or(1);
        table
            .put(&RouteKey {
                key: 0,
                epoch,
                secret,
            })
            .unwrap();
    }

    /// Book a **deposit**: sender receives value and credits `depositor`. A
    /// claim the other way is cancelled first.
    ///
    /// `request_id` if supplied must be a live please-book posted by
    /// `depositor` naming the sender as creditor.
    #[action]
    fn deposit(depositor: AccountNumber, asset_id: u16, amount: Quantity, request_id: Option<u32>) {
        let request_id = request_or_none(request_id);
        let receiver = get_sender();
        assert!(depositor != receiver, "cannot deposit from self");
        assert_account_exists(depositor);
        assert!(amount.value > 0, "deposit amount must be positive");
        Asset::get_assert(asset_id);
        let req_memo = if request_id != 0 {
            PayRequest::fulfill_please_book(request_id, receiver, depositor, asset_id, amount)
        } else {
            String::new()
        };
        let netted = Connection::get_live(depositor, receiver, asset_id).deposit(amount);
        emit_pair_activity(
            receiver,
            depositor,
            receiver,
            asset_id,
            ActivityKind::Deposit,
            amount,
            netted,
            asset_id,
            request_id,
            &req_memo,
        );
    }

    /// What `debtor` owes `creditor` in `asset_id`.
    #[action]
    fn get_exposure(creditor: AccountNumber, debtor: AccountNumber, asset_id: u16) -> Quantity {
        Pair::exposure(creditor, debtor, asset_id)
    }

    /// Write off claims the sender holds on `debtor`. Debtor does not sign.
    ///
    /// Capped at what is owed. An already-zero balance succeeds and does
    /// nothing.
    #[action]
    fn forgive(debtor: AccountNumber, asset_id: u16, amount: Quantity) {
        let creditor = get_sender();
        assert_account_exists(debtor);
        Asset::get_assert(asset_id);
        let take = Pair::forgive(creditor, debtor, asset_id, amount);
        if take.value == 0 {
            return;
        }
        emit_pair_activity(
            creditor,
            creditor,
            debtor,
            asset_id,
            ActivityKind::Forgive,
            take,
            Quantity::new(0),
            asset_id,
            0,
            "",
        );
    }

    /// The sender reduces what **they** owe `creditor`. The creditor does not
    /// sign. For the rare case where something went wrong and a debt should
    /// not stand, so it is as blunt as `forgive` and not undoable.
    ///
    /// It only touches the direct pair between the sender and `creditor`, in
    /// one asset. It can reduce that debt to zero and no further: it never
    /// books a claim the other way, and an amount above the debt is capped at
    /// the debt. Owing nothing is an error, so a mistyped account does not
    /// pass quietly.
    ///
    /// The creditor's line to the sender shrinks by the same amount, so a
    /// disowned debt cannot be drawn again. Without that, a revolving line
    /// would refill and could be drawn and disowned without end.
    ///
    /// `memo` says why. It is stored on the activity row both parties see.
    #[action]
    fn disown(creditor: AccountNumber, asset_id: u16, amount: Quantity, memo: Memo) {
        let debtor = get_sender();
        assert_account_exists(creditor);
        Asset::get_assert(asset_id);
        assert!(
            Pair::exposure(creditor, debtor, asset_id).value > 0,
            "you do not owe this account anything in this asset"
        );
        let take = Pair::forgive(creditor, debtor, asset_id, amount);
        Pair::shrink_line(creditor, debtor, asset_id, take);
        emit_pair_activity(
            debtor,
            creditor,
            debtor,
            asset_id,
            ActivityKind::Disown,
            take,
            Quantity::new(0),
            asset_id,
            0,
            &memo.to_string(),
        );
    }

    fn route_key() -> RouteKey {
        RouteKeyTable::read()
            .get_index_pk()
            .get(&0)
            .expect("routing key is not set")
    }

    /// Clear the common amount from a circle of debts in one currency.
    /// Any participant can request their own proposal and submit it. No draw,
    /// fee, conversion, token transfer or credit-line budget change is involved.
    #[action]
    fn settle(asset_id: u16, amount: Quantity, settlement: String) {
        use crate::route::Settlement;

        let proposal = Settlement::open(&route_key(), &settlement, crate::tables::now().ticks())
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            proposal.debts[0].0 == get_sender()
                && proposal.asset_id == asset_id
                && amount.value > 0
                && amount.value == proposal.amount(),
            "{}",
            Settlement::INVALID
        );
        // The seal is not authority to change the ledger. Check every edge
        // before reducing any, even if a changed debt would leave the same min.
        let debts = proposal
            .debts
            .iter()
            .zip(proposal.debts.iter().cycle().skip(1));
        for (&(debtor, balance), &(creditor, _)) in debts.clone() {
            assert!(
                debtor != GLOBAL
                    && debtor != creditor
                    && RoutingPolicy::can_net(debtor, creditor, asset_id)
                    && Pair::exposure(creditor, debtor, asset_id).value == balance,
                "{}",
                Settlement::INVALID
            );
        }
        for (&(debtor, _), &(creditor, _)) in debts {
            Pair::reduce(creditor, debtor, asset_id, amount);
            // The initiator may not be a party to this debt.
            emit_pair_activity(
                debtor,
                creditor,
                debtor,
                asset_id,
                ActivityKind::CycleNet,
                amount,
                amount,
                asset_id,
                0,
                "",
            );
        }
    }

    /// Open a sealed route. Does not check who submitted: a payee can submit
    /// a payer's repeating payment. Callers that draw the sender check that.
    fn open_route(route: &str) -> crate::route::OpenedRoute {
        let key = route_key();
        let opened = crate::route::open(&key.secret, route, crate::tables::now().ticks())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(opened.terms.epoch, key.epoch, "route is from an old key");
        opened
    }

    fn assert_route_payer(opened: &crate::route::OpenedRoute) {
        assert_eq!(
            opened.terms.payer,
            get_sender(),
            "route was quoted for a different payer"
        );
    }

    /// Path payment along a sealed route from [`quotePath`].
    ///
    /// The hop list is not an argument. The query service searched and sealed
    /// it, along with the exact amount each hop draws. This action opens that
    /// blob, prices every hop live, and aborts if any draw differs from the
    /// quote. `min_return` is the caller's own floor on top of that.
    ///
    /// # Example
    ///
    /// `path_pay(route, amount_aud, min_return_usd)`, where `route` was sealed
    /// for the hops `[(Gary, AUD), (Steve, USD)]`:
    /// 1. **First hop** — sender draws `amount` on Gary in **AUD** (line and/or
    ///    reverse claim that auto-nets).
    /// 2. **Currency change** — if the previous hop posted a [`TallyRelay`]
    ///    for the pair, the curve sizes the next hop. Otherwise apply their
    ///    creditor-side [`FxOffer`]. Does **not** rebook the previous
    ///    claim: the payer still owes the middle man the full from-asset.
    /// 3. **Later hops** — intermediate's live [`ForwardOffer`] fee, then
    ///    draw on the next line. The fee is the only price.
    /// 4. **`min_return`** — final hop principal (in **last** asset) ≥ this.
    ///
    /// The sender may be the last hop when that asset differs from the first.
    /// A same-asset return, or any hop after the sender, is rejected.
    ///
    /// Atomic: all legs succeed or none stick.
    ///
    /// Each draw **auto-nets** that pair/asset (via [`Connection::draw`]).
    ///
    /// `invoice` if supplied must be a live invoice; last hop must
    /// be the invoice poster in that asset. Partial payments are allowed,
    /// but the last draw must not exceed the invoice's remaining amount.
    #[action]
    fn path_pay(route: String, amount: Quantity, min_return: Quantity, invoice: Option<InvoiceId>) {
        let request_id = invoice.map(InvoiceId::resolve).unwrap_or_default();
        assert!(amount.value > 0, "path_pay amount must be positive");
        let opened = open_route(&route);
        assert_route_payer(&opened);
        assert_eq!(
            opened.terms.amount_in, amount.value,
            "route amount does not match the signed amount"
        );
        assert!(
            opened.terms.amount_out >= min_return.value,
            "route receive is below min_return"
        );
        run_path(
            get_sender(),
            &opened.hops,
            amount,
            min_return,
            request_id,
            "",
        );
    }

    /// Pay exactly the specified amounts on a single route. The payer supplies
    /// the destination and currencies independently of the quote.
    #[action]
    fn pay_checked(
        route: String,
        amount_in: Quantity,
        amount_out: Quantity,
        requirements: PaymentRequirements,
    ) {
        assert!(
            amount_in.value > 0 && amount_out.value > 0,
            "payment amounts must be positive"
        );
        let opened = open_route(&route);
        assert_route_payer(&opened);
        let terms = &opened.terms;
        assert!(terms.payee == requirements.payee, "payment payee mismatch");
        assert!(
            terms.from_asset == requirements.from_asset && terms.to_asset == requirements.to_asset,
            "payment asset mismatch"
        );
        assert!(
            terms.amount_in == amount_in.value
                && terms.amount_out == amount_out.value
                && opened.hops.last().unwrap().amount == amount_out.value,
            "payment amount mismatch"
        );
        let first = opened.hops[0];
        let first_hop = account_or_global(requirements.first_hop);
        if first_hop != GLOBAL {
            assert!(first.account == first_hop, "payment first hop mismatch");
        }
        let payer = get_sender();
        if requirements.unwind_only {
            let connection = Connection::get_live(first.account, payer, first.asset_id);
            assert!(
                connection.new_draw(amount_in) == 0,
                "payment would create new debt"
            );
        }
        run_path(payer, &opened.hops, amount_in, amount_out, 0, "");
    }

    /// Submit two to four routes as one payment. Each leg is repriced against
    /// the book left by the preceding legs; a failure rolls back the whole action.
    #[action]
    fn pay_split(
        routes: Vec<String>,
        amount_in: Quantity,
        amount_out: Quantity,
        invoice: Option<InvoiceId>,
    ) {
        let request_id = invoice.map(InvoiceId::resolve);
        assert!(
            (2..=crate::split::MAX_LEGS).contains(&routes.len()),
            "expected two to four payment routes"
        );
        let payer = get_sender();
        let mut legs: Vec<crate::route::OpenedRoute> = Vec::with_capacity(routes.len());
        let (mut send, mut receive) = (0u64, 0u64);
        for route in &routes {
            let leg = open_route(route);
            assert_route_payer(&leg);
            // Nonces and draw amounts can differ for the same path.
            let node = |hop: &crate::route::QuotedHop| (hop.account, hop.asset_id);
            assert!(
                !legs
                    .iter()
                    .any(|other| other.hops.iter().map(node).eq(leg.hops.iter().map(node))),
                "duplicate payment route"
            );
            let terms = &leg.terms;
            assert!(
                terms.payee != payer && terms.amount_out == leg.hops.last().unwrap().amount,
                "invalid payment leg"
            );
            send = send
                .checked_add(terms.amount_in)
                .expect("split input overflow");
            receive = receive
                .checked_add(terms.amount_out)
                .expect("split output overflow");
            legs.push(leg);
        }
        assert!(
            send == amount_in.value && receive == amount_out.value,
            "split payment totals changed"
        );
        let first = &legs[0].terms;
        let (payee, from, to) = (first.payee, first.from_asset, first.to_asset);
        assert!(
            legs.iter()
                .all(|l| (l.terms.payee, l.terms.from_asset, l.terms.to_asset) == (payee, from, to)),
            "split routes must share a payee and currencies"
        );
        let settlement_accounts: Vec<AccountNumber> = legs
            .iter()
            .map(|leg| last_hop_debtor(payer, &leg.hops))
            .collect();
        if let Some(id) = request_id {
            assert!(
                PayRequest::live_invoice_remaining(id, payee, to, &settlement_accounts)
                    == amount_out,
                "split must pay the exact invoice balance"
            );
        }
        let mut direct = 0u64;
        for leg in legs {
            let (_, created) =
                crate::tables::draw_payment_leg(payer, &leg.hops, leg.terms.amount_in.into());
            direct = direct.checked_add(created).expect("split credit overflow");
        }
        if let Some(id) = request_id {
            PayRequest::fulfill_invoice(
                id,
                payer,
                payee,
                to,
                &settlement_accounts,
                amount_out,
                direct,
            );
        }
        emit_pair_activity(
            payer,
            payer,
            payee,
            from,
            ActivityKind::PathPay,
            amount_in,
            amount_out,
            to,
            request_id.unwrap_or_default(),
            "",
        );
    }

    /// Path-pay that ends by selling the last hop's Tally for that account's tokens.
    ///
    /// The last hop must have posted a token relay for that asset and
    /// `token_id`. The path draws the Tally amount on them, then their pool
    /// pays `recipient`. They do not also owe `recipient` the Tally asset.
    /// `min_tokens` floors the token output after the pool fee. A one-hop
    /// path books the owner's global forward on top of `amount`, same as
    /// `tok_relay_out`. `max_owed` caps that Tally before netting, and zero
    /// is a cap of zero. A longer path draws exactly `amount` on the first
    /// hop and does not use `max_owed`.
    ///
    /// A longer path does not tell the sender whose pool it was. Their
    /// history gets one `relay_out` row with themselves as the counterparty,
    /// which stands for "the network". The owner gets one with the sender as
    /// the counterparty. Both carry the memo `{tokens} of token {id} to
    /// {recipient}`, the tokens as a decimal. A one-hop path leaves the
    /// sender owing the owner, so it names them.
    #[action]
    fn path_cash(
        route: String,
        amount: Quantity,
        token_id: u32,
        recipient: AccountNumber,
        min_tokens: Quantity,
        max_owed: Quantity,
    ) {
        assert!(amount.value > 0, "path_cash amount must be positive");
        assert_account_exists(recipient);
        let opened = open_route(&route);
        assert_route_payer(&opened);
        assert_eq!(
            opened.terms.amount_in, amount.value,
            "route amount does not match the signed amount"
        );
        let sender = get_sender();
        let hops = &opened.hops;
        let first_asset = hops[0].asset_id;
        let last = hops[hops.len() - 1];
        let direct = hops.len() == 1;
        let tally_in = if direct {
            assert!(last.account != sender, "path cannot draw on self");
            let owed = TokenRelay::owed_with_forward(last.account, last.asset_id, amount);
            TokenRelay::assert_max_owed(owed, max_owed);
            Connection::get_live(last.account, sender, last.asset_id).draw(owed, sender);
            amount
        } else {
            // Not `run_path`: its summary row would name the pool's owner in
            // the sender's history.
            draw_path(sender, hops, amount)
        };
        let tokens_out = TokenRelay::pay_tokens_for_tally(
            last.account,
            last.asset_id,
            token_id,
            tally_in,
            recipient,
            min_tokens,
        );
        if !direct {
            let token = psibase::services::tokens::Wrapper::call()
                .getToken(token_id)
                .expect("unknown token");
            let precision = Precision::new(token.precision).expect("invalid token precision");
            let memo = format!(
                "{} of token {token_id} to {recipient}",
                Decimal::new(tokens_out, precision)
            );
            // The sender's row says what they spent and names no pool: its
            // counterparty is the sender.
            emit_activity_row(
                sender,
                sender,
                sender,
                first_asset,
                ActivityKind::RelayOut,
                amount,
                &memo,
            );
            // The owner's row is with the buyer, and says what reached the
            // pool.
            emit_activity_row(
                sender,
                last.account,
                sender,
                last.asset_id,
                ActivityKind::RelayOut,
                tally_in,
                &memo,
            );
        }
    }

    /// Sell tokens into a pool, then route the proceeds along a path.
    ///
    /// The reverse of [`path_cash`]. The route's first hop is the pool owner,
    /// in the pool's asset. The sale books what the owner then owes the
    /// sender (after the owner's forward, as for [`tok_relay_in`]), and the
    /// path's first draw spends exactly that claim. The rest of the path runs
    /// as [`path_pay`] does. A route that ends at the sender in another asset
    /// turns tokens into that asset, through whatever relays or FX offers the
    /// quote found.
    ///
    /// Quote with `quoteTokenSell`, which counts the claim before it exists.
    /// The tokens come from the sender's credit to Tally, so `tokens.credit`
    /// Tally `amount_tokens` first. If the pool pays less than the route
    /// draws, nothing happens; if it pays more, the extra stays owed by the
    /// pool owner. `min_return` floors what the last hop receives.
    #[action]
    fn tok_sell_path(route: String, token_id: u32, amount_tokens: Quantity, min_return: Quantity) {
        assert!(
            amount_tokens.value > 0,
            "tok_sell_path amount must be positive"
        );
        let opened = open_route(&route);
        assert_route_payer(&opened);
        assert!(
            opened.terms.amount_out >= min_return.value,
            "route receive is below min_return"
        );
        let sender = get_sender();
        let pool = opened.hops[0];
        // The sale must cover the route's first draw. If the deposit nets
        // existing debt, restoring that portion also requires the owner's line.
        TokenRelay::relay_in(
            pool.account,
            sender,
            pool.asset_id,
            token_id,
            amount_tokens,
            Quantity::new(opened.terms.amount_in),
        );
        run_sell_path(
            sender,
            &opened.hops,
            Quantity::new(opened.terms.amount_in),
            min_return,
        );
    }

    /// Pay a live invoice by walking hops **backward** from remaining.
    ///
    /// `max_spend` is a send budget in the first hop's asset. The action
    /// computes the smallest send that covers remaining (undo hop fees
    /// and FX) and requires that send ≤ `max_spend`. A route whose output
    /// rounds past the exact remaining amount is rejected.
    ///
    /// `invoice` must be a live invoice; last hop must be the invoice
    /// poster in that asset. No `min_return`. Anyone with a path to the
    /// poster may pay (`counterparty` is who was billed, `0` = anyone).
    #[action]
    fn pay_inv(route: String, max_spend: Quantity, invoice: InvoiceId) {
        let request_id = invoice.resolve();
        assert!(max_spend.value > 0, "pay_inv max_spend must be positive");
        let opened = open_route(&route);
        assert_route_payer(&opened);
        let sender = get_sender();
        let hops = &opened.hops;
        let last_hop = hops[hops.len() - 1];
        assert_eq!(
            last_hop.account, opened.terms.payee,
            "route does not end at the invoice payee"
        );
        let via = last_hop_debtor(sender, hops);
        let remaining = PayRequest::live_invoice_remaining(
            request_id,
            last_hop.account,
            last_hop.asset_id,
            &[via],
        );
        let required = path_required_send(hops, remaining);
        assert!(
            required.value <= max_spend.value,
            "pay_inv max_spend below required send"
        );
        run_path(sender, hops, required, remaining, request_id, "");
    }

    /// Repeating path payment. Sender is the payer. Returns the series id.
    ///
    /// `ends_at` of 0 means no scheduled end. A period is payable when
    /// `next_due <= now` and (`ends_at` is 0 or `next_due < ends_at`).
    #[action]
    fn st_pay_ath(
        payee: AccountNumber,
        asset_id: u16,
        amount: Quantity,
        max_spend: Quantity,
        period_seconds: u32,
        next_due: TimePointSec,
        ends_at: TimePointSec,
    ) -> u32 {
        PayAuth::create(
            get_sender(),
            payee,
            asset_id,
            amount,
            max_spend,
            period_seconds,
            next_due,
            ends_at,
        )
    }

    /// Pay the oldest due period. Sender is the payer or the payee.
    /// The stored payer is drawn. This does not fulfill an invoice. The
    /// route starts and ends in the series asset; hops between may convert.
    ///
    /// The payer's run sends what delivers `amount`, fees included, up to
    /// `max_spend`. The payee's run sends exactly `amount`, quoted exact-in,
    /// and the payee receives it less the path's fees. Its first hop must be
    /// the payee, an account the payer knows (a line to them in any asset),
    /// or a draw that only unwinds a claim they owe her.
    #[action]
    fn run_pay_ath(id: u32, route: String) {
        let opened = open_route(&route);
        let row = PayAuth::get_assert(id);
        assert_eq!(
            opened.terms.payer, row.payer,
            "route was quoted for a different payer"
        );
        assert_eq!(
            opened.terms.payee, row.payee,
            "route does not pay the stored payee"
        );
        PayAuth::run(id, &opened.hops, get_sender());
    }

    /// Delete a repeating payment. Payer or payee.
    ///
    /// `force_cancel` false throws when a period is payable. True deletes
    /// the row anyway and does not pay that period.
    #[action]
    fn rm_pay_ath(id: u32, force_cancel: bool) {
        PayAuth::cancel(id, get_sender(), force_cancel);
    }

    /// Post an invoice or please-book.
    ///
    /// Invoice: poster is payee; `counterparty` is who was billed (omit for anyone).
    /// Set `notify` to call `on_inv_paid` on the poster upon payment.
    /// Set `settle_via` to require every payment leg to arrive directly from that account.
    /// Set `ref_id` to register an optional poster-scoped reference for `InvoiceId::Ref`.
    /// Please-book: poster asks `counterparty` (creditor) to deposit them.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn st_req(
        kind: RequestKind,
        counterparty: Option<AccountNumber>,
        asset_id: u16,
        amount: Quantity,
        memo: Memo,
        expires_at: Option<TimePointSec>,
        notify: Option<bool>,
        settle_via: Option<AccountNumber>,
        ref_id: Option<u64>,
    ) -> u32 {
        let sender = get_sender();
        PayRequest::create(
            sender,
            kind,
            sender,
            account_or_global(counterparty),
            asset_id,
            amount,
            memo,
            expiry(expires_at),
            notify.unwrap_or(false),
            account_or_global(settle_via),
            ref_id_or_none(ref_id),
        )
    }

    /// Start a shared expense sheet. The member order also fixes share order.
    #[action]
    fn cr_group(name: Memo, members: Vec<AccountNumber>) -> u32 {
        crate::tables::ExpenseGroup::create(get_sender(), name, members)
    }

    #[action]
    fn cr_grp_inv(
        name: Memo,
        members: Vec<AccountNumber>,
        labels: Vec<Memo>,
        invite_ids: Vec<u32>,
        payloads: Vec<Vec<u8>>,
    ) -> u32 {
        crate::tables::ExpenseGroup::create_with_invites(
            get_sender(),
            name,
            members,
            labels,
            invite_ids,
            payloads,
        )
    }

    #[action]
    fn add_member(id: u32, revision: u32, member: AccountNumber) {
        crate::tables::ExpenseGroup::owned(id, revision).add_member(member);
    }

    #[action]
    fn add_grp_inv(id: u32, revision: u32, label: Memo, invite_id: u32, invite_payload: Vec<u8>) {
        crate::tables::ExpenseGroup::owned(id, revision).add_invite(
            label,
            invite_id,
            invite_payload,
        );
    }

    #[action]
    fn new_grp_inv(id: u32, revision: u32, index: u32, invite_id: u32, invite_payload: Vec<u8>) {
        crate::tables::ExpenseGroup::owned(id, revision)
            .change_link(index, Some((invite_id, invite_payload)));
    }

    #[action]
    fn rm_grp_inv(id: u32, revision: u32, index: u32) {
        crate::tables::ExpenseGroup::owned(id, revision).change_link(index, None);
    }

    #[action]
    fn add_expense(
        id: u32,
        revision: u32,
        payer: AccountNumber,
        memo: Memo,
        asset_id: u16,
        shares: Vec<Quantity>,
    ) {
        let sender = get_sender();
        crate::tables::ExpenseGroup::editable(id, revision, sender)
            .add(sender, payer, memo, asset_id, shares);
    }

    #[action]
    fn edit_expense(
        id: u32,
        revision: u32,
        index: u32,
        payer: AccountNumber,
        memo: Memo,
        asset_id: u16,
        shares: Vec<Quantity>,
    ) {
        let sender = get_sender();
        crate::tables::ExpenseGroup::editable(id, revision, sender)
            .edit(sender, index, payer, memo, asset_id, shares);
    }

    #[action]
    fn rm_expense(id: u32, revision: u32, index: u32) {
        let sender = get_sender();
        crate::tables::ExpenseGroup::editable(id, revision, sender).remove(sender, index);
    }

    #[action]
    fn stl_group(id: u32, revision: u32, index: u32) -> u32 {
        let sender = get_sender();
        crate::tables::ExpenseGroup::editable(id, revision, sender).settle(sender, index)
    }

    #[action]
    fn cncl_group(id: u32, revision: u32) {
        let sender = get_sender();
        crate::tables::ExpenseGroup::editable(id, revision, sender).cancel(sender);
    }

    /// Cancel an open request. Poster only.
    #[action]
    fn rm_req(id: u32) {
        PayRequest::cancel(id, get_sender());
    }

    /// Activity history, one row per party as `account`. The same account
    /// on both sides is one row.
    ///
    /// - `kind`: `path_draw` | `path_pay` | `deposit` | `book` |
    ///   `convert` | `credit_line` | `rm_credit_line` | `book_auth` |
    ///   `rm_book_auth` | `sell_claim` | `buy_claim` | `invoice` |
    ///   `please_book` | `fulfill` | `req_cancel` | `cycle_net` |
    ///   `forgive` | `disown` | `cash_out` | `cash_in` | `relay` | `take`
    /// - `amount`: primary quantity (human decimal at `asset_id` precision)
    /// - `netted`: auto-net cancelled; convert/`path_pay` output at `other_asset_id`.
    ///   On `convert` this is the new debt, and `actor` is who owes it.
    ///   On `cycle_net` this equals `amount`; `actor` is this pair's debtor.
    /// - `other_asset_id`: convert/`path_pay` destination asset; else same as `asset_id`
    /// - `request_id`: linked request (`0` = none)
    /// - `memo`: request memo when linked; debtor account on `sell_claim` /
    ///   `buy_claim`; hop debtor on `path_draw` (not the path payer); the
    ///   reason on `disown`
    #[event(history)]
    pub fn activity(
        account: AccountNumber,
        counterparty: AccountNumber,
        asset_id: u16,
        kind: String,
        amount: String,
        netted: String,
        other_asset_id: u16,
        actor: AccountNumber,
        request_id: u32,
        memo: String,
    ) {
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        InitTable::read()
            .get_index_pk()
            .get(&())
            .expect("service not inited");
    }
}

#[cfg(test)]
mod tests;
