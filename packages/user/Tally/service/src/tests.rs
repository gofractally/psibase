#![allow(non_snake_case)]

#[cfg(test)]
mod tests {
    use crate::route::QuotedHop;
    use crate::tables::{
        Asset, BookAuth, CashDirection, CashQuote, ClaimOffer, ClaimSide, FxBound, FxExecution,
        FxOffer, FxSide, InitTable, Pair, PairTable, PayAuth, PayAuthTab, PayRequest, RequestKind,
        TallyInvite, TallyInviteTable, TallyRelay, TokenRelay, TokenSellLeg, PPM_SCALE, RATE_SCALE,
    };
    use crate::tables::{
        ExpenseGroup, GroupExpense, InvoiceId, InvoiceRef, PaymentRequirements, Row,
    };
    use crate::Wrapper;
    use psibase::services::token_types::{Decimal, Precision, Quantity};
    use psibase::services::tokens::{
        self, Address, AddressRow, Kind, Terms, TransferFlags, Wrapper as Tokens,
    };
    use psibase::*;

    fn hop(account: AccountNumber, asset_id: u16) -> QuotedHop {
        QuotedHop {
            account,
            asset_id,
            amount: 0,
        }
    }

    const TEST_ROUTE_KEY: [u8; 32] = [7; 32];

    // Chain::install gives the service account to root. Exercise its delegated
    // authority while keeping Tally as the sender seen by rotate_key.
    fn rotate_as_owner(chain: &Chain, key: Vec<u8>) -> ChainEmptyResult {
        let action = Wrapper::pack_from(Wrapper::SERVICE).rotate_key(key);
        services::auth_delegate::Wrapper::push_from(chain, services::producers::ROOT)
            .actAs(Wrapper::SERVICE, vec![action])
    }

    fn ensure_route_key(chain: &psibase::Chain) {
        let table = crate::tables::RouteKeyTable::read();
        if table.get_index_pk().get(&0).is_some() {
            return;
        }
        rotate_as_owner(chain, TEST_ROUTE_KEY.to_vec())
            .get()
            .expect("rotate route key");
    }

    fn chain_seconds(chain: &psibase::Chain) -> i64 {
        seconds_of(
            psibase::services::transact::Wrapper::push(chain)
                .currentBlock()
                .get()
                .expect("current block")
                .time,
        )
        .ticks()
    }

    /// Seal a hop list the way the query service would, with every term set.
    fn seal_with(
        chain: &psibase::Chain,
        payer: AccountNumber,
        mut hops: Vec<QuotedHop>,
        amount_in: u64,
        amount_out: u64,
        expires_at: i64,
    ) -> String {
        ensure_route_key(chain);
        let mut random = [0_u8; 24 + 12 * 48];
        random[0] = 1;
        let last = *hops.last().expect("hops");
        crate::tables::price_test_hops(&mut hops, amount_in, chain_seconds(chain));
        crate::route::seal(
            &TEST_ROUTE_KEY,
            crate::route::RouteTerms {
                epoch: 1,
                payer,
                payee: last.account,
                from_asset: hops[0].asset_id,
                to_asset: last.asset_id,
                amount_in,
                amount_out,
                expires_at,
            },
            &hops,
            &random,
        )
        .expect("seal route")
    }

    /// Seal a hop list the way the query service would. `amount` is the draw.
    /// Most tests pass `min_return` on the action, so the sealed receive is
    /// left open. The `route_*` tests below set it.
    fn seal(
        chain: &psibase::Chain,
        payer: AccountNumber,
        hops: Vec<QuotedHop>,
        amount: Quantity,
    ) -> String {
        let now = chain_seconds(chain);
        seal_with(chain, payer, hops, amount.value, u64::MAX, now + 60)
    }

    /// Seal for `pay_inv`: the send is the smallest that clears the invoice.
    fn seal_inv(
        chain: &psibase::Chain,
        payer: AccountNumber,
        hops: Vec<QuotedHop>,
        request_id: u32,
    ) -> String {
        let remaining = PayRequest::get(request_id)
            .map(|row| row.remaining.value)
            .unwrap_or(1);
        let now = chain_seconds(chain);
        let send = crate::tables::peek_required_send(&hops, remaining, now).unwrap_or(remaining);
        seal_with(chain, payer, hops, send, u64::MAX, now + 60)
    }

    /// Seal for `run_pay_ath`: the send is the smallest that delivers one period.
    fn seal_auth(
        chain: &psibase::Chain,
        payer: AccountNumber,
        hops: Vec<QuotedHop>,
        id: u32,
    ) -> String {
        let now = chain_seconds(chain);
        let send = PayAuth::get(id)
            .and_then(|row| crate::tables::peek_required_send(&hops, row.amount.value, now))
            .unwrap_or(1);
        seal_with(chain, payer, hops, send, u64::MAX, now + 60)
    }

    /// Seal for a payee's `run_pay_ath`: the payer sends exactly the series
    /// amount, and the payee receives it less fees.
    fn seal_payee_run(
        chain: &psibase::Chain,
        payer: AccountNumber,
        hops: Vec<QuotedHop>,
        id: u32,
    ) -> String {
        let now = chain_seconds(chain);
        let amount = PayAuth::get(id).map(|row| row.amount.value).unwrap_or(1);
        seal_with(chain, payer, hops, amount, u64::MAX, now + 60)
    }

    fn never() -> TimePointSec {
        TimePointSec::from_ticks(0)
    }

    fn exp(
        chain: &psibase::Chain,
        creditor: AccountNumber,
        debtor: AccountNumber,
        asset_id: u16,
    ) -> u64 {
        Wrapper::push(chain)
            .get_exposure(creditor, debtor, asset_id)
            .get()
            .unwrap()
            .value
    }

    fn tally_gql(chain: &psibase::Chain, query: &str) -> Result<serde_json::Value, psibase::Error> {
        Ok(chain.graphql(Wrapper::SERVICE, query)?)
    }

    /// A query as `user`, through the same session token the UI uses.
    fn tally_gql_as(
        chain: &psibase::Chain,
        user: AccountNumber,
        query: &str,
    ) -> Result<serde_json::Value, psibase::Error> {
        let token = chain.login(user, Wrapper::SERVICE)?;
        Ok(chain.graphql_auth(Wrapper::SERVICE, query, &token)?)
    }

    /// The first GraphQL error message, or a marker when there is none.
    fn gql_error(reply: &serde_json::Value) -> String {
        reply
            .pointer("/errors/0/message")
            .and_then(|m| m.as_str())
            .unwrap_or("(no error)")
            .to_string()
    }

    /// `account`'s own feed, read as `account`: history is private to its owner.
    fn activity_nodes(chain: &psibase::Chain, account: AccountNumber) -> Vec<serde_json::Value> {
        let graph = tally_gql_as(
            chain,
            account,
            &format!(
                r#"{{ activity(account: "{account}", last: 50) {{
                    edges {{ node {{ kind amount netted actor counterparty memo assetId otherAssetId requestId }} }}
                }} }}"#
            ),
        )
        .unwrap_or_else(|err| panic!("activity query failed: {err}"));
        let edges = graph
            .pointer("/data/activity/edges")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_else(|| panic!("activity edges missing: {graph}"));
        edges
            .into_iter()
            .filter_map(|edge| edge.get("node").cloned())
            .collect()
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_init_seeds_default_assets(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let seeded = crate::iso4217::SEEDED_ASSETS;
        assert_eq!(
            InitTable::read()
                .get_index_pk()
                .get(&())
                .unwrap()
                .next_asset_id,
            seeded.len() as u16 + 1
        );
        for (i, &(symbol, precision, description)) in seeded.iter().enumerate() {
            let asset = Asset::get_by_symbol_assert(symbol);
            assert_eq!(asset.id, (i as u16) + 1);
            assert_eq!(asset.precision.value(), precision);
            assert_eq!(asset.description.to_string(), description);
            assert!(
                !description.to_ascii_lowercase().contains("ounce"),
                "{description}"
            );
        }
        for symbol in [
            account!("euro"),
            account!("ved"),
            account!("svc"),
            account!("xau"),
            account!("xag"),
            account!("xpt"),
            account!("xpd"),
            account!("bov"),
            account!("xdr"),
            account!("xts"),
            account!("xxx"),
        ] {
            assert!(Asset::get_by_symbol(symbol).is_none());
        }

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_add_asset_anyone(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let prec = Precision::new(2).unwrap();
        let next = InitTable::read()
            .get_index_pk()
            .get(&())
            .unwrap()
            .next_asset_id;
        let id = Wrapper::push_from(&chain, alice)
            .add_asset(account!("foo"), prec, "Test foo".into())
            .get()?;
        assert_eq!(id, next);
        let asset = Asset::get_assert(id);
        assert_eq!(asset.symbol, account!("foo"));
        assert_eq!(asset.precision.value(), 2);

        let id2 = Wrapper::push_from(&chain, bob)
            .add_asset(
                account!("bar"),
                Precision::new(0).unwrap(),
                "Test bar".into(),
            )
            .get()?;
        assert_eq!(id2, next + 1);
        assert_eq!(Asset::get_assert(id2).precision.value(), 0);

        let dup = Wrapper::push_from(&chain, alice)
            .add_asset(account!("foo"), prec, "duplicate".into())
            .get();
        assert!(dup.is_err());

        let empty = Wrapper::push_from(&chain, alice)
            .add_asset(AccountNumber::new(0), prec, "no symbol".into())
            .get();
        assert!(empty.is_err());

        Ok(())
    }

    /// Two accounts and a USD route between them. No lines: every route test
    /// below fails before a hop is drawn.
    fn route_net(chain: &psibase::Chain) -> (AccountNumber, AccountNumber, u16) {
        Wrapper::push(chain).init().get().unwrap();
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        (alice, gary, usd)
    }

    fn pay_error(
        chain: &psibase::Chain,
        sender: AccountNumber,
        route: String,
        amount: u64,
        min_return: u64,
    ) -> String {
        let pushed = Wrapper::push_from(chain, sender).path_pay(
            route,
            Quantity::new(amount),
            Quantity::new(min_return),
            None,
        );
        pushed
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error: path_pay succeeded)".to_string())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_route_key_unset_blocks_payment_and_reports_not_ready(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, _gary, _usd) = route_net(&chain);
        let ready = tally_gql(&chain, "{ routingReady }")?;
        assert_eq!(
            ready.pointer("/data/routingReady"),
            Some(&serde_json::json!(false)),
            "{ready}"
        );

        let err = pay_error(&chain, alice, "00".to_string(), 10, 10);
        assert!(err.contains("routing key is not set"), "{err}");
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_route_key_provision_rotate_and_permissions(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, usd) = route_net(&chain);

        let denied = Wrapper::push_from(&chain, alice)
            .rotate_key(vec![1; 32])
            .get()
            .expect_err("only the service account may set the key");
        assert!(
            denied.to_string().contains("only the service account"),
            "{denied}"
        );
        let short = rotate_as_owner(&chain, vec![1; 31])
            .get()
            .expect_err("key must be 32 bytes");
        assert!(short.to_string().contains("must be 32 bytes"), "{short}");

        // Provision, seal under epoch 1, then rotate: the old quote stops opening.
        let route = seal(&chain, alice, vec![hop(gary, usd)], Quantity::new(10));
        let ready = tally_gql(&chain, "{ routingReady }")?;
        assert_eq!(
            ready.pointer("/data/routingReady"),
            Some(&serde_json::json!(true)),
            "{ready}"
        );
        rotate_as_owner(&chain, TEST_ROUTE_KEY.to_vec()).get()?;
        let err = pay_error(&chain, alice, route, 10, 0);
        assert!(err.contains("route is from an old key"), "{err}");
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_route_is_bound_to_payer_amount_receive_and_time(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, usd) = route_net(&chain);
        let now = chain_seconds(&chain);

        // Quoted for alice. Gary cannot spend it.
        let route = seal_with(&chain, alice, vec![hop(gary, usd)], 500, 500, now + 60);
        let err = pay_error(&chain, gary, route.clone(), 500, 500);
        assert!(
            err.contains("route was quoted for a different payer"),
            "{err}"
        );

        // The signed amount must be the quoted draw.
        let err = pay_error(&chain, alice, route.clone(), 400, 400);
        assert!(
            err.contains("route amount does not match the signed amount"),
            "{err}"
        );

        // A floor above the quoted receive is rejected before any hop runs.
        let err = pay_error(&chain, alice, route.clone(), 500, 501);
        assert!(err.contains("route receive is below min_return"), "{err}");

        // A flipped character in the blob is not a route.
        let mut bytes = route.clone().into_bytes();
        let mid = bytes.len() / 2;
        bytes[mid] = if bytes[mid] == b'0' { b'1' } else { b'0' };
        let err = pay_error(&chain, alice, String::from_utf8(bytes).unwrap(), 500, 500);
        assert!(err.contains("payment unavailable"), "{err}");

        // The same blob is rejected once its quote has expired.
        pin(&chain, now + 120);
        let err = pay_error(&chain, alice, route, 500, 500);
        assert!(err.contains("payment unavailable"), "{err}");
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_path_needs_a_signed_in_caller(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (_alice, _gary, usd) = route_net(&chain);
        ensure_route_key(&chain);
        let query = format!(
            r#"{{ quotePath(from: "alice", to: "gary", amount: "1", fromAsset: {usd}, toAsset: {usd}, maxHops: 3, exactOut: true) {{ route }} }}"#
        );
        let reply = tally_gql(&chain, &query)?;
        assert!(gql_error(&reply).contains("sign in"), "{reply}");
        assert!(reply.pointer("/data/quotePath/route").is_none(), "{reply}");

        // Signed in as someone who is neither end of the payment.
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        let reply = tally_gql_as(&chain, carol, &query)?;
        assert!(gql_error(&reply).contains("payer or the payee"), "{reply}");
        Ok(())
    }

    /// Lines and forwarding that alice, gary and carol can tell apart:
    /// alice->gary, carol->alice, and gary->carol, which alice is not a party to.
    fn private_net(chain: &psibase::Chain) -> (AccountNumber, AccountNumber, AccountNumber, u16) {
        let (alice, gary, usd) = route_net(chain);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        Wrapper::push_from(chain, alice)
            .st_crd_lne(gary, usd, Quantity::new(100), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(50), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, gary)
            .st_crd_lne(carol, usd, Quantity::new(70), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, alice)
            .set_forward(None, usd, Quantity::new(0), 10_000, None, true)
            .get()
            .unwrap();
        (alice, gary, carol, usd)
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_private_queries_need_sign_in(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (_alice, _gary, _carol, usd) = private_net(&chain);
        for query in [
            r#"{ creditLines(account: "alice") { creditor } }"#.to_string(),
            r#"{ obligations(account: "alice") { creditor } }"#.to_string(),
            r#"{ bookAuths(account: "alice") { creditor } }"#.to_string(),
            format!(r#"{{ exposure(creditor: "alice", debtor: "gary", assetId: {usd}) }}"#),
            r#"{ forwardOffers(poster: "alice") { poster } }"#.to_string(),
            r#"{ requests(account: "alice") { id } }"#.to_string(),
            r#"{ request(id: 1) { id } }"#.to_string(),
            r#"{ payAuths(account: "alice") { id } }"#.to_string(),
            r#"{ invites(inviter: "alice") { id } }"#.to_string(),
            r#"{ activity(account: "alice", last: 5) { edges { node { kind } } } }"#.to_string(),
        ] {
            let reply = tally_gql(&chain, &query)?;
            assert!(gql_error(&reply).contains("sign in"), "{query} -> {reply}");
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_network_wide_queries_are_gone(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (alice, _gary, _carol, _usd) = private_net(&chain);
        for query in [
            "{ networkLines { creditor } }",
            "{ networkForwardOffers { poster } }",
            r#"{ pathGraph(from: "alice", to: "gary", maxHops: 3) { now } }"#,
        ] {
            // Not even a signed-in caller can ask for the whole graph.
            let reply = tally_gql_as(&chain, alice, query)?;
            assert!(
                gql_error(&reply).contains("Unknown field"),
                "{query} -> {reply}"
            );
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_private_queries_return_only_rows_the_caller_is_party_to(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, carol, usd) = private_net(&chain);
        let creditors = |reply: &serde_json::Value| -> Vec<String> {
            let mut rows: Vec<String> = reply
                .pointer("/data/creditLines")
                .and_then(|v| v.as_array())
                .unwrap_or_else(|| panic!("no creditLines in {reply}"))
                .iter()
                .map(|r| {
                    format!(
                        "{}>{}",
                        r["creditor"].as_str().unwrap(),
                        r["debtor"].as_str().unwrap()
                    )
                })
                .collect();
            rows.sort();
            rows
        };
        let lines = |who: AccountNumber, about: &str| {
            tally_gql_as(
                &chain,
                who,
                &format!(r#"{{ creditLines(account: "{about}") {{ creditor debtor }} }}"#),
            )
        };

        // Your own account: every line you are on.
        assert_eq!(
            creditors(&lines(alice, "alice")?),
            vec!["alice>gary", "carol>alice"]
        );
        // Someone else's account: only the lines between you and them.
        assert_eq!(creditors(&lines(gary, "alice")?), vec!["alice>gary"]);
        assert_eq!(creditors(&lines(gary, "carol")?), vec!["gary>carol"]);
        assert_eq!(creditors(&lines(carol, "gary")?), vec!["gary>carol"]);
        // gary->carol is not visible to alice at all.
        let alice_on_gary = creditors(&lines(alice, "gary")?);
        assert_eq!(alice_on_gary, vec!["alice>gary"]);

        // Obligations follow the same rule.
        Wrapper::push_from(&chain, carol)
            .path_pay(
                seal(&chain, carol, vec![hop(gary, usd)], Quantity::new(10)),
                Quantity::new(10),
                Quantity::new(0),
                None,
            )
            .get()?;
        let owed = tally_gql_as(
            &chain,
            alice,
            r#"{ obligations(account: "gary") { creditor debtor } }"#,
        )?;
        assert_eq!(
            owed.pointer("/data/obligations")
                .and_then(|v| v.as_array())
                .map(|v| v.len()),
            Some(0),
            "alice is not a party to gary and carol's debt: {owed}"
        );
        let owed = tally_gql_as(
            &chain,
            carol,
            r#"{ obligations(account: "gary") { creditor debtor } }"#,
        )?;
        assert_eq!(
            owed.pointer("/data/obligations")
                .and_then(|v| v.as_array())
                .map(|v| v.len()),
            Some(1),
            "{owed}"
        );

        // Things only the owner may read.
        let routing = tally_gql_as(
            &chain,
            gary,
            r#"{ forwardOffers(poster: "alice") { poster } }"#,
        )?;
        assert!(gql_error(&routing).contains("your own"), "{routing}");
        let own = tally_gql_as(
            &chain,
            alice,
            r#"{ forwardOffers(poster: "alice") { poster } }"#,
        )?;
        assert_eq!(gql_error(&own), "(no error)", "{own}");
        let feed = tally_gql_as(
            &chain,
            gary,
            r#"{ activity(account: "alice", last: 5) { edges { node { kind } } } }"#,
        )?;
        assert!(gql_error(&feed).contains("your own"), "{feed}");
        let invites = tally_gql_as(&chain, gary, r#"{ invites(inviter: "alice") { id } }"#)?;
        assert!(gql_error(&invites).contains("your own"), "{invites}");
        let third_party = tally_gql_as(
            &chain,
            alice,
            &format!(r#"{{ exposure(creditor: "gary", debtor: "carol", assetId: {usd}) }}"#),
        )?;
        assert!(gql_error(&third_party).contains("party"), "{third_party}");

        // Marketplace data stays public: no sign-in needed.
        let public = tally_gql(&chain, "{ assets { id } constants { ppmScale } }")?;
        assert_eq!(gql_error(&public), "(no error)", "{public}");
        Ok(())
    }

    /// Quote through the real query service, then execute the sealed route.
    /// Also proves the search's per-hop amounts equal what the chain draws.
    fn quote_route(
        chain: &psibase::Chain,
        payer: AccountNumber,
        payee: AccountNumber,
        usd: u16,
        receive_raw: u64,
    ) -> Result<(String, u64, u64, u64), psibase::Error> {
        let precision = Asset::get(usd).unwrap().precision;
        let human = Decimal::new(Quantity::new(receive_raw), precision).to_string();
        let reply = tally_gql_as(
            chain,
            payer,
            &format!(
                r#"{{ quotePath(from: "{payer}", to: "{payee}", amount: "{human}", fromAsset: {usd}, toAsset: {usd}, maxHops: 4, exactOut: true) {{ route amountIn amountOut minReturn hopCount }} }}"#
            ),
        )?;
        let q = reply
            .pointer("/data/quotePath")
            .unwrap_or_else(|| panic!("quotePath failed: {reply}"));
        let num = |k: &str| q[k].as_str().unwrap().parse::<u64>().unwrap();
        Ok((
            q["route"].as_str().unwrap().to_string(),
            num("amountIn"),
            num("amountOut"),
            q["hopCount"].as_u64().unwrap(),
        ))
    }

    /// alice -> gary (2% forward) -> steve, with room on every line.
    fn quoted_net(chain: &psibase::Chain) -> (AccountNumber, AccountNumber, AccountNumber, u16) {
        Wrapper::push(chain).init().get().unwrap();
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()
            .unwrap();
        ensure_route_key(chain);
        (alice, gary, steve, usd)
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_checked_pins_terms_and_limits_new_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let (route, send, receive, _) = quote_route(&chain, alice, steve, usd, 490)?;
        let terms = PaymentRequirements {
            payee: steve,
            from_asset: usd,
            to_asset: usd,
            first_hop: Some(gary),
            unwind_only: false,
        };
        let pay = |input: u64, output: u64, expected| {
            Wrapper::push_from(&chain, alice).pay_checked(
                route.clone(),
                input.into(),
                output.into(),
                expected,
            )
        };
        Wrapper::push_from(&chain, steve)
            .pay_checked(route.clone(), send.into(), receive.into(), terms)
            .match_error("route was quoted for a different payer")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                first_hop: Some(AccountNumber::new(0)),
                ..terms
            },
        )
        .match_error("account must not be zero")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                payee: gary,
                ..terms
            },
        )
        .match_error("payment payee mismatch")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                first_hop: Some(steve),
                ..terms
            },
        )
        .match_error("payment first hop mismatch")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                from_asset: 0,
                ..terms
            },
        )
        .match_error("payment asset mismatch")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                to_asset: 0,
                ..terms
            },
        )
        .match_error("payment asset mismatch")?;
        pay(send + 1, receive, terms).match_error("payment amount mismatch")?;
        pay(send, receive - 1, terms).match_error("payment amount mismatch")?;
        pay(
            send,
            receive,
            PaymentRequirements {
                unwind_only: true,
                ..terms
            },
        )
        .match_error("payment would create new debt")?;
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        pay(send, receive, terms).get()?;
        assert_eq!(exp(&chain, gary, alice, usd), send);
        assert_eq!(exp(&chain, steve, gary, usd), receive);

        // Even with reciprocal credit, a payout must not cross through zero.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, usd, 100.into(), false)
            .get()?;
        let unwind = |amount: u64| {
            let route = seal_with(
                &chain,
                gary,
                vec![hop(alice, usd)],
                amount,
                amount,
                chain_seconds(&chain) + 60,
            );
            Wrapper::push_from(&chain, gary).pay_checked(
                route,
                amount.into(),
                amount.into(),
                PaymentRequirements {
                    payee: alice,
                    first_hop: Some(alice),
                    unwind_only: true,
                    ..terms
                },
            )
        };
        unwind(send + 1).match_error("payment would create new debt")?;
        assert_eq!(exp(&chain, gary, alice, usd), send);
        unwind(send).get()?;
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_partial_by_ref_settles_by_netting(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, _, usd) = quoted_net(&chain);
        let route = seal_with(
            &chain,
            alice,
            vec![hop(gary, usd)],
            100,
            100,
            chain_seconds(&chain) + 60,
        );
        Wrapper::push_from(&chain, alice)
            .path_pay(route, 100.into(), 100.into(), None)
            .get()?;
        let id = Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::Invoice(()),
                None,
                usd,
                100.into(),
                "net".into(),
                None,
                None,
                Some(gary),
                Some(77),
            )
            .get()?;
        let invoice = InvoiceId::Ref(InvoiceRef {
            poster: alice,
            ref_id: 77,
        });
        let reverse = |amount| {
            seal_with(
                &chain,
                gary,
                vec![hop(alice, usd)],
                amount,
                amount,
                chain_seconds(&chain) + 60,
            )
        };
        Wrapper::push_from(&chain, gary)
            .path_pay(reverse(40), 40.into(), 40.into(), Some(invoice))
            .get()?;
        assert_eq!(PayRequest::get_assert(id).remaining.value, 60);
        assert_eq!(exp(&chain, gary, alice, usd), 60);
        Wrapper::push_from(&chain, gary)
            .pay_inv(reverse(60), 60.into(), invoice)
            .get()?;
        assert!(PayRequest::get_by_ref(alice, 77).is_none());
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_route_executes_with_the_quoted_amounts(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let (route, amount_in, amount_out, hops) = quote_route(&chain, alice, steve, usd, 490)?;
        assert_eq!(hops, 2);
        assert!(
            amount_out >= 490 && amount_in > amount_out,
            "{amount_in} {amount_out}"
        );

        Wrapper::push_from(&chain, alice)
            .path_pay(route, Quantity::new(amount_in), Quantity::new(490), None)
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), amount_in);
        assert_eq!(exp(&chain, steve, gary, usd), amount_out);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_reverse_claim_and_depleting_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, _, usd) = quoted_net(&chain);
        let creditor = Wrapper::push_from(&chain, gary);
        creditor.rm_crd_lne(alice, usd).get()?;
        creditor.deposit(alice, usd, 400.into(), None).get()?;

        // A reverse claim is routable without a line.
        let (route, send, _, hops) = quote_route(&chain, alice, gary, usd, 100)?;
        assert_eq!((send, hops), (100, 1));
        Wrapper::push_from(&chain, alice)
            .path_pay(route, send.into(), 100.into(), None)
            .get()?;
        assert_eq!(exp(&chain, alice, gary, usd), 300);

        // The same edge now combines unwind and the unspent budget, not the raised limit.
        creditor.st_crd_lne(alice, usd, 200.into(), true).get()?;
        creditor.st_crd_lne(alice, usd, 900.into(), true).get()?;
        let over = Decimal::new(501.into(), Asset::get(usd).unwrap().precision);
        let reply = tally_gql_as(
            &chain,
            alice,
            &format!(
                r#"{{ quotePath(from: "alice", to: "gary", amount: "{over}", fromAsset: {usd}, toAsset: {usd}, maxHops: 1) {{ route }} }}"#
            ),
        )?;
        assert!(gql_error(&reply).contains("no path"), "{reply}");
        let (route, send, _, hops) = quote_route(&chain, alice, gary, usd, 500)?;
        assert_eq!((send, hops), (500, 1));
        Wrapper::push_from(&chain, alice)
            .path_pay(route, send.into(), 500.into(), None)
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), 200);
        Ok(())
    }

    /// The amounts are the protection here, not `min_return`: a floor of 0
    /// would accept any fill, and a replaced fee still fails.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_changed_fee_fails_even_with_no_min_return(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let (route, amount_in, _out, _) = quote_route(&chain, alice, steve, usd, 490)?;

        // Gary raises his fee from 2% to 10% after the quote.
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        let err = pay_error(&chain, alice, route.clone(), amount_in, 0);
        assert!(err.contains("path price changed since the quote"), "{err}");
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);

        // Put the fee back and the same quote runs.
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(route, Quantity::new(amount_in), Quantity::new(0), None)
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), amount_in);
        Ok(())
    }

    /// A route whose sealed amount for one hop is off by one does not run, even
    /// though the draw would have succeeded and `min_return` is 0.
    #[psibase::test_case(packages("Tally"))]
    fn test_each_sealed_hop_amount_must_match_the_live_price(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let now = chain_seconds(&chain);
        let seal_amounts = |second| {
            let mut random = [0_u8; 24 + 12 * 48];
            random[0] = 1;
            crate::route::seal(
                &TEST_ROUTE_KEY,
                crate::route::RouteTerms {
                    epoch: 1,
                    payer: alice,
                    payee: steve,
                    from_asset: usd,
                    to_asset: usd,
                    amount_in: 500,
                    amount_out: u64::MAX,
                    expires_at: now + 60,
                },
                &[
                    QuotedHop {
                        account: gary,
                        asset_id: usd,
                        amount: 500,
                    },
                    QuotedHop {
                        account: steve,
                        asset_id: usd,
                        amount: second,
                    },
                ],
                &random,
            )
            .expect("seal route")
        };
        // 500 through a 2% forward draws 490 on the second hop.
        for wrong in [489, 491, 0] {
            let err = pay_error(&chain, alice, seal_amounts(wrong), 500, 0);
            assert!(
                err.contains("path price changed since the quote"),
                "{wrong}: {err}"
            );
        }
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal_amounts(490),
                Quantity::new(500),
                Quantity::new(0),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 490);
        Ok(())
    }

    struct Quoted {
        route: String,
        amount_in: u64,
        amount_out: u64,
        min_return: u64,
        hops: u64,
    }

    /// Quote through the real query service, as `user`. `amount_raw` is what the
    /// payee receives in `to_asset` when `exact_out`, otherwise what the payer
    /// sends in `from_asset`.
    fn quote_between(
        chain: &psibase::Chain,
        user: AccountNumber,
        payer: AccountNumber,
        payee: AccountNumber,
        (from_asset, to_asset): (u16, u16),
        amount_raw: u64,
        exact_out: bool,
    ) -> Quoted {
        let amount_asset = if exact_out { to_asset } else { from_asset };
        let precision = Asset::get(amount_asset).unwrap().precision;
        let human = Decimal::new(Quantity::new(amount_raw), precision).to_string();
        let reply = tally_gql_as(
            chain,
            user,
            &format!(
                r#"{{ quotePath(from: "{payer}", to: "{payee}", amount: "{human}", fromAsset: {from_asset}, toAsset: {to_asset}, maxHops: 5, exactOut: {exact_out}) {{ route amountIn amountOut minReturn hopCount }} }}"#
            ),
        )
        .unwrap();
        let q = reply
            .pointer("/data/quotePath")
            .unwrap_or_else(|| panic!("quotePath failed: {reply}"));
        let quote = read_path_quote(q);
        if exact_out {
            assert_eq!(quote.amount_out, amount_raw);
        }
        quote
    }

    fn read_path_quote(q: &serde_json::Value) -> Quoted {
        let num = |k: &str| q[k].as_str().unwrap().parse::<u64>().unwrap();
        Quoted {
            route: q["route"].as_str().unwrap().to_string(),
            amount_in: num("amountIn"),
            amount_out: num("amountOut"),
            min_return: num("minReturn"),
            hops: q["hopCount"].as_u64().unwrap(),
        }
    }

    struct FxNet {
        isabelle: AccountNumber,
        john: AccountNumber,
        mike: AccountNumber,
        james: AccountNumber,
        aud: u16,
        usd: u16,
    }

    /// Isabelle owes in AUD. John takes AUD and posts an AUD->USD offer (0.65,
    /// 10 flat). Mike and James are USD hops, Mike keeping a 1% forward fee.
    fn fx_net(chain: &psibase::Chain) -> FxNet {
        Wrapper::push(chain).init().get().unwrap();
        let isabelle = account!("isabelle");
        let john = account!("john");
        let mike = account!("mike");
        let james = account!("james");
        for a in [isabelle, john, mike, james] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let limit = Quantity::new(1_000_000);
        Wrapper::push_from(chain, john)
            .st_crd_lne(isabelle, aud, limit, false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, mike)
            .st_crd_lne(john, usd, limit, false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, james)
            .st_crd_lne(mike, usd, limit, false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, john)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()
            .unwrap();
        Wrapper::push_from(chain, mike)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE / 100, None, true)
            .get()
            .unwrap();
        post_fx(chain, john, aud, usd, 65);
        ensure_route_key(chain);
        FxNet {
            isabelle,
            john,
            mike,
            james,
            aud,
            usd,
        }
    }

    /// John's AUD->USD offer at `percent` USD per 100 AUD, with a flat 10 AUD fee.
    fn post_fx(chain: &psibase::Chain, john: AccountNumber, aud: u16, usd: u16, percent: u64) {
        Wrapper::push_from(chain, john)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(10),
                RATE_SCALE * percent / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()
            .unwrap();
    }

    /// Isabelle pays James in USD while owing John in AUD, across John's offer.
    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_fx_route_exact_out_crosses_currencies(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let n = fx_net(&chain);
        let q = quote_between(
            &chain,
            n.isabelle,
            n.isabelle,
            n.james,
            (n.aud, n.usd),
            5_000,
            true,
        );
        assert_eq!(q.hops, 3, "john (AUD), mike (USD), james (USD)");
        assert!(q.amount_out >= 5_000);

        Wrapper::push_from(&chain, n.isabelle)
            .path_pay(
                q.route,
                Quantity::new(q.amount_in),
                Quantity::new(q.min_return),
                None,
            )
            .get()?;

        // Isabelle stays in AUD. John takes the USD liability to Mike.
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), q.amount_in);
        assert_eq!(exp(&chain, n.isabelle, n.john, n.usd), 0);
        // Worked from the offer, not from the quote: (send - 10 flat) * 0.65.
        let fx_out = (q.amount_in - 10) * 65 / 100;
        assert_eq!(exp(&chain, n.mike, n.john, n.usd), fx_out);
        // Mike keeps 1% of what he forwards to James.
        let paid = exp(&chain, n.james, n.mike, n.usd);
        assert_eq!(paid, q.amount_out);
        let fee = fx_out - paid;
        assert!(
            fee >= fx_out / 100 && fee <= fx_out / 100 + 1,
            "fee {fee} of {fx_out}"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_fx_route_exact_in_crosses_currencies(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let n = fx_net(&chain);
        let q = quote_between(
            &chain,
            n.isabelle,
            n.isabelle,
            n.james,
            (n.aud, n.usd),
            10_000,
            false,
        );
        assert_eq!(q.amount_in, 10_000);
        assert_eq!(
            q.min_return, q.amount_out,
            "exact-in floors at the quoted receive"
        );

        Wrapper::push_from(&chain, n.isabelle)
            .path_pay(
                q.route,
                Quantity::new(10_000),
                Quantity::new(q.min_return),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), 10_000);
        // (10_000 - 10) * 0.65 = 6_493.5, floored.
        assert_eq!(exp(&chain, n.mike, n.john, n.usd), 6_493);
        assert_eq!(exp(&chain, n.james, n.mike, n.usd), q.amount_out);
        Ok(())
    }

    /// John moves his rate after the quote. Even a better-for-John rate fails
    /// with no floor set: the payer approved a different price.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_replaced_fx_rate_fails_the_quoted_route(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let n = fx_net(&chain);
        let pair = (n.aud, n.usd);
        let q = quote_between(&chain, n.isabelle, n.isabelle, n.james, pair, 5_000, true);

        post_fx(&chain, n.john, n.aud, n.usd, 60);
        let err = pay_error(&chain, n.isabelle, q.route.clone(), q.amount_in, 0);
        assert!(err.contains("path price changed since the quote"), "{err}");
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), 0);
        assert_eq!(exp(&chain, n.james, n.mike, n.usd), 0);

        // A fresh quote prices the new rate: more AUD for the same USD.
        let fresh = quote_between(&chain, n.isabelle, n.isabelle, n.james, pair, 5_000, true);
        assert!(
            fresh.amount_in > q.amount_in,
            "{} vs {}",
            fresh.amount_in,
            q.amount_in
        );
        Wrapper::push_from(&chain, n.isabelle)
            .path_pay(
                fresh.route,
                Quantity::new(fresh.amount_in),
                Quantity::new(fresh.min_return),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), fresh.amount_in);
        Ok(())
    }

    /// Bob pays Alice in AUD through John's USD/AUD relay curve.
    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_relay_route_executes_and_goes_stale_after_another_trade(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        ensure_route_key(&chain);
        let pair = (net.usd, net.aud);
        let quote =
            |amount: u64| quote_between(&chain, net.bob, net.bob, net.alice, pair, amount, true);

        let first = quote(1_000);
        let second = quote(1_000);
        assert_eq!(first.amount_in, second.amount_in);
        assert_eq!(first.hops, 3, "brandon, john (USD), alice (AUD)");

        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                first.route,
                Quantity::new(first.amount_in),
                Quantity::new(first.min_return),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), first.amount_in);
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), first.amount_out);

        // That trade moved the curve. The second quote priced the old reserves.
        let err = pay_error(&chain, net.bob, second.route, second.amount_in, 0);
        assert!(err.contains("path price changed since the quote"), "{err}");

        // A fresh quote prices the new reserves: AUD is dearer in USD now.
        let third = quote(1_000);
        assert!(
            third.amount_in > first.amount_in,
            "{} vs {}",
            third.amount_in,
            first.amount_in
        );
        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                third.route,
                Quantity::new(third.amount_in),
                Quantity::new(third.min_return),
                None,
            )
            .get()?;
        assert_eq!(
            exp(&chain, net.alice, net.john, net.aud),
            first.amount_out + third.amount_out
        );
        Ok(())
    }

    /// Zac can only reach John. John can swap locally or forward AUD to James
    /// or Mike and bring the USD back. Only the two shared lines deplete.
    fn swap_net(chain: &psibase::Chain) -> (AccountNumber, [AccountNumber; 3], u16, u16) {
        Wrapper::push(chain).init().get().unwrap();
        let zac = account!("zac");
        let john = account!("john");
        let james = account!("james");
        let mike = account!("mike");
        chain.new_account(zac).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let reserve = Quantity::new(9_000_000);
        let limit = Quantity::new(3_000_000);
        for (owner, peer) in [(john, zac), (james, john), (mike, john)] {
            chain.new_account(owner).unwrap();
            let host = Wrapper::push_from(chain, owner);
            host.st_relay(aud, reserve, usd, reserve, 0).get().unwrap();
            forward_any(chain, owner, usd);
            let shared = peer == zac;
            host.st_crd_lne(peer, aud, limit, shared).get().unwrap();
            Wrapper::push_from(chain, peer)
                .st_crd_lne(owner, usd, limit, shared)
                .get()
                .unwrap();
        }
        forward_any(chain, john, aud);
        // John owes Zac 50 AUD, and Zac owes John 40 USD.
        Wrapper::push_from(chain, john)
            .deposit(zac, aud, Quantity::new(500_000), None)
            .get()
            .unwrap();
        Wrapper::push_from(chain, zac)
            .deposit(john, usd, Quantity::new(400_000), None)
            .get()
            .unwrap();
        ensure_route_key(chain);
        (zac, [john, james, mike], aud, usd)
    }

    fn swap_query(aud: u16, usd: u16, amount: &str) -> String {
        format!(
            r#"{{ quoteSwap(amount: "{amount}", fromAsset: {aud}, toAsset: {usd}, maxHops: 4) {{
                amountIn amountOut minReturn expiresAt
                legs {{ route amountIn amountOut minReturn expiresAt hopCount }}
            }} }}"#
        )
    }

    fn swap_legs(
        chain: &psibase::Chain,
        user: AccountNumber,
        (aud, usd): (u16, u16),
        expected_out: u64,
    ) -> Vec<Quoted> {
        let reply = tally_gql_as(chain, user, &swap_query(aud, usd, "300")).unwrap();
        assert_eq!(gql_error(&reply), "(no error)", "{reply}");
        let swap = &reply["data"]["quoteSwap"];
        assert_eq!(swap["amountIn"], "3000000");
        assert_eq!(swap["amountOut"], expected_out.to_string());
        assert_eq!(swap["minReturn"], swap["amountOut"]);
        assert!(swap["expiresAt"].as_i64().unwrap() > chain_seconds(chain));
        let mut legs = Vec::new();
        for row in swap["legs"].as_array().unwrap() {
            assert_eq!(row["expiresAt"], swap["expiresAt"]);
            let leg = read_path_quote(row);
            assert_eq!(leg.min_return, leg.amount_out);
            legs.push(leg);
        }
        // The plugin reads each action's signed amounts from the public
        // envelope fields, not the GraphQL leg amounts.
        let routes: Vec<_> = legs.iter().map(|q| q.route.clone()).collect();
        let amounts =
            crate::route::swap_amounts(&routes, aud, usd, 3_000_000, expected_out).unwrap();
        assert_eq!(
            amounts,
            legs.iter()
                .map(|q| (q.amount_in, q.amount_out))
                .collect::<Vec<_>>()
        );
        legs
    }

    fn push_swap(
        chain: &psibase::Chain,
        user: AccountNumber,
        legs: Vec<Quoted>,
    ) -> ChainEmptyResult {
        let mut tx = Transaction::default();
        for leg in legs {
            tx.actions.push(Wrapper::pack_from(user).path_pay(
                leg.route,
                Quantity::new(leg.amount_in),
                Quantity::new(leg.min_return),
                None,
            ));
        }
        chain.fill_tapos(&mut tx, 2);
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            ..Default::default()
        });
        chain.start_block();
        ChainEmptyResult { trace }
    }

    #[psibase::test_case(packages("Tally"))]
    fn iou_swap_caller_and_shared_capacity(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (zac, [john, james, _], aud, usd) = swap_net(&chain);
        let query = swap_query(aud, usd, "300");
        let reply = tally_gql(&chain, &query)?;
        assert!(gql_error(&reply).contains("sign in"), "{reply}");
        assert!(reply["data"]["quoteSwap"].is_null(), "{reply}");
        let reply = tally_gql_as(&chain, james, &query)?;
        assert_eq!(gql_error(&reply), "no path", "{reply}");

        // Each leg fits, but the shared entry has only 300 + 50 AUD in total.
        let reply = tally_gql_as(&chain, zac, &swap_query(aud, usd, "350.0001"))?;
        assert_eq!(gql_error(&reply), "no path", "{reply}");

        // The shared exit now fits 185 + 40 USD: no split can beat the single.
        Wrapper::push_from(&chain, zac)
            .st_crd_lne(john, usd, Quantity::new(1_850_000), true)
            .get()?;
        let legs = swap_legs(&chain, zac, (aud, usd), 2_250_000);
        assert_eq!(legs.len(), 1);
        push_swap(&chain, zac, legs).get()?;
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn iou_swap_beats_quote_path_and_executes_three_legs(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (zac, [john, james, mike], aud, usd) = swap_net(&chain);
        let single = quote_between(&chain, zac, zac, zac, (aud, usd), 3_000_000, false);
        assert_eq!(
            (single.amount_in, single.amount_out),
            (3_000_000, 2_250_000)
        );
        assert_eq!(single.min_return, single.amount_out);

        let legs = swap_legs(&chain, zac, (aud, usd), 2_700_000);
        assert_eq!(legs.len(), 3);
        for leg in &legs {
            assert_eq!((leg.amount_in, leg.amount_out), (1_000_000, 900_000));
        }
        push_swap(&chain, zac, legs).get()?;

        for owner in [john, james, mike] {
            assert_eq!(relay_sides(owner, aud, usd), (10_000_000, 8_100_000));
        }
        assert_eq!(signed_for(john, zac, aud), 2_500_000);
        assert_eq!(signed_for(zac, john, usd), 2_300_000);
        assert_eq!(Pair::line(john, zac, aud).unwrap().remaining.value, 500_000);
        assert_eq!(Pair::line(zac, john, usd).unwrap().remaining.value, 700_000);
        for owner in [james, mike] {
            assert_eq!(signed_for(owner, john, aud), 1_000_000);
            assert_eq!(signed_for(john, owner, usd), 900_000);
            assert_eq!(signed_for(zac, owner, aud), 0);
            assert_eq!(signed_for(zac, owner, usd), 0);
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn iou_swap_pool_fees_can_favour_two_remote_pools(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (zac, [john, james, mike], aud, usd) = swap_net(&chain);
        for (owner, fee) in [(john, 500_000), (james, 100_000), (mike, 100_000)] {
            Wrapper::push_from(&chain, owner)
                .st_relay_fee(aud, usd, fee)
                .get()?;
        }
        // Each remote leg prices 135 of the 150 AUD. John's forwarding is
        // still free; his own curve is too expensive to include.
        let legs = swap_legs(&chain, zac, (aud, usd), 2 * 1_173_913);
        assert_eq!(legs.len(), 2);
        assert!(legs
            .iter()
            .all(|leg| leg.hops == 4 && leg.amount_in == 1_500_000));
        push_swap(&chain, zac, legs).get()?;
        assert_eq!(relay_sides(john, aud, usd), (9_000_000, 9_000_000));
        for owner in [james, mike] {
            assert_eq!(relay_sides(owner, aud, usd), (10_350_000, 7_826_087));
            assert_eq!(signed_for(owner, john, aud), 1_500_000);
            assert_eq!(signed_for(john, owner, usd), 1_173_913);
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn iou_swap_stale_last_leg_rolls_back_the_batch(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (zac, [john, james, mike], aud, usd) = swap_net(&chain);
        let mut legs = swap_legs(&chain, zac, (aud, usd), 2_700_000);
        // Only the two-hop leg uses John's curve. Run both remote legs first.
        legs.sort_by_key(|q| std::cmp::Reverse(q.hops));
        assert_eq!(legs.iter().map(|q| q.hops).collect::<Vec<_>>(), [4, 4, 2]);
        Wrapper::push_from(&chain, john)
            .st_relay(
                aud,
                Quantity::new(9_000_000),
                usd,
                Quantity::new(10_000_000),
                0,
            )
            .get()?;
        push_swap(&chain, zac, legs).match_error("path price changed since the quote")?;

        assert_eq!(relay_sides(john, aud, usd), (9_000_000, 10_000_000));
        for owner in [james, mike] {
            assert_eq!(relay_sides(owner, aud, usd), (9_000_000, 9_000_000));
            assert_eq!(signed_for(owner, john, aud), 0);
            assert_eq!(signed_for(john, owner, usd), 0);
        }
        assert_eq!(signed_for(john, zac, aud), -500_000);
        assert_eq!(signed_for(zac, john, usd), -400_000);
        assert_eq!(
            Pair::line(john, zac, aud).unwrap().remaining.value,
            3_000_000
        );
        assert_eq!(
            Pair::line(zac, john, usd).unwrap().remaining.value,
            3_000_000
        );
        Ok(())
    }

    const PAYMENT_PAYER: AccountNumber = account!("alice");
    const PAYMENT_PAYEE: AccountNumber = account!("steve");
    const PAYMENT_VIA: [AccountNumber; 3] = [account!("gary"), account!("james"), account!("mike")];

    fn payment_net(chain: &psibase::Chain) -> u16 {
        Wrapper::push(chain).init().get().unwrap();
        ensure_route_key(chain);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        chain.new_account(PAYMENT_PAYER).unwrap();
        chain.new_account(PAYMENT_PAYEE).unwrap();
        for (via, limit) in PAYMENT_VIA.into_iter().zip([30, 40, 25]) {
            chain.new_account(via).unwrap();
            Wrapper::push_from(chain, via)
                .st_crd_lne(
                    PAYMENT_PAYER,
                    usd,
                    Quantity::new(limit),
                    via == PAYMENT_VIA[0],
                )
                .get()
                .unwrap();
            forward_any(chain, via, usd);
            offer_line(chain, PAYMENT_PAYEE, via, usd);
        }
        let [gary, james, mike] = PAYMENT_VIA;
        // Gary's raised limit does not refill his 30 budget. Alice can unwind 10 first.
        let creditor = Wrapper::push_from(chain, gary);
        creditor
            .st_crd_lne(PAYMENT_PAYER, usd, 90.into(), true)
            .get()
            .unwrap();
        creditor
            .deposit(PAYMENT_PAYER, usd, 10.into(), None)
            .get()
            .unwrap();
        Wrapper::push_from(chain, PAYMENT_PAYER)
            .deposit(james, usd, 5.into(), None)
            .get()
            .unwrap();
        // A claim in another asset must not enter the USD preview.
        Wrapper::push_from(chain, mike)
            .deposit(PAYMENT_PAYER, aud, 500.into(), None)
            .get()
            .unwrap();
        usd
    }

    fn payment_query(usd: u16, amount: u64, exact_out: bool) -> String {
        format!(
            r#"{{ quotePayment(to: "steve", amount: "{amount}", fromAsset: {usd}, toAsset: {usd},
                exactOut: {exact_out}, maxHops: 4) {{
                amountIn amountOut minReturn expiresAt
                legs {{ route amountIn amountOut minReturn hopCount }}
                simulation {{ claimsBefore claimsAfter debtBefore debtAfter
                    availableBefore availableAfter unwound newDebt }}
            }} }}"#
        )
    }

    fn payment_preview(chain: &psibase::Chain, usd: u16) -> (Vec<Quoted>, serde_json::Value) {
        let reply = tally_gql_as(chain, PAYMENT_PAYER, &payment_query(usd, 100, true)).unwrap();
        let q = &reply["data"]["quotePayment"];
        for field in ["amountIn", "amountOut", "minReturn"] {
            assert_eq!(q[field], "100", "{reply}");
        }
        assert!(q["expiresAt"].as_i64().unwrap() > chain_seconds(chain));
        let legs = q["legs"]
            .as_array()
            .unwrap()
            .iter()
            .map(read_path_quote)
            .collect();
        (legs, q["simulation"].clone())
    }

    fn split_routes(chain: &psibase::Chain, usd: u16) -> Vec<String> {
        let (mut legs, simulation) = payment_preview(chain, usd);
        assert_eq!(
            simulation,
            serde_json::json!({
                "claimsBefore": "10", "claimsAfter": "0", "debtBefore": "5", "debtAfter": "95",
                "availableBefore": "100", "availableAfter": "0", "unwound": "10", "newDebt": "90"
            })
        );
        legs.sort_by_key(|leg| std::cmp::Reverse(leg.amount_in));
        assert_eq!(legs.len(), 3);
        for (leg, amount) in legs.iter().zip([40, 35, 25]) {
            assert_eq!(
                (leg.amount_in, leg.amount_out, leg.min_return),
                (amount, amount, amount)
            );
            assert_eq!(leg.hops, 2);
            assert!(!leg.route.is_empty());
        }
        legs.into_iter().map(|leg| leg.route).collect()
    }

    fn assert_payment_state(usd: u16, paid: bool) {
        use crate::tables::Connection;
        let expected = if paid {
            [(0, 30, 0, 40), (0, 40, 0, 35), (0, 25, 0, 25)]
        } else {
            [(10, 0, 40, 0), (0, 5, 35, 0), (0, 0, 25, 0)]
        };
        for (via, (claim, debt, available, delivered)) in PAYMENT_VIA.into_iter().zip(expected) {
            let edge = Connection::get_live(via, PAYMENT_PAYER, usd);
            assert_eq!(edge.reverse().value, claim, "{via}");
            assert_eq!(edge.forward().value, debt, "{via}");
            assert_eq!(edge.capacity(), available, "{via}");
            assert_eq!(
                Connection::get_live(PAYMENT_PAYEE, via, usd)
                    .forward()
                    .value,
                delivered
            );
        }
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_payment_split_simulation(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let routes = split_routes(&chain, usd);
        assert_payment_state(usd, false);
        Wrapper::push_from(&chain, PAYMENT_PAYER)
            .pay_split(routes, 100.into(), 100.into(), None)
            .get()?;
        assert_payment_state(usd, true);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_checked_unwind_only_allows_forwarded_credit(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let gary = PAYMENT_VIA[0];
        // Alice holds 10 against Gary. Gary holds nothing against Steve.
        assert_eq!(exp(&chain, PAYMENT_PAYER, gary, usd), 10);
        assert_eq!(exp(&chain, PAYMENT_PAYEE, gary, usd), 0);
        let route = seal_with(
            &chain,
            PAYMENT_PAYER,
            vec![hop(gary, usd), hop(PAYMENT_PAYEE, usd)],
            10,
            10,
            chain_seconds(&chain) + 60,
        );
        Wrapper::push_from(&chain, PAYMENT_PAYER)
            .pay_checked(
                route,
                10.into(),
                10.into(),
                PaymentRequirements {
                    payee: PAYMENT_PAYEE,
                    from_asset: usd,
                    to_asset: usd,
                    first_hop: Some(gary),
                    unwind_only: true,
                },
            )
            .get()?;
        assert_eq!(exp(&chain, PAYMENT_PAYER, gary, usd), 0);
        assert_eq!(exp(&chain, gary, PAYMENT_PAYER, usd), 0);
        assert_eq!(exp(&chain, PAYMENT_PAYEE, gary, usd), 10);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_payment_split_respects_last_hop(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let [gary, james, _] = PAYMENT_VIA;
        // Alice can reach Gary directly with 40 and through James with 35.
        // The remaining 25 can reach Steve only through Mike.
        offer_line(&chain, gary, james, usd);
        let pinned = |amount: u64| {
            let query = format!(
                r#"{{ quotePayment(to: "steve", amount: "{amount}", fromAsset: {usd}, toAsset: {usd},
                    exactOut: true, lastHop: "gary") {{ amountOut legs {{ route }} }} }}"#
            );
            tally_gql_as(&chain, PAYMENT_PAYER, &query)
        };
        let reply = pinned(75)?;
        let quote = &reply["data"]["quotePayment"];
        assert_eq!(quote["amountOut"], "75", "{reply}");
        let legs = quote["legs"].as_array().unwrap();
        assert_eq!(legs.len(), 2);
        for leg in legs {
            let route = crate::route::open(
                &TEST_ROUTE_KEY,
                leg["route"].as_str().unwrap(),
                chain_seconds(&chain),
            )
            .unwrap();
            assert_eq!(route.hops.last().unwrap().account, PAYMENT_PAYEE);
            assert_eq!(route.hops[route.hops.len() - 2].account, gary);
        }
        let unrestricted = tally_gql_as(&chain, PAYMENT_PAYER, &payment_query(usd, 100, true))?;
        assert_eq!(unrestricted["data"]["quotePayment"]["amountOut"], "100");
        let rejected = pinned(100)?;
        assert!(
            gql_error(&rejected).contains("no path or split payment available"),
            "{rejected}"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_payment_prefers_single(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        offer_line(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd);
        let (legs, simulation) = payment_preview(&chain, usd);
        assert_eq!(legs.len(), 1);
        let leg = &legs[0];
        assert_eq!(
            (leg.hops, leg.amount_in, leg.amount_out, leg.min_return),
            (1, 100, 100, 100)
        );
        // Include all USD positions, not just the direct edge.
        assert_eq!(
            simulation,
            serde_json::json!({
                "claimsBefore": "10", "claimsAfter": "10", "debtBefore": "5", "debtAfter": "105",
                "availableBefore": "100100", "availableAfter": "100000", "unwound": "0", "newDebt": "100"
            })
        );
        Wrapper::push_from(&chain, PAYMENT_PAYER)
            .path_pay(leg.route.clone(), 100.into(), 100.into(), None)
            .get()?;
        assert_eq!(exp(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd), 100);
        assert_payment_state(usd, false);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_payment_private_payer(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let query = payment_query(usd, 100, true);
        let reply = tally_gql(&chain, &query)?;
        assert!(gql_error(&reply).contains("sign in"), "{reply}");
        assert!(reply["data"]["quotePayment"].is_null());
        let bob = account!("bob");
        chain.new_account(bob)?;
        let reply = tally_gql_as(&chain, bob, &query)?;
        assert!(gql_error(&reply).contains("no path"), "{reply}");
        assert!(reply["data"]["quotePayment"].is_null());
        let routes = split_routes(&chain, usd);
        // Give Bob enough credit so only the payer binding prevents execution.
        for via in PAYMENT_VIA {
            offer_line(&chain, via, bob, usd);
        }
        Wrapper::push_from(&chain, bob)
            .pay_split(routes, 100.into(), 100.into(), None)
            .get()
            .expect_err("another payer's sealed routes");
        assert_payment_state(usd, false);
        Ok(())
    }

    /// Fee-free diamond: payer -> one of four branches -> hub -> payee.
    /// The maximum is min(sum of branch capacities, shared capacity). At the
    /// exact sum, every branch must fill, regardless of the planner's ordering.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_split_capacity(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x7370_6c74;
        let mut pick = seeded_picker(SEED);
        Wrapper::push(&chain).init().get()?;
        ensure_route_key(&chain);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let hub = account!("hub");
        let branches = [
            account!("gary"),
            account!("james"),
            account!("mike"),
            account!("bob"),
        ];
        for user in [PAYMENT_PAYER, PAYMENT_PAYEE, hub]
            .into_iter()
            .chain(branches)
        {
            chain.new_account(user)?;
        }
        forward_any(&chain, hub, usd);
        for via in branches {
            forward_any(&chain, via, usd);
            Wrapper::push_from(&chain, via)
                .st_crd_lne(PAYMENT_PAYER, usd, 100_000.into(), true)
                .get()?;
        }
        let mut booked = [0_u64; 4];
        for step in 0..12 {
            let count = 2 + step % 3;
            let mut capacity = [0_u64; 4];
            for (i, via) in branches.into_iter().enumerate() {
                if i < count {
                    capacity[i] = 2 + pick(200) as u64;
                }
                Wrapper::push_from(&chain, hub)
                    .st_crd_lne(via, usd, (booked[i] + capacity[i]).into(), false)
                    .get()?;
            }
            let total = capacity.iter().sum::<u64>();
            let limit = booked.iter().sum::<u64>() + total;
            let payee = Wrapper::push_from(&chain, PAYMENT_PAYEE);
            let payer = Wrapper::push_from(&chain, PAYMENT_PAYER);
            let query = payment_query(usd, total, step % 2 == 0);
            let context = format!("seed {SEED:#x}, step {step}, capacities {capacity:?}");
            let check = |expected: [u64; 4]| {
                for (i, via) in branches.into_iter().enumerate() {
                    let (line, owed, reverse) = Pair::snapshot(via, PAYMENT_PAYER, usd);
                    assert_eq!(
                        (owed.value, reverse.value, line.unwrap().remaining.value),
                        (expected[i], 0, 100_000 - expected[i]),
                        "{context}: {via} budget"
                    );
                    assert_eq!(
                        Pair::exposure(hub, via, usd).value,
                        expected[i],
                        "{context}: {via} to hub"
                    );
                }
                assert_eq!(
                    Pair::exposure(PAYMENT_PAYEE, hub, usd).value,
                    expected.iter().sum::<u64>(),
                    "{context}: shared debt"
                );
            };
            payee.st_crd_lne(hub, usd, limit.into(), false).get()?;
            let reply = tally_gql_as(&chain, PAYMENT_PAYER, &query)?;
            let legs = reply["data"]["quotePayment"]["legs"]
                .as_array()
                .unwrap_or_else(|| panic!("{context}: {reply}"));
            let mut amounts = Vec::new();
            let mut routes = Vec::new();
            for leg in legs {
                let q = read_path_quote(leg);
                assert_eq!((q.amount_in, q.hops), (q.amount_out, 3), "{context}");
                amounts.push(q.amount_out);
                routes.push(q.route);
            }
            let mut expected = capacity[..count].to_vec();
            expected.sort_unstable();
            amounts.sort_unstable();
            assert_eq!(amounts, expected, "{context}");
            check(booked);

            // Every leg still fits alone. Only the final draw runs out of room.
            payee
                .st_crd_lne(hub, usd, (limit - 1).into(), false)
                .get()?;
            let refused = tally_gql_as(&chain, PAYMENT_PAYER, &query)?;
            assert_eq!(
                refused["errors"][0]["message"], "no path or split payment available",
                "{context}: {refused}"
            );
            assert!(
                payer
                    .pay_split(routes.clone(), total.into(), total.into(), None)
                    .get()
                    .is_err(),
                "{context}"
            );
            check(booked);

            payee.st_crd_lne(hub, usd, limit.into(), false).get()?;
            payer
                .pay_split(routes, total.into(), total.into(), None)
                .get()?;
            for i in 0..4 {
                booked[i] += capacity[i];
            }
            check(booked);
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_split_stale_last_leg_rolls_back(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let routes = split_routes(&chain, usd);
        // The sorted 25 leg is Mike's. The first two draws still fit.
        Wrapper::push_from(&chain, PAYMENT_VIA[2])
            .set_forward(None, usd, 1.into(), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, PAYMENT_PAYER)
            .pay_split(routes.clone(), 100.into(), 100.into(), None)
            .get()
            .expect_err("last leg repriced");
        assert_payment_state(usd, false);
        forward_any(&chain, PAYMENT_VIA[2], usd);
        Wrapper::push_from(&chain, PAYMENT_PAYER)
            .pay_split(routes, 100.into(), 100.into(), None)
            .get()?;
        assert_payment_state(usd, true);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_split_rejects_duplicates_and_wrong_totals(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let routes = split_routes(&chain, usd);
        let payer = Wrapper::push_from(&chain, PAYMENT_PAYER);
        for (send, receive) in [(101, 100), (100, 99)] {
            payer
                .pay_split(
                    routes.clone(),
                    Quantity::new(send),
                    Quantity::new(receive),
                    None,
                )
                .get()
                .expect_err("totals must match exactly, not just bound the payment");
        }
        // All draws fit and totals match, isolating the count and duplicate checks.
        offer_line(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd);
        let (legs, _) = payment_preview(&chain, usd);
        assert_eq!(legs.len(), 1);
        let direct = &legs[0].route;
        payer
            .pay_split(vec![direct.clone()], 100.into(), 100.into(), None)
            .get()
            .expect_err("a single route belongs to path_pay");
        payer
            .pay_split(vec![direct.clone(); 2], 200.into(), 200.into(), None)
            .get()
            .expect_err("duplicate route");
        let (fresh, _) = payment_preview(&chain, usd);
        let resealed = &fresh[0].route;
        assert_ne!(direct, resealed);
        payer
            .pay_split(
                vec![direct.clone(), resealed.clone()],
                200.into(),
                200.into(),
                None,
            )
            .get()
            .expect_err("same path sealed with a fresh nonce");
        let mut four = routes;
        four.push(direct.clone());
        let mut five = four.clone();
        let bob = account!("bob");
        chain.new_account(bob)?;
        offer_line(&chain, bob, PAYMENT_PAYER, usd);
        offer_line(&chain, PAYMENT_PAYEE, bob, usd);
        forward_any(&chain, bob, usd);
        five.push(seal_with(
            &chain,
            PAYMENT_PAYER,
            vec![hop(bob, usd), hop(PAYMENT_PAYEE, usd)],
            100,
            100,
            chain_seconds(&chain) + 60,
        ));
        payer
            .pay_split(five, 300.into(), 300.into(), None)
            .get()
            .expect_err("at most four routes");
        assert_eq!(exp(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd), 0);
        assert_payment_state(usd, false);
        payer.pay_split(four, 200.into(), 200.into(), None).get()?;
        assert_eq!(exp(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd), 100);
        assert_payment_state(usd, true);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_split_invoice_live_remaining(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = payment_net(&chain);
        let routes = split_routes(&chain, usd);
        let payee = Wrapper::push_from(&chain, PAYMENT_PAYEE);
        let id = payee
            .st_req(
                RequestKind::Invoice(()),
                Some(PAYMENT_PAYER),
                usd,
                110.into(),
                "lunch".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let payer = Wrapper::push_from(&chain, PAYMENT_PAYER);
        payer
            .pay_split(
                routes.clone(),
                100.into(),
                100.into(),
                Some(InvoiceId::Id(id)),
            )
            .get()
            .expect_err("a split cannot partially settle an invoice");
        assert_eq!(PayRequest::get_assert(id).remaining.value, 110);
        assert_payment_state(usd, false);

        payee
            .st_crd_lne(PAYMENT_PAYER, usd, 10.into(), false)
            .get()?;
        let direct = seal(
            &chain,
            PAYMENT_PAYER,
            vec![hop(PAYMENT_PAYEE, usd)],
            10.into(),
        );
        payer
            .path_pay(direct, 10.into(), 10.into(), Some(InvoiceId::Id(id)))
            .get()?;
        assert_eq!(PayRequest::get_assert(id).remaining.value, 100);
        payer
            .pay_split(routes, 100.into(), 100.into(), Some(InvoiceId::Id(id)))
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, PAYMENT_PAYEE, PAYMENT_PAYER, usd), 10);
        assert_payment_state(usd, true);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_route_pays_an_invoice_and_binds_the_price(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(400),
                "lunch".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let q = quote_between(&chain, alice, alice, steve, (usd, usd), 400, true);

        // A budget under the quoted send is refused.
        let low = Wrapper::push_from(&chain, alice)
            .pay_inv(
                q.route.clone(),
                Quantity::new(q.amount_in - 1),
                InvoiceId::Id(id),
            )
            .get()
            .expect_err("budget below the send");
        assert!(
            low.to_string().contains("max_spend below required send"),
            "{low}"
        );

        // Gary raises his fee. A generous budget would absorb it. The price
        // check does not.
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        let moved = Wrapper::push_from(&chain, alice)
            .pay_inv(
                q.route.clone(),
                Quantity::new(q.amount_in * 2),
                InvoiceId::Id(id),
            )
            .get()
            .expect_err("the fee moved");
        assert!(
            moved
                .to_string()
                .contains("path price changed since the quote"),
            "{moved}"
        );
        assert!(PayRequest::get(id).is_some());

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .pay_inv(q.route, Quantity::new(q.amount_in), InvoiceId::Id(id))
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, steve, gary, usd), 400);
        assert_eq!(exp(&chain, gary, alice, usd), q.amount_in);
        Ok(())
    }

    /// The payee runs the payer's repeating payment with a route they quoted
    /// for the payer.
    #[psibase::test_case(packages("Tally"))]
    fn test_quoted_route_runs_a_repeating_payment_and_binds_the_price(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        // Steve routes this, so Alice must know the first hop.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, usd, Quantity::new(0), false)
            .get()?;
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        // Steve collects, so he quotes exact-in: Alice sends 400 and he bears Gary's fee.
        let q = quote_between(&chain, steve, alice, steve, (usd, usd), 400, false);
        assert_eq!(q.amount_in, 400);

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        let moved = Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, q.route.clone())
            .get()
            .expect_err("the fee moved");
        assert!(
            moved
                .to_string()
                .contains("path price changed since the quote"),
            "{moved}"
        );
        assert_eq!(pay_row(id).next_due.ticks(), start);
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, q.route)
            .get()?;
        assert_eq!(pay_row(id).next_due.ticks(), start + 100);
        assert_eq!(exp(&chain, steve, gary, usd), q.amount_out);
        assert_eq!(exp(&chain, gary, alice, usd), 400);
        Ok(())
    }

    /// Alice pays Steve 400 a period (ceiling 1000) through Gary. Steve also
    /// controls `carol`, who lined Alice unasked and charges 60%.
    fn skim_net(
        chain: &psibase::Chain,
    ) -> (
        AccountNumber,
        AccountNumber,
        AccountNumber,
        AccountNumber,
        u16,
    ) {
        let (alice, gary, steve, usd) = quoted_net(chain);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        // Unsolicited: Alice did not ask Carol for this line.
        Wrapper::push_from(chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, steve)
            .st_crd_lne(carol, usd, Quantity::new(10_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, carol)
            .set_forward(
                None,
                usd,
                Quantity::new(0),
                PPM_SCALE * 60 / 100,
                None,
                true,
            )
            .get()
            .unwrap();
        (alice, gary, steve, carol, usd)
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_payee_cannot_start_a_series_run_at_an_account_the_payer_does_not_know(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, _gary, steve, carol, usd) = skim_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        let skim = vec![hop(carol, usd), hop(steve, usd)];

        // Steve runs it through his own account.
        let refused = Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, seal_payee_run(&chain, alice, skim.clone(), id))
            .get()
            .expect_err("Alice never agreed to Carol");
        assert!(
            refused
                .to_string()
                .contains("payer does not know the first hop"),
            "{refused}"
        );
        assert_eq!(pay_row(id).next_due.ticks(), start);
        assert_eq!(exp(&chain, carol, alice, usd), 0);

        // Her own run is her own choice of route, and needs no such line.
        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, skim.clone(), id))
            .get()?;
        assert_eq!(exp(&chain, carol, alice, usd), 1_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_a_line_from_the_payer_makes_a_first_hop_known(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, _gary, steve, carol, usd) = skim_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        let route = |chain: &psibase::Chain| {
            seal_payee_run(chain, alice, vec![hop(carol, usd), hop(steve, usd)], id)
        };

        // Carol's line to Alice does not count. Alice's line to Carol does,
        // even at a limit of 0.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(carol, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, route(&chain))
            .get()?;
        // She agreed to Carol. Steve ran it, so she sends 400 and his own
        // account's fee comes out of what he receives.
        assert_eq!(exp(&chain, carol, alice, usd), 400);
        assert_eq!(exp(&chain, steve, carol, usd), 160);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_a_debt_from_the_payer_does_not_make_a_first_hop_known(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, _gary, steve, carol, usd) = skim_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);

        // Alice owes Carol 50. A debt is not consent: other people's offers can
        // create one. With no line from Alice, the payee cannot start her
        // payment at Carol.
        Wrapper::push_from(&chain, alice)
            .deposit(carol, usd, Quantity::new(50), None)
            .get()?;
        assert_eq!(exp(&chain, carol, alice, usd), 50);
        let run = Wrapper::push_from(&chain, steve).run_pay_ath(
            id,
            seal_payee_run(&chain, alice, vec![hop(carol, usd), hop(steve, usd)], id),
        );
        let err = run.trace.error_text().unwrap_or_default();
        assert!(err.contains("payer does not know the first hop"), "{err}");
        assert_eq!(exp(&chain, carol, alice, usd), 50);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_a_payee_run_may_start_at_the_payee_or_unwind_what_the_first_hop_owes(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, _carol, usd) = skim_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);

        // Gary owes Alice more than a period costs, so the draw only cancels
        // his debt. Alice never lined Gary and creates no new debt.
        Wrapper::push_from(&chain, gary)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(
                id,
                seal_payee_run(&chain, alice, vec![hop(gary, usd), hop(steve, usd)], id),
            )
            .get()?;
        assert_eq!(
            exp(&chain, alice, gary, usd),
            1_000 - 400,
            "Gary's debt to Alice shrank"
        );
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        // Direct to the payee needs no line either: she named him, and the
        // first hop carries no fee, so he can only collect `amount`. A second
        // series, because the first has no period due now.
        let direct = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(
                direct,
                seal_payee_run(&chain, alice, vec![hop(steve, usd)], direct),
            )
            .get()?;
        assert_eq!(exp(&chain, steve, alice, usd), 400);
        Ok(())
    }

    /// The quote the payee asks for must not offer a start the chain refuses.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_payees_quote_for_the_payer_starts_only_where_she_agreed(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        let ask = |user: AccountNumber| {
            tally_gql_as(
                &chain,
                user,
                &format!(
                    r#"{{ quotePath(from: "alice", to: "steve", amount: "0.04", fromAsset: {usd}, toAsset: {usd}, maxHops: 4, exactOut: true) {{ route amountIn }} }}"#
                ),
            )
            .unwrap()
        };

        // Alice has not lined Gary. Her own quote may start at him. Steve's may not.
        assert!(ask(alice).pointer("/data/quotePath/route").is_some());
        let none = ask(steve);
        assert!(gql_error(&none).contains("agreed to"), "{none}");

        // Once she lines him, Steve's quote starts at Gary and runs.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, usd, Quantity::new(0), false)
            .get()?;
        let q = quote_between(&chain, steve, alice, steve, (usd, usd), 400, false);
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, q.route)
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), 400);
        Ok(())
    }

    /// A payee who routes the payer's series through a high-fee account they
    /// control cannot charge her more than `amount`: the payee bears the fees.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_payee_run_costs_the_payer_only_the_amount(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        // Alice agreed to Gary. Steve controls Carol, who forwards at 58%.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(carol, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .set_forward(
                None,
                usd,
                Quantity::new(0),
                PPM_SCALE * 58 / 100,
                None,
                true,
            )
            .get()?;
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        let skim = vec![hop(gary, usd), hop(carol, usd), hop(steve, usd)];

        // A route that has Alice send enough to deliver 400 after Carol's fee
        // (about 970, inside her 1,000 ceiling) is refused.
        let gross = Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, seal_auth(&chain, alice, skim.clone(), id))
            .get()
            .expect_err("a payee run sends only the amount");
        assert!(
            gross
                .to_string()
                .contains("path price changed since the quote"),
            "{gross}"
        );
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, seal_payee_run(&chain, alice, skim, id))
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), 400, "Alice pays the amount");
        assert!(exp(&chain, steve, carol, usd) < 400, "Steve bears the fees");
        Ok(())
    }

    /// The payer collecting her own series quotes exact-out: she sends what
    /// delivers the amount, fees included. The payee's exact-in quote for the
    /// amount does not run for her on a path with fees.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_payer_run_takes_an_exact_out_quote(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);

        let exact_in = quote_between(&chain, alice, alice, steve, (usd, usd), 400, false);
        let refused = Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, exact_in.route)
            .get()
            .expect_err("her run sends more than the amount");
        assert!(
            refused
                .to_string()
                .contains("path price changed since the quote"),
            "{refused}"
        );
        assert_eq!(pay_row(id).next_due.ticks(), start);

        let exact_out = quote_between(&chain, alice, alice, steve, (usd, usd), 400, true);
        assert!(exact_out.amount_in > 400, "Gary's 2% is on the send");
        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, exact_out.route)
            .get()?;
        assert_eq!(pay_row(id).next_due.ticks(), start + 100);
        assert_eq!(exp(&chain, gary, alice, usd), exact_out.amount_in);
        assert!(
            exp(&chain, steve, gary, usd) >= 400,
            "Steve receives the amount"
        );
        Ok(())
    }

    /// Alice pays Steve in USD through two conversions. Gary takes her USD
    /// and owes Hans EUR, keeping 2%. Hans takes that EUR and owes Steve USD.
    /// No route stays in USD.
    fn fx_round_trip_net(
        chain: &psibase::Chain,
    ) -> (
        AccountNumber,
        AccountNumber,
        AccountNumber,
        AccountNumber,
        u16,
        u16,
    ) {
        Wrapper::push(chain).init().get().unwrap();
        let alice = account!("alice");
        let gary = account!("gary");
        let hans = account!("hans");
        let steve = account!("steve");
        for a in [alice, gary, hans, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let eur = Asset::get_by_symbol_assert(account!("eur")).id;
        for (creditor, debtor, asset) in [(gary, alice, usd), (hans, gary, eur), (steve, hans, usd)]
        {
            Wrapper::push_from(chain, creditor)
                .st_crd_lne(debtor, asset, Quantity::new(10_000), false)
                .get()
                .unwrap();
        }
        for (poster, from, to) in [(gary, usd, eur), (hans, eur, usd)] {
            Wrapper::push_from(chain, poster)
                .st_fx_ofr(
                    from,
                    to,
                    FxSide::Buy(()),
                    Quantity::new(0),
                    RATE_SCALE,
                    Quantity::new(u64::MAX),
                    None,
                    false,
                )
                .get()
                .unwrap();
        }
        Wrapper::push_from(chain, gary)
            .set_forward(None, eur, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()
            .unwrap();
        Wrapper::push_from(chain, hans)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()
            .unwrap();
        ensure_route_key(chain);
        (alice, gary, hans, steve, usd, eur)
    }

    /// The payer's run may convert between its ends: she pays USD, covering
    /// Gary's fee, and Steve receives the USD amount.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_payer_run_may_convert_between_its_ends(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, hans, steve, usd, eur) = fx_round_trip_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);

        let q = quote_between(&chain, alice, alice, steve, (usd, usd), 400, true);
        assert_eq!(q.hops, 3, "gary (USD), hans (EUR), steve (USD)");
        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, q.route)
            .get()?;
        assert_eq!(pay_row(id).next_due.ticks(), start + 100);
        assert!(q.amount_in > 400, "Gary's 2% is on the send");
        assert_eq!(exp(&chain, gary, alice, usd), q.amount_in);
        assert!(exp(&chain, hans, gary, eur) >= 400);
        assert!(q.amount_out >= 400);
        assert_eq!(exp(&chain, steve, hans, usd), q.amount_out);
        Ok(())
    }

    /// The payee's run may convert too. Alice agreed to Gary and sends
    /// exactly 400 USD. Steve receives USD less Gary's fee.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_payee_run_may_convert_between_its_ends(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, hans, steve, usd, eur) = fx_round_trip_net(&chain);
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, usd, Quantity::new(0), false)
            .get()?;
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);

        let q = quote_between(&chain, steve, alice, steve, (usd, usd), 400, false);
        assert_eq!(q.hops, 3, "gary (USD), hans (EUR), steve (USD)");
        Wrapper::push_from(&chain, steve)
            .run_pay_ath(id, q.route)
            .get()?;
        assert_eq!(pay_row(id).next_due.ticks(), start + 100);
        assert_eq!(exp(&chain, gary, alice, usd), 400, "Alice pays the amount");
        let eur_leg = exp(&chain, hans, gary, eur);
        assert!(
            eur_leg > 0 && eur_leg < 400,
            "Gary keeps his fee: {eur_leg}"
        );
        assert!(q.amount_out < 400, "Steve bears the fee");
        assert_eq!(exp(&chain, steve, hans, usd), q.amount_out);
        Ok(())
    }

    /// The ends are still fixed: the payer is drawn, and the payee is paid,
    /// in the series asset.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_pay_auth_route_must_start_and_end_in_the_series_asset(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, hans, steve, usd, eur) = fx_round_trip_net(&chain);
        let start = chain_seconds(&chain);
        let id = schedule(&chain, alice, steve, usd, 400, 1_000, 100, start, 0);
        for hops in [
            vec![hop(hans, eur), hop(steve, usd)],
            vec![hop(gary, usd), hop(steve, eur)],
        ] {
            let refused = Wrapper::push_from(&chain, alice)
                .run_pay_ath(id, seal(&chain, alice, hops, Quantity::new(400)))
                .get()
                .expect_err("an end outside the series asset");
            assert!(
                refused
                    .to_string()
                    .contains("pay auth route must start and end in the series asset"),
                "{refused}"
            );
        }
        assert_eq!(pay_row(id).next_due.ticks(), start);
        Ok(())
    }

    fn seeded_picker(mut state: u32) -> impl FnMut(usize) -> usize {
        move |n| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % n
        }
    }

    /// Model the smallest output reserve that keeps x*y from decreasing. The
    /// service instead computes the payout directly. Inputs here are small raw units.
    fn model_swap(x: u64, y: u64, input: u64, ppm: u32) -> (u64, u64) {
        let fee = (input * u64::from(ppm) + 999_999) / 1_000_000;
        let next_x = x + (input - fee);
        let next_y = (x * y + next_x - 1) / next_x;
        (next_x, next_y)
    }

    #[psibase::test_case(packages("Tally"))]
    fn randomized_fx_fills(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x6678_6669;
        let mut pick = seeded_picker(SEED);
        let FxNet {
            isabelle,
            john,
            mike,
            aud,
            usd,
            ..
        } = fx_net(&chain);
        let payer = Wrapper::push_from(&chain, isabelle);
        let (mut sent, mut received) = (0u64, 0u64);
        for step in 0..12 {
            let percent = 40 + pick(141) as u64;
            let fee = pick(13) as u64;
            let fills = [40 + pick(200) as u64, 40 + pick(200) as u64];
            let mut left = fills.iter().sum::<u64>();
            Wrapper::push_from(&chain, john)
                .st_fx_ofr(
                    aud,
                    usd,
                    FxSide::Buy(()),
                    fee.into(),
                    RATE_SCALE * percent / 100,
                    left.into(),
                    None,
                    false,
                )
                .get()?;
            for input in fills {
                let output = (input - fee) * percent / 100;
                let q = quote_between(&chain, isabelle, isabelle, mike, (aud, usd), input, false);
                let context = format!("seed {SEED:#x}, order {step}, input {input}, left {left}");
                assert_eq!((q.amount_in, q.amount_out), (input, output), "{context}");
                let check = |sent, received, left| {
                    assert_eq!(Pair::exposure(john, isabelle, aud).value, sent, "{context}");
                    assert_eq!(Pair::exposure(mike, john, usd).value, received, "{context}");
                    assert_eq!(
                        FxOffer::get(john, aud, usd, true).map(|row| row.remaining.value),
                        (left > 0).then_some(left),
                        "{context}"
                    );
                };
                let over = left + 1;
                let route = seal(
                    &chain,
                    isabelle,
                    vec![hop(john, aud), hop(mike, usd)],
                    over.into(),
                );
                let err = pay_error(&chain, isabelle, route, over, 1);
                assert!(
                    err.contains("fx offer amount exceeds remaining"),
                    "{context}: {err}"
                );
                check(sent, received, left);
                payer
                    .path_pay(q.route, input.into(), output.into(), None)
                    .get()?;
                sent += input;
                received += output;
                left -= input;
                check(sent, received, left);
            }
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn randomized_credit_pool(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x706f_6f6c;
        let mut pick = seeded_picker(SEED);
        let RelayNet {
            bob,
            brandon,
            john,
            alice,
            usd,
            aud,
        } = relay_net(&chain);
        ensure_route_key(&chain);
        post_relay(&chain, john, usd, aud);
        let (mut x, mut y) = (10_000, 15_000);
        let mut sent = 0u64;
        for step in 0..24 {
            let ppm = pick(150_001) as u32;
            Wrapper::push_from(&chain, john)
                .st_relay_fee(usd, aud, ppm)
                .get()?;
            let target = 30 + pick(250) as u64;
            let exact_out = step % 2 == 1;
            // Choose a reachable output, then search raw units for the first
            // input that buys it. No inverse pricing code is shared with Tally.
            let output = y - model_swap(x, y, target, ppm).1;
            let input = if exact_out {
                (1..=target)
                    .find(|&n| y - model_swap(x, y, n, ppm).1 == output)
                    .unwrap()
            } else {
                target
            };
            let q = quote_between(
                &chain,
                bob,
                bob,
                alice,
                (usd, aud),
                if exact_out { output } else { input },
                exact_out,
            );
            let context = format!("seed {SEED:#x}, step {step}, fee {ppm}, reserves {x}/{y}");
            assert_eq!((q.amount_in, q.amount_out), (input, output), "{context}");
            Wrapper::push_from(&chain, bob)
                .path_pay(q.route, input.into(), output.into(), None)
                .get()?;
            (x, y) = model_swap(x, y, input, ppm);
            sent += input;
            assert_eq!(relay_sides(john, usd, aud), (x, y), "{context}");
            assert_eq!(Pair::exposure(brandon, bob, usd).value, sent, "{context}");
            assert_eq!(Pair::exposure(john, brandon, usd).value, sent, "{context}");
            assert_eq!(
                Pair::exposure(alice, john, aud).value,
                15_000 - y,
                "{context}"
            );
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn randomized_token_pool(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x746f_6b6e;
        let mut pick = seeded_picker(SEED);
        let usd = settlement_net(&chain, [0; 3]);
        let gas = mint_gas(&chain, JOHN, JOHN, 30_000);
        let (mut virtual_usd, mut tokens) = (10_000, 15_000);
        post_token_pool(&chain, JOHN, usd, gas, virtual_usd, tokens);
        offer_line(&chain, JOHN, MIKE, usd);
        offer_line(&chain, MIKE, JOHN, usd);
        forward_any(&chain, JOHN, usd);
        let trader = Wrapper::push_from(&chain, MIKE);
        let (mut wallet, mut fees, mut debt) = (0u64, 0u64, 0i64);
        for step in 0..24 {
            let ppm = pick(100_001) as u32;
            Wrapper::push_from(&chain, JOHN)
                .st_tok_fee(usd, gas, ppm)
                .get()?;
            let context = format!("seed {SEED:#x}, step {step}, fee {ppm}");
            if step % 2 == 0 {
                let input = 100 + pick(300) as u64;
                let (next_usd, next_tokens) = model_swap(virtual_usd, tokens, input, ppm);
                let payout = tokens - next_tokens;
                trader
                    .tok_relay_out(JOHN, usd, gas, input.into(), payout.into(), input.into())
                    .get()?;
                assert_eq!(shared_from_tally(&chain, gas, MIKE), payout, "{context}");
                take_from_tally(&chain, MIKE, gas, payout);
                wallet += payout;
                debt += input as i64;
                (virtual_usd, tokens) = (next_usd, next_tokens);
            } else {
                let input = 10 + pick(wallet as usize - 9) as u64;
                let (next_tokens, next_usd) = model_swap(tokens, virtual_usd, input, ppm);
                let payout = virtual_usd - next_usd;
                credit_relay(&chain, MIKE, gas, input);
                trader
                    .tok_relay_in(JOHN, usd, gas, input.into(), payout.into())
                    .get()?;
                fees += input - (next_tokens - tokens);
                wallet -= input;
                debt -= payout as i64;
                (virtual_usd, tokens) = (next_usd, next_tokens);
            }
            assert_eq!(
                TokenRelay::get_assert(JOHN, usd, gas).reserve_tally.value,
                virtual_usd,
                "{context}"
            );
            assert_eq!(pair_bal(&chain, JOHN, usd, gas), tokens, "{context}");
            assert_eq!(shared_from_tally(&chain, gas, JOHN), fees, "{context}");
            assert_eq!(token_balance(&chain, gas, MIKE), wallet, "{context}");
            assert_eq!(tokens + fees + wallet, 15_000, "{context}");
            assert_eq!(
                both(&chain, JOHN, MIKE, usd),
                (debt.max(0) as u64, (-debt).max(0) as u64),
                "{context}"
            );
        }
        Ok(())
    }

    /// Every operation touches the same three users. USD follows CYCLE (John ->
    /// Brandon -> Mike -> John); a negative entry is a claim in reverse. John's
    /// pool pays AUD to Brandon, whose FX order converts AUD back into USD.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_mixed_ledger(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use crate::tables::GroupDebt;
        const SEED: u32 = 0x6d69_7865;
        let mut pick = seeded_picker(SEED);
        let usd = settlement_net(&chain, [0; 3]);
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let group = cycle_group(&chain, "Trip");
        allow_cycle(&chain, usd);
        for (debtor, creditor, _) in CYCLE {
            offer_line(&chain, creditor, debtor, usd);
            offer_line(&chain, debtor, creditor, usd);
        }
        offer_line(&chain, BRANDON, JOHN, aud);
        forward_any(&chain, JOHN, aud);
        forward_any(&chain, BRANDON, usd);
        let john = Wrapper::push_from(&chain, JOHN);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        let mike = Wrapper::push_from(&chain, MIKE);
        let mut budget = 100_000u64;
        mike.st_crd_lne(BRANDON, usd, budget.into(), true).get()?;
        let mut order = 50_000u64;
        brandon
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                2.into(),
                RATE_SCALE * 3 / 4,
                order.into(),
                None,
                false,
            )
            .get()?;
        let (mut x, mut y) = (10_000u64, 15_000u64);
        john.st_relay(usd, x.into(), aud, y.into(), 12_500).get()?;
        let gas = mint_gas(&chain, JOHN, JOHN, 30_000);
        post_token_pool(&chain, JOHN, usd, gas, 10_000, 15_000);
        forward_any(&chain, JOHN, usd);
        let (mut virtual_usd, mut tokens) = (10_000u64, 15_000u64);
        let mut debt = [0i64; 3];
        let (mut tagged, mut aud_debt) = (0u64, 0u64);
        let mut settlements = 0;

        // Shuffle complete rounds so every seed exercises every operation.
        #[derive(Clone, Copy, Debug)]
        enum Op {
            Group,
            Forgive,
            Split,
            Fx,
            Pool,
            Tokens,
            Reverse,
            Settle,
            Reject,
        }
        use Op::*;
        let mut ops = [
            Group, Forgive, Split, Fx, Pool, Tokens, Reverse, Settle, Reject,
        ];
        for round in 0..12 {
            for i in (1..ops.len()).rev() {
                ops.swap(i, pick(i + 1));
            }
            for op in ops {
                let n = 40 + pick(140) as u64;
                let context = format!("seed {SEED:#x}, round {round}, {op:?}, amount {n}");
                match op {
                    Group => {
                        pay_cycle_leg(&chain, group, usd, JOHN, n);
                        let prior = debt[0].max(0);
                        debt[0] += n as i64;
                        tagged += (debt[0].max(0) - prior) as u64;
                    }
                    Forgive => {
                        brandon.forgive(JOHN, usd, n.into()).get()?;
                        debt[0] -= debt[0].clamp(0, n as i64);
                        tagged = tagged.saturating_sub(n);
                    }
                    Reverse => {
                        let route = seal(&chain, BRANDON, vec![hop(JOHN, usd)], n.into());
                        brandon.path_pay(route, n.into(), n.into(), None).get()?;
                        debt[0] -= n as i64;
                        tagged = tagged.saturating_sub(n);
                    }
                    Split => {
                        let direct = 1 + pick(40) as u64;
                        let expires = chain_seconds(&chain) + 60;
                        let routes = vec![
                            seal_with(&chain, JOHN, vec![hop(MIKE, usd)], direct, direct, expires),
                            seal_with(
                                &chain,
                                JOHN,
                                vec![hop(BRANDON, usd), hop(MIKE, usd)],
                                n,
                                n,
                                expires,
                            ),
                        ];
                        let total = Quantity::new(direct + n);
                        john.pay_split(routes, total, total, None).get()?;
                        debt[0] += n as i64;
                        debt[1] += n as i64;
                        debt[2] -= direct as i64;
                        budget -= n;
                    }
                    Fx => {
                        let output = (n - 2) * 3 / 4;
                        let route = seal(
                            &chain,
                            JOHN,
                            vec![hop(BRANDON, aud), hop(MIKE, usd)],
                            n.into(),
                        );
                        john.path_pay(route, n.into(), output.into(), None).get()?;
                        order -= n;
                        aud_debt += n;
                        debt[1] += output as i64;
                        budget -= output;
                    }
                    Pool | Reject => {
                        let (next_x, next_y) = model_swap(x, y, n, 12_500);
                        let output = y - next_y;
                        let route = seal(
                            &chain,
                            MIKE,
                            vec![hop(JOHN, usd), hop(BRANDON, aud)],
                            n.into(),
                        );
                        if matches!(op, Reject) {
                            // The signed draws are valid but the final payout is one unit short.
                            let err = pay_error(&chain, MIKE, route, n, output + 1);
                            assert!(err.contains("min_return"), "{context}: {err}");
                        } else {
                            mike.path_pay(route, n.into(), output.into(), None).get()?;
                            debt[2] += n as i64;
                            aud_debt += output;
                            (x, y) = (next_x, next_y);
                        }
                    }
                    Tokens => {
                        let (next_usd, next_tokens) = model_swap(virtual_usd, tokens, n, 0);
                        mike.tok_relay_out(
                            JOHN,
                            usd,
                            gas,
                            n.into(),
                            (tokens - next_tokens).into(),
                            n.into(),
                        )
                        .get()?;
                        debt[2] += n as i64;
                        (virtual_usd, tokens) = (next_usd, next_tokens);
                    }
                    Settle => {
                        // Brandon -> Mike never reverses, so only the forward ring can close.
                        let clear = (*debt.iter().min().unwrap()).max(0) as u64;
                        let quote = settlement_quote(&chain, JOHN, usd);
                        assert_eq!(
                            quote.as_ref().map(|q| q.0.value),
                            (clear > 0).then_some(clear),
                            "{context}"
                        );
                        if let Some((amount, proposal, _)) = quote {
                            john.settle(usd, amount, proposal).get()?;
                            for d in &mut debt {
                                *d -= clear as i64;
                            }
                            tagged = tagged.saturating_sub(clear);
                            settlements += 1;
                        }
                    }
                }
                for (i, (debtor, creditor, _)) in CYCLE.into_iter().enumerate() {
                    for (asset, expected) in [
                        (usd, debt[i]),
                        (aud, if i == 0 { aud_debt as i64 } else { 0 }),
                    ] {
                        let (_, owed, reverse) = Pair::snapshot(creditor, debtor, asset);
                        assert_eq!(
                            (owed.value, reverse.value),
                            (expected.max(0) as u64, (-expected).max(0) as u64),
                            "{context}, edge {i}, asset {asset}"
                        );
                    }
                }
                let tag = GroupDebt::by_pk(&(JOHN, BRANDON, usd, group));
                assert_eq!(
                    tag.map(|t| t.amount),
                    (tagged > 0).then_some(tagged),
                    "{context}"
                );
                assert_eq!(
                    Pair::line(MIKE, BRANDON, usd).unwrap().remaining.value,
                    budget,
                    "{context}"
                );
                assert_eq!(
                    FxOffer::get_assert(BRANDON, aud, usd, true).remaining.value,
                    order,
                    "{context}"
                );
                assert_eq!(relay_sides(JOHN, usd, aud), (x, y), "{context}");
                assert_eq!(
                    TokenRelay::get_assert(JOHN, usd, gas).reserve_tally.value,
                    virtual_usd,
                    "{context}"
                );
                assert_eq!(pair_bal(&chain, JOHN, usd, gas), tokens, "{context}");
                assert_eq!(
                    shared_from_tally(&chain, gas, MIKE),
                    15_000 - tokens,
                    "{context}"
                );
            }
        }
        assert!(settlements > 0);
        Ok(())
    }

    /// Compare every directed exposure with a separate signed ledger. The route
    /// helper constructs the transaction, but never supplies an expected result.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_ledger(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x7461_6c6c;
        let mut pick = seeded_picker(SEED);
        let users = [
            account!("alice"),
            account!("bob"),
            account!("carol"),
            account!("dan"),
        ];
        Wrapper::push(&chain).init().get()?;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Arrays are indexed [debtor][creditor]. Lowering a limit does
        // not change an existing debt, and repayments can cross through zero.
        let mut debt = [[0_i64; 4]; 4];
        let mut limits = [[500_i64; 4]; 4];
        let mut budget = limits;
        let depletes = |i: usize, j: usize| (i + j) % 2 == 1;
        // Different fixed and proportional terms for each potential intermediary.
        let fees: [(u64, u32); 4] = [(0, 0), (1, 1), (0, 125_000), (3, 333_333)];
        for (user, (fixed, ppm)) in users.into_iter().zip(fees) {
            chain.new_account(user)?;
            Wrapper::push_from(&chain, user)
                .set_forward(None, usd, fixed.into(), ppm, None, true)
                .get()?;
        }
        for (a, &debtor) in users.iter().enumerate() {
            for (b, &creditor) in users.iter().enumerate() {
                if a != b {
                    Wrapper::push_from(&chain, creditor)
                        .st_crd_lne(debtor, usd, (limits[a][b] as u64).into(), depletes(a, b))
                        .get()?;
                }
            }
        }

        let (mut paid, mut denied, mut late_denials, mut crossed) = (0, 0, 0, 0);
        let (mut rounded, mut forgiven, mut budget_denials) = (0, 0, 0);
        // Only the portion beyond the opposite claim uses fresh credit.
        let fresh = |balance: i64, draw: i64| (draw + balance.min(0)).max(0);
        for step in 0..240 {
            let a = pick(4);
            let b = (a + 1 + pick(3)) % 4;
            if step % 5 == 0 {
                limits[a][b] = (pick(9) * 100) as i64;
                budget[a][b] = if depletes(a, b) {
                    budget[a][b].min(limits[a][b])
                } else {
                    limits[a][b]
                };
                Wrapper::push_from(&chain, users[b])
                    .st_crd_lne(users[a], usd, (limits[a][b] as u64).into(), depletes(a, b))
                    .get()?;
            } else if step % 7 == 0 {
                let amount = 1 + pick(500) as i64;
                Wrapper::push_from(&chain, users[b])
                    .forgive(users[a], usd, (amount as u64).into())
                    .get()?;
                let written_off = amount.min(debt[a][b].max(0));
                debt[a][b] -= written_off;
                debt[b][a] += written_off;
                forgiven += written_off;
            } else {
                let send = 1 + pick(600) as i64;
                let mut legs = vec![(a, b, send)];
                let mut fractional_fee = false;
                if pick(2) == 1 {
                    let others: Vec<_> = (0..4).filter(|&i| i != a && i != b).collect();
                    let (fixed, ppm) = fees[b];
                    let numerator = send * i64::from(ppm);
                    fractional_fee = numerator % 1_000_000 != 0;
                    let charge = fixed as i64 + (numerator + 999_999) / 1_000_000;
                    legs.push((b, others[pick(2)], send - charge));
                }
                let blocked = legs.iter().position(|&(i, j, draw)| {
                    draw <= 0
                        || debt[i][j] + draw > limits[i][j]
                        || (depletes(i, j) && fresh(debt[i][j], draw) > budget[i][j])
                });
                let hops = legs.iter().map(|&(_, j, _)| hop(users[j], usd)).collect();
                let amount = Quantity::new(send as u64);
                let route = seal(&chain, users[a], hops, amount);
                let receive = Quantity::new(legs.last().unwrap().2.max(1) as u64);
                let result = Wrapper::push_from(&chain, users[a])
                    .path_pay(route, amount, receive, None)
                    .get();
                assert_eq!(
                    result.is_ok(),
                    blocked.is_none(),
                    "seed {SEED:#x}, step {step}, legs {legs:?}, blocked {blocked:?}: {result:?}"
                );
                if let Some(index) = blocked {
                    denied += 1;
                    let (i, j, draw) = legs[index];
                    if draw > 0 && debt[i][j] + draw <= limits[i][j] {
                        budget_denials += 1;
                    }
                    if index == 1 {
                        late_denials += 1;
                    }
                } else {
                    paid += 1;
                    if fractional_fee {
                        rounded += 1;
                    }
                    for (i, j, draw) in legs {
                        if depletes(i, j) {
                            budget[i][j] -= fresh(debt[i][j], draw);
                        }
                        if debt[i][j] < 0 && debt[i][j] + draw > 0 {
                            crossed += 1;
                        }
                        debt[i][j] += draw;
                        debt[j][i] -= draw;
                    }
                }
            }
            for (i, &debtor) in users.iter().enumerate() {
                for (j, &creditor) in users.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let (line, owed, _) = Pair::snapshot(creditor, debtor, usd);
                    let line = line.unwrap();
                    assert_eq!(
                        (
                            line.limit.value,
                            line.remaining.value,
                            line.deplete_on_debit,
                            owed.value
                        ),
                        (
                            limits[i][j] as u64,
                            budget[i][j] as u64,
                            depletes(i, j),
                            debt[i][j].max(0) as u64
                        ),
                        "seed {SEED:#x}, step {step}, {debtor} owes {creditor}"
                    );
                }
            }
        }
        assert!(paid > 0 && denied > 0 && late_denials > 0 && crossed > 0);
        assert!(rounded > 0 && forgiven > 0 && budget_denials > 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_same_asset_hops(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        chain.new_account(steve).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let amount = Quantity::new(500);

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, usd), hop(steve, usd)], amount),
                amount,
                Quantity::new(490),
                None,
            )
            .get()?;

        assert_eq!(exp(&chain, gary, alice, usd), 500);
        assert_eq!(exp(&chain, steve, gary, usd), 490);

        Ok(())
    }

    /// Bandit books $10 AUD of chores (he owes Bluey). Bluey pays Bingo $2.50
    /// for a popper through dad — Bingo will not take Bluey's IOU. No line
    /// from Bandit to Bluey: she can only spend what she is already owed.
    #[psibase::test_case(packages("Tally"))]
    fn test_bluey_pays_bingo_popper_through_bandit(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let bandit = account!("bandit");
        let bluey = account!("bluey");
        let bingo = account!("bingo");
        for a in [bandit, bluey, bingo] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let chores = Quantity::new(100_000); // $10.0000
        let popper = Quantity::new(25_000); // $2.5000
        let leftover = Quantity::new(chores.value - popper.value);

        Wrapper::push_from(&chain, bandit)
            .deposit(bluey, aud, chores, None)
            .get()?;
        assert_eq!(exp(&chain, bluey, bandit, aud), chores.value);

        // Children consider their parents debt to be as good as cash.
        // Therefore set high credit limits.
        Wrapper::push_from(&chain, bingo)
            .st_crd_lne(bandit, aud, Quantity::new(1_000_000), false)
            .get()?;
        Wrapper::push_from(&chain, bluey)
            .st_crd_lne(bandit, aud, Quantity::new(1_000_000), false)
            .get()?;

        // Bandit allows forwarding to his children, free of charge.
        Wrapper::push_from(&chain, bandit)
            .set_forward(Some(bingo), aud, Quantity::new(0), 0, None, true)
            .get()?;

        Wrapper::push_from(&chain, bandit)
            .set_forward(Some(bluey), aud, Quantity::new(0), 0, None, true)
            .get()?;

        assert!(Wrapper::push_from(&chain, bluey)
            .path_pay(
                seal(&chain, bluey, vec![hop(bingo, aud)], popper),
                popper,
                popper,
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, bluey)
            .path_pay(
                seal(
                    &chain,
                    bluey,
                    vec![hop(bandit, aud), hop(bingo, aud)],
                    popper,
                ),
                popper,
                popper,
                None,
            )
            .get()?;

        assert_eq!(exp(&chain, bluey, bandit, aud), leftover.value);
        assert_eq!(exp(&chain, bingo, bandit, aud), popper.value);
        assert_eq!(exp(&chain, bandit, bluey, aud), 0);
        assert_eq!(exp(&chain, bingo, bluey, aud), 0);
        assert_eq!(exp(&chain, bluey, bingo, aud), 0);

        assert!(Wrapper::push_from(&chain, bluey)
            .path_pay(
                seal(
                    &chain,
                    bluey,
                    vec![hop(bandit, aud), hop(bingo, aud)],
                    Quantity::new(leftover.value + 1)
                ),
                Quantity::new(leftover.value + 1),
                Quantity::new(leftover.value + 1),
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, bluey)
            .path_pay(
                seal(
                    &chain,
                    bluey,
                    vec![hop(bandit, aud), hop(bingo, aud)],
                    leftover,
                ),
                leftover,
                leftover,
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bluey, bandit, aud), 0);
        assert_eq!(exp(&chain, bingo, bandit, aud), chores.value);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_cross_asset(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        chain.new_account(steve).unwrap();

        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;

        // Gary (middle man / claim holder) posts AUD→USD (0.70).
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        // Gary routes same-asset USD to Steve (no fee).
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(700),
                None,
            )
            .get()?;

        // Alice stays in AUD; Gary takes the USD liability to Steve.
        assert_eq!(exp(&chain, gary, alice, aud), 1_000);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 700);

        Ok(())
    }

    /// Multi-hop currency path:
    ///   Zac → Mitchell → John  (AUD)
    ///   John → Mike → Brandon  (USD, FX at John→Mike)
    ///
    /// Atomic path_pay:
    ///   [(mitchell, AUD), (john, AUD), (mike, USD), (brandon, USD)]
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_zac_mitchell_john_aud_then_usd_mike_brandon(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let zac = account!("zac");
        let mitchell = account!("mitchell");
        let john = account!("john");
        let mike = account!("mike");
        let brandon = account!("brandon");
        for a in [zac, mitchell, john, mike, brandon] {
            chain.new_account(a).unwrap();
        }

        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let limit = Quantity::new(1_000_000);
        let amount_aud = Quantity::new(10_000);

        // --- Credit lines (creditor extends to debtor) ---
        // Mitchell ← Zac (AUD)
        Wrapper::push_from(&chain, mitchell)
            .st_crd_lne(zac, aud, limit, false)
            .get()?;
        // John ← Mitchell (AUD)
        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, limit, false)
            .get()?;
        // Mike ← John (USD) — capacity for AUD→USD hop
        Wrapper::push_from(&chain, mike)
            .st_crd_lne(john, usd, limit, false)
            .get()?;
        // Brandon ← Mike (USD)
        Wrapper::push_from(&chain, brandon)
            .st_crd_lne(mike, usd, limit, false)
            .get()?;

        // --- Routing (same-asset fees) ---
        // Mitchell → John, AUD, 5% hop fee
        Wrapper::push_from(&chain, mitchell)
            .set_forward(None, aud, Quantity::new(0), PPM_SCALE * 5 / 100, None, true)
            .get()?;
        // John → Mike, USD (after convert), no fee
        Wrapper::push_from(&chain, john)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        // Mike → Brandon, USD, 1% hop fee
        Wrapper::push_from(&chain, mike)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 1 / 100, None, true)
            .get()?;
        // John (AUD creditor / middle man into USD) posts AUD→USD at 0.65
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 65 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        // 10_000 AUD:
        //   Zac owes Mitchell 10_000 AUD
        //   Mitchell owes John  9_500 AUD  (5% hop fee; not rebooked)
        //   John owes Mike      6_175 USD  (John's 0.65 FX)
        //   Mike owes Brandon   6_113 USD  (1% hop fee)
        let min_brandon = Quantity::new(6_113);

        Wrapper::push_from(&chain, zac)
            .path_pay(
                seal(
                    &chain,
                    zac,
                    vec![
                        hop(mitchell, aud),
                        hop(john, aud),
                        hop(mike, usd),
                        hop(brandon, usd),
                    ],
                    amount_aud,
                ),
                amount_aud,
                min_brandon,
                None,
            )
            .get()?;

        // AUD book
        assert_eq!(
            exp(&chain, mitchell, zac, aud),
            10_000,
            "Zac owes Mitchell 10000 AUD"
        );
        // John prices AUD→USD but does not rebook Mitchell's AUD claim.
        assert_eq!(
            exp(&chain, john, mitchell, aud),
            9_500,
            "Mitchell still owes John 9500 AUD"
        );
        assert_eq!(
            exp(&chain, john, mitchell, usd),
            0,
            "path_pay does not rebook into USD"
        );
        // USD path
        assert_eq!(
            exp(&chain, mike, john, usd),
            6_175,
            "John owes Mike 6175 USD"
        );
        assert_eq!(
            exp(&chain, brandon, mike, usd),
            6_113,
            "Mike owes Brandon 6113 USD after 1% fee"
        );

        assert_eq!(exp(&chain, mike, john, aud), 0);
        assert_eq!(exp(&chain, brandon, mike, aud), 0);

        Ok(())
    }

    /// Cafe cash flow:
    /// John prepays $100 cash; the cafe books a deposit (cafe owes John).
    /// Friends pay the cafe through John instead of cards. John posts a
    /// 1% path-forward toward the cafe. Cafe invoices Mitchell $5; he
    /// path-pays through John and must send more than $5 so $5 arrives.
    /// John is leaving, so he sells $90 of cafe claim to Pippa
    /// at a 5/90 haircut: she takes the $90 claim and owes him $85.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_cafe(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let mitchell = account!("mitchell");
        let john = account!("john");
        let cafe = account!("cafe");
        let pippa = account!("pippa");
        for a in [mitchell, john, cafe, pippa] {
            chain.new_account(a).unwrap();
        }

        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        Wrapper::push_from(&chain, cafe)
            .deposit(john, aud, 100_0000.into(), None)
            .get()?;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, 10_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(Some(cafe), aud, 0.into(), PPM_SCALE / 100, None, false)
            .get()?;

        let id = Wrapper::push_from(&chain, cafe)
            .st_req(
                RequestKind::Invoice(()),
                Some(mitchell),
                aud,
                5_0000.into(),
                "coffee".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        // 1% hop fee: 50506 * 99/100 floors to 50000.
        Wrapper::push_from(&chain, mitchell)
            .path_pay(
                seal(
                    &chain,
                    mitchell,
                    vec![hop(john, aud), hop(cafe, aud)],
                    5_0506.into(),
                ),
                5_0506.into(),
                5_0000.into(),
                Some(InvoiceId::Id(id)),
            )
            .get()?;

        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, john, cafe, aud), 95_0000);
        assert_eq!(exp(&chain, john, mitchell, aud), 5_0506);
        assert_eq!(exp(&chain, mitchell, cafe, aud), 0);

        // $90 face at a 5/90 haircut → Pippa owes John $85. In ppm the haircut
        // is 55,555, so the cost is 85.000005, and a buyer's cost rounds up.
        // buy_claim draws that cost on John's line to Pippa.
        Wrapper::push_from(&chain, john)
            .st_crd_lne(pippa, aud, 85_0001.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_claim(
                Some(cafe),
                aud,
                ClaimSide::Sell(()),
                Quantity::new(0),
                -((PPM_SCALE as i32) * 5 / 90),
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, cafe)
            .st_crd_lne(pippa, aud, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, pippa)
            .st_crd_lne(cafe, aud, 90_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, pippa)
            .buy_claim(john, cafe, aud, 90_0000.into(), Quantity::new(u64::MAX))
            .get()?;

        assert_eq!(exp(&chain, john, cafe, aud), 5_0000);
        assert_eq!(exp(&chain, pippa, cafe, aud), 90_0000);
        assert_eq!(exp(&chain, john, pippa, aud), 85_0001);
        assert_eq!(exp(&chain, john, mitchell, aud), 5_0506);

        Ok(())
    }

    /// Same multi-hop graph, but min_return too high after FX + fee → full revert.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_currency_hop_min_return_reverts(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let zac = account!("zac");
        let mitchell = account!("mitchell");
        let john = account!("john");
        let mike = account!("mike");
        let brandon = account!("brandon");
        for a in [zac, mitchell, john, mike, brandon] {
            chain.new_account(a).unwrap();
        }

        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let limit = Quantity::new(1_000_000);

        Wrapper::push_from(&chain, mitchell)
            .st_crd_lne(zac, aud, limit, false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, limit, false)
            .get()?;
        Wrapper::push_from(&chain, mike)
            .st_crd_lne(john, usd, limit, false)
            .get()?;
        Wrapper::push_from(&chain, brandon)
            .st_crd_lne(mike, usd, limit, false)
            .get()?;

        Wrapper::push_from(&chain, mitchell)
            .set_forward(None, aud, Quantity::new(0), PPM_SCALE * 5 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, mike)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 1 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 65 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        // Actual final = 6113; demand 7000 → fail; no legs stick.
        let result = Wrapper::push_from(&chain, zac)
            .path_pay(
                seal(
                    &chain,
                    zac,
                    vec![
                        hop(mitchell, aud),
                        hop(john, aud),
                        hop(mike, usd),
                        hop(brandon, usd),
                    ],
                    Quantity::new(10_000),
                ),
                Quantity::new(10_000),
                Quantity::new(7_000),
                None,
            )
            .get();
        assert!(result.is_err());

        assert_eq!(exp(&chain, mitchell, zac, aud), 0);
        assert_eq!(exp(&chain, john, mitchell, aud), 0);
        assert_eq!(exp(&chain, mike, john, usd), 0);
        assert_eq!(exp(&chain, brandon, mike, usd), 0);

        Ok(())
    }

    /// From-asset `remaining` caps path FX. A hop larger than what is left
    /// is rejected whole. Posting again replaces what is left.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_offer_remaining_caps_path(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;

        let zero = Wrapper::push_from(&chain, gary).st_fx_ofr(
            aud,
            usd,
            FxSide::Buy(()),
            Quantity::new(0),
            RATE_SCALE * 50 / 100,
            Quantity::new(0),
            None,
            false,
        );
        let err = zero
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer remaining must be positive"),
            "zero remaining: {err}"
        );
        assert!(FxOffer::get(gary, aud, usd, true).is_none());

        // 1000 AUD at 0.70 needs 1000 of budget. 500 delivers 350 USD.
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(500),
                None,
                false,
            )
            .get()?;

        let too_big = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(700),
            None,
        );
        let err = too_big
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "path over remaining: {err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        assert_eq!(
            FxOffer::get_assert(gary, aud, usd, true).remaining.value,
            500
        );

        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(700),
                "x".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let inv = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(&chain, alice, vec![hop(gary, aud), hop(steve, usd)], id),
            Quantity::new(2_000),
            InvoiceId::Id(id),
        );
        let err = inv
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "invoice over remaining: {err}"
        );
        assert_eq!(PayRequest::get_assert(id).remaining.value, 700);
        assert_eq!(exp(&chain, steve, gary, usd), 0);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(500),
                ),
                Quantity::new(500),
                Quantity::new(350),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 500);
        assert_eq!(exp(&chain, steve, gary, usd), 350);
        assert!(FxOffer::get(gary, aud, usd, true).is_none());
        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1)
                ),
                Quantity::new(1),
                Quantity::new(0),
                None
            )
            .get()
            .is_err());
        assert_eq!(exp(&chain, gary, alice, aud), 500);
        assert_eq!(exp(&chain, steve, gary, usd), 350);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_rm_fx_ofr_removes_offer(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let gary = account!("gary");
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        assert!(FxOffer::get(gary, aud, usd, true).is_some());

        Wrapper::push_from(&chain, gary)
            .rm_fx_ofr(aud, usd, FxSide::Buy(()))
            .get()?;
        assert!(FxOffer::get(gary, aud, usd, true).is_none());
        assert!(Wrapper::push_from(&chain, gary)
            .rm_fx_ofr(aud, usd, FxSide::Buy(()))
            .get()
            .is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_requires_routing(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        chain.new_account(steve).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(1_000), false)
            .get()?;

        let result = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(0),
                None,
            )
            .get();
        assert!(result.is_err());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_min_return(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        chain.new_account(steve).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(50), 0, None, true)
            .get()?;

        let result = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(80),
                None,
            )
            .get();
        assert!(result.is_err());

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(50),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 50);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_deposit_auto_nets_full(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let amount = Quantity::new(100);

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], amount),
                amount,
                amount,
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, amount, None)
            .get()?;

        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(exp(&chain, alice, bob, usd), 0);

        Ok(())
    }

    /// path_pay / Connection::draw auto-nets mutual claims on the pair.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_auto_nets_reverse_draw(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // Mutual revolving lines.
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;

        // Alice draws 100 on Bob → Bob is creditor, Alice debtor.
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        assert_eq!(exp(&chain, alice, bob, usd), 0);

        // Bob draws 100 on Alice → reverse claim auto-nets to zero.
        Wrapper::push_from(&chain, bob)
            .path_pay(
                seal(&chain, bob, vec![hop(alice, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(exp(&chain, alice, bob, usd), 0);

        // Partial reverse: Alice draws 100, Bob draws 40 → Alice still owes 60.
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .path_pay(
                seal(&chain, bob, vec![hop(alice, usd)], Quantity::new(40)),
                Quantity::new(40),
                Quantity::new(40),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 60);
        assert_eq!(exp(&chain, alice, bob, usd), 0);

        Ok(())
    }

    /// Alice holds Bob debt, sells to Peter under Peter's buy-claim offer.
    /// Peter takes Bob face; Alice gets face after fees as claim on Peter.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_discount(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(peter).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // Alice holds Bob debt via deposit (Bob books liability to Alice...
        // deposit: sender=receiver owes depositor. Alice deposit depositor=bob → Alice owes Bob.
        // We need Bob owes Alice: Bob deposit depositor=alice.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(10_000), None)
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 10_000);

        // Peter willing to be owed by Bob up to 10k.
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        // Global buy-claim: 5% take fee (no forward offer needed).
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                (PPM_SCALE * 5 / 100) as i32,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;

        // Alice signs the 5% haircut she was shown. A later worse spread fails.
        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(10_000), Quantity::new(9_500))
            .get()?;

        // Bob now owes Peter full face; Alice holds 9500 on Peter.
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, peter, bob, usd), 10_000);
        assert_eq!(exp(&chain, alice, peter, usd), 9_500);

        Ok(())
    }

    /// Same as buy-claim, but Peter posts a 5% premium: Alice gets 10500 on Peter.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_premium(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(peter).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(10_000), None)
            .get()?;

        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                -(PPM_SCALE as i32) * 5 / 100,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;

        // Alice signs the 5% premium she was shown.
        Wrapper::push_from(&chain, alice)
            .sell_claim(
                peter,
                bob,
                usd,
                Quantity::new(10_000),
                Quantity::new(10_500),
            )
            .get()?;

        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, peter, bob, usd), 10_000);
        assert_eq!(exp(&chain, alice, peter, usd), 10_500);

        Ok(())
    }

    /// Alice signs the 5% haircut she was shown. Peter replaces it with 20%.
    /// The take must not land: she would receive 8_000 for the same face.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_min_proceeds_rejects_worse_spread(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(10_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                (PPM_SCALE * 20 / 100) as i32,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;

        let taken = Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(10_000), Quantity::new(9_500))
            .get();
        assert!(
            taken.is_err(),
            "worse haircut cleared a signed 9_500 floor, got {taken:?}"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 10_000);
        assert_eq!(exp(&chain, peter, bob, usd), 0);
        assert_eq!(exp(&chain, alice, peter, usd), 0);
        Ok(())
    }

    /// Alice sells Peter her 100 claim on Bob at a 5% premium: a cost of 105.
    /// Alice's line to Peter has room for it, so only Peter's signed cap can
    /// stop the take.
    fn premium_claim_sale(
        chain: &psibase::Chain,
    ) -> (AccountNumber, AccountNumber, AccountNumber, u16) {
        Wrapper::push(chain).init().get().unwrap();
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let line = |creditor: AccountNumber, debtor: AccountNumber, limit: u64| {
            Wrapper::push_from(chain, creditor)
                .st_crd_lne(debtor, usd, Quantity::new(limit), false)
                .get()
                .unwrap();
        };
        Wrapper::push_from(chain, bob)
            .deposit(alice, usd, Quantity::new(100), None)
            .get()
            .unwrap();
        line(peter, bob, 100);
        line(bob, peter, 0);
        line(alice, peter, 1_000);
        // Positive on a sell post is the seller's profit.
        Wrapper::push_from(chain, alice)
            .set_claim(
                None,
                usd,
                ClaimSide::Sell(()),
                Quantity::new(0),
                (PPM_SCALE * 5 / 100) as i32,
                Quantity::new(u64::MAX),
                None,
            )
            .get()
            .unwrap();
        (alice, bob, peter, usd)
    }

    /// Pippa signs John's 0% ask. He replaces it with a 5% premium. The take
    /// must not land: she would owe 105 for the same 100 face.
    #[psibase::test_case(packages("Tally"))]
    fn test_buy_claim_max_cost_rejects_worse_premium(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob, peter, usd) = premium_claim_sale(&chain);
        let taken = Wrapper::push_from(&chain, peter)
            .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(104))
            .get()
            .expect_err("a cost of 105 clears a signed 104 cap");
        assert!(
            taken.to_string().contains("claim cost above max_cost"),
            "{taken}"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 100);
        assert_eq!(exp(&chain, peter, bob, usd), 0);
        assert_eq!(exp(&chain, alice, peter, usd), 0);

        Wrapper::push_from(&chain, peter)
            .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(105))
            .get()?;
        assert_eq!(exp(&chain, peter, bob, usd), 100);
        assert_eq!(exp(&chain, alice, peter, usd), 105);
        Ok(())
    }

    /// A zero cap would let the seller's replaced offer book any cost on the
    /// buyer, so it is refused rather than read as no cap.
    #[psibase::test_case(packages("Tally"))]
    fn test_buy_claim_refuses_a_zero_max_cost(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (alice, bob, peter, usd) = premium_claim_sale(&chain);
        let refused = Wrapper::push_from(&chain, peter)
            .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(0))
            .get()
            .expect_err("zero leaves the cost uncapped");
        assert!(
            refused.to_string().contains("max_cost must cap the cost"),
            "{refused}"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 100);
        assert_eq!(exp(&chain, alice, peter, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_specific_buy_claim_does_not_block_global_forward(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        // Specific buy-claim must not affect path forward.
        Wrapper::push_from(&chain, gary)
            .set_claim(
                Some(steve),
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 2 / 100, None, true)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(500),
                ),
                Quantity::new(500),
                Quantity::new(490),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 490);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_expired_specific_falls_back_to_global(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(
                Some(steve),
                usd,
                Quantity::new(0),
                0,
                Some(TimePointSec::from_ticks(1)),
                true,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(10), 0, None, true)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(90),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 90);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_deplete_on_debit_keeps_limit_cap(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        let line = Pair::line(bob, alice, usd).unwrap();
        assert_eq!(line.limit.value, 100);
        assert_eq!(line.remaining.value, 100);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(60)),
                Quantity::new(60),
                Quantity::new(60),
                None,
            )
            .get()?;
        let line = Pair::line(bob, alice, usd).unwrap();
        assert_eq!(line.limit.value, 100);
        assert_eq!(line.remaining.value, 40);
        assert_eq!(exp(&chain, bob, alice, usd), 60);
        assert!(exp(&chain, bob, alice, usd) <= line.limit.value);

        // Remaining is 40, not 40-after-shrunk-cap.
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(40)),
                Quantity::new(40),
                Quantity::new(40),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 0);

        // Repay does not restore remaining.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(100), None)
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        let over = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(1)),
                Quantity::new(1),
                Quantity::new(1),
                None,
            )
            .get();
        assert!(over.is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_consumes_depleting_remaining(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(50), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(50), Quantity::new(0))
            .get()?;
        let line = Pair::line(peter, bob, usd).unwrap();
        assert_eq!(line.limit.value, 100);
        assert_eq!(line.remaining.value, 50);
        assert_eq!(exp(&chain, peter, bob, usd), 50);
        Ok(())
    }

    /// Claim transfer spends remaining only on `new_draw`,
    /// same as `path_pay` (`new_draw = amount − reverse`).
    ///
    /// Auto-net means a pair is only ever live in one direction, so the
    /// line cap is `capacity` (reverse + headroom). Remaining is the bug if
    /// we `consume_remaining(amount)` for the full face: a standing buy offer
    /// plus a depleting line can be griefed — the seller hits the bid,
    /// the books net to zero against the buyer's existing debt to the
    /// debtor, and remaining still shrinks.
    ///
    /// Books before the take:
    /// - Alice holds 50 on Bob (the claim being sold)
    /// - Peter owes Bob 50 (the reverse claim)
    /// - Peter's depleting line to Bob is 100, remaining still 100
    ///
    /// After a take of 50: pair nets to 0, remaining still 100.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_remaining_only_new_draw(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // Alice holds 50 on Bob.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(50), None)
            .get()?;
        // Peter owes Bob 50. Same pair, other way: the reverse claim.
        Wrapper::push_from(&chain, peter)
            .deposit(bob, usd, Quantity::new(50), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        // Debtor must know the buyer. Live claims already exist both ways;
        // a 0-limit line is the same consent `path_pay` would use.
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;

        assert_eq!(exp(&chain, alice, bob, usd), 50);
        assert_eq!(exp(&chain, bob, peter, usd), 50);
        assert_eq!(Pair::line(peter, bob, usd).unwrap().remaining.value, 100);

        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(50), Quantity::new(0))
            .get()?;

        // Wash: Peter's new claim on Bob nets against the 50 he owed.
        assert_eq!(exp(&chain, peter, bob, usd), 0);
        assert_eq!(exp(&chain, bob, peter, usd), 0);
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        // Alice is paid in a claim on Peter (0% spread).
        assert_eq!(exp(&chain, alice, peter, usd), 50);

        let line = Pair::line(peter, bob, usd).unwrap();
        assert_eq!(
            line.remaining.value, 100,
            "face 50 fully unwound the reverse claim, so new_draw is 0 \
             and remaining must stay 100"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_requires_debtor_line_to_buyer(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;

        assert!(Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(1_000), Quantity::new(0))
            .get()
            .is_err());

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(1_000), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, peter, bob, usd), 1_000);
        Ok(())
    }

    /// Global buy is the rate. New exposure needs the buyer's line to the
    /// debtor and is capped by that line. Steve cannot dump $2,000 of
    /// Carol onto Peter when Peter's empty line to her is $500.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_requires_buyer_line_and_caps_size(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let peter = account!("peter");
        let steve = account!("steve");
        let carol = account!("carol");
        for a in [peter, steve, carol] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, carol)
            .deposit(steve, usd, Quantity::new(2_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;

        assert!(
            Wrapper::push_from(&chain, steve)
                .sell_claim(peter, carol, usd, Quantity::new(500), Quantity::new(0))
                .get()
                .is_err(),
            "global buy without a buyer line must not take new exposure"
        );

        Wrapper::push_from(&chain, peter)
            .st_crd_lne(carol, usd, Quantity::new(500), false)
            .get()?;
        assert!(
            Wrapper::push_from(&chain, steve)
                .sell_claim(peter, carol, usd, Quantity::new(2_000), Quantity::new(0))
                .get()
                .is_err(),
            "cannot dump more than the buyer's empty line"
        );
        Wrapper::push_from(&chain, steve)
            .sell_claim(peter, carol, usd, Quantity::new(500), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, peter, carol, usd), 500);
        assert_eq!(exp(&chain, steve, carol, usd), 1_500);
        assert_eq!(exp(&chain, steve, peter, usd), 500);
        Ok(())
    }

    /// Unwind-only take: Peter already owes Carol 500. Steve's 500 claim
    /// nets that away. No new exposure, so no buyer line required.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_unwind_needs_no_buyer_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let peter = account!("peter");
        let steve = account!("steve");
        let carol = account!("carol");
        for a in [peter, steve, carol] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, carol)
            .deposit(steve, usd, Quantity::new(500), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .deposit(carol, usd, Quantity::new(500), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, steve)
            .sell_claim(peter, carol, usd, Quantity::new(500), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, peter, carol, usd), 0);
        assert_eq!(exp(&chain, carol, peter, usd), 0);
        assert_eq!(exp(&chain, steve, carol, usd), 0);
        assert_eq!(exp(&chain, steve, peter, usd), 500);
        Ok(())
    }

    /// Mallory cannot become a claim-buyer on Bob by owing Bob dust.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_dust_deposit_does_not_know_buyer(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let mallory = account!("mallory");
        for a in [alice, bob, mallory] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .deposit(bob, usd, Quantity::new(1), None)
            .get()?;

        assert!(
            Wrapper::push_from(&chain, alice)
                .sell_claim(mallory, bob, usd, Quantity::new(1_000), Quantity::new(0))
                .get()
                .is_err(),
            "dust deposit must not make bob know mallory as buyer"
        );
        Ok(())
    }

    /// A sell offer's fixed fee is the seller's charge, on top of face. It must
    /// not come off the price, or a buyer who splits a purchase into small
    /// takes buys the claim for almost nothing.
    #[psibase::test_case(packages("Tally"))]
    fn test_sell_offer_fixed_fee_is_charged_not_discounted(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Bob owes Alice 10,000. Alice sells it with a 100 fixed fee.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(10_000), None)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_claim(
                None,
                usd,
                ClaimSide::Sell(()),
                Quantity::new(100),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        // Peter lines Bob to hold his debt, Bob knows Peter, and Alice takes
        // Peter's IOU as payment.
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(peter, usd, Quantity::new(100_000), false)
            .get()?;

        // Ten takes of 101 each: 1,010 of Bob's debt.
        for _ in 0..10 {
            Wrapper::push_from(&chain, peter)
                .buy_claim(alice, bob, usd, Quantity::new(101), Quantity::new(u64::MAX))
                .get()?;
        }
        let bought = exp(&chain, peter, bob, usd);
        let paid = exp(&chain, alice, peter, usd);
        assert_eq!(bought, 1_010);
        assert_eq!(
            paid,
            bought + 10 * 100,
            "Peter bought {bought} of face and owes Alice only {paid}"
        );
        Ok(())
    }

    /// A full-size deposit makes the claim transfer a pure unwind, which
    /// skips the buyer-line check. The proceeds still need Alice's line.
    #[psibase::test_case(packages("Tally"))]
    fn test_buy_claim_full_deposit_needs_seller_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let mallory = account!("mallory");
        for a in [alice, bob, mallory] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(100), None)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_claim(
                None,
                usd,
                ClaimSide::Sell(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .deposit(bob, usd, Quantity::new(100), None)
            .get()?;

        assert!(
            Wrapper::push_from(&chain, mallory)
                .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(u64::MAX))
                .get()
                .is_err(),
            "full unwind must not pay Alice with Mallory's unbacked IOU"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 100);
        assert_eq!(exp(&chain, bob, mallory, usd), 100);
        assert_eq!(exp(&chain, alice, mallory, usd), 0);

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(mallory, usd, Quantity::new(100), false)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(u64::MAX))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, mallory, bob, usd), 0);
        assert_eq!(exp(&chain, bob, mallory, usd), 0);
        assert_eq!(exp(&chain, alice, mallory, usd), 100);
        Ok(())
    }

    /// The cost is capped by Alice's line to Peter, and what Peter already
    /// owes her counts against it. The debtor side is satisfied throughout,
    /// so only the seller's line can reject.
    #[psibase::test_case(packages("Tally"))]
    fn test_buy_claim_cost_capped_by_seller_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(100), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(100), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_claim(
                None,
                usd,
                ClaimSide::Sell(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(peter, usd, Quantity::new(99), false)
            .get()?;

        assert!(
            Wrapper::push_from(&chain, peter)
                .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(u64::MAX))
                .get()
                .is_err(),
            "a cost of 100 must not clear Alice's 99 line to Peter"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 100);
        assert_eq!(exp(&chain, peter, bob, usd), 0);
        assert_eq!(exp(&chain, alice, peter, usd), 0);

        Wrapper::push_from(&chain, peter)
            .buy_claim(alice, bob, usd, Quantity::new(99), Quantity::new(u64::MAX))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 1);
        assert_eq!(exp(&chain, peter, bob, usd), 99);
        assert_eq!(exp(&chain, alice, peter, usd), 99);

        assert!(
            Wrapper::push_from(&chain, peter)
                .buy_claim(alice, bob, usd, Quantity::new(1), Quantity::new(u64::MAX))
                .get()
                .is_err(),
            "Alice's line to Peter is full"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 1);
        assert_eq!(exp(&chain, alice, peter, usd), 99);
        Ok(())
    }

    /// Alice already owes Peter 100. A cost that only unwinds that debt
    /// needs no line from her. Anything past it does.
    #[psibase::test_case(packages("Tally"))]
    fn test_buy_claim_unwind_needs_no_seller_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(150), None)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .deposit(peter, usd, Quantity::new(100), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(150), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_claim(
                None,
                usd,
                ClaimSide::Sell(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;

        assert!(
            Wrapper::push_from(&chain, peter)
                .buy_claim(alice, bob, usd, Quantity::new(150), Quantity::new(u64::MAX))
                .get()
                .is_err(),
            "only 100 of the cost unwinds; the other 50 needs Alice's line"
        );
        assert_eq!(exp(&chain, alice, bob, usd), 150);
        assert_eq!(exp(&chain, peter, bob, usd), 0);
        assert_eq!(exp(&chain, peter, alice, usd), 100);

        Wrapper::push_from(&chain, peter)
            .buy_claim(alice, bob, usd, Quantity::new(100), Quantity::new(u64::MAX))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 50);
        assert_eq!(exp(&chain, peter, bob, usd), 100);
        assert_eq!(exp(&chain, peter, alice, usd), 0);
        assert_eq!(exp(&chain, alice, peter, usd), 0);
        Ok(())
    }

    /// Closed global forward: Gary must have lined Steve before Steve can be
    /// introduced as Gary's creditor.
    #[psibase::test_case(packages("Tally"))]
    fn test_closed_forward_requires_line_to_next_hop(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, false)
            .get()?;

        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100)
                ),
                Quantity::new(100),
                Quantity::new(100),
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(steve, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 100);
        Ok(())
    }

    /// The request, pay-auth and book-auth listings read two indexes each, one
    /// per side. Every row an account is on appears once, in key order, and
    /// nothing between two other accounts leaks.
    #[psibase::test_case(packages("Tally"))]
    fn test_listings_cover_both_sides_once_in_order(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        for a in [alice, bob, carol] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let ids = |reply: &serde_json::Value, pointer: &str| -> Vec<u64> {
            assert_eq!(gql_error(reply), "(no error)", "{reply}");
            reply
                .pointer(pointer)
                .and_then(|v| v.as_array())
                .unwrap_or_else(|| panic!("no {pointer}: {reply}"))
                .iter()
                .map(|row| row["id"].as_u64().unwrap())
                .collect()
        };

        // Requests: alice posts to bob and to anyone, bob posts to alice, carol
        // posts to bob.
        let post = |poster: AccountNumber, to: Option<AccountNumber>| -> u64 {
            u64::from(
                Wrapper::push_from(&chain, poster)
                    .st_req(
                        RequestKind::Invoice(()),
                        to,
                        usd,
                        Quantity::new(100),
                        "m".into(),
                        None,
                        None,
                        None,
                        None,
                    )
                    .get()
                    .unwrap(),
            )
        };
        let a_to_bob = post(alice, Some(bob));
        let bob_to_a = post(bob, Some(alice));
        let carol_to_bob = post(carol, Some(bob));
        let a_open = post(alice, None);
        let requests = |who: AccountNumber, account: &str, extra: &str| {
            tally_gql_as(
                &chain,
                who,
                &format!(r#"{{ requests(account: "{account}"{extra}) {{ id }} }}"#),
            )
            .unwrap()
        };
        assert_eq!(
            ids(&requests(alice, "alice", ""), "/data/requests"),
            vec![a_to_bob, bob_to_a, a_open]
        );
        assert_eq!(
            ids(&requests(bob, "bob", ""), "/data/requests"),
            vec![a_to_bob, bob_to_a, carol_to_bob]
        );
        assert_eq!(
            ids(
                &requests(alice, "alice", ", asCounterparty: false"),
                "/data/requests"
            ),
            vec![a_to_bob, a_open]
        );
        assert_eq!(
            ids(
                &requests(alice, "alice", ", asPoster: false"),
                "/data/requests"
            ),
            vec![bob_to_a]
        );
        // Between alice and bob only. Carol's request to bob is not alice's.
        assert_eq!(
            ids(&requests(alice, "bob", ""), "/data/requests"),
            vec![a_to_bob, bob_to_a]
        );

        // Repeating payments: alice pays bob, bob pays alice, carol pays bob.
        let start = chain_seconds(&chain);
        let a_pays = u64::from(schedule(&chain, alice, bob, usd, 100, 1_000, 100, start, 0));
        let b_pays = u64::from(schedule(&chain, bob, alice, usd, 100, 1_000, 100, start, 0));
        let c_pays = u64::from(schedule(&chain, carol, bob, usd, 100, 1_000, 100, start, 0));
        let pay_auths = |who: AccountNumber, account: &str| {
            tally_gql_as(
                &chain,
                who,
                &format!(r#"{{ payAuths(account: "{account}") {{ id }} }}"#),
            )
            .unwrap()
        };
        assert_eq!(
            ids(&pay_auths(alice, "alice"), "/data/payAuths"),
            vec![a_pays, b_pays]
        );
        assert_eq!(
            ids(&pay_auths(bob, "bob"), "/data/payAuths"),
            vec![a_pays, b_pays, c_pays]
        );
        assert_eq!(
            ids(&pay_auths(alice, "bob"), "/data/payAuths"),
            vec![a_pays, b_pays]
        );
        assert_eq!(
            ids(&pay_auths(bob, "carol"), "/data/payAuths"),
            vec![c_pays]
        );

        // Book-auths: each one is a debtor's grant to a creditor.
        for (debtor, creditor, asset) in [
            (alice, bob, usd),
            (alice, bob, aud),
            (bob, alice, usd),
            (carol, bob, usd),
        ] {
            Wrapper::push_from(&chain, debtor)
                .st_bk_ath(creditor, asset, Quantity::new(1_000), None)
                .get()?;
        }
        let grants =
            |who: AccountNumber, account: &str, extra: &str| -> Vec<(String, String, u64)> {
                let reply = tally_gql_as(
                &chain,
                who,
                &format!(
                    r#"{{ bookAuths(account: "{account}"{extra}) {{ debtor creditor assetId }} }}"#
                ),
            )
            .unwrap();
                assert_eq!(gql_error(&reply), "(no error)", "{reply}");
                reply
                    .pointer("/data/bookAuths")
                    .and_then(|v| v.as_array())
                    .unwrap()
                    .iter()
                    .map(|r| {
                        (
                            r["debtor"].as_str().unwrap().to_string(),
                            r["creditor"].as_str().unwrap().to_string(),
                            r["assetId"].as_u64().unwrap(),
                        )
                    })
                    .collect()
            };
        let row = |d: &str, c: &str, asset: u16| (d.to_string(), c.to_string(), u64::from(asset));
        let (low, high) = if usd < aud { (usd, aud) } else { (aud, usd) };
        let mut alice_to_bob = vec![row("alice", "bob", low), row("alice", "bob", high)];
        alice_to_bob.sort();
        let mut everything = alice_to_bob.clone();
        everything.push(row("bob", "alice", usd));
        everything.sort();
        assert_eq!(grants(alice, "alice", ""), everything);
        assert_eq!(grants(alice, "alice", ", asCreditor: false"), alice_to_bob);
        assert_eq!(
            grants(alice, "alice", ", asDebtor: false"),
            vec![row("bob", "alice", usd)]
        );
        // Carol's grant to bob is bob's to see, and not alice's.
        assert_eq!(grants(bob, "carol", ""), vec![row("carol", "bob", usd)]);
        assert!(!grants(alice, "bob", "")
            .iter()
            .any(|(debtor, _, _)| debtor == "carol"));
        Ok(())
    }

    /// Disowning a debt shrinks the creditor's line by the same amount, so a
    /// revolving line cannot be drawn, disowned and drawn again.
    #[psibase::test_case(packages("Tally"))]
    fn test_disown_shrinks_the_line_so_it_cannot_refill(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        for a in [alice, bob, carol] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(bob, usd, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        let pay = |chain: &psibase::Chain, amount: u64| {
            let route = seal(
                chain,
                alice,
                vec![hop(bob, usd), hop(carol, usd)],
                Quantity::new(amount),
            );
            pay_error(chain, alice, route, amount, amount)
        };

        assert_eq!(pay(&chain, 600), "(no error: path_pay succeeded)");
        Wrapper::push_from(&chain, alice)
            .disown(bob, usd, Quantity::new(600), "".into())
            .get()?;
        let line = Pair::line(bob, alice, usd).expect("the line stays");
        assert_eq!(
            line.limit.value, 400,
            "the line shrank by what was disowned"
        );

        // What is left is what Bob still lends: 400, not 1000 again.
        assert!(pay(&chain, 401).contains("capacity"));
        assert_eq!(pay(&chain, 400), "(no error: path_pay succeeded)");
        assert_eq!(exp(&chain, carol, bob, usd), 1_000);

        // Disowning past the limit leaves a 0 line, which still knows her.
        Wrapper::push_from(&chain, alice)
            .disown(bob, usd, Quantity::new(400), "".into())
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().limit.value, 0);
        Ok(())
    }

    /// A depleting line keeps its spent budget, and the clamp to the new
    /// limit does not hand any back.
    #[psibase::test_case(packages("Tally"))]
    fn test_disown_clamps_a_depleting_budget(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(1_000), true)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(1), "".into())
            .get()
            .ok();
        Wrapper::push_from(&chain, alice)
            .deposit(bob, usd, Quantity::new(300), None)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .disown(bob, usd, Quantity::new(300), "".into())
            .get()?;
        let line = Pair::line(bob, alice, usd).unwrap();
        assert_eq!(line.limit.value, 700);
        assert!(line.remaining.value <= line.limit.value);
        Ok(())
    }

    /// A stranger cannot make a closed forward know them by getting the
    /// poster to owe them: here by selling dust into the poster's token pool.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_debt_from_a_standing_offer_does_not_make_the_next_hop_known(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let sender = account!("sender");
        let mallory = account!("mallory");
        for a in [john, sender, mallory] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 30_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        Wrapper::push_from(&chain, john)
            .st_crd_lne(sender, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .st_crd_lne(john, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(0), 0, None, false)
            .get()?;
        let pay = |chain: &psibase::Chain| {
            let route = seal(
                chain,
                sender,
                vec![hop(john, aud), hop(mallory, aud)],
                Quantity::new(100),
            );
            pay_error(chain, sender, route, 100, 100)
        };
        assert!(pay(&chain).contains("unknown counterparty"));

        give_tokens(&chain, john, mallory, gas, 10);
        credit_relay(&chain, mallory, gas, 10);
        Wrapper::push_from(&chain, mallory)
            .tok_relay_in(john, aud, gas, Quantity::new(10), Quantity::new(1))
            .get()?;
        assert!(exp(&chain, mallory, john, aud) > 0, "John owes her now");
        assert!(pay(&chain).contains("unknown counterparty"));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_bound_follows_live_debt(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        for side in [FxSide::Buy(()), FxSide::Sell(())] {
            Wrapper::push_from(&chain, gary)
                .st_fx_ofr(
                    aud,
                    usd,
                    side,
                    Quantity::new(0),
                    RATE_SCALE,
                    Quantity::new(100),
                    None,
                    false,
                )
                .get()?;
        }
        let rebook = |bound| {
            Wrapper::push_from(&chain, alice)
                .take_fx(
                    gary,
                    aud,
                    usd,
                    FxExecution::RebookOnly(()),
                    Quantity::new(100),
                    bound,
                )
                .get()
        };
        Wrapper::push_from(&chain, alice)
            .deposit(gary, aud, Quantity::new(100), None)
            .get()?;
        let err = rebook(FxBound::MinReceive(Quantity::new(100)))
            .expect_err("Alice owes Gary, so she must cap her debt");
        assert!(err.to_string().contains("FX bound not met"), "{err}");

        // Alice's 100 USD cap matches the quote, but Gary now owes her instead.
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(200), None)
            .get()?;
        let err = rebook(FxBound::MaxDebt(Quantity::new(100)))
            .expect_err("a stale debt cap cannot authorize a receipt");
        assert!(err.to_string().contains("FX bound not met"), "{err}");
        let err = rebook(FxBound::MinReceive(Quantity::new(101)))
            .expect_err("the receipt is only 100 USD");
        assert!(err.to_string().contains("FX bound not met"), "{err}");
        assert_eq!(exp(&chain, alice, gary, aud), 100);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        rebook(FxBound::MinReceive(Quantity::new(100)))?;
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 100);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_enforces_zero_and_positive_debt_caps(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Alice owes Gary 100 AUD. At 1:1 even a zero cap must reject the new debt.
        Wrapper::push_from(&chain, alice)
            .deposit(gary, aud, Quantity::new(100), None)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(1_000),
                None,
                false,
            )
            .get()?;

        let err = Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(0)),
            )
            .trace
            .error_text()
            .unwrap_or_default();
        assert!(err.contains("FX bound not met"), "{err}");
        assert_eq!(exp(&chain, gary, alice, aud), 100);

        // A cap below the price is refused, and one that covers it fills.
        let err = Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(99)),
            )
            .get()
            .expect_err("100 USD exceeds the debt cap of 99");
        assert!(err.to_string().contains("FX bound not met"), "{err}");
        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(100)),
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, usd), 100);
        Ok(())
    }

    /// John runs an AUD/USD pool and forwards only for people he knows. Isabelle
    /// swaps AUD for USD through it. John lined her in AUD, which is how she
    /// pays him. She lined John in USD, which is how he pays her. John has no
    /// USD line to her, and does not need one: his AUD line already says he
    /// knows her. The quote and the payment agree.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_line_in_any_asset_makes_the_next_hop_known(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(isabelle, aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, usd, Quantity::new(100_000), false)
            .get()?;
        for asset in [aud, usd] {
            Wrapper::push_from(&chain, john)
                .set_forward(None, asset, Quantity::new(0), 0, None, false)
                .get()?;
        }
        post_relay(&chain, john, usd, aud);
        ensure_route_key(&chain);
        assert!(Pair::line(john, isabelle, usd).is_none());

        let quote = quote_between(
            &chain,
            isabelle,
            isabelle,
            isabelle,
            (aud, usd),
            1_000,
            false,
        );
        Wrapper::push_from(&chain, isabelle)
            .path_pay(
                quote.route,
                Quantity::new(quote.amount_in),
                Quantity::new(quote.min_return),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, aud), quote.amount_in);
        assert_eq!(exp(&chain, isabelle, john, usd), quote.amount_out);
        Ok(())
    }

    /// A swap through a pool draws on the owner in the currency it pays out, so
    /// the owner needs a live global forward there. The currency paid in needs
    /// none. A pool pays out either way, so it needs both.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_pool_swap_needs_forwarding_in_the_currency_it_pays_out(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        for (creditor, debtor, asset) in [(john, isabelle, aud), (isabelle, john, usd)] {
            Wrapper::push_from(&chain, creditor)
                .st_crd_lne(debtor, asset, Quantity::new(100_000), false)
                .get()?;
        }
        post_relay(&chain, john, usd, aud);

        // Isabelle pays AUD and receives USD.
        let swap = |chain: &psibase::Chain| {
            let route = seal(
                chain,
                isabelle,
                vec![hop(john, aud), hop(isabelle, usd)],
                Quantity::new(1_000),
            );
            pay_error(chain, isabelle, route, 1_000, 1)
        };
        let err = swap(&chain);
        assert!(
            err.contains("ForwardOffer not found"),
            "no forwarding: {err}"
        );

        // Forwarding the currency paid in is not enough.
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(0), 0, None, false)
            .get()?;
        let err = swap(&chain);
        assert!(err.contains("ForwardOffer not found"), "AUD only: {err}");

        // The currency paid out is what the swap needs.
        Wrapper::push_from(&chain, john)
            .set_forward(None, usd, Quantity::new(0), 0, None, false)
            .get()?;
        assert_eq!(swap(&chain), "(no error: path_pay succeeded)");
        Ok(())
    }

    /// A debt is not a line. John owing Isabelle in AUD says nothing about USD,
    /// so with no line to her in any asset he does not know her, and a closed
    /// forward will not borrow USD from her.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_debt_in_another_asset_does_not_make_the_next_hop_known(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // John owes Isabelle AUD, which she can unwind to pay him, so the first
        // hop needs no line. John signs this himself.
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, aud, Quantity::new(5_000), None)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, usd, Quantity::new(100_000), false)
            .get()?;
        for asset in [aud, usd] {
            Wrapper::push_from(&chain, john)
                .set_forward(None, asset, Quantity::new(0), 0, None, false)
                .get()?;
        }
        post_relay(&chain, john, usd, aud);
        assert!(Pair::line(john, isabelle, aud).is_none());
        assert!(Pair::line(john, isabelle, usd).is_none());

        let route = seal(
            &chain,
            isabelle,
            vec![hop(john, aud), hop(isabelle, usd)],
            Quantity::new(1_000),
        );
        let err = pay_error(&chain, isabelle, route, 1_000, 1);
        assert!(err.contains("unknown counterparty"), "{err}");

        // One 0-limit line from John, in either asset, is the consent.
        Wrapper::push_from(&chain, john)
            .st_crd_lne(isabelle, aud, Quantity::new(0), false)
            .get()?;
        let route = seal(
            &chain,
            isabelle,
            vec![hop(john, aud), hop(isabelle, usd)],
            Quantity::new(1_000),
        );
        Wrapper::push_from(&chain, isabelle)
            .path_pay(route, Quantity::new(1_000), Quantity::new(1), None)
            .get()?;
        Ok(())
    }

    /// Mallory cannot open Alice's closed forward by owing her dust, then
    /// lining her so a path would new_draw.
    #[psibase::test_case(packages("Tally"))]
    fn test_closed_forward_dust_deposit_does_not_know_next_hop(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let mallory = account!("mallory");
        let sender = account!("sender");
        for a in [alice, mallory, sender] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(sender, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_forward(None, usd, Quantity::new(0), 0, None, false)
            .get()?;
        Wrapper::push_from(&chain, mallory)
            .deposit(alice, usd, Quantity::new(1), None)
            .get()?;

        assert!(
            Wrapper::push_from(&chain, sender)
                .path_pay(
                    seal(
                        &chain,
                        sender,
                        vec![hop(alice, usd), hop(mallory, usd)],
                        Quantity::new(100)
                    ),
                    Quantity::new(100),
                    Quantity::new(100),
                    None
                )
                .get()
                .is_err(),
            "dust + attacker line must not open a closed forward"
        );
        Ok(())
    }

    /// Prepaid reverse claim: cafe owes john, closed forward, hop only
    /// unwinds — no john→cafe line needed.
    #[psibase::test_case(packages("Tally"))]
    fn test_closed_forward_unwind_does_not_need_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let mitchell = account!("mitchell");
        let john = account!("john");
        let cafe = account!("cafe");
        for a in [mitchell, john, cafe] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, usd, Quantity::new(1_000_000), false)
            .get()?;
        Wrapper::push_from(&chain, cafe)
            .deposit(john, usd, Quantity::new(100_0000), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(Some(cafe), usd, Quantity::new(0), 0, None, false)
            .get()?;

        Wrapper::push_from(&chain, mitchell)
            .path_pay(
                seal(
                    &chain,
                    mitchell,
                    vec![hop(john, usd), hop(cafe, usd)],
                    Quantity::new(50_0000),
                ),
                Quantity::new(50_0000),
                Quantity::new(50_0000),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, john, cafe, usd), 50_0000);
        Ok(())
    }

    /// Specific path-forward can be posted before the next hop knows the
    /// poster; `path_pay` still fails until they line them.
    #[psibase::test_case(packages("Tally"))]
    fn test_specific_forward_may_be_posted_before_next_hop_knows(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(Some(steve), usd, Quantity::new(0), 0, None, true)
            .get()?;

        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100)
                ),
                Quantity::new(100),
                Quantity::new(100),
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 100);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_replacing_closed_forward_opens_it(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, false)
            .get()?;
        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100)
                ),
                Quantity::new(100),
                Quantity::new(100),
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 100);
        Ok(())
    }

    /// Re-posting a forward offer applies `allow_unknown` (not insert-only).
    #[psibase::test_case(packages("Tally"))]
    fn test_global_forward_update_sets_allow_unknown(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, false)
            .get()?;
        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100)
                ),
                Quantity::new(100),
                Quantity::new(100),
                None
            )
            .get()
            .is_err());

        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 100);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_rm_crd_lne_blocks_sell_and_erases_row(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        assert!(Pair::line(bob, peter, usd).is_some());

        Wrapper::push_from(&chain, bob)
            .rm_crd_lne(peter, usd)
            .get()?;
        assert!(Pair::line(bob, peter, usd).is_none());
        assert!(Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(1_000), Quantity::new(0))
            .get()
            .is_err());
        assert_eq!(exp(&chain, alice, bob, usd), 1_000);
        Ok(())
    }

    /// John takes 12 weetbix and 80.0g of coffee. Isabelle's later 3 weetbix
    /// net his biscuit claim to 9. The coffee claim stays.
    #[psibase::test_case(packages("Tally"))]
    fn test_pantry_open_biscuits_and_debtor_priced_coffee(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let weetbix = Asset::get_by_symbol_assert(account!("weetbix")).id;
        // Precision 1: 80.0g is 800 raw units.
        let coffee = Wrapper::push_from(&chain, john)
            .add_asset(
                account!("coffee"),
                Precision::new(1).unwrap(),
                "0.1g of beans".into(),
            )
            .get()?;

        Wrapper::push_from(&chain, john)
            .deposit(isabelle, weetbix, Quantity::new(12), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, coffee, Quantity::new(800), None)
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, weetbix), 12);
        assert_eq!(exp(&chain, isabelle, john, coffee), 800);

        Wrapper::push_from(&chain, isabelle)
            .deposit(john, weetbix, Quantity::new(3), None)
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, weetbix), 9);
        assert_eq!(exp(&chain, john, isabelle, weetbix), 0);
        assert_eq!(exp(&chain, isabelle, john, coffee), 800);
        Ok(())
    }

    /// Michelle left 100.0g of merlo at Isabelle's. John takes it. He has no
    /// line to Michelle, so the draw goes through Isabelle: he owes her the
    /// beans, and her AUD line to her mum carries the $5.00 on.
    #[psibase::test_case(packages("Tally"))]
    fn test_merlo_debt_reaches_michelle_through_isabelle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        let michelle = account!("michelle");
        for a in [john, isabelle, michelle] {
            chain.new_account(a).unwrap();
        }

        let merlo = Wrapper::push_from(&chain, isabelle)
            .add_asset(
                account!("merlo"),
                Precision::new(1).unwrap(),
                "special beans, 0.1g".into(),
            )
            .get()?;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let grams = Quantity::new(1_000);
        let dollars = Quantity::new(50_000);

        // Mum will let Isabelle owe AUD. Isabelle will let John owe the beans
        // and will price them onto that AUD line.
        Wrapper::push_from(&chain, michelle)
            .st_crd_lne(isabelle, aud, dollars, false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, merlo, grams, false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_fx_ofr(
                merlo,
                aud,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50,
                grams,
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(Some(michelle), aud, Quantity::new(0), 0, None, true)
            .get()?;

        let direct = Wrapper::push_from(&chain, john)
            .path_pay(
                seal(&chain, john, vec![hop(michelle, aud)], dollars),
                dollars,
                dollars,
                None,
            )
            .get();
        assert!(
            direct.is_err(),
            "john has no line to michelle; isabelle has to sit in the middle"
        );
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert_eq!(exp(&chain, isabelle, john, merlo), 0);

        Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![hop(isabelle, merlo), hop(michelle, aud)],
                    grams,
                ),
                grams,
                dollars,
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, merlo), grams.value);
        assert_eq!(exp(&chain, michelle, isabelle, aud), dollars.value);
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert_eq!(exp(&chain, michelle, john, merlo), 0);
        assert_eq!(exp(&chain, isabelle, john, aud), 0);
        assert_eq!(exp(&chain, michelle, isabelle, merlo), 0);
        assert!(FxOffer::get(isabelle, merlo, aud, true).is_none());
        Ok(())
    }

    /// John ate 10 of Michelle's Weet-Bix. He pays her back in biscuits.
    ///
    /// Isabelle lines John, and Michelle lines Isabelle, both in weetbix.
    /// The path stays in weetbix, so Michelle is owed biscuits by Isabelle
    /// and John is owed nothing. Michelle's $0.10 quote is not on that
    /// path. A return to John in AUD would be Isabelle's trade, and she has
    /// not posted one. Isabelle is the debtor of the biscuit claim, so she
    /// is the one who can take Michelle's quote. Ten biscuits become $1.00.
    #[psibase::test_case(packages("Tally"))]
    fn test_john_repays_michelle_weetbix_through_isabelle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        let michelle = account!("michelle");
        for a in [john, isabelle, michelle] {
            chain.new_account(a).unwrap();
        }
        let weetbix = Asset::get_by_symbol_assert(account!("weetbix")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        assert_eq!(Asset::get_assert(weetbix).precision.value(), 0);
        // Precision 0 biscuit, precision 4 dollars. $0.10 is 1_000 raw.
        const BISCUITS: u64 = 10;
        const DOLLARS: u64 = 10_000;
        let rate = RATE_SCALE * 1_000;

        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, weetbix, Quantity::new(BISCUITS), false)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_crd_lne(isabelle, weetbix, Quantity::new(BISCUITS), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(None, weetbix, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_fx_ofr(
                weetbix,
                aud,
                FxSide::Buy(()),
                Quantity::new(0),
                rate,
                Quantity::new(BISCUITS),
                None,
                false,
            )
            .get()?;

        let trade = Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![hop(isabelle, weetbix), hop(john, aud)],
                    Quantity::new(BISCUITS),
                ),
                Quantity::new(BISCUITS),
                Quantity::new(DOLLARS),
                None,
            )
            .get()
            .expect_err("a return to John would need Isabelle's rate");
        assert!(trade.to_string().contains("FxOffer not found"), "{trade}");
        assert_eq!(exp(&chain, isabelle, john, weetbix), 0);
        assert_eq!(exp(&chain, michelle, isabelle, weetbix), 0);

        Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![hop(isabelle, weetbix), hop(michelle, weetbix)],
                    Quantity::new(BISCUITS),
                ),
                Quantity::new(BISCUITS),
                Quantity::new(BISCUITS),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, weetbix), BISCUITS);
        assert_eq!(exp(&chain, michelle, isabelle, weetbix), BISCUITS);
        assert_eq!(exp(&chain, michelle, john, weetbix), 0);
        assert_eq!(exp(&chain, michelle, isabelle, aud), 0);
        assert_eq!(exp(&chain, john, isabelle, aud), 0);
        assert_eq!(
            FxOffer::get(michelle, weetbix, aud, true)
                .unwrap()
                .remaining
                .value,
            BISCUITS
        );

        let john_converts = Wrapper::push_from(&chain, john)
            .take_fx(
                michelle,
                weetbix,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(BISCUITS),
                FxBound::MaxDebt(Quantity::new(DOLLARS)),
            )
            .get()
            .expect_err("John does not owe Michelle the biscuits");
        assert!(
            john_converts
                .to_string()
                .contains("nothing to convert in from_asset"),
            "{john_converts}"
        );

        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                michelle,
                weetbix,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(BISCUITS),
                FxBound::MaxDebt(Quantity::new(DOLLARS)),
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, weetbix), BISCUITS);
        assert_eq!(exp(&chain, michelle, isabelle, weetbix), 0);
        assert_eq!(exp(&chain, michelle, isabelle, aud), DOLLARS);
        assert_eq!(exp(&chain, isabelle, michelle, aud), 0);
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert!(FxOffer::get(michelle, weetbix, aud, true).is_none());
        Ok(())
    }

    /// John ate 6 Weet-Bix and charged the car 12 kWh at Michelle's.
    /// Both path-pays stay in the consumed asset and stop on Michelle,
    /// so Isabelle is the debtor of both claims. Isabelle then books
    /// the 4 kWh she owes John, which nets his charge down to 8 kWh.
    /// That book does not touch what she still owes her mum.
    ///
    /// Michelle's kWh→AUD buy is a rebook of the from-asset the taker
    /// still owes her. John does not owe her kWh, so he cannot take it.
    /// Isabelle does. 12 kWh at $0.30 become $3.60 of AUD she owes mum.
    /// John still owes Isabelle the leftover 8 kWh. The biscuits stay
    /// where the path left them.
    #[psibase::test_case(packages("Tally"))]
    fn test_isabelle_trades_mums_kwh_john_keeps_his(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        let michelle = account!("michelle");
        for a in [john, isabelle, michelle] {
            chain.new_account(a).unwrap();
        }
        let weetbix = Asset::get_by_symbol_assert(account!("weetbix")).id;
        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        assert_eq!(Asset::get_assert(weetbix).precision.value(), 0);
        assert_eq!(Asset::get_assert(kwh).precision.value(), 3);
        assert_eq!(Asset::get_assert(aud).precision.value(), 4);

        // kWh is precision 3, AUD is precision 4. $0.30 is 3_000 raw per 1_000 raw kWh.
        const BISCUITS: u64 = 6;
        const KWH: u64 = 1_000;
        const CHARGE: u64 = 12 * KWH;
        const ISABELLE_OWES_JOHN: u64 = 4 * KWH;
        const JOHN_KEEPS: u64 = 8 * KWH;
        const AUD_PER_KWH: u64 = 3_000;
        let rate = AUD_PER_KWH * RATE_SCALE / KWH;
        let quoted_aud = AUD_PER_KWH * 12;

        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, weetbix, Quantity::new(BISCUITS), false)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_crd_lne(isabelle, weetbix, Quantity::new(BISCUITS), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, kwh, Quantity::new(CHARGE), false)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_crd_lne(isabelle, kwh, Quantity::new(CHARGE), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(None, weetbix, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(None, kwh, Quantity::new(0), 0, None, true)
            .get()?;

        Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![hop(isabelle, weetbix), hop(michelle, weetbix)],
                    Quantity::new(BISCUITS),
                ),
                Quantity::new(BISCUITS),
                Quantity::new(BISCUITS),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![hop(isabelle, kwh), hop(michelle, kwh)],
                    Quantity::new(CHARGE),
                ),
                Quantity::new(CHARGE),
                Quantity::new(CHARGE),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, weetbix), BISCUITS);
        assert_eq!(exp(&chain, michelle, isabelle, weetbix), BISCUITS);
        assert_eq!(exp(&chain, isabelle, john, kwh), CHARGE);
        assert_eq!(exp(&chain, michelle, isabelle, kwh), CHARGE);
        assert_eq!(exp(&chain, michelle, john, kwh), 0);
        assert_eq!(exp(&chain, michelle, john, weetbix), 0);

        // Isabelle owes John 4 kWh. Debtor-signed, so it nets his claim to 8.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, kwh, Quantity::new(ISABELLE_OWES_JOHN), None)
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, kwh), JOHN_KEEPS);
        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(exp(&chain, michelle, isabelle, kwh), CHARGE);

        Wrapper::push_from(&chain, michelle)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(0),
                rate,
                Quantity::new(CHARGE),
                None,
                false,
            )
            .get()?;

        let john_takes = Wrapper::push_from(&chain, john)
            .take_fx(
                michelle,
                kwh,
                aud,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(CHARGE),
                FxBound::MinReceive(Quantity::new(quoted_aud)),
            )
            .get()
            .expect_err("John does not owe Michelle the kWh");
        // A buy with no existing debt opens both legs. John has no AUD line
        // to Michelle, so the from-leg cannot book.
        assert!(
            john_takes
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{john_takes}"
        );
        let john_converts = Wrapper::push_from(&chain, john)
            .take_fx(
                michelle,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(CHARGE),
                FxBound::MaxDebt(Quantity::new(quoted_aud)),
            )
            .get()
            .expect_err("John does not owe Michelle the kWh");
        assert!(
            john_converts
                .to_string()
                .contains("nothing to convert in from_asset"),
            "{john_converts}"
        );
        assert_eq!(exp(&chain, isabelle, john, kwh), JOHN_KEEPS);
        assert_eq!(exp(&chain, michelle, isabelle, kwh), CHARGE);
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert_eq!(exp(&chain, michelle, john, kwh), 0);
        assert_eq!(
            FxOffer::get(michelle, kwh, aud, true)
                .unwrap()
                .remaining
                .value,
            CHARGE
        );

        // The whole click is debt she owes, so the bound is a cap.
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                michelle,
                kwh,
                aud,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(CHARGE),
                FxBound::MaxDebt(Quantity::new(quoted_aud)),
            )
            .get()?;
        assert_eq!(exp(&chain, michelle, isabelle, kwh), 0);
        assert_eq!(exp(&chain, michelle, isabelle, aud), quoted_aud);
        assert_eq!(exp(&chain, isabelle, michelle, aud), 0);
        assert_eq!(exp(&chain, isabelle, john, kwh), JOHN_KEEPS);
        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(exp(&chain, michelle, john, kwh), 0);
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert_eq!(exp(&chain, isabelle, john, weetbix), BISCUITS);
        assert_eq!(exp(&chain, michelle, isabelle, weetbix), BISCUITS);
        assert!(FxOffer::get(michelle, kwh, aud, true).is_none());
        Ok(())
    }

    /// John likes Michelle's $0.30 and wants the dollars back through Isabelle.
    ///
    /// The kWh lines are 50, not the 12 already drawn by the visit. Michelle
    /// forwards AUD to Isabelle, Isabelle has lined her $100, Isabelle forwards
    /// AUD to John, and John has lined her $100. Isabelle also forwards the
    /// kWh on to mum, which the same-asset hop needs.
    ///
    /// The path draws new claims. It does not rebook anything John already
    /// owes, and it does not make him owe Michelle the kWh. 20 kWh becomes
    /// $6.00 of AUD that lands on him, with Isabelle holding both middle books.
    #[psibase::test_case(packages("Tally"))]
    fn test_john_borrows_mums_kwh_rate_back_through_isabelle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let isabelle = account!("isabelle");
        let michelle = account!("michelle");
        for a in [john, isabelle, michelle] {
            chain.new_account(a).unwrap();
        }
        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        // kWh precision 3, AUD precision 4. $0.30 is 3_000 raw per 1_000 raw kWh.
        // $100 is 1_000_000 raw.
        const KWH: u64 = 1_000;
        const LINE: u64 = 50 * KWH;
        const TRADE: u64 = 20 * KWH;
        const AUD_LINE: u64 = 1_000_000;
        const AUD_PER_KWH: u64 = 3_000;
        let rate = AUD_PER_KWH * RATE_SCALE / KWH;
        let quoted_aud = AUD_PER_KWH * 20;

        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(john, kwh, Quantity::new(LINE), false)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_crd_lne(isabelle, kwh, Quantity::new(LINE), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .st_crd_lne(michelle, aud, Quantity::new(AUD_LINE), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(isabelle, aud, Quantity::new(AUD_LINE), false)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(Some(michelle), kwh, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .set_forward(Some(isabelle), aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .set_forward(Some(john), aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, michelle)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(0),
                rate,
                Quantity::new(LINE),
                None,
                false,
            )
            .get()?;

        // Her rate is not a take he can sign. He does not owe her kWh, and she
        // has not lined him, so opening both legs has no from-asset capacity.
        let john_takes = Wrapper::push_from(&chain, john)
            .take_fx(
                michelle,
                kwh,
                aud,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(TRADE),
                FxBound::MinReceive(Quantity::new(quoted_aud)),
            )
            .get()
            .expect_err("the buy is a rebook of debt John does not owe");
        assert!(
            john_takes
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{john_takes}"
        );

        Wrapper::push_from(&chain, john)
            .path_pay(
                seal(
                    &chain,
                    john,
                    vec![
                        hop(isabelle, kwh),
                        hop(michelle, kwh),
                        hop(isabelle, aud),
                        hop(john, aud),
                    ],
                    Quantity::new(TRADE),
                ),
                Quantity::new(TRADE),
                Quantity::new(quoted_aud),
                None,
            )
            .get()?;

        assert_eq!(exp(&chain, isabelle, john, kwh), TRADE);
        assert_eq!(exp(&chain, michelle, isabelle, kwh), TRADE);
        assert_eq!(exp(&chain, isabelle, michelle, aud), quoted_aud);
        assert_eq!(exp(&chain, john, isabelle, aud), quoted_aud);
        assert_eq!(exp(&chain, michelle, john, kwh), 0);
        assert_eq!(exp(&chain, michelle, john, aud), 0);
        assert_eq!(exp(&chain, michelle, isabelle, aud), 0);
        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(
            FxOffer::get(michelle, kwh, aud, true)
                .unwrap()
                .remaining
                .value,
            LINE - TRADE
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_fx_after_full_reverse_net(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        // Reverse AUD book: Gary owes Alice 1000. Hop-0 debit nets it away.
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(1_000), None)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(700),
                None,
            )
            .get()?;
        // Full unwind: Alice–Gary AUD clears; hop notional still FX'd to Steve.
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 700);
        Ok(())
    }

    /// Alice pays Steve 1_000 AUD through Gary. Gary's fee is 100 and his
    /// rate is 0.70, so he is owed the full 1_000 and owes Steve 630.
    /// A debtor-side row at 0.50 must not be the one that prices the hop.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_quote_path_fee_comes_off_what_is_owed_onward(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        // Fee equal to the send. The hop prices nothing, and the books stay put.
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(1_000),
                RATE_SCALE * 70 / 100,
                Quantity::new(1_000),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Sell(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(9_000),
                None,
                false,
            )
            .get()?;
        let consumed = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(0),
            None,
        );
        let err = consumed
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — path_pay succeeded)".to_string());
        assert!(err.contains("fixed fee consumes entire amount"), "{err}");
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        assert_eq!(
            FxOffer::get(gary, aud, usd, true).unwrap().remaining.value,
            1_000
        );

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(100),
                RATE_SCALE * 70 / 100,
                Quantity::new(1_000),
                None,
                false,
            )
            .get()?;

        // (1000 − 100) × 0.70 = 630. Asking for 700 must fail and leave the budget.
        let short = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(700),
            None,
        );
        let err = short
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — path_pay succeeded)".to_string());
        assert!(
            err.contains("path_pay final amount below min_return"),
            "{err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        assert_eq!(
            FxOffer::get(gary, aud, usd, true).unwrap().remaining.value,
            1_000
        );

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(630),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 1_000);
        assert_eq!(exp(&chain, steve, gary, usd), 630);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert!(
            FxOffer::get(gary, aud, usd, true).is_none(),
            "the budget falls by the incoming 1_000, not by 1_000 − fee"
        );
        assert_eq!(
            FxOffer::get(gary, aud, usd, false).unwrap().remaining.value,
            9_000,
            "the debtor-side row is not the path rate"
        );
        assert_eq!(
            FxOffer::get(gary, aud, usd, false).unwrap().fx_rate,
            RATE_SCALE * 50 / 100
        );

        Ok(())
    }

    /// A debtor-side quote is not a path rate.
    /// fxOffers still lists it. Removing the creditor row makes
    /// the path fail again while the debtor row remains.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_quote_path_ignores_debtor_side(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Sell(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(5_000),
                None,
                false,
            )
            .get()?;

        fn gary_sides(raw: &serde_json::Value, key: &str, aud: u16, usd: u16) -> Vec<bool> {
            let list = raw
                .pointer(key)
                .and_then(|v| v.as_array())
                .unwrap_or_else(|| panic!("no {key} in {raw}"));
            let mut sides: Vec<bool> = list
                .iter()
                .filter(|row| {
                    row.get("poster").and_then(|v| v.as_str()) == Some("gary")
                        && row.get("fromAsset").and_then(|v| v.as_u64()) == Some(aud as u64)
                        && row.get("toAsset").and_then(|v| v.as_u64()) == Some(usd as u64)
                })
                .map(|row| {
                    row.get("posterIsCreditor")
                        .and_then(|v| v.as_bool())
                        .unwrap_or_else(|| panic!("posterIsCreditor in {raw}"))
                })
                .collect();
            sides.sort();
            sides
        }
        let policies_q = r#"{ fxOffers(poster: "gary") {
            poster fromAsset toAsset posterIsCreditor
        } }"#;
        let listed = tally_gql(&chain, policies_q)?;
        assert_eq!(
            gary_sides(&listed, "/data/fxOffers", aud, usd),
            vec![false],
            "{listed}"
        );

        let debtor_only = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(0),
            None,
        );
        let err = debtor_only
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — path_pay succeeded)".to_string());
        assert!(err.contains("FxOffer not found"), "{err}");
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        assert_eq!(
            FxOffer::get(gary, aud, usd, false).unwrap().remaining.value,
            5_000
        );

        // More than the path spends, so Remove is what deletes the creditor row.
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(2_000),
                None,
                false,
            )
            .get()?;
        let listed = tally_gql(&chain, policies_q)?;
        assert_eq!(
            gary_sides(&listed, "/data/fxOffers", aud, usd),
            vec![false, true],
            "{listed}"
        );

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(700),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 1_000);
        assert_eq!(exp(&chain, steve, gary, usd), 700);
        assert_eq!(
            FxOffer::get(gary, aud, usd, true).unwrap().remaining.value,
            1_000
        );
        assert_eq!(
            FxOffer::get(gary, aud, usd, false).unwrap().remaining.value,
            5_000
        );

        Wrapper::push_from(&chain, gary)
            .rm_fx_ofr(aud, usd, FxSide::Buy(()))
            .get()?;
        let again = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(0),
            None,
        );
        let err = again
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — path_pay succeeded)".to_string());
        assert!(err.contains("FxOffer not found"), "{err}");
        assert_eq!(exp(&chain, gary, alice, aud), 1_000);
        assert_eq!(exp(&chain, steve, gary, usd), 700);
        assert!(FxOffer::get(gary, aud, usd, true).is_none());
        assert_eq!(
            FxOffer::get(gary, aud, usd, false).unwrap().remaining.value,
            5_000
        );

        let listed = tally_gql(&chain, policies_q)?;
        assert_eq!(
            gary_sides(&listed, "/data/fxOffers", aud, usd),
            vec![false],
            "{listed}"
        );

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_fx_after_partial_reverse_net(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(400), None)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(700),
                None,
            )
            .get()?;
        // 400 unwind + 600 new: Alice owes Gary 600 AUD; Sam gets 1000×0.70 USD.
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, aud), 600);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 700);
        Ok(())
    }

    /// Same unwind as `test_path_pay_fx_after_partial_reverse_net`, then a
    /// second FX hop through Sam in GBP.
    ///
    ///   Alice → Gary AUD (400 reverse) → Steve USD (0.70) → Sam GBP (0.80)
    ///
    /// Hop 0 nets 400; Alice still owes Gary 600 AUD.
    /// Hop 1: Gary's 0.70 → Steve is owed 700 USD (Gary still owed 600 AUD).
    /// Hop 2: Steve's 0.80 → Sam is owed 560 GBP (Gary still owed 700 USD).
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_fx_aud_usd_gbp_after_partial_reverse(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        let sam = account!("sam");
        for a in [alice, gary, steve, sam] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gbp = Asset::get_by_symbol_assert(account!("gbp")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, sam)
            .st_crd_lne(steve, gbp, Quantity::new(10_000), false)
            .get()?;

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        // Steve sits between USD and GBP.
        Wrapper::push_from(&chain, steve)
            .st_fx_ofr(
                usd,
                gbp,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 80 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .set_forward(None, gbp, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(400), None)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd), hop(sam, gbp)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(560),
                None,
            )
            .get()?;

        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(
            exp(&chain, gary, alice, aud),
            600,
            "unwind leftover stays AUD"
        );
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(
            exp(&chain, steve, gary, usd),
            700,
            "Gary keeps USD claim on the hop"
        );
        assert_eq!(
            exp(&chain, steve, gary, gbp),
            0,
            "Steve prices GBP; does not rebook USD"
        );
        assert_eq!(exp(&chain, sam, steve, gbp), 560);
        assert_eq!(exp(&chain, sam, steve, usd), 0);
        Ok(())
    }

    /// Alice's FX quote must not price a hop through Gary.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_fx_uses_middle_man_policy_not_sender(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        let no_gary = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get();
        assert!(
            no_gary.is_err(),
            "path_pay must fail without Gary's AUD→USD offer"
        );

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(700),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 1_000);
        assert_eq!(
            exp(&chain, gary, alice, usd),
            0,
            "Alice is not rebooked to USD"
        );
        assert_eq!(
            exp(&chain, steve, gary, usd),
            700,
            "Gary's 0.70, not Alice's 0.50"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_credit_line_and_deposit_reject_bad_args(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        assert!(Wrapper::push_from(&chain, alice)
            .st_crd_lne(alice, usd, Quantity::new(100), false)
            .get()
            .is_err());
        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let missing = crate::iso4217::SEEDED_ASSETS.len() as u16 + 1;
        assert!(Wrapper::push_from(&chain, alice)
            .st_crd_lne(bob, missing, Quantity::new(100), false)
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .deposit(alice, usd, Quantity::new(1), None)
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .deposit(bob, usd, Quantity::new(0), None)
            .get()
            .is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_optional_arguments_reject_explicit_zero(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let owner = Wrapper::push_from(&chain, alice);
        let zero = Some(AccountNumber::new(0));
        let invalid = "account must not be zero";

        owner
            .set_forward(zero, usd, 0.into(), 0, None, true)
            .match_error(invalid)?;
        owner.rm_forward(zero, usd).match_error(invalid)?;
        owner
            .set_claim(zero, usd, ClaimSide::Buy(()), 0.into(), 0, 100.into(), None)
            .match_error(invalid)?;
        owner
            .rm_claim(zero, usd, ClaimSide::Buy(()))
            .match_error(invalid)?;
        owner
            .st_netting(zero, usd, Some(true))
            .match_error(invalid)?;
        owner
            .st_req(
                RequestKind::Invoice(()),
                zero,
                usd,
                100.into(),
                "".into(),
                None,
                None,
                None,
                None,
            )
            .match_error(invalid)?;
        owner
            .st_req(
                RequestKind::Invoice(()),
                None,
                usd,
                100.into(),
                "".into(),
                None,
                None,
                zero,
                None,
            )
            .match_error(invalid)?;
        owner
            .st_req(
                RequestKind::Invoice(()),
                None,
                usd,
                100.into(),
                "".into(),
                None,
                None,
                None,
                Some(0),
            )
            .match_error("ref id must not be zero")?;
        owner
            .set_forward(
                None,
                usd,
                0.into(),
                0,
                Some(TimePointSec::from_ticks(0)),
                false,
            )
            .match_error("expiry must be positive")?;
        owner
            .deposit(alice, usd, 1.into(), Some(0))
            .match_error("request id must not be zero")?;
        owner
            .path_pay(String::new(), 1.into(), 1.into(), Some(InvoiceId::Id(0)))
            .match_error("request id must not be zero")?;
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_named_counterparties_must_exist(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let ghost = account!("nobody");

        assert!(Wrapper::push_from(&chain, alice)
            .st_crd_lne(ghost, usd, Quantity::new(100), false)
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .set_forward(Some(ghost), usd, Quantity::new(0), 0, None, true)
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .set_claim(
                Some(ghost),
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None
            )
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .set_claim(
                Some(ghost),
                usd,
                ClaimSide::Sell(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None
            )
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::Invoice(()),
                Some(ghost),
                usd,
                Quantity::new(1),
                "".into(),
                None,
                None,
                None,
                None
            )
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .deposit(ghost, usd, Quantity::new(1), None)
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .forgive(ghost, usd, Quantity::new(1))
            .get()
            .is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_offer_upserts_require_registered_asset(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Ids are 1..=seeded. 99 is a real currency.
        let missing = crate::iso4217::SEEDED_ASSETS.len() as u16 + 1;

        let fx = Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                usd,
                missing,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get();
        assert!(fx.is_err());
        let fx_from = Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                missing,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get();
        assert!(fx_from.is_err());
        let fwd = Wrapper::push_from(&chain, alice)
            .set_forward(None, missing, Quantity::new(0), 0, None, true)
            .get();
        assert!(fwd.is_err());
        let buy = Wrapper::push_from(&chain, alice)
            .set_claim(
                None,
                missing,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get();
        assert!(buy.is_err());
        let write_off = Wrapper::push_from(&chain, alice)
            .forgive(alice, missing, Quantity::new(1))
            .get();
        assert!(write_off.is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_sell_claim_specific_take_overrides_global(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        for a in [alice, bob, peter] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                (PPM_SCALE * 5 / 100) as i32,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, peter)
            .set_claim(
                Some(bob),
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(1_000), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, alice, peter, usd), 1_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_forgive_writes_off_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // Bob books a deposit from Alice → Alice holds 1000 on Bob.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 1_000);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        Wrapper::push_from(&chain, alice)
            .forgive(bob, usd, Quantity::new(300))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 700);
        assert_eq!(
            exp(&chain, bob, alice, usd),
            0,
            "forgive does not book a reverse claim"
        );

        // Over-ask is capped at live exposure (leftover is unused).
        Wrapper::push_from(&chain, alice)
            .forgive(bob, usd, Quantity::new(10_000))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        assert!(Wrapper::push_from(&chain, alice)
            .forgive(alice, usd, Quantity::new(1))
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, alice)
            .forgive(bob, usd, Quantity::new(0))
            .get()
            .is_err());
        // Already empty: succeeds and does nothing.
        Wrapper::push_from(&chain, alice)
            .forgive(bob, usd, Quantity::new(1))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        Ok(())
    }

    /// The debtor can drop their own debt to zero, in the direct pair only,
    /// and never into a claim the other way.
    #[psibase::test_case(packages("Tally"))]
    fn test_disown_reduces_the_debtors_own_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // Bob owes Alice 1000 and Carol 50.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .deposit(carol, usd, Quantity::new(50), None)
            .get()?;

        // Alice owes Bob nothing, so she has nothing to disown.
        let creditor = Wrapper::push_from(&chain, alice)
            .disown(bob, usd, Quantity::new(1), "".into())
            .get()
            .expect_err("the creditor owes nothing");
        assert!(creditor.to_string().contains("do not owe"), "{creditor}");
        assert_eq!(exp(&chain, alice, bob, usd), 1_000);

        Wrapper::push_from(&chain, bob)
            .disown(alice, usd, Quantity::new(300), "booked twice".into())
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 700);
        // The reason is on the row both parties see.
        for (who, other) in [(bob, "alice"), (alice, "bob")] {
            let row = activity_nodes(&chain, who)
                .into_iter()
                .find(|n| n.get("kind").and_then(|k| k.as_str()) == Some("disown"))
                .expect("disown row");
            assert_eq!(row["memo"], "booked twice");
            assert_eq!(row["actor"], "bob");
            assert_eq!(row["counterparty"], other);
        }
        assert_eq!(
            exp(&chain, bob, alice, usd),
            0,
            "disown does not book a claim the other way"
        );

        // An amount past the debt stops at zero. It never goes negative.
        Wrapper::push_from(&chain, bob)
            .disown(alice, usd, Quantity::new(10_000), "".into())
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        // Nothing left to disown, so the call fails and changes nothing.
        let again = Wrapper::push_from(&chain, bob)
            .disown(alice, usd, Quantity::new(1), "".into())
            .get()
            .expect_err("nothing owed");
        assert!(again.to_string().contains("do not owe"), "{again}");
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        // Only the pair named is touched.
        assert_eq!(exp(&chain, carol, bob, usd), 50);

        assert!(Wrapper::push_from(&chain, bob)
            .disown(carol, usd, Quantity::new(0), "".into())
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, bob)
            .disown(bob, usd, Quantity::new(1), "".into())
            .get()
            .is_err());
        assert_eq!(exp(&chain, carol, bob, usd), 50);
        Ok(())
    }

    /// A balance at the i64 ceiling can still be forgiven.
    #[psibase::test_case(packages("Tally"))]
    fn test_deposit_max_principal_can_be_forgiven(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .deposit(bob, usd, Quantity::new(i64::MAX as u64), None)
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), i64::MAX as u64);

        Wrapper::push_from(&chain, bob)
            .forgive(alice, usd, Quantity::new(u64::MAX))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        Ok(())
    }

    /// Same poster/asset: 5% path hop, 0% buy-claim. Each action uses its own row.
    #[psibase::test_case(packages("Tally"))]
    fn test_forward_and_buy_claim_fees_independent(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, bob, carol, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), PPM_SCALE * 5 / 100, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(u64::MAX),
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(950),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, steve, gary, usd), 950);

        Wrapper::push_from(&chain, bob)
            .deposit(carol, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(gary, usd, Quantity::new(0), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .sell_claim(gary, bob, usd, Quantity::new(1_000), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, carol, gary, usd), 1_000);
        assert_eq!(exp(&chain, gary, bob, usd), 1_000);
        Ok(())
    }

    /// C lined B, B lined A. A pays C via B. C can pay A back by unwinding
    /// those claims — no opposite credit lines required.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_pay_unwinds_reverse_claims(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bobby");
        let c = account!("carol");
        for acct in [a, b, c] {
            chain.new_account(acct).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, b)
            .st_crd_lne(a, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, c)
            .st_crd_lne(b, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, b)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        Wrapper::push_from(&chain, a)
            .path_pay(
                seal(
                    &chain,
                    a,
                    vec![hop(b, usd), hop(c, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1_000),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, b, a, usd), 1_000);
        assert_eq!(exp(&chain, c, b, usd), 1_000);

        Wrapper::push_from(&chain, c)
            .path_pay(
                seal(
                    &chain,
                    c,
                    vec![hop(b, usd), hop(a, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1_000),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, b, a, usd), 0);
        assert_eq!(exp(&chain, c, b, usd), 0);
        assert_eq!(exp(&chain, a, b, usd), 0);
        assert_eq!(exp(&chain, b, c, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_path_pay_fulfills(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(400),
                "for lunch".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        assert_eq!(PayRequest::get_assert(id).remaining.value, 400);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    Quantity::new(400),
                ),
                Quantity::new(400),
                Quantity::new(400),
                Some(InvoiceId::Id(id)),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, steve, gary, usd), 400);
        Ok(())
    }

    /// A 2:1 order skips odd outputs. Neither invoice action may book 102
    /// and report only 101, even if the payer approved the send.
    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_rejects_rounded_fx_surplus(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let n = fx_net(&chain);
        post_fx(&chain, n.john, n.aud, n.usd, 200);
        let id = Wrapper::push_from(&chain, n.mike)
            .st_req(
                RequestKind::Invoice(()),
                Some(n.isabelle),
                n.usd,
                101.into(),
                "".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let quote = |send| {
            quote_between(
                &chain,
                n.isabelle,
                n.isabelle,
                n.mike,
                (n.aud, n.usd),
                send,
                false,
            )
        };
        let over = quote(61); // (61 - 10) * 2
        assert_eq!(over.amount_out, 102);
        let err = Wrapper::push_from(&chain, n.isabelle)
            .pay_inv(over.route.clone(), 61.into(), InvoiceId::Id(id))
            .get()
            .expect_err("invoice cannot be paid exactly");
        assert!(
            err.to_string()
                .contains("invoice payment exceeds remaining"),
            "{err}"
        );
        let err = Wrapper::push_from(&chain, n.isabelle)
            .path_pay(over.route, 61.into(), 102.into(), Some(InvoiceId::Id(id)))
            .get()
            .expect_err("path_pay must not overpay either");
        assert!(
            err.to_string()
                .contains("invoice payment exceeds remaining"),
            "{err}"
        );
        assert_eq!(PayRequest::get_assert(id).remaining.value, 101);
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), 0);
        assert_eq!(exp(&chain, n.mike, n.john, n.usd), 0);
        assert_eq!(
            FxOffer::get_assert(n.john, n.aud, n.usd, true)
                .remaining
                .value,
            u64::MAX
        );

        Wrapper::push_from(&chain, n.isabelle)
            .path_pay(
                quote(60).route,
                60.into(),
                100.into(),
                Some(InvoiceId::Id(id)),
            )
            .get()?;
        assert_eq!(PayRequest::get_assert(id).remaining.value, 1);
        assert_eq!(exp(&chain, n.mike, n.john, n.usd), 100);

        // A different rate can deliver the last unit exactly.
        post_fx(&chain, n.john, n.aud, n.usd, 100);
        let exact = quote_between(
            &chain,
            n.isabelle,
            n.isabelle,
            n.mike,
            (n.aud, n.usd),
            1,
            true,
        );
        Wrapper::push_from(&chain, n.isabelle)
            .pay_inv(exact.route, exact.amount_in.into(), InvoiceId::Id(id))
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, n.mike, n.john, n.usd), 101);
        Ok(())
    }

    /// `pay_inv` walks back: $5 invoice, $20 budget, no hop fee → send $5.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_inv_walks_back_zero_fee(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let mitchell = account!("mitchell");
        let john = account!("john");
        let cafe = account!("cafe");
        for a in [mitchell, john, cafe] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, cafe)
            .st_crd_lne(john, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(cafe, aud, 0.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(Some(cafe), aud, 0.into(), 0, None, false)
            .get()?;

        let id = Wrapper::push_from(&chain, cafe)
            .st_req(
                RequestKind::Invoice(()),
                Some(mitchell),
                aud,
                5_0000.into(),
                "coffee".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, mitchell)
            .pay_inv(
                seal_inv(&chain, mitchell, vec![hop(john, aud), hop(cafe, aud)], id),
                20_0000.into(),
                InvoiceId::Id(id),
            )
            .get()?;

        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, john, mitchell, aud), 5_0000);
        assert_eq!(exp(&chain, cafe, john, aud), 5_0000);
        assert_eq!(exp(&chain, cafe, mitchell, aud), 0);
        Ok(())
    }

    /// 1% hop fee: $5 invoice needs send 5.0506, not the $20 budget.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_inv_walks_back_hop_fee(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let mitchell = account!("mitchell");
        let john = account!("john");
        let cafe = account!("cafe");
        for a in [mitchell, john, cafe] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, cafe)
            .st_crd_lne(john, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(cafe, aud, 0.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(Some(cafe), aud, 0.into(), PPM_SCALE / 100, None, false)
            .get()?;

        let id = Wrapper::push_from(&chain, cafe)
            .st_req(
                RequestKind::Invoice(()),
                Some(mitchell),
                aud,
                5_0000.into(),
                "coffee".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, mitchell)
            .pay_inv(
                seal_inv(&chain, mitchell, vec![hop(john, aud), hop(cafe, aud)], id),
                20_0000.into(),
                InvoiceId::Id(id),
            )
            .get()?;

        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, john, mitchell, aud), 5_0506);
        assert_eq!(exp(&chain, cafe, john, aud), 5_0000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_inv_max_spend_too_small(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let mitchell = account!("mitchell");
        let john = account!("john");
        let cafe = account!("cafe");
        for a in [mitchell, john, cafe] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(mitchell, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, cafe)
            .st_crd_lne(john, aud, 50_0000.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(cafe, aud, 0.into(), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(Some(cafe), aud, 0.into(), 0, None, false)
            .get()?;

        let id = Wrapper::push_from(&chain, cafe)
            .st_req(
                RequestKind::Invoice(()),
                Some(mitchell),
                aud,
                5_0000.into(),
                "coffee".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        let failed = Wrapper::push_from(&chain, mitchell).pay_inv(
            seal_inv(&chain, mitchell, vec![hop(john, aud), hop(cafe, aud)], id),
            4_0000.into(),
            InvoiceId::Id(id),
        );
        let err = failed
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("max_spend below required send"),
            "test_pay_inv_max_spend_too_small: got {err}"
        );
        assert_eq!(PayRequest::get_assert(id).remaining.value, 5_0000);
        assert_eq!(exp(&chain, john, mitchell, aud), 0);
        assert_eq!(exp(&chain, cafe, john, aud), 0);
        Ok(())
    }

    /// Expired FX must fail at invert (`fx offer expired`), not after
    /// sizing a send and hitting `max_spend below required send`.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_inv_expired_fx_fails_at_invert(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                Some(TimePointSec::from_ticks(1)),
                false,
            )
            .get()?;

        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(700),
                "x".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        let failed = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(&chain, alice, vec![hop(gary, aud), hop(steve, usd)], id),
            Quantity::new(500),
            InvoiceId::Id(id),
        );
        let err = failed
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer expired"),
            "test_pay_inv_expired_fx_fails_at_invert: got {err}"
        );
        assert!(
            !err.contains("max_spend below required send"),
            "expired FX must not be inverted then fail the budget: got {err}"
        );
        assert_eq!(PayRequest::get_assert(id).remaining.value, 700);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_rejects_wrong_payer_or_hop(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(100),
                "".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        // Ends at Gary, not Steve.
        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                Some(InvoiceId::Id(id))
            )
            .get()
            .is_err());
        assert_eq!(PayRequest::get_assert(id).remaining.value, 100);

        // Named counterparty is who was billed; anyone with a path may pay.
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(steve, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                Some(InvoiceId::Id(id)),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_without_counterparty_anyone_pays(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let steve = account!("steve");
        for a in [alice, steve] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                None,
                usd,
                Quantity::new(100),
                "".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(steve, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                Some(InvoiceId::Id(id)),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        Ok(())
    }

    #[test]
    fn test_st_req_rejects_unknown_kind() {
        // The typed action cannot express an unknown variant; corrupt its wire tag.
        let mut kind = psio::to_pssz(&RequestKind::Invoice(()));
        kind[0] = 3;
        assert!(psio::from_pssz::<RequestKind>(&kind).is_err());
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_please_book_requires_counterparty(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        assert!(Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::PleaseBook(()),
                None,
                usd,
                Quantity::new(100),
                "".into(),
                None,
                None,
                None,
                None
            )
            .get()
            .is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_please_book_deposit_fulfills(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(1_000)),
                Quantity::new(1_000),
                Quantity::new(1_000),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 1_000);

        let id = Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::PleaseBook(()),
                Some(bob),
                usd,
                Quantity::new(1_000),
                "cash in person".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        // Debtor cannot book their own please-book.
        assert!(Wrapper::push_from(&chain, alice)
            .deposit(alice, usd, Quantity::new(1_000), Some(id))
            .get()
            .is_err());

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), Some(id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert!(PayRequest::get(id).is_none());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_request_cancel_blocks_fulfill(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let id = Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::PleaseBook(()),
                Some(bob),
                usd,
                Quantity::new(50),
                "".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice).rm_req(id).get()?;
        assert!(PayRequest::get(id).is_none());
        assert!(Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(50), Some(id))
            .get()
            .is_err());
        Ok(())
    }

    /// Re-posting a depleting line (same or higher limit) must not refill spent remaining.
    #[psibase::test_case(packages("Tally"))]
    fn test_want_deplete_edit_does_not_refill_remaining(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(60)),
                Quantity::new(60),
                Quantity::new(60),
                None,
            )
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 40);

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        assert_eq!(
            Pair::line(bob, alice, usd).unwrap().remaining.value,
            40,
            "test_want_deplete_edit_does_not_refill_remaining: re-post reset remaining \
             to the limit; spent remaining must stay 40"
        );

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(200), true)
            .get()?;
        assert_eq!(
            Pair::line(bob, alice, usd).unwrap().remaining.value,
            40,
            "test_want_deplete_edit_does_not_refill_remaining: raising the limit refilled remaining"
        );
        Ok(())
    }

    /// Toggle deplete off then on must not restore spent remaining.
    #[psibase::test_case(packages("Tally"))]
    fn test_deplete_toggle_does_not_refill_remaining(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(60)),
                Quantity::new(60),
                Quantity::new(60),
                None,
            )
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 40);

        for limit in [100, 40] {
            Wrapper::push_from(&chain, bob)
                .st_crd_lne(alice, usd, Quantity::new(limit), false)
                .get()?;
            Wrapper::push_from(&chain, bob)
                .st_crd_lne(alice, usd, Quantity::new(100), true)
                .get()?;
            assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 40);
        }

        // Disown can also bring a revolving limit down to the saved budget.
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, 100.into(), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .disown(bob, usd, 60.into(), "".into())
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().limit.value, 40);
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, 100.into(), true)
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 40);
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        Ok(())
    }

    /// Fully spent remaining (0) then revolving → depleting must not restore
    /// the budget. The upsert used to treat remaining==0 as first enable.
    #[psibase::test_case(packages("Tally"))]
    fn test_deplete_toggle_does_not_refill_zero_remaining(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 0);

        for limit in [100, 0] {
            Wrapper::push_from(&chain, bob)
                .st_crd_lne(alice, usd, Quantity::new(limit), false)
                .get()?;
            Wrapper::push_from(&chain, bob)
                .st_crd_lne(alice, usd, Quantity::new(100), true)
                .get()?;
            assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 0);
        }

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(100), None)
            .get()?;
        let over = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(1)),
                Quantity::new(1),
                Quantity::new(1),
                None,
            )
            .get();
        assert!(over.is_err());
        Ok(())
    }

    /// A revolving line keeps remaining equal to its limit, including after the
    /// limit changes, so the first switch to depleting can still be drawn.
    /// Spending that budget is permanent: repayment does not restore it.
    #[psibase::test_case(packages("Tally"))]
    fn test_revolving_first_deplete_has_budget(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100), false)
            .get()?;
        let line = Pair::line(bob, alice, usd).unwrap();
        assert!(!line.deplete_on_debit);
        assert_eq!(line.remaining.value, 100);

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(200), false)
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 200);

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(200), true)
            .get()?;
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 200);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(200)),
                Quantity::new(200),
                Quantity::new(200),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 200);
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 0);

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(200), None)
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        let over = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(bob, usd)], Quantity::new(1)),
                Quantity::new(1),
                Quantity::new(1),
                None,
            )
            .get();
        assert!(over.is_err());
        Ok(())
    }

    /// Full unwind on hop 0 is not an unfinished path: FX still forwards the
    /// hop notional (min_return 0 must not look like a prefix-only settlement).
    #[psibase::test_case(packages("Tally"))]
    fn test_want_path_pay_full_unwind_still_forwards_fx(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(1_000), None)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(0),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 700);
        Ok(())
    }

    fn enable_auto_debit(chain: &Chain, who: AccountNumber, token_id: u32) {
        let holder = Tokens::push_from(chain, who);
        holder.accept(token_id).get().unwrap();
        holder
            .setState(token_id, tokens::STATE_ACCEPT)
            .get()
            .unwrap();
    }

    fn token_balance(chain: &Chain, token_id: u32, who: AccountNumber) -> u64 {
        Tokens::push_from(chain, who)
            .getBalance(token_id, who)
            .get()
            .unwrap()
            .value
    }

    // Read the native rows independently of both Tally and its query service.
    // Each payout waits under its own transfer sequence, including repeated fees.
    fn waiting(chain: &Chain, token_id: u32, who: AccountNumber) -> Vec<AddressRow> {
        chain.select_chain();
        let mut prefix = psio::to_key(&(Tokens::SERVICE, tokens::ADDRESS_TABLE));
        prefix.extend(psio::to_key(&0u8));
        prefix.extend(psio::to_key(&(
            who,
            token_id,
            Wrapper::SERVICE,
            Kind::WAITING,
        )));
        let handle = KvHandle::new(DbId::Service, &prefix, KvMode::Read);
        let mut start = Vec::new();
        let mut rows = Vec::new();
        while let Some((key, bytes)) = kv_first(&handle, &start, &[]) {
            rows.push(psio::from_pssz::<AddressRow>(&bytes).unwrap());
            start = key;
            start.push(0);
        }
        rows
    }

    fn shared_from_tally(chain: &Chain, token_id: u32, who: AccountNumber) -> u64 {
        waiting(chain, token_id, who)
            .iter()
            .map(|row| row.amount)
            .sum()
    }

    fn assert_pending_tokens(
        chain: &psibase::Chain,
        token_id: u32,
        who: AccountNumber,
        expected: &str,
    ) {
        let query = format!(r#"{{ pendingTokenBalance(account: "{who}", tokenId: {token_id}) }}"#);
        let reply = tally_gql_as(chain, who, &query).unwrap();
        assert_eq!(reply["data"]["pendingTokenBalance"], expected, "{reply}");
    }

    fn take_from_tally(chain: &Chain, who: AccountNumber, token_id: u32, amount: u64) {
        let rows = waiting(chain, token_id, who);
        assert_eq!(rows.iter().map(|row| row.amount).sum::<u64>(), amount);
        let holder = Tokens::push_from(chain, who);
        holder.accept(token_id).get().unwrap();
        for row in rows {
            holder
                .transfer(
                    token_id,
                    Address::tagged(Wrapper::SERVICE, who, Kind::WAITING, row.tag),
                    Address::own(who),
                    row.amount.into(),
                    "take".into(),
                    vec![],
                    TransferFlags::NONE,
                    Terms::NONE,
                )
                .get()
                .unwrap();
        }
    }

    fn mint_gas(chain: &Chain, minter: AccountNumber, holder: AccountNumber, supply: u64) -> u32 {
        let issuer = Tokens::push_from(chain, minter);
        let token_id = issuer
            .create(Precision::new(4).unwrap(), supply.into())
            .get()
            .unwrap();
        issuer
            .mint(token_id, supply.into(), "gas".into())
            .get()
            .unwrap();
        if holder != minter {
            enable_auto_debit(chain, holder, token_id);
            issuer
                .transfer(
                    token_id,
                    Address::own(minter),
                    Address::own(holder),
                    supply.into(),
                    "gas".into(),
                    vec![],
                    TransferFlags::NONE,
                    Terms::NONE,
                )
                .get()
                .unwrap();
        }
        token_id
    }

    fn funding_address(from: AccountNumber) -> Address {
        Address::held(from, Wrapper::SERVICE, Kind::FIRST_FREE)
    }

    // The signer sets funds aside; the next Tally action spends as beneficiary.
    fn credit_tally(chain: &Chain, from: AccountNumber, token_id: u32, amount: u64, memo: &str) {
        Tokens::push_from(chain, from)
            .transfer(
                token_id,
                Address::own(from),
                funding_address(from),
                amount.into(),
                memo.into(),
                vec![],
                TransferFlags::NONE,
                Terms::TRUSTEE_WITHDRAWS | Terms::BENEFICIARY_WITHDRAWS,
            )
            .get()
            .unwrap();
    }

    fn credit_relay(chain: &Chain, from: AccountNumber, token_id: u32, amount: u64) {
        credit_tally(chain, from, token_id, amount, "relay");
    }

    fn escrow_balance(chain: &Chain, token_id: u32, address: Address) -> u64 {
        Tokens::push_from(chain, address.trustee)
            .getEscrow(token_id, address)
            .get()
            .unwrap()
            .amount
            .value
    }

    fn vault_bal(chain: &Chain, poster: AccountNumber, token_id: u32) -> u64 {
        let address = Address::tagged(
            Wrapper::SERVICE,
            Wrapper::SERVICE,
            Kind::own(2),
            poster.value,
        );
        escrow_balance(chain, token_id, address)
    }

    fn pair_address(owner: AccountNumber, asset_id: u16, token_id: u32) -> Address {
        let pool = TokenRelay::get_assert(owner, asset_id, token_id);
        Address::tagged(
            Wrapper::SERVICE,
            Wrapper::SERVICE,
            Kind::own(3),
            pool.reserve_tag,
        )
    }

    fn pair_bal(chain: &Chain, owner: AccountNumber, asset_id: u16, token_id: u32) -> u64 {
        escrow_balance(chain, token_id, pair_address(owner, asset_id, token_id))
    }

    fn post_token_pool(
        chain: &psibase::Chain,
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        reserve_tally: u64,
        reserve_tokens: u64,
    ) {
        credit_relay(chain, owner, token_id, reserve_tokens);

        Wrapper::push_from(chain, owner)
            .st_tok_relay(
                asset_id,
                token_id,
                Quantity::new(reserve_tally),
                Quantity::new(reserve_tokens),
                0,
            )
            .get()
            .unwrap();
    }

    /// The query service may not read the Tokens service's tables: the
    /// platform only lets a service read its own prefix. The pool and vault
    /// listings must get their balances through Tally instead.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_pool_and_vault_listings_do_not_read_tokens_tables(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 30_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        credit_tally(&chain, john, gas, 5_000, "cash_quote");
        Wrapper::push_from(&chain, john)
            .st_csh_qte(
                aud,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(1),
                None,
                Quantity::new(5_000),
            )
            .get()?;

        let pools = tally_gql_as(&chain, john, "{ tokenRelays { owner tokenReserve } }")?;
        assert_eq!(gql_error(&pools), "(no error)", "{pools}");
        assert_eq!(
            pools.pointer("/data/tokenRelays/0/tokenReserve"),
            Some(&serde_json::json!("1.5000")),
            "{pools}"
        );

        let vault = tally_gql(
            &chain,
            r#"{ cashVault(poster: "john") { tokenId balance } }"#,
        )?;
        assert_eq!(gql_error(&vault), "(no error)", "{vault}");
        assert_eq!(
            vault.pointer("/data/cashVault/0/balance"),
            Some(&serde_json::json!("0.5000")),
            "{vault}"
        );
        assert_eq!(
            vault
                .pointer("/data/cashVault")
                .and_then(|v| v.as_array())
                .map(|v| v.len()),
            Some(1),
            "the pool's tokens are not in the vault: {vault}"
        );

        // What is left in the wallet: 3.0000 minted, 1.5000 in the pool and
        // 0.5000 in the vault. Only the owner may ask.
        let own = tally_gql_as(
            &chain,
            john,
            &format!(r#"{{ walletBalance(account: "john", tokenId: {gas}) }}"#),
        )?;
        assert_eq!(gql_error(&own), "(no error)", "{own}");
        assert_eq!(
            own.pointer("/data/walletBalance"),
            Some(&serde_json::json!("1.0000")),
            "{own}"
        );
        let other = tally_gql(
            &chain,
            &format!(r#"{{ walletBalance(account: "john", tokenId: {gas}) }}"#),
        )?;
        assert!(gql_error(&other).contains("sign in"), "{other}");
        Ok(())
    }

    /// The swap page quotes a token pool through the query service. What it
    /// says must be what the swap then does, forward fee included.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_swap_quote_matches_the_swap(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 30_000);
        let owner = Wrapper::push_from(&chain, john);
        credit_relay(&chain, john, gas, 15_000);
        owner
            .st_tok_relay(
                aud,
                gas,
                Quantity::new(10_000),
                Quantity::new(15_000),
                100_000,
            )
            .get()?;
        owner
            .set_forward(None, aud, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        owner
            .st_crd_lne(alice, aud, Quantity::new(100_000), false)
            .get()?;

        let quote = |amount: u64, tokens_in: bool| {
            format!(
                r#"{{ tokenSwapQuote(owner: "john", assetId: {aud}, tokenId: {gas}, amount: "{amount}", tokensIn: {tokens_in}) {{ tally tokens owed }} }}"#
            )
        };
        let field = |reply: &serde_json::Value, name: &str| -> u64 {
            reply
                .pointer(&format!("/data/tokenSwapQuote/{name}"))
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| panic!("no {name}: {reply}"))
                .parse()
                .unwrap()
        };

        let buy = tally_gql_as(&chain, alice, &quote(1_000, false))?;
        assert_eq!(gql_error(&buy), "(no error)", "{buy}");
        let tokens = field(&buy, "tokens");
        let owed = field(&buy, "owed");
        assert_eq!(field(&buy, "tally"), 1_000);
        assert_eq!(tokens, 1_238, "only 900 enters the curve: {buy}");
        assert_eq!(owed, 1_112, "the 10% forward grosses the face: {buy}");
        Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(tokens),
                Quantity::new(owed),
            )
            .get()?;
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000 - tokens);
        assert_eq!(exp(&chain, john, alice, aud), owed);

        // Reprice future swaps at 2%, without resetting or funding either reserve.
        owner.st_tok_fee(aud, gas, 20_000).get()?;
        assert_eq!(
            TokenRelay::get_assert(john, aud, gas).reserve_tally.value,
            10_900
        );
        assert_eq!(pair_bal(&chain, john, aud, gas), 13_762);
        assert_eq!(shared_from_tally(&chain, gas, john), 0);
        let sell = tally_gql_as(&chain, alice, &quote(1_000, true))?;
        assert_eq!(gql_error(&sell), "(no error)", "{sell}");
        assert_eq!(field(&sell, "tokens"), 1_000);
        assert_eq!(field(&sell, "tally"), 724, "980 tokens priced: {sell}");
        assert_eq!(
            field(&sell, "owed"),
            651,
            "10% forward still applies: {sell}"
        );
        take_from_tally(&chain, alice, gas, tokens);
        credit_relay(&chain, alice, gas, 1_000);
        Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(651))
            .get()?;
        assert_eq!(exp(&chain, john, alice, aud), 1_112 - 651);
        assert_eq!(shared_from_tally(&chain, gas, john), 20);
        assert_pending_tokens(&chain, gas, john, "0.0020");
        take_from_tally(&chain, john, gas, 20);
        assert_pending_tokens(&chain, gas, john, "0.0000");
        assert_eq!(
            TokenRelay::get_assert(john, aud, gas).reserve_tally.value,
            10_900 - 724
        );
        assert_eq!(pair_bal(&chain, john, aud, gas), 13_762 + 980);
        assert_eq!(token_balance(&chain, gas, john), 15_020);
        assert_eq!(token_balance(&chain, gas, alice), 238);
        assert_eq!(token_balance(&chain, gas, Wrapper::SERVICE), 0);

        let signed_out = tally_gql(&chain, &quote(1_000, false))?;
        assert!(gql_error(&signed_out).contains("sign in"), "{signed_out}");
        let nothing = tally_gql_as(&chain, alice, &quote(0, false))?;
        assert!(gql_error(&nothing).contains("positive"), "{nothing}");
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_out_and_in_gas_usd(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 10_000_000);
        credit_tally(&chain, bob, gas, 5_000_000, "cash_quote");

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(1_000_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(5_000_000),
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::In(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(0),
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .cash_out(
                bob,
                usd,
                gas,
                Quantity::new(1_000_000),
                Quantity::new(1_000_000),
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 1_000_000);
        assert_eq!(shared_from_tally(&chain, gas, alice), 1_000_000);
        assert_eq!(vault_bal(&chain, bob, gas), 4_000_000);
        take_from_tally(&chain, alice, gas, 1_000_000);

        credit_tally(&chain, alice, gas, 1_000_000, "cash_in");
        Wrapper::push_from(&chain, alice)
            .cash_in(
                bob,
                usd,
                gas,
                Quantity::new(1_000_000),
                Quantity::new(1_000_000),
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(vault_bal(&chain, bob, gas), 5_000_000);
        assert_eq!(token_balance(&chain, gas, bob), 5_000_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_out_non_one_to_one(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 10_000_000);
        credit_tally(&chain, bob, gas, 5_000_000, "cash_quote");
        // 1 USD raw → 2 gas raw
        let rate = RATE_SCALE * 2;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                rate,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(5_000_000),
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .cash_out(
                bob,
                usd,
                gas,
                Quantity::new(100_000),
                Quantity::new(200_000),
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100_000);
        assert_eq!(shared_from_tally(&chain, gas, alice), 200_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_in_buys_usd_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, alice, 500_000);

        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::In(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(0),
            )
            .get()?;
        credit_tally(&chain, alice, gas, 500_000, "cash_in");
        Wrapper::push_from(&chain, alice)
            .cash_in(
                bob,
                usd,
                gas,
                Quantity::new(500_000),
                Quantity::new(500_000),
            )
            .get()?;
        // Alice paid gas from her credit to Tally; Bob owes Alice USD. Gas stays in Bob's vault.
        assert_eq!(exp(&chain, alice, bob, usd), 500_000);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(vault_bal(&chain, bob, gas), 500_000);
        assert_eq!(token_balance(&chain, gas, bob), 0);
        Ok(())
    }

    /// There is no standalone vault deposit. A cash quote funds its poster's
    /// vault from the credit they gave Tally, and a `cash_in` takes the
    /// seller's tokens from theirs.
    #[psibase::test_case(packages("Tally"))]
    fn test_cash_quote_funds_the_vault_and_cash_in_takes_credit(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 1_000);
        give_tokens(&chain, bob, alice, gas, 300);

        let post = |direction: CashDirection, fund: u64| {
            Wrapper::push_from(&chain, bob)
                .st_csh_qte(
                    usd,
                    gas,
                    direction,
                    0.into(),
                    RATE_SCALE,
                    Quantity::new(1_000),
                    None,
                    Quantity::new(fund),
                )
                .get()
        };

        // Funding with nothing credited fails, and leaves no quote behind.
        assert!(post(CashDirection::Out(()), 500).is_err());
        assert!(crate::tables::CashQuoteTab::read()
            .get_index_pk()
            .get(&(bob, usd, gas, true))
            .is_none());

        // The credit becomes the vault when the quote is posted.
        credit_tally(&chain, bob, gas, 500, "cash_quote");
        post(CashDirection::Out(()), 500)?;
        assert_eq!(vault_bal(&chain, bob, gas), 500);
        assert_eq!(token_balance(&chain, gas, bob), 200);

        // Posting again with an amount tops the vault up. Zero adds none.
        credit_tally(&chain, bob, gas, 100, "cash_quote");
        post(CashDirection::Out(()), 100)?;
        assert_eq!(vault_bal(&chain, bob, gas), 600);
        post(CashDirection::Out(()), 0)?;
        assert_eq!(vault_bal(&chain, bob, gas), 600);

        // An in quote pays nothing out, so it takes no deposit.
        credit_tally(&chain, bob, gas, 100, "cash_quote");
        assert!(post(CashDirection::In(()), 100).is_err());
        assert_eq!(vault_bal(&chain, bob, gas), 600);
        post(CashDirection::In(()), 0)?;

        // Selling into an in quote takes the credit, not a vault.
        let sell = || {
            Wrapper::push_from(&chain, alice)
                .cash_in(bob, usd, gas, Quantity::new(300), Quantity::new(0))
                .get()
        };
        assert!(sell().is_err(), "nothing was credited to Tally");
        credit_tally(&chain, alice, gas, 300, "cash_in");
        sell()?;
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(vault_bal(&chain, bob, gas), 900);
        assert_eq!(exp(&chain, alice, bob, usd), 300);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_out_requires_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 1_000_000);
        enable_auto_debit(&chain, alice, gas);

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(0),
            )
            .get()?;
        let err = Wrapper::push_from(&chain, alice)
            .cash_out(
                bob,
                usd,
                gas,
                Quantity::new(100_000),
                Quantity::new(100_000),
            )
            .get()
            .unwrap_err();
        assert!(
            err.to_string().contains("insufficient balance"),
            "got {err}"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_in_requires_a_credit(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, alice, 100_000);

        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::In(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(0),
            )
            .get()?;
        // The tokens are in Alice's wallet. Selling them takes a credit to
        // Tally, and she has made none.
        let err = Wrapper::push_from(&chain, alice)
            .cash_in(
                bob,
                usd,
                gas,
                Quantity::new(100_000),
                Quantity::new(100_000),
            )
            .get()
            .unwrap_err();
        assert!(
            err.to_string().contains("insufficient balance"),
            "got {err}"
        );
        assert_eq!(token_balance(&chain, gas, alice), 100_000);
        assert_eq!(vault_bal(&chain, bob, gas), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_withdraw_returns_tokens(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let gas = mint_gas(&chain, bob, bob, 1_000_000);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        credit_tally(&chain, bob, gas, 400_000, "cash_quote");
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(1),
                None,
                Quantity::new(400_000),
            )
            .get()?;
        assert_eq!(vault_bal(&chain, bob, gas), 400_000);
        assert_eq!(token_balance(&chain, gas, bob), 600_000);

        Wrapper::push_from(&chain, bob)
            .csh_wd(gas, Quantity::new(400_000))
            .get()?;
        assert_eq!(vault_bal(&chain, bob, gas), 0);
        assert_eq!(shared_from_tally(&chain, gas, bob), 400_000);
        take_from_tally(&chain, bob, gas, 400_000);
        assert_eq!(token_balance(&chain, gas, bob), 1_000_000);
        Ok(())
    }

    /// A cash-out credits the taker. Debiting that credit is the taker's choice.
    #[psibase::test_case(packages("Tally"))]
    fn test_cash_out_credits_without_debit(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 1_000_000);
        credit_tally(&chain, bob, gas, 500_000, "cash_quote");
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(100_000), true)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(100_000),
                None,
                Quantity::new(500_000),
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .cash_out(
                bob,
                usd,
                gas,
                Quantity::new(100_000),
                Quantity::new(100_000),
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100_000);
        assert_eq!(shared_from_tally(&chain, gas, alice), 100_000);
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(vault_bal(&chain, bob, gas), 400_000);
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, 0);
        assert_eq!(
            CashQuote::get_assert(bob, usd, gas, true).remaining.value,
            0
        );
        Ok(())
    }

    /// Withdrawing the vault credits the poster even when auto-debit is off.
    #[psibase::test_case(packages("Tally"))]
    fn test_cash_withdraw_credits_without_debit(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        let gas = mint_gas(&chain, bob, bob, 1_000_000);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        credit_tally(&chain, bob, gas, 400_000, "cash_quote");
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(1),
                None,
                Quantity::new(400_000),
            )
            .get()?;
        Tokens::push_from(&chain, bob)
            .setState(gas, tokens::STATE_ASK)
            .get()?;

        Wrapper::push_from(&chain, bob)
            .csh_wd(gas, Quantity::new(400_000))
            .get()?;
        assert_eq!(vault_bal(&chain, bob, gas), 0);
        assert_eq!(shared_from_tally(&chain, gas, bob), 400_000);
        assert_eq!(token_balance(&chain, gas, bob), 600_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_cash_james_friends(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let james = account!("james");
        chain.new_account(james).unwrap();
        let gas = mint_gas(&chain, james, james, 1_000_000);
        credit_tally(&chain, james, gas, 400_000, "cash_quote");

        // james friend Bob comes along
        let bob = account!("bob");
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Out: 1 USD → 0.1 gas. Fair reverse is 1 gas → 10 USD.
        let out_rate = RATE_SCALE / 10;
        // In: 1 gas → 9 USD (10% worse than the reverse).
        let in_rate = RATE_SCALE * 9;

        // James lists a rate he's willing to sell his gas tokens for USD.
        Wrapper::push_from(&chain, james)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                out_rate,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(400_000),
            )
            .get()?;
        assert_eq!(vault_bal(&chain, james, gas), 400_000);
        assert_eq!(token_balance(&chain, gas, james), 600_000);

        // James gives his friend Bob a credit line so he can access funds
        Wrapper::push_from(&chain, james)
            .st_crd_lne(bob, usd, 10_000.into(), false)
            .get()?;

        // Bob can now access the gas token with only his credit line
        Wrapper::push_from(&chain, bob)
            .cash_out(james, usd, gas, 5_000.into(), 500.into())
            .get()?;

        assert_eq!(shared_from_tally(&chain, gas, bob), 500);
        assert_eq!(exp(&chain, james, bob, usd), 5_000);
        assert_eq!(vault_bal(&chain, james, gas), 399_500);
        take_from_tally(&chain, bob, gas, 500);

        // James allows his friend to send it back, but only at a 10% worse rate.
        Wrapper::push_from(&chain, james)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::In(()),
                0.into(),
                in_rate,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(0),
            )
            .get()?;

        credit_tally(&chain, bob, gas, 500, "cash_in");

        Wrapper::push_from(&chain, bob)
            .cash_in(james, usd, gas, 500.into(), 4_500.into())
            .get()?;

        assert_eq!(token_balance(&chain, gas, bob), 0);
        assert_eq!(vault_bal(&chain, bob, gas), 0);
        assert_eq!(vault_bal(&chain, james, gas), 400_000);
        assert_eq!(exp(&chain, james, bob, usd), 500);

        Ok(())
    }

    fn invite_payload(seed: u8) -> Vec<u8> {
        psio::to_pssz(&psibase::services::invite::InvPayload {
            fingerprint: vec![seed; 32],
            secret: String::new(),
        })
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_claim_extends_credit_line(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 42u32;
        let limit = Quantity::new(10_000);

        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(1),
                1,
                usd,
                limit,
                false,
                Quantity::new(0),
            )
            .get()?;

        let stored = TallyInvite::get_assert(invite_id);
        assert_eq!(stored.inviter, alice);
        assert_eq!(stored.asset_id, usd);
        assert_eq!(stored.limit.value, limit.value);
        assert_eq!(TallyInvite::list_by_inviter(alice).len(), 1);
        assert!(Pair::line(alice, bob, usd).is_none());

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;

        let line = Pair::line(alice, bob, usd).unwrap();
        assert_eq!(line.limit.value, limit.value);
        assert!(!line.deplete_on_debit);

        // The hook sender is invite. The row still names Alice, who lined Bob.
        let lines = activity_nodes(&chain, alice)
            .into_iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("credit_line"))
            .collect::<Vec<_>>();
        assert!(
            !lines.is_empty()
                && lines
                    .iter()
                    .all(|row| row.get("actor").and_then(|a| a.as_str()) == Some("alice")),
            "invite hook recorded the submitter, not the inviter: {lines:?}"
        );
        let stored = TallyInvite::get_assert(invite_id);
        assert_eq!(stored.claimed_by, Some(bob));
        assert_eq!(TallyInvite::list_by_inviter(alice).len(), 1);

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;
        assert_eq!(
            Pair::line(alice, bob, usd).unwrap().limit.value,
            limit.value
        );
        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, carol)
            .get()?;
        assert!(Pair::line(alice, carol, usd).is_none());
        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_claim_skips_existing_credit_line(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(bob, usd, Quantity::new(1), true)
            .get()?;

        let invite_id = 7u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(2),
                1,
                usd,
                Quantity::new(99_000),
                false,
                Quantity::new(0),
            )
            .get()?;

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;

        let line = Pair::line(alice, bob, usd).unwrap();
        assert_eq!(line.limit.value, 1);
        assert!(line.deplete_on_debit);

        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, carol)
            .get()?;
        assert!(Pair::line(alice, carol, usd).is_none());
        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_deposit_only_books_a_debt_at_claim(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 11u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(7),
                1,
                usd,
                Quantity::new(0),
                false,
                Quantity::new(5_000),
            )
            .get()?;

        // Nothing is booked until someone claims.
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        let hook = psibase::services::invite::Wrapper::SERVICE;
        Wrapper::push_from(&chain, hook)
            .onInvAccept(invite_id, bob)
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 5_000);
        assert!(Pair::line(alice, bob, usd).is_none());
        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        // A repeat claim and a second claimee book nothing more.
        Wrapper::push_from(&chain, hook)
            .onInvAccept(invite_id, bob)
            .get()?;
        Wrapper::push_from(&chain, hook)
            .onInvAccept(invite_id, carol)
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 5_000);
        assert_eq!(exp(&chain, carol, alice, usd), 0);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_deposit_and_line_stack(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 12u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(8),
                1,
                usd,
                Quantity::new(10_000),
                false,
                Quantity::new(5_000),
            )
            .get()?;

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;

        // Alice owes Bob the deposit, and Bob may still draw on her line.
        assert_eq!(exp(&chain, bob, alice, usd), 5_000);
        assert_eq!(Pair::line(alice, bob, usd).unwrap().limit.value, 10_000);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_deposit_nets_against_what_the_claimee_owes(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // Bob already owes Alice 2_000.
        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(2_000), None)
            .get()?;

        let invite_id = 13u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(9),
                1,
                usd,
                Quantity::new(0),
                false,
                Quantity::new(5_000),
            )
            .get()?;
        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;

        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 3_000);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_needs_a_line_or_a_deposit(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        chain.new_account(alice).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let result = Wrapper::push_from(&chain, alice)
            .cr_invite(
                14,
                invite_payload(10),
                1,
                usd,
                Quantity::new(0),
                false,
                Quantity::new(0),
            )
            .get();
        assert!(result.is_err());
        assert!(TallyInvite::list_by_inviter(alice).is_empty());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_rejects_num_accounts_other_than_one(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        chain.new_account(alice).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let result = Wrapper::push_from(&chain, alice)
            .cr_invite(
                1,
                invite_payload(5),
                2,
                usd,
                Quantity::new(5_000),
                false,
                Quantity::new(0),
            )
            .get();
        assert!(result.is_err());
        assert!(TallyInvite::list_by_inviter(alice).is_empty());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_hook_rejects_non_invite_sender(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 9u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(3),
                1,
                usd,
                Quantity::new(5_000),
                false,
                Quantity::new(0),
            )
            .get()?;

        let result = Wrapper::push_from(&chain, alice)
            .onInvAccept(invite_id, bob)
            .get();
        assert!(result.is_err());
        assert!(Pair::line(alice, bob, usd).is_none());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_revoke(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 11u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(4),
                1,
                usd,
                Quantity::new(5_000),
                false,
                Quantity::new(0),
            )
            .get()?;

        let result = Wrapper::push_from(&chain, bob).rm_invite(invite_id).get();
        assert!(result.is_err());

        Wrapper::push_from(&chain, alice)
            .rm_invite(invite_id)
            .get()?;
        assert!(TallyInviteTable::read()
            .get_index_pk()
            .get(&invite_id)
            .is_none());

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;
        assert!(Pair::line(alice, bob, usd).is_none());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invite_rm_after_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let invite_id = 13u32;
        Wrapper::push_from(&chain, alice)
            .cr_invite(
                invite_id,
                invite_payload(6),
                1,
                usd,
                Quantity::new(5_000),
                false,
                Quantity::new(0),
            )
            .get()?;

        Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
            .onInvAccept(invite_id, bob)
            .get()?;
        assert_eq!(TallyInvite::get_assert(invite_id).claimed_by, Some(bob));

        Wrapper::push_from(&chain, alice)
            .rm_invite(invite_id)
            .get()?;
        assert!(TallyInviteTable::read()
            .get_index_pk()
            .get(&invite_id)
            .is_none());
        assert_eq!(Pair::line(alice, bob, usd).unwrap().limit.value, 5_000);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_book_auth_creditor_books_deposit(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_bk_ath(bob, usd, Quantity::new(10_000), None)
            .get()?;
        let auth = BookAuth::get_assert(alice, bob, usd);
        assert_eq!(auth.remaining.value, 10_000);

        Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(3_000), "dinner".into())
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 3_000);
        assert_eq!(BookAuth::get_assert(alice, bob, usd).remaining.value, 7_000);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_book_auth_revoke_and_expiry(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_bk_ath(bob, usd, Quantity::new(5_000), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(100), "".into())
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);

        Wrapper::push_from(&chain, alice)
            .rm_bk_ath(bob, usd)
            .get()?;
        assert!(BookAuth::get(alice, bob, usd).is_none());
        assert!(Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(100), "".into())
            .get()
            .is_err());

        Wrapper::push_from(&chain, alice)
            .st_bk_ath(
                bob,
                usd,
                Quantity::new(5_000),
                Some(TimePointSec::from_ticks(1)),
            )
            .get()?;
        assert!(Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(100), "".into())
            .get()
            .is_err());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_book_auth_nets_reverse(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(2_000), None)
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 2_000);

        Wrapper::push_from(&chain, alice)
            .st_bk_ath(bob, usd, Quantity::new(5_000), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .book(alice, usd, Quantity::new(2_000), "tab".into())
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        Ok(())
    }

    /// A claim offer's face budget is spent on each take and stays at 0 so it
    /// can be topped up. The line cap is separate.
    #[psibase::test_case(packages("Tally"))]
    fn test_claim_offer_remaining_caps_and_tops_up(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let peter = account!("peter");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(peter).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .deposit(alice, usd, Quantity::new(1_000), None)
            .get()?;
        Wrapper::push_from(&chain, peter)
            .st_crd_lne(bob, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(peter, usd, Quantity::new(0), false)
            .get()?;
        assert!(Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(0),
                None
            )
            .get()
            .is_err());
        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(400),
                None,
            )
            .get()?;

        assert!(Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(401), Quantity::new(0))
            .get()
            .is_err());
        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(400), Quantity::new(0))
            .get()?;
        assert_eq!(
            ClaimOffer::get_assert(peter, ClaimOffer::GLOBAL, usd, ClaimSide::Buy(()))
                .remaining
                .value,
            0
        );
        assert!(Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(1), Quantity::new(0))
            .get()
            .is_err());

        Wrapper::push_from(&chain, peter)
            .set_claim(
                None,
                usd,
                ClaimSide::Buy(()),
                Quantity::new(0),
                0,
                Quantity::new(600),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .sell_claim(peter, bob, usd, Quantity::new(600), Quantity::new(0))
            .get()?;
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        assert_eq!(exp(&chain, peter, bob, usd), 1_000);
        assert_eq!(
            ClaimOffer::get_assert(peter, ClaimOffer::GLOBAL, usd, ClaimSide::Buy(()))
                .remaining
                .value,
            0
        );
        Wrapper::push_from(&chain, peter)
            .rm_claim(None, usd, ClaimSide::Buy(()))
            .get()?;
        assert!(crate::tables::ClaimOfferTab::read()
            .get_index_pk()
            .get(&(peter, ClaimOffer::GLOBAL, usd, ClaimOffer::BUY))
            .is_none());
        Ok(())
    }

    /// Cash quotes spend the taker's input and keep a zero row for a top-up.
    #[psibase::test_case(packages("Tally"))]
    fn test_cash_quote_remaining_caps_and_tops_up(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, bob, bob, 1_000);
        credit_tally(&chain, bob, gas, 1_000, "cash_quote");
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        assert!(Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(0),
                None,
                Quantity::new(0)
            )
            .get()
            .is_err());
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(100),
                None,
                Quantity::new(1_000),
            )
            .get()?;

        assert!(Wrapper::push_from(&chain, alice)
            .cash_out(bob, usd, gas, Quantity::new(101), Quantity::new(0),)
            .get()
            .is_err());
        Wrapper::push_from(&chain, alice)
            .cash_out(bob, usd, gas, Quantity::new(100), Quantity::new(100))
            .get()?;
        assert_eq!(
            CashQuote::get_assert(bob, usd, gas, true).remaining.value,
            0
        );
        assert!(Wrapper::push_from(&chain, alice)
            .cash_out(bob, usd, gas, Quantity::new(1), Quantity::new(0))
            .get()
            .is_err());

        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(50),
                None,
                Quantity::new(0),
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .cash_out(bob, usd, gas, Quantity::new(50), Quantity::new(50))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 150);
        assert_eq!(
            CashQuote::get_assert(bob, usd, gas, true).remaining.value,
            0
        );
        assert_eq!(shared_from_tally(&chain, gas, alice), 150);
        take_from_tally(&chain, alice, gas, 150);

        credit_tally(&chain, alice, gas, 80, "cash_in");
        Wrapper::push_from(&chain, bob)
            .st_csh_qte(
                usd,
                gas,
                CashDirection::In(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(80),
                None,
                Quantity::new(0),
            )
            .get()?;
        assert!(Wrapper::push_from(&chain, alice)
            .cash_in(bob, usd, gas, Quantity::new(81), Quantity::new(0))
            .get()
            .is_err());
        Wrapper::push_from(&chain, alice)
            .cash_in(bob, usd, gas, Quantity::new(80), Quantity::new(80))
            .get()?;
        assert_eq!(
            CashQuote::get_assert(bob, usd, gas, false).remaining.value,
            0
        );
        Ok(())
    }

    fn pin(chain: &psibase::Chain, seconds: i64) {
        chain.start_block_at(block_time_from_seconds(seconds).expect("valid block time"));
    }

    fn pay_row(id: u32) -> PayAuth {
        PayAuthTab::read().get_index_pk().get(&id).unwrap()
    }

    fn schedule(
        chain: &psibase::Chain,
        payer: AccountNumber,
        payee: AccountNumber,
        asset: u16,
        amount: u64,
        max_spend: u64,
        period: u32,
        next_due: i64,
        ends_at: i64,
    ) -> u32 {
        Wrapper::push_from(chain, payer)
            .st_pay_ath(
                payee,
                asset,
                Quantity::new(amount),
                Quantity::new(max_spend),
                period,
                TimePointSec::from_ticks(next_due),
                TimePointSec::from_ticks(ends_at),
            )
            .get()
            .unwrap()
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_create_rejects(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        assert_eq!(
            InitTable::read()
                .get_index_pk()
                .get(&())
                .unwrap()
                .next_pay_auth_id,
            1
        );
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let now = TimePointSec::from_ticks(1_700_000_000);
        pin(&chain, now.ticks());

        let rejected = Wrapper::push_from(&chain, alice).st_pay_ath(
            alice,
            usd,
            Quantity::new(100),
            Quantity::new(100),
            100,
            now,
            never(),
        );
        assert!(rejected.get().is_err());

        let rejected = Wrapper::push_from(&chain, alice).st_pay_ath(
            bob,
            usd,
            Quantity::new(0),
            Quantity::new(100),
            100,
            now,
            never(),
        );
        assert!(rejected.get().is_err());

        let rejected = Wrapper::push_from(&chain, alice).st_pay_ath(
            bob,
            usd,
            Quantity::new(100),
            Quantity::new(50),
            100,
            now,
            never(),
        );
        assert!(rejected.get().is_err());

        let rejected = Wrapper::push_from(&chain, alice).st_pay_ath(
            bob,
            usd,
            Quantity::new(100),
            Quantity::new(100),
            0,
            now,
            never(),
        );
        assert!(rejected.get().is_err());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_pays_due_period_without_sliding(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, 100, 100, 100, START, 0);
        assert_eq!(id, 1);

        pin(&chain, START + 40);
        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        assert_eq!(pay_row(id).next_due.ticks(), START + 100);

        let early = Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id));
        assert!(early.get().is_err());
        assert_eq!(pay_row(id).next_due.ticks(), START + 100);
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_stacked_periods_pay_one_at_a_time(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, 100, 100, 100, START - 250, 0);

        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        assert_eq!(pay_row(id).next_due.ticks(), START - 150);

        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 200);
        assert_eq!(pay_row(id).next_due.ticks(), START - 50);

        Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 300);
        assert_eq!(pay_row(id).next_due.ticks(), START + 50);

        let extra = Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id));
        assert!(extra.get().is_err());
        assert_eq!(exp(&chain, bob, alice, usd), 300);
        assert_eq!(pay_row(id).next_due.ticks(), START + 50);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_rejects_bad_path(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        let dave = account!("dave");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        chain.new_account(dave).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        Wrapper::push_from(&chain, dave)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(dave, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .set_forward(Some(bob), usd, Quantity::new(10), 0, None, true)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, 100, 100, 100, START, 0);

        let wrong_payee = Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(carol, usd)], id));
        assert!(wrong_payee.get().is_err());
        let wrong_asset = Wrapper::push_from(&chain, alice)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, aud)], id));
        assert!(wrong_asset.get().is_err());
        let over_ceiling = Wrapper::push_from(&chain, alice).run_pay_ath(
            id,
            seal_auth(&chain, alice, vec![hop(dave, usd), hop(bob, usd)], id),
        );
        assert!(over_ceiling.get().is_err());

        assert_eq!(pay_row(id).next_due.ticks(), START);
        assert_eq!(exp(&chain, dave, alice, usd), 0);
        assert_eq!(exp(&chain, bob, dave, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_payee_runs_third_party_cannot(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, 100, 100, 100, START, 0);

        let third = Wrapper::push_from(&chain, carol)
            .run_pay_ath(id, seal_auth(&chain, carol, vec![hop(bob, usd)], id));
        assert!(third.get().is_err());
        let third_cancel = Wrapper::push_from(&chain, carol).rm_pay_ath(id, true);
        assert!(third_cancel.get().is_err());
        assert_eq!(pay_row(id).next_due.ticks(), START);

        Wrapper::push_from(&chain, bob)
            .run_pay_ath(id, seal_auth(&chain, alice, vec![hop(bob, usd)], id))
            .get()?;
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        assert_eq!(exp(&chain, alice, bob, usd), 0);
        // Bob submitted. The hop still names Alice, who was drawn.
        let draws = activity_nodes(&chain, alice)
            .into_iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("path_draw"))
            .collect::<Vec<_>>();
        assert!(!draws.is_empty(), "payee-run emitted no path_draw rows");
        assert!(
            draws
                .iter()
                .all(|row| row.get("actor").and_then(|a| a.as_str()) == Some("alice")),
            "path_draw recorded the submitter, not the payer: {draws:?}"
        );
        Ok(())
    }

    /// Bob runs Alice's payment through Carol. Alice's feed only has hop 0.
    /// Carol's copy is the hop that drew her line, and that row still names Alice.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_payee_runs_later_hop_names_payer(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(carol, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .set_forward(Some(bob), usd, Quantity::new(0), 0, None, true)
            .get()?;
        // The payee routes this, so Alice must know the first hop: a 0 line is enough.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(carol, usd, Quantity::new(0), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, 100, 100, 100, START, 0);

        Wrapper::push_from(&chain, bob)
            .run_pay_ath(
                id,
                seal_auth(&chain, alice, vec![hop(carol, usd), hop(bob, usd)], id),
            )
            .get()?;
        assert_eq!(exp(&chain, carol, alice, usd), 100);
        assert_eq!(exp(&chain, bob, carol, usd), 100);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        let mut draws = Vec::new();
        for who in [alice, carol, bob] {
            draws.extend(
                activity_nodes(&chain, who)
                    .into_iter()
                    .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("path_draw")),
            );
        }
        assert!(
            !draws.is_empty(),
            "payee-run through a middle hop emitted no path_draw rows"
        );
        assert!(
            draws
                .iter()
                .all(|row| row.get("actor").and_then(|a| a.as_str()) == Some("alice")),
            "a later hop named the middleman or the submitter, not the payer: {draws:?}"
        );
        let carol_hops = activity_nodes(&chain, carol)
            .into_iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("path_draw"))
            .collect::<Vec<_>>();
        assert_eq!(
            carol_hops.len(),
            2,
            "Carol should see both hops: {carol_hops:?}"
        );
        assert!(
            carol_hops.iter().any(|row| {
                row.get("counterparty").and_then(|c| c.as_str()) == Some("bob")
                    && row.get("actor").and_then(|a| a.as_str()) == Some("alice")
            }),
            "the hop that drew Carol named someone else: {carol_hops:?}"
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_cancel_deletes_without_paying(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let due = schedule(&chain, alice, bob, usd, 100, 100, 100, START, 0);
        let blocked = Wrapper::push_from(&chain, alice).rm_pay_ath(due, false);
        assert!(blocked.get().is_err());
        assert!(pay_row(due).id == due);
        assert_eq!(exp(&chain, bob, alice, usd), 0);

        Wrapper::push_from(&chain, bob)
            .rm_pay_ath(due, true)
            .get()?;
        assert!(PayAuth::get(due).is_none());
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        let gone = Wrapper::push_from(&chain, alice)
            .run_pay_ath(due, seal_auth(&chain, alice, vec![hop(bob, usd)], due));
        assert!(gone.get().is_err());

        let payer_cancels = schedule(&chain, alice, bob, usd, 100, 100, 100, START + 500, 0);
        Wrapper::push_from(&chain, alice)
            .rm_pay_ath(payer_cancels, false)
            .get()?;
        assert!(PayAuth::get(payer_cancels).is_none());

        let payee_cancels = schedule(&chain, alice, bob, usd, 100, 100, 100, START + 500, 0);
        Wrapper::push_from(&chain, bob)
            .rm_pay_ath(payee_cancels, false)
            .get()?;
        assert!(PayAuth::get(payee_cancels).is_none());

        let ending = schedule(&chain, alice, bob, usd, 100, 100, 100, START, START + 50);
        Wrapper::push_from(&chain, alice)
            .run_pay_ath(
                ending,
                seal_auth(&chain, alice, vec![hop(bob, usd)], ending),
            )
            .get()?;
        assert_eq!(pay_row(ending).next_due.ticks(), START + 100);
        let after_end = Wrapper::push_from(&chain, alice).run_pay_ath(
            ending,
            seal_auth(&chain, alice, vec![hop(bob, usd)], ending),
        );
        assert!(after_end.get().is_err());
        Wrapper::push_from(&chain, alice)
            .rm_pay_ath(ending, false)
            .get()?;
        assert!(PayAuth::get(ending).is_none());
        assert_eq!(exp(&chain, bob, alice, usd), 100);
        Ok(())
    }

    /// A round trip through the sender must not burn a depleting line.
    ///
    /// Carol's global forward unwinds the draw, so the books would net to
    /// zero while `remaining` stayed spent.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_cannot_round_trip_through_sender(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(carol).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(100), true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        let err = Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(carol, usd), hop(alice, usd)],
                    Quantity::new(100),
                ),
                Quantity::new(100),
                Quantity::new(0),
                None,
            )
            .get()
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("path cannot route back through the sender"),
            "got {err}"
        );
        assert_eq!(exp(&chain, carol, alice, usd), 0);
        assert_eq!(exp(&chain, alice, carol, usd), 0);
        assert_eq!(Pair::line(carol, alice, usd).unwrap().remaining.value, 100);
        Ok(())
    }

    /// Alice can end a path on herself once the asset has changed. Bob's rate
    /// sizes the return. Both claims stay. The same asset, or a hop after
    /// Alice, still fails.
    #[psibase::test_case(packages("Tally"))]
    fn test_path_return_to_sender_in_another_asset(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        for a in [alice, bob, carol] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(bob, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(10_000),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, bob)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;

        let onward = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(bob, aud), hop(alice, usd), hop(carol, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(0),
            None,
        );
        assert!(onward
            .trace
            .error_text()
            .unwrap_or_else(|| "".to_string())
            .contains("path cannot route back through the sender"));
        let same = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(bob, usd), hop(alice, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(0),
            None,
        );
        assert!(same
            .trace
            .error_text()
            .unwrap_or_else(|| "".to_string())
            .contains("path cannot route back through the sender"));
        assert_eq!(exp(&chain, bob, alice, aud), 0);
        assert_eq!(exp(&chain, alice, bob, usd), 0);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(bob, aud), hop(alice, usd)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1_000),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, alice, aud), 1_000);
        assert_eq!(exp(&chain, alice, bob, usd), 1_000);
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(exp(&chain, carol, alice, usd), 0);
        let pays: Vec<_> = activity_nodes(&chain, alice)
            .into_iter()
            .filter(|n| n.get("kind").and_then(|k| k.as_str()) == Some("path_pay"))
            .collect();
        assert_eq!(
            pays.len(),
            1,
            "a return to the sender is one payment: {pays:?}"
        );
        assert_eq!(
            pays[0].get("amount").and_then(|v| v.as_str()),
            Some("0.1000")
        );
        assert_eq!(
            pays[0].get("netted").and_then(|v| v.as_str()),
            Some("0.1000")
        );
        // Actor stays Alice on both hops. Memo is the hop debtor. The return
        // credits Alice, so that hop's debtor is Bob, not her.
        let draws = activity_nodes(&chain, alice)
            .into_iter()
            .filter(|n| n.get("kind").and_then(|k| k.as_str()) == Some("path_draw"))
            .collect::<Vec<_>>();
        assert_eq!(draws.len(), 2, "return path has two hops: {draws:?}");
        assert!(
            draws
                .iter()
                .all(|n| n.get("actor").and_then(|a| a.as_str()) == Some("alice")),
            "path_draw actor must stay the payer: {draws:?}"
        );
        assert!(
            draws.iter().any(|n| {
                n.get("memo").and_then(|m| m.as_str()) == Some("alice")
                    && n["assetId"].as_u64() == Some(u64::from(aud))
            }),
            "hop 0 should name Alice as the debtor: {draws:?}"
        );
        assert!(
            draws.iter().any(|n| {
                n.get("memo").and_then(|m| m.as_str()) == Some("bob")
                    && n["assetId"].as_u64() == Some(u64::from(usd))
            }),
            "the return hop should name Bob as the debtor, not Alice: {draws:?}"
        );
        let bob_return = activity_nodes(&chain, bob)
            .into_iter()
            .filter(|n| {
                n.get("kind").and_then(|k| k.as_str()) == Some("path_draw")
                    && n.get("memo").and_then(|m| m.as_str()) == Some("bob")
            })
            .collect::<Vec<_>>();
        assert!(
            !bob_return.is_empty()
                && bob_return
                    .iter()
                    .all(|n| n.get("actor").and_then(|a| a.as_str()) == Some("alice")),
            "middleman hop named the hop debtor as actor: {bob_return:?}"
        );
        Ok(())
    }

    /// A cycle that returns to the payer is not one authorized period.
    ///
    /// `max_spend` is the most that period may draw the payer. Repeating
    /// Bob in `[Bob, Carol, Alice, Bob]` would draw Alice twice, so the
    /// run must fail and leave the books untouched.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_cycle_does_not_draw_payer_twice(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        const AMOUNT: u64 = 100;

        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(AMOUNT * 2), true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(bob, usd, Quantity::new(AMOUNT), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .deposit(carol, usd, Quantity::new(AMOUNT), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .set_forward(Some(carol), usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .set_forward(Some(alice), usd, Quantity::new(0), 0, None, false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_forward(Some(bob), usd, Quantity::new(0), 0, None, false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, AMOUNT, AMOUNT, 100, START, 0);

        let cycled = Wrapper::push_from(&chain, bob).run_pay_ath(
            id,
            seal_auth(
                &chain,
                alice,
                vec![
                    hop(bob, usd),
                    hop(carol, usd),
                    hop(alice, usd),
                    hop(bob, usd),
                ],
                id,
            ),
        );
        assert!(cycled.get().is_err());
        assert_eq!(pay_row(id).next_due.ticks(), START);
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(exp(&chain, carol, alice, usd), AMOUNT);
        assert_eq!(exp(&chain, carol, bob, usd), 0);
        assert_eq!(
            Pair::line(bob, alice, usd).unwrap().remaining.value,
            AMOUNT * 2
        );
        Ok(())
    }

    /// `[Carol, Dave, Alice, Bob]` does not repeat a creditor, but it draws
    /// the payer onto Carol and then draws the payer's line to Dave.
    #[psibase::test_case(packages("Tally"))]
    fn test_pay_auth_return_through_payer_does_not_draw_twice(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let carol = account!("carol");
        let dave = account!("dave");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        chain.new_account(carol).unwrap();
        chain.new_account(dave).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        const AMOUNT: u64 = 100;

        Wrapper::push_from(&chain, carol)
            .st_crd_lne(alice, usd, Quantity::new(AMOUNT), true)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(carol, usd, Quantity::new(AMOUNT), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(dave, usd, Quantity::new(AMOUNT), true)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(alice, usd, Quantity::new(AMOUNT), true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .set_forward(Some(dave), usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .set_forward(Some(alice), usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .set_forward(Some(bob), usd, Quantity::new(0), 0, None, true)
            .get()?;
        // The payee routes this, so Alice must know the first hop.
        Wrapper::push_from(&chain, alice)
            .st_crd_lne(carol, usd, Quantity::new(0), false)
            .get()?;

        const START: i64 = 1_700_000_000;
        pin(&chain, START);
        let id = schedule(&chain, alice, bob, usd, AMOUNT, AMOUNT, 100, START, 0);

        let err = Wrapper::push_from(&chain, bob)
            .run_pay_ath(
                id,
                seal_auth(
                    &chain,
                    alice,
                    vec![
                        hop(carol, usd),
                        hop(dave, usd),
                        hop(alice, usd),
                        hop(bob, usd),
                    ],
                    id,
                ),
            )
            .get()
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("path cannot route back through the sender"),
            "got {err}"
        );
        assert_eq!(pay_row(id).next_due.ticks(), START);
        assert_eq!(exp(&chain, carol, alice, usd), 0);
        assert_eq!(exp(&chain, dave, carol, usd), 0);
        assert_eq!(exp(&chain, alice, dave, usd), 0);
        assert_eq!(exp(&chain, bob, alice, usd), 0);
        assert_eq!(
            Pair::line(carol, alice, usd).unwrap().remaining.value,
            AMOUNT
        );
        assert_eq!(
            Pair::line(alice, dave, usd).unwrap().remaining.value,
            AMOUNT
        );
        assert_eq!(Pair::line(bob, alice, usd).unwrap().remaining.value, AMOUNT);
        Ok(())
    }

    struct RelayNet {
        bob: AccountNumber,
        brandon: AccountNumber,
        john: AccountNumber,
        alice: AccountNumber,
        usd: u16,
        aud: u16,
    }

    /// Bob draws Brandon, Brandon draws John, in USD. John's AUD line to Alice
    /// is the exit. Reserves are John's 10000 USD / 15000 AUD.
    fn relay_net(chain: &psibase::Chain) -> RelayNet {
        Wrapper::push(chain).init().get().unwrap();
        let bob = account!("bob");
        let brandon = account!("brandon");
        let john = account!("john");
        let alice = account!("alice");
        for a in [bob, brandon, john, alice] {
            chain.new_account(a).unwrap();
        }
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        Wrapper::push_from(chain, brandon)
            .st_crd_lne(bob, usd, Quantity::new(100_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, john)
            .st_crd_lne(brandon, usd, Quantity::new(100_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, alice)
            .st_crd_lne(john, aud, Quantity::new(100_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, brandon)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()
            .unwrap();
        Wrapper::push_from(chain, john)
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()
            .unwrap();
        RelayNet {
            bob,
            brandon,
            john,
            alice,
            usd,
            aud,
        }
    }

    fn post_relay(chain: &psibase::Chain, john: AccountNumber, usd: u16, aud: u16) {
        Wrapper::push_from(chain, john)
            .st_relay(usd, Quantity::new(10_000), aud, Quantity::new(15_000), 0)
            .get()
            .unwrap();
    }

    fn relay_sides(john: AccountNumber, usd: u16, aud: u16) -> (u64, u64) {
        let row = TallyRelay::get(john, usd, aud).expect("relay");
        if row.asset_lo == usd {
            (row.reserve_lo.value, row.reserve_hi.value)
        } else {
            (row.reserve_hi.value, row.reserve_lo.value)
        }
    }

    #[psibase::test_case(packages("Tally"))]
    fn pool_fees_are_validated_per_owner_and_pair(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        let (john, aud, usd) = (net.john, net.aud, net.usd);
        let eur = Asset::get_by_symbol_assert(account!("eur")).id;
        let gas = mint_gas(&chain, john, john, 10_000);
        let owner = Wrapper::push_from(&chain, john);
        let other = Wrapper::push_from(&chain, net.bob);
        let reserve = Quantity::new(10_000);
        let invalid = "pool fee must be under 100%";
        owner
            .st_relay(aud, reserve, usd, reserve, PPM_SCALE)
            .match_error(invalid)?;
        // No token credit yet: an invalid fee must fail before the funding step.
        owner
            .st_tok_relay(aud, gas, reserve, reserve, u32::MAX)
            .match_error(invalid)?;
        assert!(TallyRelay::get(john, aud, usd).is_none());
        assert_eq!(token_balance(&chain, gas, john), 10_000);

        owner.st_relay(aud, reserve, usd, reserve, 3_000).get()?;
        owner.st_relay(aud, reserve, eur, reserve, 10_000).get()?;
        post_token_pool(&chain, john, aud, gas, 10_000, 10_000);
        let list = || {
            tally_gql_as(
                &chain,
                john,
                r#"{ tallyRelays(owner: "john") { feePpm } tokenRelays { feePpm } }"#,
            )
            .unwrap()
        };
        let data = list();
        assert_eq!(data["data"]["tokenRelays"][0]["feePpm"], 0, "{data}");
        let mut fees: Vec<_> = data["data"]["tallyRelays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["feePpm"].as_u64().unwrap())
            .collect();
        fees.sort_unstable();
        assert_eq!(fees, [3_000, 10_000]);
        owner.st_tok_fee(aud, gas, 20_000).get()?;
        other
            .st_relay_fee(usd, aud, 0)
            .match_error("relay not found")?;
        other
            .st_tok_fee(aud, gas, 0)
            .match_error("token relay not found")?;
        owner
            .st_relay_fee(usd, aud, PPM_SCALE)
            .match_error(invalid)?;
        owner.st_tok_fee(aud, gas, PPM_SCALE).match_error(invalid)?;
        assert_eq!(list()["data"]["tokenRelays"][0]["feePpm"], 20_000);
        assert_eq!(TallyRelay::get(john, usd, aud).unwrap().fee_ppm, 3_000);
        owner.st_relay_fee(usd, aud, PPM_SCALE - 1).get()?;
        assert_eq!(TallyRelay::get(john, aud, usd).unwrap().fee_ppm, 999_999);
        assert_eq!(TallyRelay::get(john, aud, eur).unwrap().fee_ppm, 10_000);
        owner.st_tok_fee(aud, gas, 0).get()?;
        assert_eq!(TokenRelay::get_assert(john, aud, gas).fee_ppm, 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 10_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn iou_pool_fee_reprices_exact_in_and_out_without_resetting_reserves(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        let (john, aud, usd) = (net.john, net.aud, net.usd);
        let owner = Wrapper::push_from(&chain, john);
        post_relay(&chain, john, usd, aud);
        owner
            .set_forward(None, aud, Quantity::new(1), 50_000, None, true)
            .get()?;
        ensure_route_key(&chain);
        let quote = |amount, exact| {
            quote_between(
                &chain,
                net.bob,
                net.bob,
                net.alice,
                (usd, aud),
                amount,
                exact,
            )
        };
        let stale = quote(1_000, false);
        owner.st_relay_fee(aud, usd, 100_000).get()?;
        let err = pay_error(&chain, net.bob, stale.route, stale.amount_in, 0);
        assert!(err.contains("path price changed since the quote"), "{err}");
        assert_eq!(relay_sides(john, usd, aud), (10_000, 15_000));
        assert_eq!(exp(&chain, john, net.brandon, usd), 0);

        // John receives 1,000 USD; 900 is priced. The AUD forward takes
        // 5% then one unit off the 1,238 output, independently of the pool.
        assert_eq!(quote(1_000, false).amount_out, 1_175);
        let exact = quote(1_175, true);
        assert_eq!(exact.amount_in, 1_000);
        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                exact.route,
                Quantity::new(exact.amount_in),
                Quantity::new(exact.min_return),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, john, net.brandon, usd), 1_000);
        assert_eq!(exp(&chain, net.alice, john, aud), 1_175);
        owner.st_relay_fee(usd, aud, 0).get()?;
        assert_eq!(TallyRelay::get(john, usd, aud).unwrap().fee_ppm, 0);
        assert_eq!(relay_sides(john, usd, aud), (10_900, 15_000 - 1_238));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_relay_path_usd_to_aud(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));

        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        let missing = Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(
                    &chain,
                    net.bob,
                    vec![
                        hop(net.brandon, net.usd),
                        hop(net.john, net.usd),
                        hop(carol, net.aud),
                    ],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get();
        assert!(missing.is_err(), "a hop with no line must abort");
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), 0);

        let short = Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(
                    &chain,
                    net.bob,
                    vec![
                        hop(net.brandon, net.usd),
                        hop(net.john, net.usd),
                        hop(net.alice, net.aud),
                    ],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1_364),
                None,
            )
            .get();
        assert!(short.is_err(), "min_return above the curve must abort");
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 0);

        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(
                    &chain,
                    net.bob,
                    vec![
                        hop(net.brandon, net.usd),
                        hop(net.john, net.usd),
                        hop(net.alice, net.aud),
                    ],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1_363),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), 1_000);
        assert_eq!(exp(&chain, net.john, net.brandon, net.usd), 1_000);
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 1_363);
        assert_eq!(exp(&chain, net.john, net.bob, net.usd), 0);
        assert_eq!(exp(&chain, net.bob, net.john, net.usd), 0);
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (11_000, 13_637));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_relay_exact_out_inverts_curve(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        let id = Wrapper::push_from(&chain, net.alice)
            .st_req(
                RequestKind::Invoice(()),
                Some(net.bob),
                net.aud,
                Quantity::new(1_363),
                "aud".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let hops = vec![
            hop(net.brandon, net.usd),
            hop(net.john, net.usd),
            hop(net.alice, net.aud),
        ];
        let err = Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops.clone(), id),
                Quantity::new(999),
                InvoiceId::Id(id),
            )
            .get()
            .expect_err("999 is under the curve's required send");
        assert!(
            err.to_string().contains("max_spend below required send"),
            "{err}"
        );
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));
        assert_eq!(PayRequest::get_assert(id).remaining.value, 1_363);

        Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops, id),
                Quantity::new(1_000),
                InvoiceId::Id(id),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 1_363);
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), 1_000);
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (11_000, 13_637));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    /// Payments through an account are priced by a pool or an order for a
    /// pair, never both. The service refuses the second, whoever posts it.
    fn test_pool_and_fx_order_cannot_share_a_pair(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        let post_order = |from: u16, to: u16, side: FxSide, rate: u64| {
            Wrapper::push_from(&chain, net.john)
                .st_fx_ofr(
                    from,
                    to,
                    side,
                    Quantity::new(0),
                    rate,
                    Quantity::new(u64::MAX),
                    None,
                    false,
                )
                .get()
        };
        let pay = |min_return: u64| {
            Wrapper::push_from(&chain, net.bob)
                .path_pay(
                    seal(
                        &chain,
                        net.bob,
                        vec![
                            hop(net.brandon, net.usd),
                            hop(net.john, net.usd),
                            hop(net.alice, net.aud),
                        ],
                        Quantity::new(1_000),
                    ),
                    Quantity::new(1_000),
                    Quantity::new(min_return),
                    None,
                )
                .get()
        };

        // A pool is up: a creditor-side order is refused in either direction.
        post_relay(&chain, net.john, net.usd, net.aud);
        for (from, to) in [(net.usd, net.aud), (net.aud, net.usd)] {
            let err = post_order(from, to, FxSide::Buy(()), RATE_SCALE * 2)
                .expect_err("a pool and an order cannot both price this pair");
            assert!(
                err.to_string().contains("you have a pool for this pair"),
                "{err}"
            );
        }
        // The debtor side never prices a payment, so it does not conflict.
        post_order(net.usd, net.aud, FxSide::Sell(()), RATE_SCALE * 2)?;
        pay(1_363)?;
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 1_363);

        // Removing the pool frees the pair for an order, which then prices it.
        Wrapper::push_from(&chain, net.john)
            .rm_relay(net.usd, net.aud)
            .get()?;
        post_order(net.usd, net.aud, FxSide::Buy(()), RATE_SCALE * 2)?;
        pay(2_000)?;
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 3_363);

        // And the other way round: with an order up, a pool is refused.
        let err = Wrapper::push_from(&chain, net.john)
            .st_relay(
                net.usd,
                Quantity::new(10_000),
                net.aud,
                Quantity::new(15_000),
                0,
            )
            .get()
            .expect_err("an order is posted for this pair");
        assert!(
            err.to_string()
                .contains("you have an FX order for this pair"),
            "{err}"
        );
        assert!(TallyRelay::get(net.john, net.usd, net.aud).is_none());
        Wrapper::push_from(&chain, net.john)
            .rm_fx_ofr(net.usd, net.aud, FxSide::Buy(()))
            .get()?;
        post_relay(&chain, net.john, net.usd, net.aud);
        assert!(TallyRelay::get(net.john, net.usd, net.aud).is_some());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    /// With no pool fee, only John's 10% forward reduces what Alice is owed.
    /// A same-asset draw on John does not.
    fn test_zero_fee_relay_still_pays_the_forward(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        Wrapper::push_from(&chain, net.john)
            .set_forward(None, net.aud, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(
                    &chain,
                    net.bob,
                    vec![
                        hop(net.brandon, net.usd),
                        hop(net.john, net.usd),
                        hop(net.alice, net.aud),
                    ],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get()?;
        // Curve of 1,000 is 1,363. John's forward keeps 10%.
        assert_eq!(exp(&chain, net.alice, net.john, net.aud), 1_226);
        assert_eq!(exp(&chain, net.john, net.brandon, net.usd), 1_000);
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (11_000, 13_637));

        Wrapper::push_from(&chain, net.john)
            .st_crd_lne(net.bob, net.usd, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(
                    &chain,
                    net.bob,
                    vec![hop(net.john, net.usd)],
                    Quantity::new(500),
                ),
                Quantity::new(500),
                Quantity::new(500),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, net.john, net.bob, net.usd), 500);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_out(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        Wrapper::push_from(&chain, john)
            .st_crd_lne(alice, aud, Quantity::new(100_000), false)
            .get()?;

        let tokens = Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(1_363),
                Quantity::new(1_000),
            )
            .get();
        assert!(tokens.is_ok(), "{tokens:?}");
        assert_eq!(exp(&chain, john, alice, aud), 1_000);
        assert_eq!(shared_from_tally(&chain, gas, alice), 1_363);
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 13_637);
        assert_eq!(vault_bal(&chain, john, gas), 0);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            11_000
        );

        let reserve = pair_address(john, aud, gas);
        Wrapper::push_from(&chain, john)
            .rm_tok_relay(aud, gas)
            .get()?;
        assert!(TokenRelay::get(john, aud, gas).is_none());
        assert_eq!(escrow_balance(&chain, gas, reserve), 0);
        assert_eq!(shared_from_tally(&chain, gas, john), 13_637);
        assert_eq!(token_balance(&chain, gas, john), 5_000);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_relay_path_cash_pays_tokens(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let bob = account!("bob");
        let brandon = account!("brandon");
        let john = account!("john");
        let alice = account!("alice");
        for a in [bob, brandon, john, alice] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        Wrapper::push_from(&chain, brandon)
            .st_crd_lne(bob, aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(brandon, aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, brandon)
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;

        let ghost = account!("nobody");
        let missing = Wrapper::push_from(&chain, bob)
            .path_cash(
                seal(
                    &chain,
                    bob,
                    vec![hop(brandon, aud), hop(john, aud)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                gas,
                ghost,
                Quantity::new(1),
                Quantity::new(1_000),
            )
            .get()
            .expect_err("path_cash must name an existing account");
        assert!(missing.to_string().contains("does not exist"), "{missing}");
        assert_eq!(exp(&chain, brandon, bob, aud), 0);
        assert_eq!(exp(&chain, john, brandon, aud), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            10_000
        );

        Wrapper::push_from(&chain, bob)
            .path_cash(
                seal(
                    &chain,
                    bob,
                    vec![hop(brandon, aud), hop(john, aud)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                gas,
                alice,
                Quantity::new(1_363),
                Quantity::new(1_000),
            )
            .get()?;
        assert_eq!(exp(&chain, brandon, bob, aud), 1_000);
        assert_eq!(exp(&chain, john, brandon, aud), 1_000);
        assert_eq!(exp(&chain, john, alice, aud), 0);
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert!(
            activity_nodes(&chain, alice).iter().all(|row| !matches!(
                row.get("kind").and_then(|k| k.as_str()),
                Some("relay" | "relay_in" | "relay_out")
            )),
            "token recipient has no Tally claim on the relay owner"
        );
        // Bob bought through Brandon and is not told whose pool it was:
        // nothing in his history names John. He has one row for the buy,
        // with himself as the counterparty. Its memo says how many tokens
        // moved and that Alice, not Bob, received them.
        let bobs = activity_nodes(&chain, bob);
        assert!(
            bobs.iter().all(|row| {
                row["counterparty"] != "john"
                    && row["actor"] != "john"
                    && !row["memo"].as_str().unwrap_or("").contains("john")
            }),
            "{bobs:?}"
        );
        let bought: Vec<_> = bobs
            .iter()
            .filter(|row| row["kind"] == "relay_out")
            .collect();
        assert_eq!(bought.len(), 1, "{bobs:?}");
        assert_eq!(bought[0]["counterparty"], "bob");
        assert_eq!(bought[0]["amount"], "0.1000");
        assert_eq!(bought[0]["memo"], format!("0.1363 of token {gas} to alice"));
        // John's history says who bought from his pool, as a row with Bob,
        // so it shows on Bob's page in John's history.
        let sold: Vec<_> = activity_nodes(&chain, john)
            .into_iter()
            .filter(|row| row["kind"] == "relay_out")
            .collect();
        assert_eq!(sold.len(), 1, "{sold:?}");
        assert_eq!(sold[0]["actor"], "bob");
        assert_eq!(sold[0]["counterparty"], "bob");
        assert_eq!(sold[0]["memo"], format!("0.1363 of token {gas} to alice"));
        assert_eq!(shared_from_tally(&chain, gas, alice), 1_363);
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 13_637);
        assert_eq!(vault_bal(&chain, john, gas), 0);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            11_000
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_in(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        give_tokens(&chain, john, alice, gas, 1_000);
        credit_relay(&chain, alice, gas, 1_000);

        Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(625))
            .get()?;
        assert_eq!(exp(&chain, alice, john, aud), 625);
        assert_eq!(pair_bal(&chain, john, aud, gas), 16_000);
        assert_eq!(vault_bal(&chain, john, gas), 0);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            9_375
        );
        Ok(())
    }

    /// Alice sells tokens into John's AUD pool and is paid in USD: the route
    /// spends the AUD claim the sale books on John, through John's USD/AUD
    /// relay, back to Alice in USD. One transaction, quoted before the claim
    /// exists.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_sell_path_routes_the_proceeds_through_a_relay(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        post_relay(&chain, john, usd, aud);
        Wrapper::push_from(&chain, john)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        ensure_route_key(&chain);
        // Alice holds 1,000 tokens.
        give_tokens(&chain, john, alice, gas, 1_000);

        let ask = |to_asset: u16| {
            tally_gql_as(
                &chain,
                alice,
                &format!(
                    r#"{{ quoteTokenSell(owner: "{john}", assetId: {aud}, tokenId: {gas}, amount: "1000", toAsset: {to_asset}, maxHops: 3) {{ tokens claim route {{ route amountIn amountOut minReturn hopCount }} }} }}"#
                ),
            )
            .unwrap()
        };

        // The pool pays in AUD already: that is a plain sale.
        let same = ask(aud);
        assert!(gql_error(&same).contains("tok_relay_in"), "{same}");
        // John has nothing to pay Alice USD with until she lines him.
        let no_line = ask(usd);
        assert!(gql_error(&no_line).contains("no path"), "{no_line}");

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(john, usd, Quantity::new(100_000), false)
            .get()?;
        let reply = ask(usd);
        let q = reply
            .pointer("/data/quoteTokenSell")
            .unwrap_or_else(|| panic!("quoteTokenSell failed: {reply}"));
        let num = |v: &serde_json::Value| v.as_str().unwrap().parse::<u64>().unwrap();
        assert_eq!(num(&q["claim"]), 625);
        // John charges 10% in tokens, then 5% on AUD going into his IOU pool.
        let owner = Wrapper::push_from(&chain, john);
        owner.st_tok_fee(aud, gas, 100_000).get()?;
        owner.st_relay_fee(usd, aud, 50_000).get()?;
        let reply = ask(usd);
        let q = &reply["data"]["quoteTokenSell"];
        assert_eq!(num(&q["claim"]), 566);
        let route = &q["route"];
        assert_eq!(
            route["hopCount"].as_u64(),
            Some(2),
            "john (AUD), alice (USD)"
        );
        assert_eq!(num(&route["amountIn"]), 566);
        let usd_out = num(&route["amountOut"]);
        assert_eq!(usd_out, 345);
        let sealed = route["route"].as_str().unwrap().to_string();
        let min_return = Quantity::new(num(&route["minReturn"]));

        // Without the tokens credited to Tally, nothing happens.
        let no_credit = Wrapper::push_from(&chain, alice)
            .tok_sell_path(sealed.clone(), gas, Quantity::new(1_000), min_return)
            .get();
        assert!(no_credit.is_err(), "nothing was credited to Tally");
        assert_eq!(exp(&chain, alice, john, usd), 0);

        credit_relay(&chain, alice, gas, 1_000);
        Wrapper::push_from(&chain, alice)
            .tok_sell_path(sealed, gas, Quantity::new(1_000), min_return)
            .get()?;
        // Alice is owed USD, and the AUD claim the sale booked is spent.
        assert_eq!(exp(&chain, alice, john, usd), usd_out);
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert_eq!(exp(&chain, john, alice, aud), 0);
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(shared_from_tally(&chain, gas, john), 100);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_900);
        assert_eq!(
            TokenRelay::get_assert(john, aud, gas).reserve_tally.value,
            10_000 - 566
        );
        assert_eq!(relay_sides(john, usd, aud), (10_000 - 345, 15_000 + 537));
        Ok(())
    }

    /// Selling into a pool takes the tokens from the seller's credit to Tally.
    /// The cash vault is not involved, and a sale with no credit fails.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_in_takes_tokens_from_the_wallet_credit(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        // Alice holds 1,000 tokens in her wallet.
        give_tokens(&chain, john, alice, gas, 1_000);
        let before = token_balance(&chain, gas, alice);
        assert_eq!(before, 1_000);

        let no_credit = Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(1))
            .get();
        assert!(no_credit.is_err(), "nothing was credited to Tally");
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);

        credit_relay(&chain, alice, gas, 1_000);
        Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(1))
            .get()?;
        assert_eq!(token_balance(&chain, gas, alice), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 16_000);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(shared_from_tally(&chain, gas, alice), 0);
        Ok(())
    }

    /// With a zero pool fee, John's 10% forward changes only the Tally claim.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_forward_is_not_a_token_fee(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 30_000);
        credit_relay(&chain, john, gas, 15_000);
        Wrapper::push_from(&chain, john)
            .st_tok_relay(aud, gas, Quantity::new(10_000), Quantity::new(15_000), 0)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(0), PPM_SCALE / 10, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(alice, aud, Quantity::new(100_000), false)
            .get()?;

        let face_only = Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(1),
                Quantity::new(1_000),
            )
            .get()
            .expect_err("10% forward grosses the face above the cap");
        assert!(
            face_only.to_string().contains("relay tally above max_owed"),
            "{face_only}"
        );
        assert_eq!(exp(&chain, john, alice, aud), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);

        Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(1),
                Quantity::new(1_112),
            )
            .get()?;
        // Curve prices 1,000 and pays 1,363 tokens. The forward is extra Tally Alice owes.
        assert_eq!(exp(&chain, john, alice, aud), 1_112);
        assert_eq!(shared_from_tally(&chain, gas, alice), 1_363);
        assert_eq!(shared_from_tally(&chain, gas, john), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000 - 1_363);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            11_000
        );

        give_tokens(&chain, john, alice, gas, 1_000);
        credit_relay(&chain, alice, gas, 1_000);
        Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(1))
            .get()?;
        // Against the moved pool, 1,000 tokens price 751 Tally. Forward keeps 10%.
        // 675 nets the 1,112 draw, so 437 remains.
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000 - 1_363 + 1_000);
        assert_eq!(shared_from_tally(&chain, gas, john), 0);
        assert_eq!(vault_bal(&chain, alice, gas), 0);
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert_eq!(exp(&chain, john, alice, aud), 437);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            11_000 - 751
        );

        // A one-hop path_cash is the same swap. The curve prices 1,000 and
        // pays every token. The 1,112 draw is extra Tally, not a token cut.
        let tokens_before = shared_from_tally(&chain, gas, alice);
        let pair_before = pair_bal(&chain, john, aud, gas);
        let weight_before = TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value;
        let face_only = Wrapper::push_from(&chain, alice)
            .path_cash(
                seal(&chain, alice, vec![hop(john, aud)], Quantity::new(1_000)),
                Quantity::new(1_000),
                gas,
                alice,
                Quantity::new(1),
                Quantity::new(1_000),
            )
            .get()
            .expect_err("one-hop forward grosses the face above the cap");
        assert!(
            face_only.to_string().contains("relay tally above max_owed"),
            "{face_only}"
        );
        assert_eq!(exp(&chain, john, alice, aud), 437);
        assert_eq!(shared_from_tally(&chain, gas, alice), tokens_before);

        Wrapper::push_from(&chain, alice)
            .path_cash(
                seal(&chain, alice, vec![hop(john, aud)], Quantity::new(1_000)),
                Quantity::new(1_000),
                gas,
                alice,
                Quantity::new(1),
                Quantity::new(1_112),
            )
            .get()?;
        assert_eq!(exp(&chain, john, alice, aud), 437 + 1_112);
        assert_eq!(shared_from_tally(&chain, gas, alice), tokens_before + 1_301);
        assert_eq!(pair_bal(&chain, john, aud, gas), pair_before - 1_301);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            weight_before + 1_000
        );

        let self_hop = Wrapper::push_from(&chain, john).path_cash(
            seal(&chain, john, vec![hop(john, aud)], Quantity::new(1)),
            Quantity::new(1),
            gas,
            john,
            Quantity::new(1),
            Quantity::new(1),
        );
        assert!(
            self_hop
                .trace
                .error_text()
                .unwrap_or_else(|| "".to_string())
                .contains("path cannot draw on self"),
            "{}",
            self_hop
                .trace
                .error_text()
                .unwrap_or_else(|| "".to_string())
        );
        Ok(())
    }

    /// A replaced fixed forward can gross a 100 face up to the whole claim.
    /// The signed cap stops that. The curve still prices the face.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_out_caps_forward_against_a_claim(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        Wrapper::push_from(&chain, john)
            .deposit(alice, aud, Quantity::new(10_000), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(9_900), 0, None, true)
            .get()?;

        let face = Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(100),
                Quantity::new(1),
                Quantity::new(100),
            )
            .get()
            .expect_err("fee of 9,900 grosses 100 up to the whole claim");
        assert!(
            face.to_string().contains("relay tally above max_owed"),
            "{face}"
        );
        let under = Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(100),
                Quantity::new(1),
                Quantity::new(9_999),
            )
            .get()
            .expect_err("one below the grossed debt still fails");
        assert!(
            under.to_string().contains("relay tally above max_owed"),
            "{under}"
        );
        let path = Wrapper::push_from(&chain, alice)
            .path_cash(
                seal(&chain, alice, vec![hop(john, aud)], Quantity::new(100)),
                Quantity::new(100),
                gas,
                alice,
                Quantity::new(1),
                Quantity::new(100),
            )
            .get()
            .expect_err("one-hop path_cash uses the same cap");
        assert!(
            path.to_string().contains("relay tally above max_owed"),
            "{path}"
        );
        assert_eq!(exp(&chain, alice, john, aud), 10_000);
        assert_eq!(exp(&chain, john, alice, aud), 0);
        assert_eq!(shared_from_tally(&chain, gas, alice), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            10_000
        );

        // 15,000 * 100 / 10,100 = 148. The cap equals the grossed debt, so
        // the claim unwinds in full and the curve still prices 100.
        Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(100),
                Quantity::new(148),
                Quantity::new(10_000),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert_eq!(exp(&chain, john, alice, aud), 0);
        assert_eq!(shared_from_tally(&chain, gas, alice), 148);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000 - 148);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            10_100
        );
        Ok(())
    }

    /// Selling Tally that John already owes is one relay row, netted in full.
    /// It is not a path hop plus a second row that pretends nothing netted.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_out_records_the_net(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        Wrapper::push_from(&chain, john)
            .deposit(alice, aud, Quantity::new(1_000), None)
            .get()?;

        Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(1_363),
                Quantity::new(1_000),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert_eq!(exp(&chain, john, alice, aud), 0);

        let nodes = activity_nodes(&chain, alice);
        assert!(
            nodes
                .iter()
                .all(|row| row.get("kind").and_then(|k| k.as_str()) != Some("path_draw")),
            "a relay swap is not a path hop: {nodes:?}"
        );
        let relays: Vec<_> = nodes
            .iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("relay_out"))
            .collect();
        assert_eq!(relays.len(), 1, "{nodes:?}");
        assert_eq!(
            relays[0].get("amount").and_then(|v| v.as_str()),
            Some("0.1000")
        );
        assert_eq!(
            relays[0].get("netted").and_then(|v| v.as_str()),
            Some("0.1000")
        );
        Ok(())
    }

    /// Buying Tally that cancels a debt Alice already owes is recorded as that net.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_in_records_the_net(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        Wrapper::push_from(&chain, john)
            .st_crd_lne(alice, aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(john, aud)], Quantity::new(625)),
                Quantity::new(625),
                Quantity::new(625),
                None,
            )
            .get()?;
        give_tokens(&chain, john, alice, gas, 1_000);
        credit_relay(&chain, alice, gas, 1_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);

        Wrapper::push_from(&chain, alice)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(625))
            .get()?;
        assert_eq!(exp(&chain, alice, john, aud), 0);
        assert_eq!(exp(&chain, john, alice, aud), 0);

        let nodes = activity_nodes(&chain, alice);
        let relays: Vec<_> = nodes
            .iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("relay_in"))
            .collect();
        assert_eq!(relays.len(), 1, "{nodes:?}");
        assert_eq!(
            relays[0].get("amount").and_then(|v| v.as_str()),
            Some("0.0625")
        );
        assert_eq!(
            relays[0].get("netted").and_then(|v| v.as_str()),
            Some("0.0625")
        );
        let draws = nodes
            .iter()
            .filter(|row| row.get("kind").and_then(|k| k.as_str()) == Some("path_draw"))
            .count();
        assert_eq!(
            draws, 1,
            "the setup draw stays; the swap does not add one: {nodes:?}"
        );
        Ok(())
    }

    /// One owner, one pool per Tally asset and token. A second IOU with the
    /// same token is a different pair. Someone else can post the same pair.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_relay_one_pair_per_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        let zero = Wrapper::push_from(&chain, john)
            .st_tok_relay(aud, gas, Quantity::new(1), Quantity::new(0), 0)
            .get()
            .expect_err("token reserve must be positive");
        assert!(
            zero.to_string()
                .contains("relay token reserve must be positive"),
            "{zero}"
        );

        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        post_token_pool(&chain, john, usd, gas, 8_000, 1_000);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);
        assert_eq!(pair_bal(&chain, john, usd, gas), 1_000);
        assert_eq!(vault_bal(&chain, john, gas), 0);

        let again = Wrapper::push_from(&chain, john)
            .st_tok_relay(aud, gas, Quantity::new(10_000), Quantity::new(1), 0)
            .get()
            .expect_err("the same owner cannot post the pair twice");
        assert!(
            again
                .to_string()
                .contains("relay already posted for this pair"),
            "{again}"
        );
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);

        give_tokens(&chain, john, alice, gas, 500);
        post_token_pool(&chain, alice, aud, gas, 100, 500);
        assert_eq!(pair_bal(&chain, alice, aud, gas), 500);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);

        let reserve = pair_address(john, aud, gas);
        Wrapper::push_from(&chain, john)
            .rm_tok_relay(aud, gas)
            .get()?;
        assert!(TokenRelay::get(john, aud, gas).is_none());
        assert_eq!(escrow_balance(&chain, gas, reserve), 0);
        assert_eq!(shared_from_tally(&chain, gas, john), 15_000);
        assert_eq!(pair_bal(&chain, john, usd, gas), 1_000);
        assert!(TokenRelay::get(john, usd, gas).is_some());
        assert_eq!(token_balance(&chain, gas, john), 3_500);
        Ok(())
    }

    /// The cash vault is a different sub-account. Funding it, withdrawing it,
    /// and filling a cash quote do not move the pool or its reserve.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_pool_ignores_cash_vault(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let john = account!("john");
        chain.new_account(alice).unwrap();
        chain.new_account(john).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 20_000);
        post_token_pool(&chain, john, aud, gas, 10_000, 15_000);
        credit_tally(&chain, john, gas, 2_000, "cash_quote");
        Wrapper::push_from(&chain, john)
            .st_crd_lne(alice, aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_csh_qte(
                aud,
                gas,
                CashDirection::Out(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                Quantity::new(2_000),
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .cash_out(john, aud, gas, Quantity::new(1_000), Quantity::new(1_000))
            .get()?;
        assert_eq!(vault_bal(&chain, john, gas), 1_000);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            10_000
        );
        assert_eq!(shared_from_tally(&chain, gas, alice), 1_000);

        Wrapper::push_from(&chain, john)
            .csh_wd(gas, Quantity::new(1_000))
            .get()?;
        assert_eq!(vault_bal(&chain, john, gas), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 15_000);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            10_000
        );

        Wrapper::push_from(&chain, alice)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(1_000),
                Quantity::new(1_363),
                Quantity::new(1_000),
            )
            .get()?;
        assert_eq!(pair_bal(&chain, john, aud, gas), 13_637);
        assert_eq!(vault_bal(&chain, john, gas), 0);
        assert_eq!(
            TokenRelay::get(john, aud, gas).unwrap().reserve_tally.value,
            11_000
        );
        Ok(())
    }

    /// A round trip through one relay prices the second swap on the reserves
    /// the first swap saved. 500 exact-out costs 501. 1,000 in delivers 999.
    #[psibase::test_case(packages("Tally"))]
    fn test_relay_round_trip_matches_quote(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        Wrapper::push_from(&chain, net.alice)
            .set_forward(None, net.aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.john)
            .set_forward(None, net.usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(net.john, net.usd, Quantity::new(100_000), false)
            .get()?;
        let hops = vec![
            hop(net.brandon, net.usd),
            hop(net.john, net.usd),
            hop(net.alice, net.aud),
            hop(net.john, net.aud),
            hop(carol, net.usd),
        ];

        let id = Wrapper::push_from(&chain, carol)
            .st_req(
                RequestKind::Invoice(()),
                Some(net.bob),
                net.usd,
                Quantity::new(500),
                "usd".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let short = Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops.clone(), id),
                Quantity::new(500),
                InvoiceId::Id(id),
            )
            .get()
            .expect_err("500 is one short of the sequential curve");
        assert!(
            short.to_string().contains("max_spend below required send"),
            "{short}"
        );
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));

        Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops.clone(), id),
                Quantity::new(501),
                InvoiceId::Id(id),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, carol, net.john, net.usd), 500);
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), 501);
        assert_eq!(exp(&chain, net.john, net.brandon, net.usd), 501);
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_001, 15_000));

        Wrapper::push_from(&chain, net.bob)
            .path_pay(
                seal(&chain, net.bob, hops, Quantity::new(1_000)),
                Quantity::new(1_000),
                Quantity::new(999),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, carol, net.john, net.usd), 1_499);
        Ok(())
    }

    /// Exact-out of 1 through one relay twice. A send of 1 rounds to nothing
    /// on the way back, and 2 already delivers 1: the search must not treat
    /// that nothing as the relay's cap.
    #[psibase::test_case(packages("Tally"))]
    fn test_exact_out_of_one_through_a_relay_twice(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        Wrapper::push_from(&chain, net.alice)
            .set_forward(None, net.aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.john)
            .set_forward(None, net.usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(net.john, net.usd, Quantity::new(100_000), false)
            .get()?;
        let hops = vec![
            hop(net.brandon, net.usd),
            hop(net.john, net.usd),
            hop(net.alice, net.aud),
            hop(net.john, net.aud),
            hop(carol, net.usd),
        ];
        let id = Wrapper::push_from(&chain, carol)
            .st_req(
                RequestKind::Invoice(()),
                Some(net.bob),
                net.usd,
                Quantity::new(1),
                "usd".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops, id),
                Quantity::new(2),
                InvoiceId::Id(id),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, carol, net.john, net.usd), 1);
        assert_eq!(exp(&chain, net.brandon, net.bob, net.usd), 2);
        Ok(())
    }

    /// Exact-out through one relay twice, with a currency cap in front.
    /// 1_024 comes back short of 1_400. 2_048 is over the cap. The payable
    /// send, 1_401, is not a power of two.
    #[psibase::test_case(packages("Tally"))]
    fn test_exact_out_between_short_output_and_policy_cap(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = relay_net(&chain);
        post_relay(&chain, net.john, net.usd, net.aud);
        let carol = account!("carol");
        chain.new_account(carol).unwrap();
        let eur = Asset::get_by_symbol_assert(account!("eur")).id;
        Wrapper::push_from(&chain, net.brandon)
            .st_crd_lne(net.bob, eur, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, net.brandon)
            .st_fx_ofr(
                eur,
                net.usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(1_500),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, net.alice)
            .set_forward(None, net.aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.john)
            .set_forward(None, net.usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, carol)
            .st_crd_lne(net.john, net.usd, Quantity::new(100_000), false)
            .get()?;
        let hops = vec![
            hop(net.brandon, eur),
            hop(net.john, net.usd),
            hop(net.alice, net.aud),
            hop(net.john, net.aud),
            hop(carol, net.usd),
        ];
        let id = Wrapper::push_from(&chain, carol)
            .st_req(
                RequestKind::Invoice(()),
                Some(net.bob),
                net.usd,
                Quantity::new(1_400),
                "usd".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let short = Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops.clone(), id),
                Quantity::new(1_024),
                InvoiceId::Id(id),
            )
            .get()
            .expect_err("1024 is below the send that delivers 1400");
        assert!(
            short.to_string().contains("max_spend below required send"),
            "{short}"
        );
        assert_eq!(relay_sides(net.john, net.usd, net.aud), (10_000, 15_000));
        assert!(PayRequest::get(id).is_some());

        Wrapper::push_from(&chain, net.bob)
            .pay_inv(
                seal_inv(&chain, net.bob, hops, id),
                Quantity::new(1_500),
                InvoiceId::Id(id),
            )
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, carol, net.john, net.usd), 1_400);
        assert_eq!(exp(&chain, net.brandon, net.bob, eur), 1_401);
        assert_eq!(
            FxOffer::get_assert(net.brandon, eur, net.usd, true)
                .remaining
                .value,
            99
        );
        Ok(())
    }

    struct WowBook {
        john: AccountNumber,
        aud: u16,
        wow: u16,
    }

    /// John's virtual book: 10,000 WoW gold against 15,000 AUD, no fee.
    /// Amounts are raw. WoW is precision 4, same as AUD.
    fn open_wow_book(chain: &psibase::Chain, friends: &[AccountNumber]) -> WowBook {
        Wrapper::push(chain).init().get().unwrap();
        let john = account!("john");
        chain.new_account(john).unwrap();
        for friend in friends {
            chain.new_account(*friend).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let wow = Asset::get_by_symbol_assert(account!("wow")).id;
        Wrapper::push_from(chain, john)
            .st_relay(wow, Quantity::new(10_000), aud, Quantity::new(15_000), 0)
            .get()
            .unwrap();
        WowBook { john, aud, wow }
    }

    fn offer_line(
        chain: &psibase::Chain,
        creditor: AccountNumber,
        debtor: AccountNumber,
        asset: u16,
    ) {
        Wrapper::push_from(chain, creditor)
            .st_crd_lne(debtor, asset, Quantity::new(100_000), false)
            .get()
            .unwrap();
    }

    fn forward_any(chain: &psibase::Chain, poster: AccountNumber, asset: u16) {
        Wrapper::push_from(chain, poster)
            .set_forward(None, asset, Quantity::new(0), 0, None, true)
            .get()
            .unwrap();
    }

    /// (AUD reserve, WoW reserve). WoW is registered after the seed list, so AUD is the low id.
    fn aud_wow(john: AccountNumber, aud: u16, wow: u16) -> (u64, u64) {
        let row = TallyRelay::get(john, aud, wow).expect("relay");
        assert_eq!((row.asset_lo, row.asset_hi), (aud, wow));
        (row.reserve_lo.value, row.reserve_hi.value)
    }

    /// Billy mails John 1,000 WoW gold and sells it on John's relay.
    ///
    /// John lines Anthony, and Anthony lines Billy, both in AUD. Those lines
    /// let Billy pay dollars through his dad. A path may end on Billy in AUD,
    /// but Billy never lined Anthony, so Anthony cannot owe him the dollars.
    /// The gold unwind is the deposit itself. The curve's AUD is a claim
    /// Anthony holds on John, which needs Anthony's line to John. Billy then
    /// spends 500 AUD through that claim.
    #[psibase::test_case(packages("Tally"))]
    fn test_wow_billy_sells_through_anthony(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let anthony = account!("anthony");
        let billy = account!("billy");
        let book = open_wow_book(&chain, &[anthony, billy]);
        let john = book.john;
        let aud = book.aud;
        let wow = book.wow;

        offer_line(&chain, john, anthony, aud);
        offer_line(&chain, anthony, billy, aud);
        // Receive side. John's line to Anthony lets Anthony pay John, not hold John's debt.
        offer_line(&chain, anthony, john, aud);
        forward_any(&chain, john, aud);
        forward_any(&chain, anthony, aud);
        assert!(Pair::line(john, billy, aud).is_none());

        let gold = 1_000u64;
        let id = Wrapper::push_from(&chain, billy)
            .st_req(
                RequestKind::PleaseBook(()),
                Some(john),
                wow,
                Quantity::new(gold),
                "mailed gold".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;

        let sell = vec![hop(john, wow), hop(anthony, aud)];
        let early = Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(&chain, billy, sell.clone(), Quantity::new(gold)),
                Quantity::new(gold),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("unvalidated mail is not gold John owes Billy");
        assert!(
            early
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{early}"
        );
        assert_eq!(aud_wow(john, aud, wow), (15_000, 10_000));
        assert_eq!(exp(&chain, billy, john, wow), 0);

        assert!(Wrapper::push_from(&chain, anthony)
            .deposit(billy, wow, Quantity::new(gold), Some(id))
            .get()
            .is_err());
        assert!(Wrapper::push_from(&chain, billy)
            .deposit(billy, wow, Quantity::new(gold), Some(id))
            .get()
            .is_err());
        Wrapper::push_from(&chain, john)
            .deposit(billy, wow, Quantity::new(gold), Some(id))
            .get()?;
        assert!(PayRequest::get(id).is_none());
        assert_eq!(exp(&chain, billy, john, wow), gold);

        let over = Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(&chain, billy, sell.clone(), Quantity::new(gold + 1)),
                Quantity::new(gold + 1),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("the sale cannot draw more gold than John owes");
        assert!(
            over.to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{over}"
        );
        assert_eq!(exp(&chain, billy, john, wow), gold);
        assert_eq!(aud_wow(john, aud, wow), (15_000, 10_000));

        let direct = Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(&chain, billy, vec![hop(john, aud)], Quantity::new(gold)),
                Quantity::new(gold),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("John did not line Billy in AUD");
        assert!(
            direct
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{direct}"
        );

        let back = Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(
                    &chain,
                    billy,
                    vec![hop(john, wow), hop(anthony, aud), hop(billy, aud)],
                    Quantity::new(gold),
                ),
                Quantity::new(gold),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("Anthony has no line from Billy");
        assert!(
            back.to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{back}"
        );
        assert_eq!(exp(&chain, billy, john, wow), gold);
        assert_eq!(aud_wow(john, aud, wow), (15_000, 10_000));

        // 15,000 * 1,000 / 11,000 = 1,363 AUD. Reserves become 13,637 AUD and 11,000 gold.
        Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(&chain, billy, sell, Quantity::new(gold)),
                Quantity::new(gold),
                Quantity::new(1_363),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, billy, john, wow), 0);
        assert_eq!(exp(&chain, john, billy, wow), 0);
        assert_eq!(exp(&chain, anthony, john, aud), 1_363);
        assert_eq!(exp(&chain, john, anthony, aud), 0);
        assert_eq!(exp(&chain, anthony, billy, aud), 0);
        assert_eq!(exp(&chain, billy, john, aud), 0);
        assert!(Pair::line(john, billy, aud).is_none());
        assert_eq!(aud_wow(john, aud, wow), (13_637, 11_000));

        // Billy spends 500 AUD through Anthony. That unwinds 500 of the sale, so John owes Anthony 863.
        Wrapper::push_from(&chain, billy)
            .path_pay(
                seal(
                    &chain,
                    billy,
                    vec![hop(anthony, aud), hop(john, aud)],
                    Quantity::new(500),
                ),
                Quantity::new(500),
                Quantity::new(500),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, anthony, billy, aud), 500);
        assert_eq!(exp(&chain, anthony, john, aud), 863);
        assert_eq!(exp(&chain, john, anthony, aud), 0);
        assert_eq!(exp(&chain, john, billy, aud), 0);
        assert_eq!(aud_wow(john, aud, wow), (13_637, 11_000));
        Ok(())
    }

    /// Matt buys WoW gold through Josh.
    ///
    /// John lines Josh, and Josh lines Matt, in AUD and in WOW. Matt pays
    /// 1,000 AUD along the AUD lines. Ending on Matt would need Matt's WOW
    /// line to John, which he never posted, so the 625 gold is John owing
    /// Josh. Josh lines John in WOW to hold that gold. John's WOW line to
    /// Josh is the spend direction and stays unused.
    #[psibase::test_case(packages("Tally"))]
    fn test_wow_matt_buys_through_josh(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let josh = account!("josh");
        let matt = account!("matt");
        let book = open_wow_book(&chain, &[josh, matt]);
        let john = book.john;
        let aud = book.aud;
        let wow = book.wow;

        offer_line(&chain, john, josh, aud);
        offer_line(&chain, josh, matt, aud);
        offer_line(&chain, john, josh, wow);
        offer_line(&chain, josh, matt, wow);
        forward_any(&chain, josh, aud);
        forward_any(&chain, john, wow);
        assert!(Pair::line(john, matt, aud).is_none());
        assert!(Pair::line(john, matt, wow).is_none());

        let skip = Wrapper::push_from(&chain, matt)
            .path_pay(
                seal(
                    &chain,
                    matt,
                    vec![hop(john, aud), hop(josh, wow)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("Matt cannot skip Josh");
        assert!(
            skip.to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{skip}"
        );

        let back = Wrapper::push_from(&chain, matt)
            .path_pay(
                seal(
                    &chain,
                    matt,
                    vec![hop(josh, aud), hop(john, aud), hop(matt, wow)],
                    Quantity::new(1_000),
                ),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("Matt never lined John in gold");
        assert!(
            back.to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{back}"
        );
        assert_eq!(aud_wow(john, aud, wow), (15_000, 10_000));
        assert_eq!(exp(&chain, josh, matt, aud), 0);

        let buy = vec![hop(josh, aud), hop(john, aud), hop(josh, wow)];
        let no_exit = Wrapper::push_from(&chain, matt)
            .path_pay(
                seal(&chain, matt, buy.clone(), Quantity::new(1_000)),
                Quantity::new(1_000),
                Quantity::new(1),
                None,
            )
            .get()
            .expect_err("Josh has no WOW line to John yet");
        assert!(
            no_exit
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{no_exit}"
        );
        assert_eq!(aud_wow(john, aud, wow), (15_000, 10_000));

        offer_line(&chain, josh, john, wow);
        // 10,000 * 1,000 / 16,000 = 625 gold. Reserves become 16,000 AUD and 9,375 gold.
        Wrapper::push_from(&chain, matt)
            .path_pay(
                seal(&chain, matt, buy, Quantity::new(1_000)),
                Quantity::new(1_000),
                Quantity::new(625),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, josh, matt, aud), 1_000);
        assert_eq!(exp(&chain, john, josh, aud), 1_000);
        assert_eq!(exp(&chain, josh, john, wow), 625);
        assert_eq!(exp(&chain, john, josh, wow), 0);
        assert_eq!(exp(&chain, josh, matt, wow), 0);
        assert_eq!(exp(&chain, matt, josh, wow), 0);
        assert_eq!(exp(&chain, matt, john, wow), 0);
        assert_eq!(aud_wow(john, aud, wow), (16_000, 9_375));
        Ok(())
    }

    /// Dave buys 90% of John's $5-for-10g quote. The dollars go through Zac.
    ///
    /// John lines Zac, and Zac lines Dave, in AUD. John already owes Dave 10g.
    /// That deposit is not spendable the other way: John still needs Dave's
    /// gold line before the quote can add another 9g. $4.50 at 2g per dollar
    /// is 9g. The quote keeps the last $0.50.
    #[psibase::test_case(packages("Tally"))]
    fn test_dave_buys_ninety_percent_of_johns_gold_quote(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let zac = account!("zac");
        let dave = account!("dave");
        for a in [john, zac, dave] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let wow = Asset::get_by_symbol_assert(account!("wow")).id;
        // Precision 4. $5 is 50_000. 10g is 100_000. 90% is $4.50 and 9g.
        const DEAL_AUD: u64 = 50_000;
        const DEAL_GOLD: u64 = 100_000;
        const PAY_AUD: u64 = 45_000;
        const GOLD_OUT: u64 = 90_000;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(zac, aud, Quantity::new(DEAL_AUD), false)
            .get()?;
        Wrapper::push_from(&chain, zac)
            .st_crd_lne(dave, aud, Quantity::new(DEAL_AUD), false)
            .get()?;
        Wrapper::push_from(&chain, zac)
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, wow, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .deposit(dave, wow, Quantity::new(DEAL_GOLD), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                aud,
                wow,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 2,
                Quantity::new(DEAL_AUD),
                None,
                false,
            )
            .get()?;
        assert_eq!(exp(&chain, dave, john, wow), DEAL_GOLD);

        let buy = vec![hop(zac, aud), hop(john, aud), hop(dave, wow)];
        let no_line = Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, buy.clone(), Quantity::new(PAY_AUD)),
                Quantity::new(PAY_AUD),
                Quantity::new(GOLD_OUT),
                None,
            )
            .get()
            .expect_err("the deposit is gold John already owes");
        assert!(
            no_line
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{no_line}"
        );
        assert_eq!(exp(&chain, dave, john, wow), DEAL_GOLD);
        assert_eq!(exp(&chain, zac, dave, aud), 0);
        assert_eq!(exp(&chain, john, zac, aud), 0);
        assert_eq!(
            FxOffer::get(john, aud, wow, true).unwrap().remaining.value,
            DEAL_AUD
        );

        // 10g already owed plus 9g from the quote.
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(john, wow, Quantity::new(DEAL_GOLD + GOLD_OUT), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, buy, Quantity::new(PAY_AUD)),
                Quantity::new(PAY_AUD),
                Quantity::new(GOLD_OUT),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, zac, dave, aud), PAY_AUD);
        assert_eq!(exp(&chain, john, zac, aud), PAY_AUD);
        assert_eq!(exp(&chain, dave, zac, aud), 0);
        assert_eq!(exp(&chain, zac, john, aud), 0);
        assert_eq!(exp(&chain, dave, john, wow), DEAL_GOLD + GOLD_OUT);
        assert_eq!(exp(&chain, john, dave, wow), 0);
        assert_eq!(
            FxOffer::get(john, aud, wow, true).unwrap().remaining.value,
            DEAL_AUD - PAY_AUD
        );
        Ok(())
    }

    /// Dave buys gold on John's relay. The dollars still go through Zac.
    ///
    /// The reserves are the same $5 and 10g as the fixed quote. A constant
    /// product pays 5g for $5, not 10g: 100_000 * 50_000 / 100_000. The
    /// reserves are not a debt, so the 10g John already owes Dave does not
    /// fund the return. Dave still has to line John in gold.
    #[psibase::test_case(packages("Tally"))]
    fn test_dave_buys_gold_on_johns_relay(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let zac = account!("zac");
        let dave = account!("dave");
        for a in [john, zac, dave] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let wow = Asset::get_by_symbol_assert(account!("wow")).id;
        // Precision 4. $5 is 50_000. 10g is 100_000. The curve pays 5g.
        const WEIGHT_AUD: u64 = 50_000;
        const WEIGHT_GOLD: u64 = 100_000;
        const PAY_AUD: u64 = 50_000;
        const GOLD_OUT: u64 = 50_000;

        Wrapper::push_from(&chain, john)
            .st_crd_lne(zac, aud, Quantity::new(PAY_AUD), false)
            .get()?;
        Wrapper::push_from(&chain, zac)
            .st_crd_lne(dave, aud, Quantity::new(PAY_AUD), false)
            .get()?;
        Wrapper::push_from(&chain, zac)
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, wow, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .deposit(dave, wow, Quantity::new(WEIGHT_GOLD), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_relay(
                aud,
                Quantity::new(WEIGHT_AUD),
                wow,
                Quantity::new(WEIGHT_GOLD),
                0,
            )
            .get()?;
        assert_eq!(exp(&chain, dave, john, wow), WEIGHT_GOLD);
        assert_eq!(aud_wow(john, aud, wow), (WEIGHT_AUD, WEIGHT_GOLD));
        assert!(FxOffer::get(john, aud, wow, true).is_none());

        let buy = vec![hop(zac, aud), hop(john, aud), hop(dave, wow)];
        let no_line = Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, buy.clone(), Quantity::new(PAY_AUD)),
                Quantity::new(PAY_AUD),
                Quantity::new(GOLD_OUT),
                None,
            )
            .get()
            .expect_err("virtual gold is not a line");
        assert!(
            no_line
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{no_line}"
        );
        assert_eq!(exp(&chain, dave, john, wow), WEIGHT_GOLD);
        assert_eq!(exp(&chain, zac, dave, aud), 0);
        assert_eq!(exp(&chain, john, zac, aud), 0);
        assert_eq!(aud_wow(john, aud, wow), (WEIGHT_AUD, WEIGHT_GOLD));

        // 10g already owed plus 5g from the curve.
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(john, wow, Quantity::new(WEIGHT_GOLD + GOLD_OUT), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, buy, Quantity::new(PAY_AUD)),
                Quantity::new(PAY_AUD),
                Quantity::new(GOLD_OUT),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, zac, dave, aud), PAY_AUD);
        assert_eq!(exp(&chain, john, zac, aud), PAY_AUD);
        assert_eq!(exp(&chain, dave, zac, aud), 0);
        assert_eq!(exp(&chain, zac, john, aud), 0);
        assert_eq!(exp(&chain, dave, john, wow), WEIGHT_GOLD + GOLD_OUT);
        assert_eq!(exp(&chain, john, dave, wow), 0);
        assert_eq!(
            aud_wow(john, aud, wow),
            (WEIGHT_AUD + PAY_AUD, WEIGHT_GOLD - GOLD_OUT)
        );
        Ok(())
    }

    /// Dave pays Mitchell through John's AUD/WoW relay.
    ///
    /// Dave draws gold on Zac, Zac draws that gold on John, and John's curve
    /// turns it into AUD owed to Mitchell. The reserves are $5 and 10g. Sending
    /// 10g returns $2.50: 50_000 * 100_000 / 200_000. Zac's gold forward and
    /// John's dollar forward carry the hops. Mitchell's AUD line is what lets
    /// the dollars land.
    #[psibase::test_case(packages("Tally"))]
    fn test_dave_pays_mitchell_through_johns_aud_wow_relay(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let john = account!("john");
        let zac = account!("zac");
        let dave = account!("dave");
        let mitchell = account!("mitchell");
        for a in [john, zac, dave, mitchell] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let wow = Asset::get_by_symbol_assert(account!("wow")).id;
        // Precision 4. $5 is 50_000. 10g is 100_000. 10g in returns $2.50.
        const WEIGHT_AUD: u64 = 50_000;
        const WEIGHT_GOLD: u64 = 100_000;
        const PAY_GOLD: u64 = 100_000;
        const AUD_OUT: u64 = 25_000;

        Wrapper::push_from(&chain, zac)
            .st_crd_lne(dave, wow, Quantity::new(PAY_GOLD), false)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(zac, wow, Quantity::new(PAY_GOLD), false)
            .get()?;
        Wrapper::push_from(&chain, zac)
            .set_forward(None, wow, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_relay(
                aud,
                Quantity::new(WEIGHT_AUD),
                wow,
                Quantity::new(WEIGHT_GOLD),
                0,
            )
            .get()?;
        assert_eq!(aud_wow(john, aud, wow), (WEIGHT_AUD, WEIGHT_GOLD));

        let pay = vec![hop(zac, wow), hop(john, wow), hop(mitchell, aud)];
        let no_line = Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, pay.clone(), Quantity::new(PAY_GOLD)),
                Quantity::new(PAY_GOLD),
                Quantity::new(AUD_OUT),
                None,
            )
            .get()
            .expect_err("Mitchell has not lined John in AUD");
        assert!(
            no_line
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{no_line}"
        );
        assert_eq!(exp(&chain, zac, dave, wow), 0);
        assert_eq!(exp(&chain, john, zac, wow), 0);
        assert_eq!(exp(&chain, mitchell, john, aud), 0);
        assert_eq!(aud_wow(john, aud, wow), (WEIGHT_AUD, WEIGHT_GOLD));

        Wrapper::push_from(&chain, mitchell)
            .st_crd_lne(john, aud, Quantity::new(AUD_OUT), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .path_pay(
                seal(&chain, dave, pay, Quantity::new(PAY_GOLD)),
                Quantity::new(PAY_GOLD),
                Quantity::new(AUD_OUT),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, zac, dave, wow), PAY_GOLD);
        assert_eq!(exp(&chain, john, zac, wow), PAY_GOLD);
        assert_eq!(exp(&chain, mitchell, john, aud), AUD_OUT);
        assert_eq!(exp(&chain, dave, zac, wow), 0);
        assert_eq!(exp(&chain, zac, john, wow), 0);
        assert_eq!(exp(&chain, john, mitchell, aud), 0);
        assert_eq!(
            aud_wow(john, aud, wow),
            (WEIGHT_AUD - AUD_OUT, WEIGHT_GOLD + PAY_GOLD)
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_fx_offer_rebook(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();

        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()?;

        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 50);

        Ok(())
    }

    /// No from-asset debt. A buy books both legs at the order rate.
    /// Lines are capacity. No forward offer.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_sell_only_rebooks_the_posters_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let poster = Wrapper::push_from(&chain, gary);
        poster.deposit(alice, aud, 60.into(), None).get()?;
        poster
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Sell(()),
                10.into(),
                RATE_SCALE,
                100.into(),
                None,
                false,
            )
            .get()?;
        let sell = |bound| {
            Wrapper::push_from(&chain, alice).take_fx(
                gary,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Sell(())),
                100.into(),
                bound,
            )
        };
        sell(FxBound::MaxDebt(50.into())).match_error("FX bound not met")?;
        sell(FxBound::MinReceive(51.into())).match_error("FX bound not met")?;
        sell(FxBound::MinReceive(50.into())).get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 50);
        assert_eq!(
            FxOffer::get_assert(gary, aud, usd, false).remaining.value,
            40
        );
        sell(FxBound::MinReceive(0.into())).match_error("nothing to convert in from_asset")?;
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_books_both_legs_at_order_rate(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(10),
                RATE_SCALE / 2,
                Quantity::new(200),
                None,
                false,
            )
            .get()?;

        let missing = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(45)),
            )
            .get()
            .expect_err("Gary has not lined Alice in USD");
        assert!(
            missing
                .to_string()
                .contains("insufficient path capacity (line + reverse claim)"),
            "{missing}"
        );
        assert_eq!(exp(&chain, alice, gary, aud), 0);

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        let short = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(46)),
            )
            .get()
            .expect_err("fee leaves 45, below the receipt floor");
        assert!(short.to_string().contains("FX bound not met"), "{short}");
        // Nothing is owed, so the fill is a receipt. A debt cap is the
        // other side and must not open the position.
        let debt_side = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(40)),
            )
            .get()
            .expect_err("a fresh buy cannot use a debt cap");
        assert!(
            debt_side.to_string().contains("FX bound not met"),
            "{debt_side}"
        );
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(45)),
            )
            .get()?;
        // 100 − 10 fee, then half.
        assert_eq!(exp(&chain, alice, gary, aud), 100);
        assert_eq!(exp(&chain, gary, alice, usd), 45);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        Ok(())
    }

    /// Leftover debt is a rebook, not a second pair of claims.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_rebooks_existing_debt(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(100),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 50);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        // Actor is who owes the new asset, so each feed can say which way it faces.
        let gary_row = activity_nodes(&chain, gary)
            .into_iter()
            .find(|n| n.get("kind").and_then(|k| k.as_str()) == Some("convert"))
            .expect("gary convert row");
        assert_eq!(gary_row["actor"], "gary");
        assert_eq!(gary_row["counterparty"], "alice");
        let alice_row = activity_nodes(&chain, alice)
            .into_iter()
            .find(|n| n.get("kind").and_then(|k| k.as_str()) == Some("convert"))
            .expect("alice convert row");
        assert_eq!(alice_row["actor"], "gary");
        assert_eq!(alice_row["counterparty"], "gary");
        Ok(())
    }

    /// A buy larger than the old bill rebooks that bill and opens the rest.
    /// The receipt floor applies to the net of both to-asset results.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_buy_fills_past_existing_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(10)),
                Quantity::new(10),
                Quantity::new(10),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(200),
                None,
                false,
            )
            .get()?;

        // 10 rebooks to 5 of debt. 90 opens 45 of receipt. Net 40.
        let short = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(41)),
            )
            .get()
            .expect_err("net receipt is 40, below the receipt floor");
        assert!(short.to_string().contains("FX bound not met"), "{short}");
        assert_eq!(exp(&chain, alice, gary, aud), 10);

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(40)),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 90);
        assert_eq!(exp(&chain, gary, alice, usd), 40);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        Ok(())
    }

    /// A rebook-only offer settles what the taker owes the poster and nothing
    /// else. Both lines are up, so an ordinary buy would open a new trade.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_only_offer_never_opens_a_trade(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(500),
                None,
                true,
            )
            .get()?;

        let past = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(150),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()
            .expect_err("150 is more than the 100 Gary owes");
        assert!(
            past.to_string().contains("amount exceeds your debt"),
            "{past}"
        );
        assert_eq!(exp(&chain, alice, gary, aud), 100);
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, alice, gary, usd), 50);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(
            FxOffer::get(alice, aud, usd, true).unwrap().remaining.value,
            400
        );

        // The debt is settled. Budget is left, but it cannot open a trade.
        let none = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(10),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()
            .expect_err("Gary owes nothing");
        assert!(
            none.to_string()
                .contains("nothing to convert in from_asset"),
            "{none}"
        );
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        Ok(())
    }

    /// A stranger with every line in place still cannot use a rebook-only
    /// offer, because they owe the poster nothing to settle.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_only_offer_refuses_a_taker_with_no_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        // Rebook-only first: the public take below leaves Gary owing Alice.
        for rebook_only in [true, false] {
            Wrapper::push_from(&chain, alice)
                .st_fx_ofr(
                    aud,
                    usd,
                    FxSide::Buy(()),
                    Quantity::new(0),
                    RATE_SCALE / 2,
                    Quantity::new(500),
                    None,
                    rebook_only,
                )
                .get()?;
            let taken = Wrapper::push_from(&chain, gary)
                .take_fx(
                    alice,
                    aud,
                    usd,
                    FxExecution::TakeOrder(FxSide::Buy(())),
                    Quantity::new(100),
                    FxBound::MinReceive(Quantity::new(50)),
                )
                .get();
            if rebook_only {
                let err = taken.expect_err("no debt to settle");
                assert!(
                    err.to_string().contains("nothing to convert in from_asset"),
                    "{err}"
                );
                assert_eq!(exp(&chain, alice, gary, aud), 0);
                assert_eq!(exp(&chain, gary, alice, usd), 0);
            } else {
                // The same take opens a trade when the offer is not rebook-only.
                taken?;
                assert_eq!(exp(&chain, alice, gary, aud), 100);
                assert_eq!(exp(&chain, gary, alice, usd), 50);
            }
        }
        Ok(())
    }

    /// A rebook-only row is not a rate for strangers: path pay cannot find it,
    /// and it does not stop the poster from posting a pool for the pair.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_only_offer_does_not_price_paths_or_block_a_pool(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(500),
                None,
                true,
            )
            .get()?;
        assert!(FxOffer::get(alice, aud, usd, true).is_some());
        assert!(FxOffer::get_path(alice, aud, usd).is_none());

        Wrapper::push_from(&chain, alice)
            .st_relay(aud, Quantity::new(10_000), usd, Quantity::new(15_000), 0)
            .get()?;

        // With a pool up, a rebook-only offer is still allowed. A public one is not.
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                usd,
                aud,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 2,
                Quantity::new(500),
                None,
                true,
            )
            .get()?;
        let public = Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(500),
                None,
                false,
            )
            .get()
            .expect_err("a public creditor-side order conflicts with the pool");
        assert!(
            public.to_string().contains("you have a pool for this pair"),
            "{public}"
        );
        Ok(())
    }

    /// A receipt floor rules out debt even when the minimum is zero.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_min_receive_rejects_debt(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(51)),
                Quantity::new(51),
                Quantity::new(51),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(200),
                None,
                false,
            )
            .get()?;

        // A preview at 49 owed shows a receipt of 1. Execution at owed 51 is a
        // debt of 1. The same absolute bound must not pass.
        let crossed = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(1)),
            )
            .get()
            .expect_err("a receipt floor cannot fill as a debt");
        assert!(
            crossed.to_string().contains("FX bound not met"),
            "{crossed}"
        );
        assert_eq!(exp(&chain, alice, gary, aud), 51);

        // A zero receipt floor allows a wash but not a debt.
        let wash = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()
            .expect_err("a zero receipt floor cannot fill as a debt");
        assert!(wash.to_string().contains("FX bound not met"), "{wash}");
        assert_eq!(exp(&chain, alice, gary, aud), 51);

        // The wash has to hold after the debt covers the whole click. A pure
        // rebook is debt, so 0 is not an open cap.
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(49)),
                Quantity::new(49),
                Quantity::new(49),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 100);
        let covered = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()
            .expect_err("a zero receipt floor cannot fill as a pure rebook");
        assert!(
            covered.to_string().contains("FX bound not met"),
            "{covered}"
        );
        // 100 at half becomes 50 of debt. A cap of 49 is the same miss.
        let cap = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(49)),
            )
            .get()
            .expect_err("pure rebook debt of 50 exceeds the cap of 49");
        assert!(cap.to_string().contains("FX bound not met"), "{cap}");
        assert_eq!(exp(&chain, alice, gary, aud), 100);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        Ok(())
    }

    /// Fee is charged on each slice. A debt cap still rejects a larger debt.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_split_fee_keeps_debt_cap(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .path_pay(
                seal(&chain, gary, vec![hop(alice, aud)], Quantity::new(80)),
                Quantity::new(80),
                Quantity::new(80),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(10),
                RATE_SCALE / 2,
                Quantity::new(200),
                None,
                false,
            )
            .get()?;

        // 80 + 10 rebooks to 45 of debt. 20 − 10 opens 5 of receipt. Net debt is 40.
        let over = Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(39)),
            )
            .get()
            .expect_err("net debt of 40 exceeds the cap of 39");
        assert!(over.to_string().contains("FX bound not met"), "{over}");
        assert_eq!(exp(&chain, alice, gary, aud), 80);

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(40)),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 20);
        assert_eq!(exp(&chain, alice, gary, usd), 40);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        Ok(())
    }

    /// One unit the poster already owes must not turn a buy into a sell.
    /// No sell row exists. The buy still opens, and that unit nets on the from-leg.
    #[psibase::test_case(packages("Tally"))]
    fn test_take_fx_buy_nets_reverse_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_crd_lne(gary, aud, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        // Alice owes Gary 1 AUD. That must not select a sell.
        Wrapper::push_from(&chain, alice)
            .deposit(gary, aud, Quantity::new(1), None)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE / 2,
                Quantity::new(200),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::TakeOrder(FxSide::Buy(())),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(50)),
            )
            .get()?;
        assert_eq!(exp(&chain, alice, gary, aud), 99);
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 50);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        assert!(FxOffer::get(alice, aud, usd, false).is_none());
        Ok(())
    }

    /// Alice caps her new debt at 50 USD. Gary replaces the quote with one
    /// that would charge 500 USD for the same 100 AUD.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_max_debt_rejects_worse_rate(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        // Same action Alice would send for the 0.50 quote. Gary has replaced it.
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 5,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        let taken = Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()
            .expect_err("the new debt exceeds the cap");
        assert!(taken.to_string().contains("FX bound not met"), "{taken}");
        assert_eq!(
            exp(&chain, gary, alice, aud),
            100,
            "worse rate must leave the from-asset debt"
        );
        assert_eq!(
            exp(&chain, gary, alice, usd),
            0,
            "worse rate must not book the unquoted to-asset debt"
        );
        Ok(())
    }

    /// Isabelle owes John 10 kWh. He posts the creditor side: 1 kWh → 0.30 AUD
    /// with a 1 kWh fee. The fee is his charge, so she owes 3.30 AUD
    /// (3.00 for the kWh plus 0.30 for the fee). The kWh debt is gone.
    #[psibase::test_case(packages("Tally"))]
    fn test_posted_fee_favours_john_when_isabelle_converts_kwh(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        // kWh is 3 decimals (1.000 = 1 kWh). AUD is 4 decimals.
        let one_kwh = 1_000u64;
        let ten_kwh = 10 * one_kwh;
        let fee_kwh = one_kwh;
        let aud_for_one_kwh = 3_000u64;
        let rate = aud_for_one_kwh * RATE_SCALE / one_kwh;
        // 10 × 0.30 AUD, plus the 1 kWh fee priced at the same rate.
        let fair_aud = aud_for_one_kwh * 10 + aud_for_one_kwh;

        // Isabelle books the kWh, so she owes John.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, kwh, Quantity::new(ten_kwh), None)
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, kwh), ten_kwh);

        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(ten_kwh),
                FxBound::MaxDebt(Quantity::new(u64::MAX)),
            )
            .get()?;

        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(
            exp(&chain, john, isabelle, aud),
            fair_aud,
            "fee should favour John: 3.30 AUD, not (10 kWh − 1 kWh fee) × 0.30"
        );

        Ok(())
    }

    /// John owes Isabelle 10 kWh. His creditor-side quote does not apply.
    /// He posts the debtor side at the same 1 kWh → 0.30 AUD with a 1 kWh
    /// fee. She takes it, and the fee comes off what he owes: 2.70 AUD.
    #[psibase::test_case(packages("Tally"))]
    fn test_posted_fee_shrinks_debt_when_john_owes_isabelle_kwh(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        let one_kwh = 1_000u64;
        let ten_kwh = 10 * one_kwh;
        let fee_kwh = one_kwh;
        let aud_for_one_kwh = 3_000u64;
        let rate = aud_for_one_kwh * RATE_SCALE / one_kwh;
        // (10 kWh − 1 kWh fee) × 0.30 AUD.
        let owing_aud = aud_for_one_kwh * 9;

        // John books the kWh, so he owes Isabelle.
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, kwh, Quantity::new(ten_kwh), None)
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, kwh), ten_kwh);

        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;

        let wrong_side = Wrapper::push_from(&chain, isabelle).take_fx(
            john,
            kwh,
            aud,
            FxExecution::RebookOnly(()),
            Quantity::new(ten_kwh),
            FxBound::MinReceive(Quantity::new(0)),
        );
        let err = wrong_side
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — rebooking succeeded)".to_string());
        assert!(
            err.contains("FxOffer not found"),
            "creditor-side quote must not rebook debt John owes, got {err}"
        );
        assert_eq!(exp(&chain, isabelle, john, kwh), ten_kwh);
        assert_eq!(exp(&chain, isabelle, john, aud), 0);
        assert_eq!(
            FxOffer::get(john, kwh, aud, true).unwrap().remaining.value,
            ten_kwh
        );

        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Sell(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(ten_kwh),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()?;

        assert_eq!(exp(&chain, isabelle, john, kwh), 0);
        assert_eq!(
            exp(&chain, isabelle, john, aud),
            owing_aud,
            "fee should favour John: 2.70 AUD"
        );
        assert!(FxOffer::get(john, kwh, aud, false).is_none());
        assert_eq!(
            FxOffer::get(john, kwh, aud, true).unwrap().remaining.value,
            ten_kwh,
            "the other side's budget stays"
        );

        Ok(())
    }

    /// Isabelle owes John 10 kWh. She converts 5, with a 1 kWh fee.
    /// Creditor side prices 6 kWh (1.80 AUD). Debtor side prices 4 kWh
    /// (1.20 AUD). The budget falls by the 5 kWh she converted.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_quote_partial_take_prices_the_fee_and_spends_the_take(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        let one_kwh = 1_000u64;
        let ten_kwh = 10 * one_kwh;
        let five_kwh = 5 * one_kwh;
        let fee_kwh = one_kwh;
        let aud_for_one_kwh = 3_000u64;
        let rate = aud_for_one_kwh * RATE_SCALE / one_kwh;
        // (5 kWh + 1 kWh fee) × 0.30 AUD.
        let creditor_aud = aud_for_one_kwh * 6;
        // (5 kWh − 1 kWh fee) × 0.30 AUD.
        let debtor_aud = aud_for_one_kwh * 4;

        Wrapper::push_from(&chain, isabelle)
            .deposit(john, kwh, Quantity::new(ten_kwh), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;

        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(five_kwh),
                FxBound::MaxDebt(Quantity::new(creditor_aud)),
            )
            .get()?;

        assert_eq!(exp(&chain, john, isabelle, kwh), five_kwh);
        assert_eq!(exp(&chain, john, isabelle, aud), creditor_aud);
        assert_eq!(
            FxOffer::get(john, kwh, aud, true).unwrap().remaining.value,
            five_kwh,
            "budget falls by the 5 kWh converted, not by take plus fee"
        );

        // Clear that book, then the same numbers the other way.
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, kwh, Quantity::new(five_kwh), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, aud, Quantity::new(creditor_aud), None)
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(exp(&chain, john, isabelle, aud), 0);

        Wrapper::push_from(&chain, john)
            .deposit(isabelle, kwh, Quantity::new(ten_kwh), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Sell(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(five_kwh),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()?;

        assert_eq!(exp(&chain, isabelle, john, kwh), five_kwh);
        assert_eq!(exp(&chain, isabelle, john, aud), debtor_aud);
        assert_eq!(
            FxOffer::get(john, kwh, aud, false).unwrap().remaining.value,
            five_kwh
        );
        assert_eq!(
            FxOffer::get(john, kwh, aud, true).unwrap().remaining.value,
            five_kwh,
            "the creditor-side budget stays at the earlier partial take"
        );

        Ok(())
    }

    /// A debtor-side fee that is the whole take, or more than the take, is
    /// rejected and changes nothing. The same take on the creditor side
    /// prices take + fee, so it goes through.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_quote_debtor_fee_that_consumes_the_take_fails(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;

        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let kwh = Asset::get_by_symbol_assert(account!("kwh")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        let one_kwh = 1_000u64;
        let ten_kwh = 10 * one_kwh;
        let fee_kwh = one_kwh;
        let aud_for_one_kwh = 3_000u64;
        let rate = aud_for_one_kwh * RATE_SCALE / one_kwh;
        // (1 kWh + 1 kWh fee) × 0.30 AUD.
        let creditor_aud = aud_for_one_kwh * 2;

        Wrapper::push_from(&chain, john)
            .deposit(isabelle, kwh, Quantity::new(ten_kwh), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Sell(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;

        for take in [one_kwh, one_kwh / 2] {
            let rejected = Wrapper::push_from(&chain, isabelle).take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(take),
                FxBound::MinReceive(Quantity::new(0)),
            );
            let err = rejected
                .trace
                .error_text()
                .unwrap_or_else(|| "(no error — rebooking succeeded)".to_string());
            assert!(
                err.contains("fixed fee consumes entire amount"),
                "take {take} with a {fee_kwh} fee: {err}"
            );
        }
        assert_eq!(exp(&chain, isabelle, john, kwh), ten_kwh);
        assert_eq!(exp(&chain, isabelle, john, aud), 0);
        assert_eq!(
            FxOffer::get(john, kwh, aud, false).unwrap().remaining.value,
            ten_kwh
        );

        // Flip the book: Isabelle owes John 1 kWh. Adding the fee prices 2 kWh.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, kwh, Quantity::new(ten_kwh + one_kwh), None)
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, kwh), one_kwh);
        assert_eq!(exp(&chain, isabelle, john, kwh), 0);
        Wrapper::push_from(&chain, john)
            .st_fx_ofr(
                kwh,
                aud,
                FxSide::Buy(()),
                Quantity::new(fee_kwh),
                rate,
                Quantity::new(ten_kwh),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                kwh,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(one_kwh),
                FxBound::MaxDebt(Quantity::new(creditor_aud)),
            )
            .get()?;

        assert_eq!(exp(&chain, john, isabelle, kwh), 0);
        assert_eq!(exp(&chain, john, isabelle, aud), creditor_aud);
        assert_eq!(
            FxOffer::get(john, kwh, aud, true).unwrap().remaining.value,
            ten_kwh - one_kwh
        );
        assert_eq!(
            FxOffer::get(john, kwh, aud, false).unwrap().remaining.value,
            ten_kwh
        );

        Ok(())
    }

    /// 1.20 with 5% off each way. Posts the four rows an exchange would:
    /// both directions, both debt sides, no fixed fee. A USD→AUD row does
    /// not quote AUD→USD.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_quote_exchange_both_directions_and_both_debt_sides(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let spread = PPM_SCALE * 5 / 100;
        let (forward, back) = crate::math::try_exchange_rates(1_200_000, spread).unwrap();
        assert_eq!((forward, back), (1_140_000, 791_666));
        assert_eq!(crate::math::try_exchange_rates(0, 0), None);
        assert_eq!(crate::math::try_exchange_rates(1_200_000, PPM_SCALE), None);
        assert_eq!(crate::math::try_exchange_rates(1, PPM_SCALE - 1), None);
        assert_eq!(crate::math::try_exchange_rates(1_000_000_000_001, 0), None);

        Wrapper::push(&chain).init().get()?;

        let john = account!("john");
        let isabelle = account!("isabelle");
        chain.new_account(john).unwrap();
        chain.new_account(isabelle).unwrap();

        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        // Precision 4: 10.0000 of either asset.
        let ten = 100_000u64;

        let same = Wrapper::push_from(&chain, john).st_fx_ofr(
            usd,
            usd,
            FxSide::Buy(()),
            Quantity::new(0),
            forward,
            Quantity::new(ten),
            None,
            false,
        );
        let err = same
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("currency convert requires different assets"),
            "{err}"
        );
        assert!(FxOffer::get(john, usd, usd, true).is_none());

        for side in [FxSide::Buy(()), FxSide::Sell(())] {
            Wrapper::push_from(&chain, john)
                .st_fx_ofr(
                    usd,
                    aud,
                    side,
                    Quantity::new(0),
                    forward,
                    Quantity::new(ten),
                    None,
                    false,
                )
                .get()?;
        }

        // She owes him 1 raw AUD. USD→AUD rows must not fill in the other way.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, aud, Quantity::new(1), None)
            .get()?;
        let missing = Wrapper::push_from(&chain, isabelle).take_fx(
            john,
            aud,
            usd,
            FxExecution::RebookOnly(()),
            Quantity::new(1),
            FxBound::MaxDebt(Quantity::new(1)),
        );
        let err = missing
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — rebooking succeeded)".to_string());
        assert!(
            err.contains("FxOffer not found"),
            "USD→AUD must not quote AUD→USD, got {err}"
        );
        assert_eq!(exp(&chain, john, isabelle, aud), 1);
        assert_eq!(exp(&chain, john, isabelle, usd), 0);
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, aud, Quantity::new(1), None)
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, aud), 0);
        assert_eq!(exp(&chain, isabelle, john, aud), 0);

        // They owe him 10 USD. 10 × 1.14 = 11.4000 AUD.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, usd, Quantity::new(ten), None)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                usd,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(ten),
                FxBound::MaxDebt(Quantity::new(114_000)),
            )
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, usd), 0);
        assert_eq!(exp(&chain, john, isabelle, aud), 114_000);
        assert!(FxOffer::get(john, usd, aud, true).is_none());
        assert_eq!(
            FxOffer::get(john, usd, aud, false).unwrap().remaining.value,
            ten
        );

        Wrapper::push_from(&chain, john)
            .deposit(isabelle, aud, Quantity::new(114_000), None)
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, aud), 0);

        // He owes her 10 USD. Same rate, the other debt side.
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, usd, Quantity::new(ten), None)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                usd,
                aud,
                FxExecution::RebookOnly(()),
                Quantity::new(ten),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, usd), 0);
        assert_eq!(exp(&chain, isabelle, john, aud), 114_000);
        assert!(FxOffer::get(john, usd, aud, false).is_none());
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, aud, Quantity::new(114_000), None)
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, aud), 0);

        for side in [FxSide::Buy(()), FxSide::Sell(())] {
            Wrapper::push_from(&chain, john)
                .st_fx_ofr(
                    aud,
                    usd,
                    side,
                    Quantity::new(0),
                    back,
                    Quantity::new(ten),
                    None,
                    false,
                )
                .get()?;
        }
        assert!(FxOffer::get(john, usd, aud, true).is_none());
        assert!(FxOffer::get(john, usd, aud, false).is_none());
        for side in [true, false] {
            let row = FxOffer::get(john, aud, usd, side).unwrap();
            assert_eq!(row.fee_fixed.value, 0);
            assert_eq!(row.fx_rate, back);
            assert_eq!(row.remaining.value, ten);
        }

        // 10 AUD × 0.791666 is 7.91666 USD. Isabelle owes it, so it rounds up.
        Wrapper::push_from(&chain, isabelle)
            .deposit(john, aud, Quantity::new(ten), None)
            .get()?;
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(ten),
                FxBound::MaxDebt(Quantity::new(79_167)),
            )
            .get()?;
        assert_eq!(exp(&chain, john, isabelle, aud), 0);
        assert_eq!(exp(&chain, john, isabelle, usd), 79_167);
        assert!(FxOffer::get(john, aud, usd, true).is_none());
        assert_eq!(
            FxOffer::get(john, aud, usd, false).unwrap().remaining.value,
            ten
        );

        Wrapper::push_from(&chain, john)
            .deposit(isabelle, usd, Quantity::new(79_167), None)
            .get()?;
        Wrapper::push_from(&chain, john)
            .deposit(isabelle, aud, Quantity::new(ten), None)
            .get()?;
        // John owes it this time, so it rounds down.
        Wrapper::push_from(&chain, isabelle)
            .take_fx(
                john,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(ten),
                FxBound::MinReceive(Quantity::new(0)),
            )
            .get()?;
        assert_eq!(exp(&chain, isabelle, john, aud), 0);
        assert_eq!(exp(&chain, isabelle, john, usd), 79_166);
        assert!(FxOffer::get(john, aud, usd, false).is_none());
        assert!(
            FxOffer::get(john, usd, aud, true).is_none(),
            "the other direction stays gone after it was spent"
        );

        Ok(())
    }

    /// A debt the taker owes rounds up when it is rebooked, so rebooking
    /// in slices costs what taking it at once does. At 0.65, 6 AUD is
    /// 3.9 USD: one take owes 4, and so do two takes of 3.
    #[psibase::test_case(packages("Tally"))]
    fn test_a_rebooked_debt_rounds_up_so_slices_save_nothing(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let n = fx_net(&chain);
        Wrapper::push_from(&chain, n.john)
            .st_fx_ofr(
                n.aud,
                n.usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 65 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, n.isabelle)
            .deposit(n.john, n.aud, Quantity::new(6), None)
            .get()?;
        for _ in 0..2 {
            Wrapper::push_from(&chain, n.isabelle)
                .take_fx(
                    n.john,
                    n.aud,
                    n.usd,
                    FxExecution::RebookOnly(()),
                    Quantity::new(3),
                    FxBound::MaxDebt(Quantity::new(2)),
                )
                .get()?;
        }
        assert_eq!(exp(&chain, n.john, n.isabelle, n.aud), 0);
        assert_eq!(exp(&chain, n.john, n.isabelle, n.usd), 4);
        Ok(())
    }

    /// From-asset `remaining` caps rebooking and path FX. A take larger than
    /// what is left is rejected whole. Posting again replaces what is left.
    #[psibase::test_case(packages("Tally"))]
    fn test_fx_offer_remaining_caps_rebook_and_path(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        let steve = account!("steve");
        for a in [alice, gary, steve] {
            chain.new_account(a).unwrap();
        }
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;

        let zero = Wrapper::push_from(&chain, gary).st_fx_ofr(
            aud,
            usd,
            FxSide::Buy(()),
            Quantity::new(0),
            RATE_SCALE * 50 / 100,
            Quantity::new(0),
            None,
            false,
        );
        let err = zero
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer remaining must be positive"),
            "zero remaining: {err}"
        );
        assert!(FxOffer::get(gary, aud, usd, true).is_none());

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(40),
                None,
                false,
            )
            .get()?;

        let over = Wrapper::push_from(&chain, alice).take_fx(
            gary,
            aud,
            usd,
            FxExecution::RebookOnly(()),
            Quantity::new(100),
            FxBound::MaxDebt(Quantity::new(u64::MAX)),
        );
        let err = over
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "rebook over remaining: {err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 100);
        assert_eq!(exp(&chain, gary, alice, usd), 0);
        assert_eq!(
            FxOffer::get_assert(gary, aud, usd, true).remaining.value,
            40
        );

        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(40),
                FxBound::MaxDebt(Quantity::new(20)),
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 60);
        assert_eq!(exp(&chain, gary, alice, usd), 20);
        assert!(FxOffer::get(gary, aud, usd, true).is_none());
        assert!(Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(1),
                FxBound::MaxDebt(Quantity::new(1)),
            )
            .get()
            .is_err());
        assert_eq!(exp(&chain, gary, alice, aud), 60);

        // 60 of exposure against a budget of 50 must not fill 50 and leave 10.
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(50),
                None,
                false,
            )
            .get()?;
        let partial = Wrapper::push_from(&chain, alice).take_fx(
            gary,
            aud,
            usd,
            FxExecution::RebookOnly(()),
            Quantity::new(100),
            FxBound::MaxDebt(Quantity::new(u64::MAX)),
        );
        let err = partial
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "no partial fill: {err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 60);
        assert_eq!(exp(&chain, gary, alice, usd), 20);
        assert_eq!(
            FxOffer::get_assert(gary, aud, usd, true).remaining.value,
            50
        );

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(60),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(60),
                FxBound::MaxDebt(Quantity::new(30)),
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 50);
        assert!(FxOffer::get(gary, aud, usd, true).is_none());

        // 1000 AUD at 0.70 needs 1000 of budget. 500 delivers 350 USD.
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(gary, usd, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 70 / 100,
                Quantity::new(500),
                None,
                false,
            )
            .get()?;

        let too_big = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, aud), hop(steve, usd)],
                Quantity::new(1_000),
            ),
            Quantity::new(1_000),
            Quantity::new(700),
            None,
        );
        let err = too_big
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "path over remaining: {err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, steve, gary, usd), 0);
        assert_eq!(
            FxOffer::get_assert(gary, aud, usd, true).remaining.value,
            500
        );

        let id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(700),
                "x".into(),
                None,
                None,
                None,
                None,
            )
            .get()?;
        let inv = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(&chain, alice, vec![hop(gary, aud), hop(steve, usd)], id),
            Quantity::new(2_000),
            InvoiceId::Id(id),
        );
        let err = inv
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error)".to_string());
        assert!(
            err.contains("fx offer amount exceeds remaining"),
            "invoice over remaining: {err}"
        );
        assert_eq!(PayRequest::get_assert(id).remaining.value, 700);
        assert_eq!(exp(&chain, steve, gary, usd), 0);

        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(500),
                ),
                Quantity::new(500),
                Quantity::new(350),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 500);
        assert_eq!(exp(&chain, steve, gary, usd), 350);
        assert!(FxOffer::get(gary, aud, usd, true).is_none());
        assert!(Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(
                    &chain,
                    alice,
                    vec![hop(gary, aud), hop(steve, usd)],
                    Quantity::new(1)
                ),
                Quantity::new(1),
                Quantity::new(0),
                None
            )
            .get()
            .is_err());
        assert_eq!(exp(&chain, gary, alice, aud), 500);
        assert_eq!(exp(&chain, steve, gary, usd), 350);

        Ok(())
    }

    /// Rebooking nets `from_asset` before the rebook. A reverse claim of 40 against
    /// a 100 claim leaves 60 to convert — no separate `net` first.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_nets_from_asset_first(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        // Reverse 40 AUD (Gary books value from Alice). Deposit auto-nets
        // to 60; rebooking also nets, so a live two-way book is the same.
        Wrapper::push_from(&chain, gary)
            .deposit(alice, aud, Quantity::new(40), None)
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 60);
        assert_eq!(exp(&chain, alice, gary, aud), 0);

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(60)),
            )
            .get()?;

        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, alice, gary, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 60);
        Ok(())
    }

    /// Reverse claim in the destination asset is cancelled by rebooking.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_autonets_reverse_to_asset(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        // Gary already owes Alice 80 USD.
        Wrapper::push_from(&chain, gary)
            .deposit(alice, usd, Quantity::new(80), None)
            .get()?;
        assert_eq!(exp(&chain, alice, gary, usd), 80);

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(100)),
            )
            .get()?;

        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 20);
        assert_eq!(exp(&chain, alice, gary, usd), 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_uses_claim_debtor_when_both_quote(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10_000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;

        // Alice owes Gary the AUD, so she posts that side of the quote.
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Sell(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 80 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        // Taker uses the maker's quote: Gary takes Alice's 0.50, not his 0.80.
        Wrapper::push_from(&chain, gary)
            .take_fx(
                alice,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MinReceive(Quantity::new(50)),
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 50);
        Ok(())
    }

    /// Rebooking uses the counterparty's quote, not the sender's. Alice cannot
    /// rebook at her own 1:1; she can take Gary's 0.50.
    #[psibase::test_case(packages("Tally"))]
    fn test_rebook_uses_counterparty_offer(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let gary = account!("gary");
        chain.new_account(alice).unwrap();
        chain.new_account(gary).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, gary)
            .st_crd_lne(alice, aud, Quantity::new(10000), false)
            .get()?;
        Wrapper::push_from(&chain, alice)
            .path_pay(
                seal(&chain, alice, vec![hop(gary, aud)], 100.into()),
                100.into(),
                100.into(),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                0.into(),
                RATE_SCALE,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;

        let no_offer = Wrapper::push_from(&chain, alice).take_fx(
            gary,
            aud,
            usd,
            FxExecution::RebookOnly(()),
            100.into(),
            FxBound::MaxDebt(100.into()),
        );
        let err = no_offer
            .trace
            .error_text()
            .unwrap_or_else(|| "(no error — rebooking succeeded)".to_string());
        assert!(
            err.contains("FxOffer not found"),
            "test_rebook_uses_counterparty_offer: want offer missing, got {err}"
        );
        assert_eq!(exp(&chain, gary, alice, aud), 100);
        assert_eq!(exp(&chain, gary, alice, usd), 0);

        Wrapper::push_from(&chain, gary)
            .st_fx_ofr(
                aud,
                usd,
                FxSide::Buy(()),
                Quantity::new(0),
                RATE_SCALE * 50 / 100,
                Quantity::new(u64::MAX),
                None,
                false,
            )
            .get()?;
        Wrapper::push_from(&chain, alice)
            .take_fx(
                gary,
                aud,
                usd,
                FxExecution::RebookOnly(()),
                Quantity::new(100),
                FxBound::MaxDebt(Quantity::new(50)),
            )
            .get()?;
        assert_eq!(exp(&chain, gary, alice, aud), 0);
        assert_eq!(exp(&chain, gary, alice, usd), 50);
        Ok(())
    }

    // ---- Pair model: one signed balance per (low, high, asset) -----------

    /// The stored row between `a` and `b`, whichever order they sort in.
    fn pair_row(a: AccountNumber, b: AccountNumber, asset: u16) -> Option<Pair> {
        let (low, high) = if a.value < b.value { (a, b) } else { (b, a) };
        PairTable::read().get_index_pk().get(&(low, high, asset))
    }

    /// Signed balance as `x` sees it: positive when `y` owes `x`.
    fn signed_for(x: AccountNumber, y: AccountNumber, asset: u16) -> i64 {
        match pair_row(x, y, asset) {
            None => 0,
            Some(row) if row.low == x => row.balance,
            Some(row) => -row.balance,
        }
    }

    /// Both directions at once: `(what y owes x, what x owes y)`.
    fn both(chain: &psibase::Chain, x: AccountNumber, y: AccountNumber, asset: u16) -> (u64, u64) {
        (exp(chain, x, y, asset), exp(chain, y, x, asset))
    }

    /// Deposit, draw and net between `x` and `y`. The script only names the
    /// roles, so running it with the two accounts swapped runs it with the
    /// other account on the `low` side of the row.
    fn net_scenario(chain: &psibase::Chain, x: AccountNumber, y: AccountNumber) {
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        // `deposit` is signed by the debtor: the depositor becomes the creditor.
        // y owes x 100.
        Wrapper::push_from(chain, y)
            .deposit(x, usd, Quantity::new(100), None)
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (100, 0));
        assert_eq!(signed_for(x, y, usd), 100);
        assert_eq!(signed_for(y, x, usd), -100);

        // x owes y 30: cancels against the 100. y owes x 70.
        Wrapper::push_from(chain, x)
            .deposit(y, usd, Quantity::new(30), None)
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (70, 0));
        assert_eq!(signed_for(x, y, usd), 70);

        // x owes y 100: cancels the 70 and flips. x owes y 30.
        Wrapper::push_from(chain, x)
            .deposit(y, usd, Quantity::new(100), None)
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (0, 30));
        assert_eq!(signed_for(x, y, usd), -30);

        // y owes x 30: exactly cancels. The row is gone.
        Wrapper::push_from(chain, y)
            .deposit(x, usd, Quantity::new(30), None)
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (0, 0));
        assert!(pair_row(x, y, usd).is_none());

        // Draws net the same way. y lines x, x draws 50 on y: x owes y 50.
        Wrapper::push_from(chain, y)
            .st_crd_lne(x, usd, Quantity::new(1_000), false)
            .get()
            .unwrap();
        Wrapper::push_from(chain, x)
            .path_pay(
                seal(&chain, x, vec![hop(y, usd)], Quantity::new(50)),
                Quantity::new(50),
                Quantity::new(50),
                None,
            )
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (0, 50));
        assert_eq!(signed_for(x, y, usd), -50);

        // x lines y, y draws 80 on x: the 50 cancels first, then 30 is new.
        // x lent y 30 on net.
        Wrapper::push_from(chain, x)
            .st_crd_lne(y, usd, Quantity::new(1_000), true)
            .get()
            .unwrap();
        Wrapper::push_from(chain, y)
            .path_pay(
                seal(&chain, y, vec![hop(x, usd)], Quantity::new(80)),
                Quantity::new(80),
                Quantity::new(80),
                None,
            )
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (30, 0));
        assert_eq!(signed_for(x, y, usd), 30);
        // Only the 30 of new use spends x's depleting budget.
        assert_eq!(Pair::line(x, y, usd).unwrap().remaining.value, 970);
        assert_eq!(Pair::line(y, x, usd).unwrap().remaining.value, 1_000);

        // Lines survive the row going through zero.
        Wrapper::push_from(chain, x)
            .forgive(y, usd, Quantity::new(30))
            .get()
            .unwrap();
        assert_eq!(both(chain, x, y, usd), (0, 0));
        assert_eq!(signed_for(x, y, usd), 0);
        let row = pair_row(x, y, usd).expect("both lines keep the row");
        assert!(row.low_line.is_some() && row.high_line.is_some());
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pair_net_when_first_account_is_low(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let (low, high) = if a.value < b.value { (a, b) } else { (b, a) };
        assert!(low.value < high.value);

        net_scenario(&chain, low, high);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let row = pair_row(low, high, usd).unwrap();
        assert_eq!((row.low, row.high), (low, high));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pair_net_when_first_account_is_high(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let (low, high) = if a.value < b.value { (a, b) } else { (b, a) };
        assert!(low.value < high.value);

        net_scenario(&chain, high, low);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let row = pair_row(low, high, usd).unwrap();
        assert_eq!((row.low, row.high), (low, high));
        Ok(())
    }

    /// The same script on three unrelated pairs. Going round the cycle
    /// p -> q -> r -> p, at least one pair has its first account on the low
    /// side of the row and at least one has it on the high side.
    #[psibase::test_case(packages("Tally"))]
    fn test_pair_net_other_names_both_orders(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let p = account!("carol");
        let q = account!("zed");
        let r = account!("aaron");
        for acct in [p, q, r] {
            chain.new_account(acct).unwrap();
        }
        let pairs = [(p, q), (q, r), (r, p)];
        let first_is_low = pairs.iter().filter(|(x, y)| x.value < y.value).count();
        assert!(
            (1..=2).contains(&first_is_low),
            "a cycle cannot be ordered the same way throughout"
        );
        for (x, y) in pairs {
            net_scenario(&chain, x, y);
        }
        Ok(())
    }

    /// A deposit against a reverse claim: smaller cancels part, equal cancels
    /// it, larger flips the direction. Forgive only writes off what is owed.
    #[psibase::test_case(packages("Tally"))]
    fn test_pair_deposit_nets_flips_and_forgive(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        // A owes B 30.
        Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(30), None)
            .get()?;
        assert_eq!(both(&chain, b, a, usd), (30, 0));

        // B owes A 100: 30 cancels, so B owes A 70 and A owes B nothing.
        Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(100), None)
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 70);
        assert_eq!(exp(&chain, b, a, usd), 0);

        // A owes B 25 more: cancels 25 of the 70.
        Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(25), None)
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 45);
        assert_eq!(exp(&chain, b, a, usd), 0);

        // Forgive is by the creditor only. B owes A, so B forgiving does nothing.
        Wrapper::push_from(&chain, b)
            .forgive(a, usd, Quantity::new(10))
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 45);
        assert_eq!(exp(&chain, b, a, usd), 0);

        // Partial write-off, then an over-ask capped at what is left.
        Wrapper::push_from(&chain, a)
            .forgive(b, usd, Quantity::new(20))
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 25);
        assert_eq!(exp(&chain, b, a, usd), 0);
        Wrapper::push_from(&chain, a)
            .forgive(b, usd, Quantity::new(1_000))
            .get()?;
        assert_eq!(both(&chain, a, b, usd), (0, 0));
        assert!(pair_row(a, b, usd).is_none());

        // Written-off debt does not become a claim the other way.
        Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(5), None)
            .get()?;
        assert_eq!(both(&chain, b, a, usd), (5, 0));
        Ok(())
    }

    /// `rm_crd_lne` erases the line and nothing else. The row goes only when
    /// both the balance and both lines are empty.
    #[psibase::test_case(packages("Tally"))]
    fn test_pair_rm_line_keeps_balance_and_row_lifecycle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;

        // A line alone makes a row.
        assert!(pair_row(a, b, usd).is_none());
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(500), false)
            .get()?;
        let row = pair_row(a, b, usd).expect("line row");
        assert_eq!(row.balance, 0);
        assert!(pair_row(a, b, aud).is_none(), "rows are per asset");

        // B draws 100. Removing A's line leaves what B owes.
        Wrapper::push_from(&chain, b)
            .path_pay(
                seal(&chain, b, vec![hop(a, usd)], Quantity::new(100)),
                Quantity::new(100),
                Quantity::new(100),
                None,
            )
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 100);
        Wrapper::push_from(&chain, a).rm_crd_lne(b, usd).get()?;
        assert!(Pair::line(a, b, usd).is_none());
        assert_eq!(exp(&chain, a, b, usd), 100);
        assert_eq!(signed_for(a, b, usd).abs(), 100);
        assert!(pair_row(a, b, usd).is_some(), "balance keeps the row");
        // Removing it again is an error: there is no line.
        assert!(Wrapper::push_from(&chain, a)
            .rm_crd_lne(b, usd)
            .get()
            .is_err());
        // Without a line B cannot draw more.
        assert!(Wrapper::push_from(&chain, b)
            .path_pay(
                seal(&chain, b, vec![hop(a, usd)], Quantity::new(1)),
                Quantity::new(1),
                Quantity::new(1),
                None
            )
            .get()
            .is_err());

        // Zero balance, no line: the row is gone.
        Wrapper::push_from(&chain, a)
            .forgive(b, usd, Quantity::new(100))
            .get()?;
        assert_eq!(both(&chain, a, b, usd), (0, 0));
        assert!(pair_row(a, b, usd).is_none());

        // A line survives the balance reaching zero.
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(500), false)
            .get()?;
        Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(40), None)
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), 40);
        Wrapper::push_from(&chain, a)
            .forgive(b, usd, Quantity::new(40))
            .get()?;
        let row = pair_row(a, b, usd).expect("line keeps the row");
        assert_eq!(row.balance, 0);
        assert_eq!(Pair::line(a, b, usd).unwrap().limit.value, 500);

        // The two sides' lines are independent.
        Wrapper::push_from(&chain, b)
            .st_crd_lne(a, usd, Quantity::new(300), true)
            .get()?;
        assert_eq!(Pair::line(a, b, usd).unwrap().limit.value, 500);
        let theirs = Pair::line(b, a, usd).unwrap();
        assert_eq!(theirs.limit.value, 300);
        assert!(theirs.deplete_on_debit);
        assert!(!Pair::line(a, b, usd).unwrap().deplete_on_debit);

        Wrapper::push_from(&chain, a).rm_crd_lne(b, usd).get()?;
        assert!(Pair::line(a, b, usd).is_none());
        assert_eq!(Pair::line(b, a, usd).unwrap().limit.value, 300);
        assert!(pair_row(a, b, usd).is_some());

        Wrapper::push_from(&chain, b).rm_crd_lne(a, usd).get()?;
        assert!(Pair::line(b, a, usd).is_none());
        assert!(pair_row(a, b, usd).is_none(), "empty row is deleted");
        Ok(())
    }

    /// The balance is an `i64`. A claim above that is rejected and leaves
    /// the ledger as it was.
    #[psibase::test_case(packages("Tally"))]
    fn test_pair_deposit_rejects_balance_range(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        for amount in [u64::MAX, i64::MAX as u64 + 1] {
            let err = Wrapper::push_from(&chain, b)
                .deposit(a, usd, Quantity::new(amount), None)
                .get()
                .expect_err("above i64::MAX");
            assert!(err.to_string().contains("balance range"), "{err}");
            assert_eq!(both(&chain, a, b, usd), (0, 0));
            assert!(pair_row(a, b, usd).is_none());
        }

        // Existing state is untouched by a rejected deposit.
        Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(10), None)
            .get()?;
        let err = Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(u64::MAX), None)
            .get()
            .expect_err("above i64::MAX");
        assert!(err.to_string().contains("balance range"), "{err}");
        assert_eq!(both(&chain, a, b, usd), (10, 0));
        // The reverse direction would net, but the size check is first.
        let err = Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(u64::MAX), None)
            .get()
            .expect_err("above i64::MAX");
        assert!(err.to_string().contains("balance range"), "{err}");
        assert_eq!(both(&chain, a, b, usd), (10, 0));

        // i64::MAX itself fits. One more in the same direction overflows.
        Wrapper::push_from(&chain, a)
            .forgive(b, usd, Quantity::new(10))
            .get()?;
        Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(i64::MAX as u64), None)
            .get()?;
        assert_eq!(exp(&chain, a, b, usd), i64::MAX as u64);
        let over = Wrapper::push_from(&chain, b)
            .deposit(a, usd, Quantity::new(1), None)
            .get()
            .expect_err("balance would pass i64::MAX");
        assert!(over.to_string().contains("overflow"), "{over}");
        assert_eq!(exp(&chain, a, b, usd), i64::MAX as u64);
        // The other direction nets down, and can then flip within range.
        Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(i64::MAX as u64), None)
            .get()?;
        assert_eq!(both(&chain, a, b, usd), (0, 0));
        assert!(pair_row(a, b, usd).is_none());
        Ok(())
    }

    /// Re-posting a line keeps `remaining` unless the new limit is lower. A
    /// revolving line's `remaining` follows its limit until it is spent.
    #[psibase::test_case(packages("Tally"))]
    fn test_pair_line_repost_clamps_remaining(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let a = account!("alice");
        let b = account!("bob");
        chain.new_account(a).unwrap();
        chain.new_account(b).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let remaining = || Pair::line(a, b, usd).unwrap().remaining.value;

        // Revolving: remaining tracks the limit both ways.
        for limit in [100, 50, 200] {
            Wrapper::push_from(&chain, a)
                .st_crd_lne(b, usd, Quantity::new(limit), false)
                .get()?;
            assert_eq!(remaining(), limit);
        }

        // Depleting: spend 60 of a 200 budget.
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(200), true)
            .get()?;
        assert_eq!(remaining(), 200);
        Wrapper::push_from(&chain, b)
            .path_pay(
                seal(&chain, b, vec![hop(a, usd)], Quantity::new(60)),
                Quantity::new(60),
                Quantity::new(60),
                None,
            )
            .get()?;
        assert_eq!(remaining(), 140);

        // A lower limit clamps the budget down.
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(100), true)
            .get()?;
        assert_eq!(remaining(), 100);
        // A higher limit does not bring it back up.
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(500), true)
            .get()?;
        assert_eq!(remaining(), 100);
        // Neither does a toggle through revolving.
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(500), false)
            .get()?;
        Wrapper::push_from(&chain, a)
            .st_crd_lne(b, usd, Quantity::new(500), true)
            .get()?;
        assert_eq!(remaining(), 100);
        // The balance is unaffected by line edits.
        assert_eq!(exp(&chain, a, b, usd), 60);

        // Repaying (netting) does not give the spent budget back.
        Wrapper::push_from(&chain, a)
            .deposit(b, usd, Quantity::new(60), None)
            .get()?;
        assert_eq!(both(&chain, a, b, usd), (0, 0));
        assert_eq!(remaining(), 100);
        Ok(())
    }

    // ---- Token pools -----------------------------------------------------

    struct PoolNet {
        john: AccountNumber,
        dan: AccountNumber,
        aud: u16,
        gas: u32,
    }

    /// `from` hands `to` some tokens, the way a person would: credit, then
    /// the receiver takes it.
    fn give_tokens(
        chain: &psibase::Chain,
        from: AccountNumber,
        to: AccountNumber,
        token_id: u32,
        amount: u64,
    ) {
        let seq = Tokens::push_from(chain, from)
            .transfer(
                token_id,
                Address::own(from),
                Address::own(to),
                amount.into(),
                "give".into(),
                vec![],
                TransferFlags::WAIT,
                Terms::NONE,
            )
            .get()
            .unwrap();
        let holder = Tokens::push_from(chain, to);
        holder.accept(token_id).get().unwrap();
        holder
            .transfer(
                token_id,
                Address::tagged(from, to, Kind::WAITING, seq.tag()),
                Address::own(to),
                amount.into(),
                "take".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
            .get()
            .unwrap();
    }

    fn token_pool(chain: &psibase::Chain) -> PoolNet {
        Wrapper::push(chain).init().get().unwrap();
        let john = account!("john");
        let dan = account!("dan");
        chain.new_account(john).unwrap();
        chain.new_account(dan).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(chain, john, john, 21_000);
        post_token_pool(chain, john, aud, gas, 20_000, 20_000);
        give_tokens(chain, john, dan, gas, 1_000);
        PoolNet {
            john,
            dan,
            aud,
            gas,
        }
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_pool_close_returns_live_reserve_and_preserves_claims(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let PoolNet {
            john,
            dan,
            aud,
            gas,
        } = token_pool(&chain);
        credit_relay(&chain, dan, gas, 1_000);
        Wrapper::push_from(&chain, dan)
            .tok_relay_in(john, aud, gas, Quantity::new(1_000), Quantity::new(952))
            .get()?;
        // Dan spends 500 of his 952 claim to buy back 537 tokens.
        Wrapper::push_from(&chain, dan)
            .tok_relay_out(
                john,
                aud,
                gas,
                Quantity::new(500),
                Quantity::new(537),
                Quantity::new(500),
            )
            .get()?;
        let remaining = 20_000 + 1_000 - 537;
        assert_eq!(pair_bal(&chain, john, aud, gas), remaining);
        assert_eq!(both(&chain, dan, john, aud), (452, 0));

        Wrapper::push_from(&chain, dan)
            .rm_tok_relay(aud, gas)
            .get()
            .expect_err("Dan cannot close John's pool");
        let reserve = pair_address(john, aud, gas);
        Wrapper::push_from(&chain, john)
            .rm_tok_relay(aud, gas)
            .get()?;
        assert!(TokenRelay::get(john, aud, gas).is_none());
        assert_eq!(escrow_balance(&chain, gas, reserve), 0);
        assert_eq!(shared_from_tally(&chain, gas, john), remaining);
        assert_eq!(shared_from_tally(&chain, gas, dan), 537);
        assert_eq!(both(&chain, dan, john, aud), (452, 0));

        // Without auto-debit, John can claim the payout before reposting.
        assert_pending_tokens(&chain, gas, john, "2.0463");
        take_from_tally(&chain, john, gas, remaining);
        post_token_pool(&chain, john, aud, gas, 10_000, 12_000);
        assert_eq!(pair_bal(&chain, john, aud, gas), 12_000);
        assert_eq!(
            TokenRelay::get_assert(john, aud, gas).reserve_tally.value,
            10_000
        );
        assert_eq!(both(&chain, dan, john, aud), (452, 0));
        Ok(())
    }

    /// A stranger can discover the pair but cannot list or quote the pool.
    #[psibase::test_case(packages("Tally"))]
    fn test_pool_listing_is_private_to_neighbours(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = token_pool(&chain);
        let list = "{ tokenRelays { owner assetId tokenId reserveTally tokenReserve } }";

        let signed_out = tally_gql(&chain, list)?;
        assert!(gql_error(&signed_out).contains("sign in"), "{signed_out}");
        let theirs = tally_gql_as(&chain, net.dan, list)?;
        assert_eq!(
            theirs.pointer("/data/tokenRelays"),
            Some(&serde_json::json!([])),
            "{theirs}"
        );
        let quote = tally_gql_as(
            &chain,
            net.dan,
            &format!(
                r#"{{ tokenSwapQuote(owner: "john", assetId: {}, tokenId: {}, amount: "100", tokensIn: false) {{ tokens }} }}"#,
                net.aud, net.gas
            ),
        )?;
        assert!(gql_error(&quote).contains("does not exist"), "{quote}");
        // The swap page can still offer the pair: it names no pool.
        let pairs = tally_gql_as(&chain, net.dan, "{ tokenSwapPairs { assetId tokenId } }")?;
        assert_eq!(
            pairs.pointer("/data/tokenSwapPairs"),
            Some(&serde_json::json!([{ "assetId": net.aud, "tokenId": net.gas }])),
            "{pairs}"
        );

        Wrapper::push_from(&chain, net.john)
            .st_crd_lne(net.dan, net.aud, Quantity::new(0), false)
            .get()?;
        let expected = serde_json::json!([{
            "owner": "john",
            "assetId": net.aud,
            "tokenId": net.gas,
            "reserveTally": "2.0000",
            "tokenReserve": "2.0000",
        }]);
        for who in [net.john, net.dan] {
            let visible = tally_gql_as(&chain, who, list)?;
            assert_eq!(
                visible.pointer("/data/tokenRelays"),
                Some(&expected),
                "{visible}"
            );
        }
        Ok(())
    }

    /// A buy comes back as a sealed route with no owner. A direct sale names
    /// the neighbouring owner because the action needs it.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_swap_plan_does_not_name_the_pool_on_a_buy(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = token_pool(&chain);
        ensure_route_key(&chain);
        let stranger = account!("stranger");
        chain.new_account(stranger).unwrap();
        Wrapper::push_from(&chain, net.john)
            .st_crd_lne(net.dan, net.aud, Quantity::new(100_000), false)
            .get()?;
        let plan = |who: AccountNumber, amount: &str, sell: bool| {
            tally_gql_as(
                &chain,
                who,
                &format!(
                    r#"{{ tokenSwapPlan(assetId: {}, tokenId: {}, amount: "{amount}", sell: {sell}) {{ sell route hopCount owed tokens owner }} }}"#,
                    net.aud, net.gas
                ),
            )
        };

        // 0.1000 AUD into 20,000 / 20,000: 1,000 in gives 952 out.
        let buy = plan(net.dan, "0.1000", false)?;
        assert_eq!(gql_error(&buy), "(no error)", "{buy}");
        let buy = buy.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(buy["owner"], serde_json::Value::Null, "{buy}");
        assert!(
            buy["route"].as_str().is_some_and(|r| !r.is_empty()),
            "{buy}"
        );
        assert_eq!(buy["hopCount"], serde_json::json!(1));
        assert_eq!(buy["tokens"], serde_json::json!("952"));
        assert_eq!(buy["owed"], serde_json::json!("1000"));

        let sell = plan(net.dan, "0.1000", true)?;
        assert_eq!(gql_error(&sell), "(no error)", "{sell}");
        let sell = sell.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(sell["owner"], serde_json::json!("john"), "{sell}");
        assert_eq!(sell["route"], serde_json::Value::Null);
        assert_eq!(sell["owed"], serde_json::json!("952"));

        // One pool that cannot be priced does not fail the quote for the
        // rest. Eve's pool pays 333 for these tokens and her fixed forward of
        // 10,000 would take all of it, so a sale into it fails. The plan
        // skips hers and still fills from John's.
        let eve = account!("eve");
        chain.new_account(eve).unwrap();
        give_tokens(&chain, net.dan, eve, net.gas, 500);
        post_token_pool(&chain, eve, net.aud, net.gas, 500, 500);
        Wrapper::push_from(&chain, eve)
            .set_forward(None, net.aud, Quantity::new(10_000), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, eve)
            .st_crd_lne(net.dan, net.aud, Quantity::new(0), false)
            .get()?;
        let sell = plan(net.dan, "0.1000", true)?;
        assert_eq!(gql_error(&sell), "(no error)", "{sell}");
        let sell = sell.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(sell["owner"], serde_json::json!("john"), "{sell}");
        assert_eq!(sell["owed"], serde_json::json!("952"));
        // Asked about that pool alone, the answer is an error, not a panic.
        let hers = tally_gql_as(
            &chain,
            net.dan,
            &format!(
                r#"{{ tokenSwapQuote(owner: "eve", assetId: {}, tokenId: {}, amount: "1000", tokensIn: true) {{ owed }} }}"#,
                net.aud, net.gas
            ),
        )?;
        assert!(
            gql_error(&hers).contains("cannot fill that amount"),
            "{hers}"
        );

        // A stranger has no neighbour or route to a pool to sell to.
        let none = plan(stranger, "0.1000", true)?;
        assert!(gql_error(&none).contains("no path"), "{none}");
        Ok(())
    }

    /// Selling tokens through `tokenSwapPlan` when you are not a neighbour of
    /// the pool owner routes the same-asset proceeds back through a middleman
    /// via `tok_sell_path`, without naming the pool owner.
    #[psibase::test_case(packages("Tally"))]
    fn test_token_swap_plan_routes_sell_through_middleman(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let net = token_pool(&chain);
        ensure_route_key(&chain);
        let buyer = account!("bigproblem");
        chain.new_account(buyer).unwrap();

        // `net.dan` is a middleman between `buyer` and pool owner `net.john`.
        // `buyer` has no direct line or pair with `net.john`.
        Wrapper::push_from(&chain, net.john)
            .st_crd_lne(net.dan, net.aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, net.dan)
            .st_crd_lne(buyer, net.aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, net.dan)
            .set_forward(None, net.aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.john)
            .set_forward(None, net.aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, net.dan)
            .st_crd_lne(net.john, net.aud, Quantity::new(100_000), false)
            .get()?;
        Wrapper::push_from(&chain, buyer)
            .st_crd_lne(net.dan, net.aud, Quantity::new(100_000), false)
            .get()?;

        Wrapper::push_from(&chain, net.john)
            .st_tok_fee(net.aud, net.gas, 100_000)
            .get()?;
        // 1. Buy tokens with AUD through `net.dan`.
        let buy_reply = tally_gql_as(
            &chain,
            buyer,
            &format!(
                r#"{{ tokenSwapPlan(assetId: {}, tokenId: {}, amount: "0.1000", sell: false, maxPools: 4) {{
                    sell route hopCount amountIn owed tokens owner legs {{ owner }}
                }} }}"#,
                net.aud, net.gas
            ),
        )?;
        assert_eq!(gql_error(&buy_reply), "(no error)", "{buy_reply}");
        let buy = buy_reply.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(buy["legs"], serde_json::json!([]));
        let buy_route = buy["route"].as_str().unwrap().to_string();
        let tokens_bought: u64 = buy["tokens"].as_str().unwrap().parse().unwrap();
        assert_eq!(tokens_bought, 861, "900 AUD units priced");
        Wrapper::push_from(&chain, buyer)
            .path_cash(
                buy_route,
                Quantity::new(1_000),
                net.gas,
                buyer,
                Quantity::new(tokens_bought),
                Quantity::new(1_000),
            )
            .get()?;
        take_from_tally(&chain, buyer, net.gas, tokens_bought);
        assert_eq!(token_balance(&chain, net.gas, buyer), tokens_bought);

        // 2. Sell half of them back to AUD via `tokenSwapPlan(sell: true)`.
        let sell_raw = tokens_bought / 2;
        let sell_human =
            Decimal::new(Quantity::new(sell_raw), Precision::new(4).unwrap()).to_string();
        let sell_reply = tally_gql_as(
            &chain,
            buyer,
            &format!(
                r#"{{ tokenSwapPlan(assetId: {}, tokenId: {}, amount: "{sell_human}", sell: true, maxPools: 4) {{
                    sell route hopCount amountIn owed tokens owner legs {{ owner }}
                }} }}"#,
                net.aud, net.gas
            ),
        )?;
        assert_eq!(gql_error(&sell_reply), "(no error)", "{sell_reply}");
        let sell = sell_reply.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(sell["legs"], serde_json::json!([]));
        assert_eq!(
            sell["owner"],
            serde_json::Value::Null,
            "routed sell hides owner: {sell}"
        );
        assert_eq!(
            sell["hopCount"],
            serde_json::json!(3),
            "john -> dan -> buyer: {sell}"
        );
        let sell_route = sell["route"].as_str().unwrap().to_string();
        let aud_out: u64 = sell["owed"].as_str().unwrap().parse().unwrap();
        assert_eq!(aud_out, 414, "387 of the 430 token units priced");

        let debt_before = exp(&chain, net.dan, buyer, net.aud);
        credit_relay(&chain, buyer, net.gas, sell_raw);
        Wrapper::push_from(&chain, buyer)
            .tok_sell_path(
                sell_route,
                net.gas,
                Quantity::new(sell_raw),
                Quantity::new(aud_out),
            )
            .get()?;

        // Pool owner owes `buyer` nothing; `buyer`'s debt to `net.dan` shrank by `aud_out`.
        assert_eq!(exp(&chain, buyer, net.john, net.aud), 0);
        assert_eq!(exp(&chain, net.john, buyer, net.aud), 0);
        assert_eq!(exp(&chain, net.dan, buyer, net.aud), debt_before - aud_out);
        assert_eq!(shared_from_tally(&chain, net.gas, net.john), 43);

        // 3. Exact-out buy (`exactOut: true`, used by Social): buy exactly 0.0500 tokens.
        let exact_reply = tally_gql_as(
            &chain,
            buyer,
            &format!(
                r#"{{ tokenSwapPlan(assetId: {}, tokenId: {}, amount: "0.0500", sell: false, exactOut: true, maxPools: 4) {{
                    sell route hopCount amountIn owed tokens owner legs {{ owner }}
                }} }}"#,
                net.aud, net.gas
            ),
        )?;
        assert_eq!(gql_error(&exact_reply), "(no error)", "{exact_reply}");
        let exact = exact_reply.pointer("/data/tokenSwapPlan").unwrap();
        assert_eq!(exact["legs"], serde_json::json!([]));
        assert_eq!(exact["owner"], serde_json::Value::Null);
        assert_eq!(exact["tokens"], serde_json::json!("500"));
        let exact_route = exact["route"].as_str().unwrap().to_string();
        let exact_in: u64 = exact["amountIn"].as_str().unwrap().parse().unwrap();
        let exact_owed: u64 = exact["owed"].as_str().unwrap().parse().unwrap();
        // 539 must enter the curve, so 599 including the fee, plus a 1% buffer.
        assert_eq!((exact_in, exact_owed), (604, 604));
        Wrapper::push_from(&chain, buyer)
            .path_cash(
                exact_route,
                Quantity::new(exact_in),
                net.gas,
                buyer,
                Quantity::new(500),
                Quantity::new(exact_owed),
            )
            .get()?;
        assert!(shared_from_tally(&chain, net.gas, buyer) >= 500);
        Ok(())
    }

    /// Dan keeps 300 tokens and offers each pool a depleting 150 AUD line.
    fn split_pools(chain: &psibase::Chain) -> (AccountNumber, [AccountNumber; 3], u16, u32) {
        Wrapper::push(chain).init().get().unwrap();
        let dan = account!("dan");
        let owners = [account!("john"), account!("bob"), account!("eve")];
        chain.new_account(dan).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(chain, dan, dan, 30_000_000);
        for (owner, reserve) in owners.into_iter().zip([9_090_000, 9_000_000, 9_000_000]) {
            chain.new_account(owner).unwrap();
            give_tokens(chain, dan, owner, gas, 9_000_000);
            post_token_pool(chain, owner, aud, gas, reserve, 9_000_000);
            Wrapper::push_from(chain, dan)
                .st_crd_lne(owner, aud, Quantity::new(1_500_000), true)
                .get()
                .unwrap();
        }
        (dan, owners, aud, gas)
    }

    fn split_plan(
        chain: &psibase::Chain,
        seller: AccountNumber,
        aud: u16,
        gas: u32,
        max_pools: Option<u8>,
    ) -> serde_json::Value {
        let limit = max_pools
            .map(|n| format!(", maxPools: {n}"))
            .unwrap_or_default();
        let reply = tally_gql_as(
            chain,
            seller,
            &format!(
                r#"{{ tokenSwapPlan(assetId: {aud}, tokenId: {gas}, amount: "300", sell: true{limit}) {{
                    sell owner route hopCount amountIn tokens owed legs {{ owner tokens owed }}
                }} }}"#
            ),
        )
        .unwrap();
        assert_eq!(gql_error(&reply), "(no error)", "{reply}");
        reply["data"]["tokenSwapPlan"].clone()
    }

    fn quoted_leg(plan: &serde_json::Value, owner: AccountNumber) -> (TokenSellLeg, u64) {
        let row = plan["legs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["owner"] == owner.to_string())
            .unwrap_or_else(|| panic!("missing {owner}: {plan}"));
        let tokens = Quantity::new(row["tokens"].as_str().unwrap().parse().unwrap());
        let owed = row["owed"].as_str().unwrap().parse().unwrap();
        (TokenSellLeg { owner, tokens }, owed)
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_quote_and_atomic_sale(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (dan, owners, aud, gas) = split_pools(&chain);
        let quote = |max| split_plan(&chain, dan, aud, gas, max);
        let single = quote(None);
        assert_eq!(single["owner"], "john");
        assert_eq!(single["owed"], "2272500");
        assert_eq!(single["legs"], serde_json::json!([]));
        assert_eq!(quote(Some(1)), single);
        let two = quote(Some(2));
        assert_eq!(two["legs"].as_array().unwrap().len(), 2);
        let two_owed: u64 = two["owed"].as_str().unwrap().parse().unwrap();

        let plan = quote(Some(4));
        assert_eq!(plan["sell"], true);
        assert!(plan["owner"].is_null() && plan["route"].is_null(), "{plan}");
        assert_eq!(plan["hopCount"], 0);
        assert_eq!(plan["amountIn"], "3000000");
        assert_eq!(plan["tokens"], "3000000");
        assert_eq!(plan["legs"].as_array().unwrap().len(), 3);
        let fills = owners.map(|owner| quoted_leg(&plan, owner));
        let legs = fills.map(|(leg, _)| leg);
        let amount = Quantity::new(legs.iter().map(|leg| leg.tokens.value).sum());
        let owed: u64 = fills.iter().map(|(_, out)| out).sum();
        assert_eq!(amount.value, 3_000_000);
        assert_eq!(plan["owed"], owed.to_string());
        assert!(2_272_500 < two_owed && two_owed < owed, "{two}");
        // Equal thirds pay 270.9000. Integer rounding can move the best allocation.
        assert!(2_709_000 < owed && owed < 2_709_200, "{plan}");
        for leg in legs {
            let target = if leg.owner == owners[0] {
                1_033_200
            } else {
                983_400
            };
            assert!(leg.tokens.value.abs_diff(target) < 5_000, "{plan}");
        }

        let sell = |min| {
            Wrapper::push_from(&chain, dan)
                .tok_split_in(aud, gas, amount, legs.to_vec(), Quantity::new(min))
                .get()
        };
        let credit = || escrow_balance(&chain, gas, funding_address(dan));
        let check_pool = |owner, tokens: u64, claim: u64| {
            let start = if owner == owners[0] {
                9_090_000
            } else {
                9_000_000
            };
            assert_eq!(claim, start * tokens / (9_000_000 + tokens));
            assert_eq!(pair_bal(&chain, owner, aud, gas), 9_000_000 + tokens);
            let pool = TokenRelay::get_assert(owner, aud, gas);
            assert_eq!(pool.reserve_tally.value, start - claim);
            assert_eq!(both(&chain, dan, owner, aud), (claim, 0));
            let line = Pair::line(dan, owner, aud).unwrap();
            assert_eq!(line.remaining.value, 1_500_000 - claim);
        };

        credit_relay(&chain, dan, gas, amount.value);
        let err = sell(owed + 1).expect_err("one above the aggregate return");
        assert!(
            err.to_string().contains("split tally below min_tally"),
            "{err}"
        );
        assert_eq!(credit(), amount.value);
        for owner in owners {
            check_pool(owner, 0, 0);
        }
        // Retry at the exact quote, without crediting Tally again.
        sell(owed)?;
        assert_eq!(credit(), 0);
        assert_eq!(token_balance(&chain, gas, dan), 0);
        for (leg, claim) in fills {
            check_pool(leg.owner, leg.tokens.value, claim);
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn token_pool_fee_changes_the_best_exact_in_and_exact_out_buy(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [john, bob, _], aud, gas) = split_pools(&chain);
        ensure_route_key(&chain);
        for owner in [john, bob] {
            Wrapper::push_from(&chain, owner)
                .st_crd_lne(dan, aud, Quantity::new(2_000_000), false)
                .get()?;
        }
        let buy = |amount: &str, exact: bool| {
            let reply = tally_gql_as(&chain, dan, &format!(
                r#"{{ tokenSwapPlan(assetId: {aud}, tokenId: {gas}, amount: "{amount}", sell: false, exactOut: {exact}, maxHops: 1) {{ amountIn owed tokens route }} }}"#
            )).unwrap();
            assert_eq!(gql_error(&reply), "(no error)", "{reply}");
            reply["data"]["tokenSwapPlan"].clone()
        };
        // Bob has the better starting price, but at 2% John wins both quotes.
        let pool = Wrapper::push_from(&chain, bob);
        pool.st_tok_fee(aud, gas, 20_000).get()?;
        assert_eq!(buy("100", false)["tokens"], "891972");
        assert_eq!(buy("90", true)["owed"], "1020100");

        pool.st_tok_fee(aud, gas, 3_000).get()?;
        assert_eq!(buy("100", false)["tokens"], "897569");
        let plan = buy("90", true);
        // Bob needs 100 AUD after the fee: 100.3010 gross plus the 1% buffer.
        assert_eq!(plan["amountIn"], "1013040");
        assert_eq!(plan["owed"], plan["amountIn"]);
        let cost = Quantity::new(1_013_040);
        Wrapper::push_from(&chain, dan)
            .path_cash(
                plan["route"].as_str().unwrap().to_owned(),
                cost,
                gas,
                dan,
                Quantity::new(900_000),
                cost,
            )
            .get()?;
        assert_eq!(exp(&chain, bob, dan, aud), cost.value);
        assert_eq!(
            TokenRelay::get_assert(bob, aud, gas).reserve_tally.value,
            10_010_000
        );
        assert_eq!(shared_from_tally(&chain, gas, dan), 908_091);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn token_pool_fee_changes_split_and_rolls_back_with_a_stale_minimum(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [john, bob, eve], aud, gas) = split_pools(&chain);
        let owner = Wrapper::push_from(&chain, john);
        enable_auto_debit(&chain, john, gas);
        let quote = |limit| split_plan(&chain, dan, aud, gas, Some(limit));
        assert_eq!(quote(1)["owner"], "john");
        owner.st_tok_fee(aud, gas, 100_000).get()?;
        assert_ne!(quote(1)["owner"], "john");
        let plan = quote(4);
        let fills = [john, bob, eve].map(|who| quoted_leg(&plan, who));
        let legs = fills.map(|(leg, _)| leg);
        // The dearer pool still helps with slippage, but takes a smaller share.
        let gross = legs[0].tokens.value;
        assert!(gross < legs[1].tokens.value && gross < legs[2].tokens.value);
        let priced = gross * 9 / 10;
        assert_eq!(fills[0].1, 9_090_000 * priced / (9_000_000 + priced));
        let min = Quantity::new(plan["owed"].as_str().unwrap().parse().unwrap());
        let sell = || {
            Wrapper::push_from(&chain, dan).tok_split_in(
                aud,
                gas,
                Quantity::new(3_000_000),
                legs.to_vec(),
                min,
            )
        };
        credit_relay(&chain, dan, gas, 3_000_000);
        owner.st_tok_fee(aud, gas, 200_000).get()?;
        sell().match_error("split tally below min_tally")?;
        assert_eq!(token_balance(&chain, gas, john), 0);
        for (leg, _) in fills {
            assert_eq!(shared_from_tally(&chain, gas, leg.owner), 0);
            assert_eq!(pair_bal(&chain, leg.owner, aud, gas), 9_000_000);
            assert_eq!(both(&chain, dan, leg.owner, aud), (0, 0));
        }
        owner.st_tok_fee(aud, gas, 100_000).get()?;
        sell().get()?;
        assert_eq!(token_balance(&chain, gas, john), gross - priced);
        assert_eq!(shared_from_tally(&chain, gas, john), 0);
        assert_eq!(pair_bal(&chain, john, aud, gas), 9_000_000 + priced);
        for (leg, owed) in fills {
            assert_eq!(both(&chain, dan, leg.owner, aud), (owed, 0));
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_reprices_live_fees_against_one_aggregate_minimum(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [john, bob, eve], aud, gas) = split_pools(&chain);
        let seller = Wrapper::push_from(&chain, dan);
        // John can pay down Dan's debt even without a line. Eve has neither.
        seller.rm_crd_lne(john, aud).get()?;
        seller
            .deposit(john, aud, Quantity::new(1_500_000), None)
            .get()?;
        seller.st_crd_lne(eve, aud, Quantity::new(0), false).get()?;
        let forward = |owner, fixed, ppm| {
            Wrapper::push_from(&chain, owner)
                .set_forward(None, aud, Quantity::new(fixed), ppm, None, true)
                .get()
        };
        forward(john, 10_000, 10_000)?;
        let plan = split_plan(&chain, dan, aud, gas, Some(4));
        let (a, quoted_a) = quoted_leg(&plan, john);
        let (b, quoted_b) = quoted_leg(&plan, bob);
        let face = 9_090_000 * a.tokens.value / (9_000_000 + a.tokens.value);
        assert_eq!(quoted_a, face * 99 / 100 - 10_000);

        // Bob now pays a dollar less, John a dollar more. The signed total
        // still holds. Only the face, not the fee, moves each virtual reserve.
        forward(john, 0, 10_000)?;
        forward(bob, 10_000, 0)?;
        credit_relay(&chain, dan, gas, 3_000_000);
        seller
            .tok_split_in(
                aud,
                gas,
                Quantity::new(3_000_000),
                vec![a, b],
                Quantity::new(quoted_a + quoted_b),
            )
            .get()?;
        assert!(Pair::line(dan, john, aud).is_none());
        assert_eq!(
            both(&chain, dan, john, aud),
            (0, 1_500_000 - quoted_a - 10_000)
        );
        assert_eq!(both(&chain, dan, bob, aud), (quoted_b - 10_000, 0));
        assert_eq!(
            TokenRelay::get_assert(john, aud, gas).reserve_tally.value,
            9_090_000 - face
        );
        assert_eq!(
            TokenRelay::get_assert(bob, aud, gas).reserve_tally.value,
            9_000_000 - quoted_b
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_rechecks_capacity_and_depletes_only_new_draw(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [john, bob, eve], aud, gas) = split_pools(&chain);
        let seller = Wrapper::push_from(&chain, dan);
        // Dan owes John 50 (capacity 200). Bob owes Dan 90 (only 60 left).
        // Eve's line in the opposite direction offers no capacity for this sale.
        seller
            .deposit(john, aud, Quantity::new(500_000), None)
            .get()?;
        Wrapper::push_from(&chain, bob)
            .deposit(dan, aud, Quantity::new(900_000), None)
            .get()?;
        seller.rm_crd_lne(eve, aud).get()?;
        Wrapper::push_from(&chain, eve)
            .st_crd_lne(dan, aud, Quantity::new(3_000_000), false)
            .get()?;
        let plan = split_plan(&chain, dan, aud, gas, Some(4));
        assert_eq!(plan["legs"].as_array().unwrap().len(), 2, "{plan}");
        let (first, john_owed) = quoted_leg(&plan, john);
        let (last, bob_owed) = quoted_leg(&plan, bob);
        assert!((1_500_001..=2_000_000).contains(&john_owed), "{plan}");
        assert!((590_000..=600_000).contains(&bob_owed), "{plan}");
        let min = Quantity::new(john_owed + bob_owed);
        let sell = || {
            seller
                .tok_split_in(aud, gas, Quantity::new(3_000_000), vec![first, last], min)
                .get()
        };
        let remaining = || Pair::line(dan, john, aud).unwrap().remaining.value;

        // Leave Bob one unit short after quoting. Even John's earlier draw must roll back.
        let extra = Quantity::new(600_001 - bob_owed);
        Wrapper::push_from(&chain, bob)
            .deposit(dan, aud, extra, None)
            .get()?;
        credit_relay(&chain, dan, gas, 3_000_000);
        let err = sell().expect_err("stale second leg");
        assert!(
            err.to_string().contains("insufficient path capacity"),
            "{err}"
        );
        assert_eq!(both(&chain, dan, john, aud), (0, 500_000));
        assert_eq!(pair_bal(&chain, john, aud, gas), 9_000_000);
        assert_eq!(remaining(), 1_500_000);

        seller.forgive(bob, aud, extra).get()?;
        sell()?;
        let drawn = john_owed - 500_000;
        assert_eq!(both(&chain, dan, john, aud), (drawn, 0));
        assert_eq!(remaining(), 1_500_000 - drawn);
        assert_eq!(both(&chain, dan, bob, aud), (900_000 + bob_owed, 0));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_must_beat_a_single_or_routed_sale(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [john, bob, eve], aud, gas) = split_pools(&chain);
        ensure_route_key(&chain);
        let seller = Wrapper::push_from(&chain, dan);
        seller.rm_crd_lne(john, aud).get()?;
        // Bob forwards only to people he knows. His zero line to Dan counts
        // even though the sale must start on John, not Bob.
        Wrapper::push_from(&chain, bob)
            .st_crd_lne(dan, aud, Quantity::new(0), false)
            .get()?;
        for (creditor, debtor) in [(dan, bob), (bob, john)] {
            Wrapper::push_from(&chain, creditor)
                .st_crd_lne(debtor, aud, Quantity::new(3_000_000), false)
                .get()?;
            Wrapper::push_from(&chain, debtor)
                .set_forward(None, aud, Quantity::new(0), 0, None, debtor == john)
                .get()?;
        }
        let quote = || split_plan(&chain, dan, aud, gas, Some(4));
        let best = quote();
        assert_eq!(best["legs"].as_array().unwrap().len(), 2, "{best}");

        // Bob and Eve at 150 each pay 257.1428. Eve's fixed 29.8928 brings
        // that down to exactly John's 227.2500 through Bob. A tie stays routed.
        Wrapper::push_from(&chain, eve)
            .set_forward(None, aud, Quantity::new(298_928), 0, None, true)
            .get()?;
        let routed = quote();
        assert_eq!(routed["owed"], "2272500");
        assert_eq!(routed["hopCount"], 3);
        assert!(routed["owner"].is_null() && routed["route"].is_string());
        assert_eq!(routed["legs"], serde_json::json!([]));

        // A zero line makes John a neighbour, not a split candidate. A named
        // sale is still a deposit and does not require headroom.
        seller
            .st_crd_lne(john, aud, Quantity::new(0), false)
            .get()?;
        let direct = quote();
        assert_eq!(direct["owner"], "john");
        assert_eq!(direct["owed"], "2272500");
        assert_eq!(direct["legs"], serde_json::json!([]));
        credit_relay(&chain, dan, gas, 3_000_000);
        seller
            .tok_relay_in(
                john,
                aud,
                gas,
                Quantity::new(3_000_000),
                Quantity::new(2_272_500),
            )
            .get()?;
        assert_eq!(exp(&chain, dan, john, aud), 2_272_500);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_compares_the_final_fx_return_and_ledger_room(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [_, bob, eve], aud, gas) = split_pools(&chain);
        ensure_route_key(&chain);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let seller = Wrapper::push_from(&chain, dan);
        seller.rm_crd_lne(eve, aud).get()?;
        seller
            .st_crd_lne(bob, aud, Quantity::new(u64::MAX), false)
            .get()?;
        let middle = Wrapper::push_from(&chain, bob);
        middle
            .st_crd_lne(eve, usd, Quantity::new(3_000_000), false)
            .get()?;
        middle
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, eve)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        post_fx(&chain, eve, aud, usd, 120);
        post_fx(&chain, bob, usd, aud, 100);

        // Eve pays only 225 AUD, less than John's 227.25, but the two FX
        // orders turn that into 269.9978 after their flat fees, beating the split.
        let quote = || split_plan(&chain, dan, aud, gas, Some(4));
        let via_fx = quote();
        assert_eq!(via_fx["owed"], "2699978", "{via_fx}");
        assert_eq!(via_fx["hopCount"], 3);

        // Bob's line is still huge, but his signed balance has room only
        // for a partial fill, not the route's last draw.
        middle
            .deposit(dan, aud, Quantity::new(i64::MAX as u64 - 1_500_000), None)
            .get()?;
        let split = quote();
        assert_eq!(split["legs"].as_array().unwrap().len(), 2, "{split}");
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_excludes_a_route_that_cannot_draw_its_sale_claim(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (dan, [_, _, eve], aud, gas) = split_pools(&chain);
        ensure_route_key(&chain);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        let seller = Wrapper::push_from(&chain, dan);
        let owner = Wrapper::push_from(&chain, eve);
        owner.rm_tok_relay(aud, gas).get()?;
        take_from_tally(&chain, eve, gas, 9_000_000);
        post_token_pool(&chain, eve, usd, gas, 12_000_000, 9_000_000);
        post_fx(&chain, eve, usd, aud, 100);
        owner
            .set_forward(None, aud, Quantity::new(0), 0, None, true)
            .get()?;
        seller
            .st_crd_lne(eve, aud, Quantity::new(3_000_000), false)
            .get()?;
        let quote = || split_plan(&chain, dan, aud, gas, Some(4));
        assert_eq!(quote()["owed"], "2999990");

        // Netting Dan's old USD debt leaves the first hop one unit short.
        seller.deposit(eve, usd, Quantity::new(1), None).get()?;
        let split = quote();
        assert_eq!(split["legs"].as_array().unwrap().len(), 2, "{split}");
        owner.st_crd_lne(dan, usd, Quantity::new(1), true).get()?;
        let route = quote();
        assert_eq!(route["owed"], "2999990");
        credit_relay(&chain, dan, gas, 3_000_000);
        seller
            .tok_sell_path(
                route["route"].as_str().unwrap().to_owned(),
                gas,
                Quantity::new(3_000_000),
                Quantity::new(2_999_990),
            )
            .get()?;
        assert_eq!(exp(&chain, dan, eve, aud), 2_999_990);
        assert_eq!(exp(&chain, eve, dan, usd), 1);
        assert_eq!(Pair::line(eve, dan, usd).unwrap().remaining.value, 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_token_split_rejects_invalid_legs_and_overflow(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let PoolNet {
            john,
            dan,
            aud,
            gas,
        } = token_pool(&chain);
        let leg = |owner, tokens| TokenSellLeg {
            owner,
            tokens: Quantity::new(tokens),
        };
        let reject = |amount, legs, reason: &str| {
            let err = Wrapper::push_from(&chain, dan)
                .tok_split_in(aud, gas, Quantity::new(amount), legs, Quantity::new(0))
                .get()
                .expect_err(reason);
            assert!(err.to_string().contains(reason), "expected {reason}: {err}");
        };
        let owners = [
            account!("bob"),
            account!("eve"),
            account!("alice"),
            account!("gary"),
        ];
        let a = leg(john, 1);
        let [b, c, d, e] = owners.map(|owner| leg(owner, 1));
        for legs in [vec![], vec![a], vec![a, b, c, d, e]] {
            reject(legs.len() as u64, legs, "invalid number of split pools");
        }
        reject(2, vec![a, a], "duplicate split pool");
        reject(2, vec![a, leg(dan, 1)], "cannot swap with self");
        reject(1, vec![a, leg(b.owner, 0)], "split amount must be positive");
        reject(3, vec![a, b], "split token total mismatch");
        reject(
            1,
            vec![leg(john, u64::MAX), leg(b.owner, 2)],
            "split token total overflow",
        );

        // One token doubles each token reserve, releasing 2^62 Tally. The
        // claims fit individually; only the fourth addition overflows u64.
        for owner in owners {
            chain.new_account(owner).unwrap();
            give_tokens(&chain, dan, owner, gas, 1);
            post_token_pool(&chain, owner, aud, gas, 1u64 << 63, 1);
            Wrapper::push_from(&chain, dan)
                .st_crd_lne(owner, aud, Quantity::new(1u64 << 62), false)
                .get()?;
        }
        credit_relay(&chain, dan, gas, 4);
        reject(4, vec![b, c, d, e], "split tally total overflow");
        assert_eq!(pair_bal(&chain, b.owner, aud, gas), 1);
        assert_eq!(both(&chain, dan, b.owner, aud), (0, 0));
        Ok(())
    }

    /// Forward fees change the claim, not the curve. The reserve can reach
    /// u64::MAX exactly, but a buy one unit larger fails.
    #[psibase::test_case(packages("Tally"))]
    fn test_pool_buy_checks_only_the_curve_reserve_for_overflow(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let (john, dan) = (account!("john"), account!("dan"));
        chain.new_account(john).unwrap();
        chain.new_account(dan).unwrap();
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let gas = mint_gas(&chain, john, john, 101);
        let start = u64::MAX - 5_000;
        post_token_pool(&chain, john, aud, gas, start, 100);
        give_tokens(&chain, john, dan, gas, 1);
        Wrapper::push_from(&chain, john)
            .set_forward(None, aud, Quantity::new(1), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, john)
            .st_crd_lne(dan, aud, Quantity::new(100_000), false)
            .get()?;

        credit_relay(&chain, dan, gas, 1);
        Wrapper::push_from(&chain, dan)
            .tok_relay_in(john, aud, gas, Quantity::new(1), Quantity::new(1))
            .get()?;
        let out = start / 101;
        let relay = TokenRelay::get_assert(john, aud, gas);
        assert_eq!(relay.reserve_tally.value, start - out);
        assert_eq!(exp(&chain, dan, john, aud), out - 1);

        let buy = |tally: u64| {
            Wrapper::push_from(&chain, dan)
                .tok_relay_out(
                    john,
                    aud,
                    gas,
                    Quantity::new(tally),
                    Quantity::new(1),
                    Quantity::new(tally + 1),
                )
                .get()
        };
        let err = buy(out + 5_001).expect_err("reserve would pass u64::MAX");
        assert!(err.to_string().contains("relay reserve overflow"), "{err}");

        buy(out + 5_000)?;
        let relay = TokenRelay::get_assert(john, aud, gas);
        assert_eq!(relay.reserve_tally.value, u64::MAX);
        assert_eq!(exp(&chain, john, dan, aud), 5_002);
        Wrapper::push_from(&chain, john)
            .rm_tok_relay(aud, gas)
            .get()?;
        assert!(TokenRelay::get(john, aud, gas).is_none());
        Ok(())
    }

    // ---- Circular settlement -------------------------------------------

    const JOHN: AccountNumber = account!("john");
    const BRANDON: AccountNumber = account!("brandon");
    const MIKE: AccountNumber = account!("mike");

    fn shares(values: &[u64]) -> Vec<Quantity> {
        values.iter().copied().map(Quantity::new).collect()
    }

    #[psibase::test_case(packages("Tally"))]
    fn group_plan_nets_per_asset_in_member_order(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        settlement_net(&chain, [0; 3]);
        let alice = account!("alice");
        chain.new_account(alice)?;
        let id = Wrapper::push_from(&chain, JOHN)
            .cr_group("Trip".into(), vec![MIKE, JOHN, BRANDON, alice])
            .get()?;
        let expense = |asset_id, payer, amounts: &[u64]| GroupExpense {
            author: JOHN,
            payer,
            memo: "meal".into(),
            asset_id,
            shares: shares(amounts),
        };
        let mut group = ExpenseGroup::by_pk(&id).unwrap();
        group.expenses = vec![
            expense(9, MIKE, &[2, 6, 0, 0]),
            expense(3, alice, &[3, 0, 4, 1]),
            expense(3, JOHN, &[5, 2, 0, 0]),
            expense(3, MIKE, &[0, 1, 0, 0]),
            expense(7, JOHN, &[6, 0, 0, 0]),
            expense(7, MIKE, &[0, 6, 0, 0]),
        ];
        // Asset 3 nets to [-7, +4, -4, +7]; asset 7 cancels entirely.
        let expected = vec![
            (3, MIKE, JOHN, 4),
            (3, MIKE, alice, 3),
            (3, BRANDON, alice, 4),
            (9, JOHN, MIKE, 6),
        ];
        assert_eq!(group.plan(), expected);
        group.expenses.reverse();
        assert_eq!(group.plan(), expected);
        Ok(())
    }

    fn group_query(chain: &psibase::Chain, who: AccountNumber, id: u32) -> serde_json::Value {
        let query = format!(
            "{{ expenseGroups {{ id }} expenseGroup(id: {id}) {{
                id revision finalized payments {{ debtor creditor assetId amount invoiceId }}
                settlements {{ debtor creditor assetId amount }}
            }} }}"
        );
        let reply = tally_gql_as(chain, who, &query).unwrap();
        assert!(reply["errors"].is_null(), "{reply}");
        reply["data"].clone()
    }

    fn group_seat(
        chain: &psibase::Chain,
        who: AccountNumber,
        id: u32,
        index: u32,
    ) -> serde_json::Value {
        let query = format!(
            "{{ expenseGroup(id: {id}) {{ seats {{ index label inviteId expiry claimed }} }} }}"
        );
        let reply = tally_gql_as(chain, who, &query).unwrap();
        assert!(reply["errors"].is_null(), "{reply}");
        reply["data"]["expenseGroup"]["seats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|seat| seat["index"] == index)
            .unwrap()
            .clone()
    }

    fn public_group_invite(chain: &psibase::Chain, id: u32) -> serde_json::Value {
        let query =
            format!("{{ groupInvite(id: {id}) {{ groupId index name inviter expiry claimed }} }}");
        let reply = tally_gql(chain, &query).unwrap();
        assert!(reply["errors"].is_null(), "{reply}");
        reply["data"]["groupInvite"].clone()
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invite_claim_once_preserves_shares_and_invoices(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let invite = Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE);
        let id = john
            .cr_grp_inv(
                "Trip".into(),
                vec![JOHN],
                vec!["Guest".into()],
                vec![42],
                vec![invite_payload(1)],
            )
            .get()?;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        assert_eq!(group().revision, 1);
        john.add_expense(id, 1, JOHN, "meal".into(), usd, shares(&[3, 7]))
            .get()?;
        assert!(john.stl_group(id, 2, 0).get().is_err());
        assert!(john.onInvAccept(42, MIKE).get().is_err());
        invite.onInvAccept(99, MIKE).get()?;
        assert_eq!(group().revision, 2);

        invite.onInvAccept(42, BRANDON).get()?;
        assert_eq!(group().revision, 3);
        assert!(invite.onInvAccept(42, BRANDON).get().is_err());
        assert!(invite.onInvAccept(42, MIKE).get().is_err());
        assert_eq!(group().revision, 3);
        assert_eq!(group().members, vec![JOHN, BRANDON]);
        assert_eq!(group().expenses[0].shares, shares(&[3, 7]));
        assert_eq!(group().plan(), vec![(usd, BRANDON, JOHN, 7)]);
        assert_eq!(group_seat(&chain, BRANDON, id, 1)["claimed"], true);
        assert_eq!(public_group_invite(&chain, 42)["claimed"], true);
        assert!(group_query(&chain, MIKE, id)["expenseGroup"].is_null());
        assert!(john
            .new_grp_inv(id, 3, 1, 43, invite_payload(2))
            .get()
            .is_err());
        for who in [BRANDON, MIKE] {
            assert!(Pair::line(JOHN, who, usd).is_none());
            assert!(Pair::line(who, JOHN, usd).is_none());
            assert_eq!(both(&chain, JOHN, who, usd), (0, 0));
        }
        assert!(john.stl_group(id, 2, 0).get().is_err());
        let invoice = john.stl_group(id, 3, 0).get()?;
        assert_eq!(group().revision, 4);
        assert!(PayRequest::get(invoice).is_some());
        let detail = group_query(&chain, BRANDON, id);
        let payment = &detail["expenseGroup"]["payments"][0];
        assert_eq!(payment["invoiceId"], invoice);
        assert_eq!(payment["amount"], "7");
        john.rm_grp_inv(id, 4, 1).get()?;
        assert!(public_group_invite(&chain, 42).is_null());
        assert_eq!(group().members, vec![JOHN, BRANDON]);
        assert_eq!(group().invoice_ids, vec![invoice]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invite_owner_controls_and_public_preview(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        let id = john
            .cr_grp_inv(
                "Trip".into(),
                vec![JOHN, BRANDON],
                vec!["Guest".into()],
                vec![42],
                vec![invite_payload(1)],
            )
            .get()?;
        let seat = group_seat(&chain, JOHN, id, 2);
        assert_eq!(seat["label"], "Guest");
        assert_eq!(seat["inviteId"], 42);
        assert_eq!(seat["claimed"], false);
        assert!(!seat["expiry"].is_null());
        let member = group_seat(&chain, BRANDON, id, 2);
        assert_eq!(member["label"], "Guest");
        assert!(member["inviteId"].is_null());
        assert!(group_query(&chain, MIKE, id)["expenseGroup"].is_null());
        assert_eq!(
            public_group_invite(&chain, 42),
            serde_json::json!({
                "groupId": id, "index": 2, "name": "Trip", "inviter": JOHN.to_string(),
                "expiry": seat["expiry"], "claimed": false
            })
        );
        assert!(brandon.rm_grp_inv(id, 1, 2).get().is_err());
        assert!(brandon
            .new_grp_inv(id, 1, 2, 43, invite_payload(2))
            .get()
            .is_err());
        assert!(brandon
            .add_grp_inv(id, 1, "Extra".into(), 43, invite_payload(2))
            .get()
            .is_err());
        assert!(brandon.add_member(id, 1, MIKE).get().is_err());
        assert!(john.rm_grp_inv(id, 1, 0).get().is_err());
        assert!(john
            .new_grp_inv(id, 1, 1, 43, invite_payload(2))
            .get()
            .is_err());
        assert!(john.rm_grp_inv(id, 1, 3).get().is_err());
        assert!(john.add_member(id, 1, BRANDON).get().is_err());
        assert!(
            Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE)
                .onInvAccept(42, BRANDON)
                .get()
                .is_err()
        );
        assert_eq!(ExpenseGroup::by_pk(&id).unwrap().revision, 1);
        assert_eq!(group_seat(&chain, JOHN, id, 2), seat);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invite_revoke_and_atomic_replacement(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let invite = Wrapper::push_from(&chain, psibase::services::invite::Wrapper::SERVICE);
        let id = john
            .cr_grp_inv(
                "Trip".into(),
                vec![JOHN],
                vec!["First".into(), "Second".into()],
                vec![41, 42],
                vec![invite_payload(1), invite_payload(2)],
            )
            .get()?;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        john.add_expense(id, 1, JOHN, "meal".into(), usd, shares(&[1, 4, 9]))
            .get()?;
        let detail = group_query(&chain, JOHN, id);
        let debts = &detail["expenseGroup"]["payments"];
        assert_eq!(debts[0]["debtor"], "First (pending #2)");
        assert_eq!(debts[1]["debtor"], "Second (pending #3)");
        assert!(john.stl_group(id, 2, 1).get().is_err());
        assert!(john.rm_grp_inv(id, 1, 1).get().is_err());
        john.rm_grp_inv(id, 2, 1).get()?;
        invite.onInvAccept(41, MIKE).get()?;
        let revoked = group_seat(&chain, JOHN, id, 1);
        assert_eq!(revoked["label"], "First");
        assert!(revoked["inviteId"].is_null());
        assert_eq!(revoked["claimed"], false);
        assert_eq!(group().revision, 3);
        assert_eq!(group().expenses[0].shares, shares(&[1, 4, 9]));
        assert!(john.stl_group(id, 3, 0).get().is_err());
        assert!(john
            .new_grp_inv(id, 2, 1, 43, invite_payload(3))
            .get()
            .is_err());
        john.new_grp_inv(id, 3, 1, 43, invite_payload(3)).get()?;
        assert_eq!(group().revision, 4);
        assert!(john
            .new_grp_inv(id, 4, 1, 42, invite_payload(4))
            .get()
            .is_err());
        assert_eq!(group_seat(&chain, JOHN, id, 1)["inviteId"], 43);
        john.new_grp_inv(id, 4, 2, 44, invite_payload(4)).get()?;
        invite.onInvAccept(42, BRANDON).get()?;
        assert_eq!(group().revision, 5);
        assert_eq!(group_seat(&chain, JOHN, id, 2)["inviteId"], 44);
        invite.onInvAccept(44, MIKE).get()?;
        invite.onInvAccept(43, BRANDON).get()?;
        assert_eq!(group().revision, 7);
        assert_eq!(group().members, vec![JOHN, BRANDON, MIKE]);
        assert_eq!(group().expenses[0].shares, shares(&[1, 4, 9]));
        assert_eq!(
            group().plan(),
            vec![(usd, BRANDON, JOHN, 4), (usd, MIKE, JOHN, 9)]
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invite_append_to_username_group_zeroes_prior_shares(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let id = john.cr_group("Trip".into(), vec![JOHN, BRANDON]).get()?;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        john.add_expense(id, 1, JOHN, "meal".into(), usd, shares(&[1, 5]))
            .get()?;
        assert_eq!(group().plan(), vec![(usd, BRANDON, JOHN, 5)]);
        assert!(john.add_member(id, 1, MIKE).get().is_err());
        john.add_member(id, 2, MIKE).get()?;
        assert_eq!(group().revision, 3);
        assert_eq!(group().members, vec![JOHN, BRANDON, MIKE]);
        assert_eq!(group().expenses[0].shares, shares(&[1, 5, 0]));
        Wrapper::push_from(&chain, MIKE)
            .add_expense(id, 3, JOHN, "ride".into(), usd, shares(&[0, 0, 8]))
            .get()?;
        let add = |revision| {
            john.add_grp_inv(id, revision, "Guest".into(), 42, invite_payload(1))
                .get()
        };
        assert!(add(3).is_err());
        add(4)?;
        assert_eq!(group().revision, 5);
        assert_eq!(group_seat(&chain, JOHN, id, 3)["inviteId"], 42);
        assert_eq!(group().expenses[0].shares, shares(&[1, 5, 0, 0]));
        assert_eq!(group().expenses[1].shares, shares(&[0, 0, 8, 0]));
        // A pending member with a zero share does not block other members.
        john.stl_group(id, 5, 0).get()?;
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invite_creation_validation_and_capacity(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let create = |members, count: u8, ids, payload_count: u8| {
            john.cr_grp_inv(
                "Trip".into(),
                members,
                (1..=count)
                    .map(|i| Memo::new(format!("Guest {i}")).unwrap())
                    .collect(),
                ids,
                (1..=payload_count).map(invite_payload).collect(),
            )
            .get()
        };
        assert!(create(vec![MIKE], 1, vec![1], 1).is_err());
        assert!(create(vec![JOHN, JOHN], 1, vec![1], 1).is_err());
        assert!(create(vec![JOHN], 2, vec![1], 2).is_err());
        assert!(create(vec![JOHN], 2, vec![1, 2], 1).is_err());
        assert!(create(vec![JOHN], 2, vec![1, 1], 2).is_err());
        assert!(create(vec![JOHN], 16, (1..=16).collect(), 16).is_err());
        let id = create(vec![JOHN], 15, (1..=15).collect(), 15)?;
        assert_eq!(group_seat(&chain, JOHN, id, 15)["inviteId"], 15);
        john.rm_grp_inv(id, 1, 15).get()?;
        // Revoking a link does not free a seat at the member limit.
        assert!(john.add_member(id, 2, MIKE).get().is_err());
        assert!(john
            .add_grp_inv(id, 2, "Extra".into(), 16, invite_payload(16))
            .get()
            .is_err());
        john.new_grp_inv(id, 2, 15, 16, invite_payload(16)).get()?;
        assert_eq!(ExpenseGroup::by_pk(&id).unwrap().revision, 3);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_membership_and_invalid_shares(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let mike = Wrapper::push_from(&chain, MIKE);
        for members in [vec![JOHN], vec![JOHN, JOHN], vec![BRANDON, MIKE]] {
            assert!(john.cr_group("Trip".into(), members).get().is_err());
        }
        let id = john.cr_group("Trip".into(), vec![JOHN, BRANDON]).get()?;
        assert!(john.stl_group(id, 1, 0).get().is_err());
        for amounts in [&[1][..], &[1, 2, 3], &[0, 0], &[u64::MAX, 1]] {
            assert!(john
                .add_expense(id, 1, JOHN, "meal".into(), usd, shares(amounts))
                .get()
                .is_err());
        }
        assert!(john
            .add_expense(id, 1, MIKE, "meal".into(), usd, shares(&[1, 2]))
            .get()
            .is_err());
        assert!(mike
            .add_expense(id, 1, JOHN, "meal".into(), usd, shares(&[1, 2]))
            .get()
            .is_err());
        john.add_expense(id, 1, JOHN, "meal".into(), usd, shares(&[1, 2]))
            .get()?;
        assert!(mike.stl_group(id, 2, 0).get().is_err());
        assert!(john.stl_group(id, 2, 1).get().is_err());
        assert!(john
            .edit_expense(id, 2, 0, JOHN, "meal".into(), usd, shares(&[1]))
            .get()
            .is_err());
        assert!(mike.rm_expense(id, 2, 0).get().is_err());
        assert_eq!(
            group_query(&chain, MIKE, id),
            serde_json::json!({"expenseGroups": [], "expenseGroup": null})
        );
        for member in [JOHN, BRANDON] {
            let data = group_query(&chain, member, id);
            assert_eq!(data["expenseGroups"], serde_json::json!([{"id": id}]));
            assert_eq!(data["expenseGroup"]["id"], id);
            assert_eq!(data["expenseGroup"]["revision"], 2);
        }
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_changes_cancel_pending_invoices_and_only_empty_groups_close(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let mike = Wrapper::push_from(&chain, MIKE);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        let id = john
            .cr_group("Trip".into(), vec![JOHN, BRANDON, MIKE])
            .get()?;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        let add = |revision| {
            mike.add_expense(id, revision, JOHN, "meal".into(), usd, shares(&[0, 5, 0]))
                .get()
        };
        add(1)?;
        assert!(john.cncl_group(id, 2).get().is_err());
        assert!(mike.stl_group(id, 2, 0).get().is_err());
        let first = brandon.stl_group(id, 2, 0).get()?;
        assert_eq!(group().revision, 3);
        assert!(john.stl_group(id, 3, 0).get().is_err());
        assert!(add(2).is_err());
        assert!(john.rm_expense(id, 2, 0).get().is_err());
        assert!(brandon.rm_expense(id, 3, 0).get().is_err());
        assert!(brandon
            .edit_expense(id, 3, 0, JOHN, "meal".into(), usd, shares(&[0, 1, 0]))
            .get()
            .is_err());
        assert!(PayRequest::get(first).is_some());
        add(3)?;
        assert!(PayRequest::get(first).is_none());
        assert_eq!(group().plan(), vec![(usd, BRANDON, JOHN, 10)]);

        let second = john.stl_group(id, 4, 0).get()?;
        let edit = |revision| {
            mike.edit_expense(
                id,
                revision,
                0,
                JOHN,
                "lunch".into(),
                usd,
                shares(&[0, 2, 3]),
            )
            .get()
        };
        assert!(edit(4).is_err());
        edit(5)?;
        assert!(PayRequest::get(second).is_none());
        assert_eq!(
            group().plan(),
            vec![(usd, BRANDON, JOHN, 7), (usd, MIKE, JOHN, 3)]
        );
        let a = john.stl_group(id, 6, 0).get()?;
        assert!(mike.stl_group(id, 6, 1).get().is_err());
        let b = mike.stl_group(id, 7, 1).get()?;
        assert!(PayRequest::get(a).is_some() && PayRequest::get(b).is_some());
        john.rm_expense(id, 8, 1).get()?;
        assert!(PayRequest::get(a).is_none() && PayRequest::get(b).is_none());
        assert_eq!(
            group().plan(),
            vec![(usd, BRANDON, JOHN, 2), (usd, MIKE, JOHN, 3)]
        );
        mike.rm_expense(id, 9, 0).get()?;
        assert!(group().plan().is_empty());
        assert_eq!(
            group_query(&chain, JOHN, id)["expenseGroup"]["settlements"],
            serde_json::json!([])
        );
        assert!(john.cncl_group(id, 9).get().is_err());
        assert!(mike.cncl_group(id, 10).get().is_err());
        john.cncl_group(id, 10).get()?;
        assert!(group().cancelled);
        assert_eq!(group().revision, 11);
        assert!(add(11).is_err());
        assert!(john.cncl_group(id, 11).get().is_err());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_invoice_progress_is_private_to_its_parties(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let mike = Wrapper::push_from(&chain, MIKE);
        let id = john
            .cr_group("Trip".into(), vec![JOHN, BRANDON, MIKE])
            .get()?;
        john.add_expense(id, 1, JOHN, "Tickets".into(), usd, shares(&[10, 0, 90]))
            .get()?;
        let invoice = john.stl_group(id, 2, 0).get()?;
        let query = format!("{{ expenseGroup(id: {id}) {{ expenses {{ shares }} payments {{ invoiceId remaining }} }} }}");
        let progress = |user| {
            let reply = tally_gql_as(&chain, user, &query).unwrap();
            let group = &reply["data"]["expenseGroup"];
            assert_eq!(
                group["expenses"][0]["shares"],
                serde_json::json!(["10", "0", "90"])
            );
            group["payments"][0].clone()
        };
        let route = |amount| {
            seal_with(
                &chain,
                MIKE,
                vec![hop(JOHN, usd)],
                amount,
                amount,
                chain_seconds(&chain) + 60,
            )
        };
        offer_line(&chain, JOHN, MIKE, usd);
        mike.path_pay(
            route(35),
            35.into(),
            35.into(),
            Some(InvoiceId::Id(invoice)),
        )
        .get()?;
        for member in [JOHN, MIKE] {
            assert_eq!(
                progress(member),
                serde_json::json!({"invoiceId": invoice, "remaining": "55"})
            );
        }
        let group = ExpenseGroup::by_pk(&id).unwrap();
        assert_eq!(group.revision, 4);
        assert_eq!(group.plan(), vec![(usd, MIKE, JOHN, 55)]);
        assert_eq!(
            progress(BRANDON),
            serde_json::json!({"invoiceId": null, "remaining": null})
        );
        john.rm_req(invoice).get()?;
        assert!(mike
            .pay_inv(route(55), 55.into(), InvoiceId::Id(invoice))
            .get()
            .is_err());
        let group = ExpenseGroup::by_pk(&id).unwrap();
        assert_eq!(group.plan(), vec![(usd, MIKE, JOHN, 55)]);
        assert_eq!(exp(&chain, JOHN, MIKE, usd), 35);
        let data = group_query(&chain, BRANDON, id);
        assert_eq!(
            data["expenseGroup"]["settlements"],
            serde_json::json!([{"debtor": "mike", "creditor": "john", "assetId": usd, "amount": "35"}])
        );
        let replacement = mike.stl_group(id, group.revision, 0).get()?;
        assert_ne!(replacement, invoice);
        assert_eq!(PayRequest::get_assert(replacement).amount.value, 55);
        mike.pay_inv(route(55), 55.into(), InvoiceId::Id(replacement))
            .get()?;
        let paid = ExpenseGroup::by_pk(&id).unwrap();
        assert_eq!(paid.revision, group.revision + 2);
        assert!(paid.plan().is_empty());
        assert_eq!(exp(&chain, JOHN, MIKE, usd), 90);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_paid_correction_reverses_overpayment_and_allows_reuse(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let john = Wrapper::push_from(&chain, JOHN);
        let mike = Wrapper::push_from(&chain, MIKE);
        let id = john.cr_group("Trip".into(), vec![JOHN, MIKE]).get()?;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        let route = |payer, payee, amount| {
            seal_with(
                &chain,
                payer,
                vec![hop(payee, usd)],
                amount,
                amount,
                chain_seconds(&chain) + 60,
            )
        };
        offer_line(&chain, JOHN, MIKE, usd);
        mike.add_expense(id, 1, JOHN, "hotel".into(), usd, shares(&[0, 90]))
            .get()?;
        let invoice = mike.stl_group(id, 2, 0).get()?;
        assert_eq!(group().plan(), vec![(usd, MIKE, JOHN, 90)]);
        mike.pay_inv(route(MIKE, JOHN, 90), 90.into(), InvoiceId::Id(invoice))
            .get()?;
        assert_eq!(group().revision, 4);
        assert!(group().plan().is_empty());
        assert!(john.stl_group(id, 4, 0).get().is_err());
        let paid = group_query(&chain, JOHN, id);
        assert_eq!(paid["expenseGroup"]["payments"], serde_json::json!([]));
        assert_eq!(
            paid["expenseGroup"]["settlements"],
            serde_json::json!([{"debtor": "mike", "creditor": "john", "assetId": usd, "amount": "90"}])
        );

        let correct = |revision| {
            john.edit_expense(
                id,
                revision,
                0,
                JOHN,
                "refund".into(),
                usd,
                shares(&[0, 60]),
            )
            .get()
        };
        assert!(correct(3).is_err());
        correct(4)?;
        assert_eq!(group().expenses[0].author, MIKE);
        assert_eq!(group().plan(), vec![(usd, JOHN, MIKE, 30)]);
        let refund = mike.stl_group(id, 5, 0).get()?;
        john.pay_inv(route(JOHN, MIKE, 30), 30.into(), InvoiceId::Id(refund))
            .get()?;
        assert_eq!(group().revision, 7);
        assert!(group().plan().is_empty());
        assert_eq!(exp(&chain, JOHN, MIKE, usd), 60);

        mike.rm_expense(id, 7, 0).get()?;
        assert_eq!(group().plan(), vec![(usd, JOHN, MIKE, 60)]);
        assert!(john.cncl_group(id, 8).get().is_err());
        john.add_expense(id, 8, JOHN, "train".into(), usd, shares(&[0, 80]))
            .get()?;
        assert_eq!(group().plan(), vec![(usd, MIKE, JOHN, 20)]);
        let next = john.stl_group(id, 9, 0).get()?;
        assert_eq!(PayRequest::get_assert(next).amount.value, 20);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_parties_invoice_preview_once_without_payment(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let debts = [19, 0, 31];
        let usd = settlement_net(&chain, debts);
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let john = Wrapper::push_from(&chain, JOHN);
        let mike = Wrapper::push_from(&chain, MIKE);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        let id = john
            .cr_group("Trip".into(), vec![JOHN, BRANDON, MIKE])
            .get()?;
        john.add_expense(id, 1, JOHN, "hotel".into(), usd, shares(&[50, 300, 100]))
            .get()?;
        brandon
            .add_expense(id, 2, BRANDON, "meal".into(), usd, shares(&[100, 10, 0]))
            .get()?;
        mike.add_expense(id, 3, MIKE, "ride".into(), aud, shares(&[75, 0, 25]))
            .get()?;

        let mut plan = [
            (usd, BRANDON, JOHN, 200u64),
            (usd, MIKE, JOHN, 100),
            (aud, JOHN, MIKE, 75),
        ];
        plan.sort_by_key(|payment| payment.0);
        let mut payments: Vec<_> = plan
            .iter()
            .map(|(asset, debtor, creditor, amount)| {
                serde_json::json!({
                    "debtor": debtor.to_string(), "creditor": creditor.to_string(),
                    "assetId": asset, "amount": amount.to_string(), "invoiceId": null
                })
            })
            .collect();
        let preview = group_query(&chain, MIKE, id);
        assert_eq!(
            preview["expenseGroup"],
            serde_json::json!({
                "id": id, "revision": 4, "settlements": [],
                "finalized": false, "payments": payments
            })
        );
        assert!(PayRequest::get(id + 1).is_none());
        assert_cycle(&chain, usd, debts);
        assert_cycle(&chain, aud, [0; 3]);

        for (i, (asset, debtor, creditor, amount)) in plan.into_iter().enumerate() {
            let revision = 4 + i as u32;
            let invoice_id = john.stl_group(id, revision, i as u32).get()?;
            let other = if debtor == JOHN { creditor } else { debtor };
            assert!(Wrapper::push_from(&chain, other)
                .stl_group(id, revision + 1, i as u32)
                .get()
                .is_err());
            let invoice = PayRequest::get_assert(invoice_id);
            assert_eq!(invoice.kind, PayRequest::INVOICE);
            assert_eq!(invoice.poster, creditor);
            assert_eq!(invoice.counterparty, debtor);
            assert_eq!(invoice.asset_id, asset);
            assert_eq!(invoice.amount.value, amount);
            assert_eq!(invoice.remaining.value, amount);
            payments[i]["invoiceId"] = invoice_id.into();
        }
        let pending = group_query(&chain, JOHN, id);
        assert_eq!(pending["expenseGroup"]["revision"], 7);
        assert_eq!(
            pending["expenseGroup"]["payments"],
            serde_json::json!(payments)
        );
        assert_eq!(
            pending["expenseGroup"]["settlements"],
            serde_json::json!([])
        );
        assert_eq!(ExpenseGroup::by_pk(&id).unwrap().plan(), plan.to_vec());
        assert!(PayRequest::get(id + 4).is_none());
        assert_cycle(&chain, usd, debts);
        assert_cycle(&chain, aud, [0; 3]);
        Ok(())
    }

    fn cycle_group(chain: &psibase::Chain, name: &str) -> u32 {
        Wrapper::push_from(chain, JOHN)
            .cr_group(name.into(), vec![JOHN, BRANDON, MIKE])
            .get()
            .unwrap()
    }

    // Invoice one leg at a time so the expense planner never nets the cycle itself.
    fn cycle_invoice(
        chain: &psibase::Chain,
        id: u32,
        asset: u16,
        debtor: AccountNumber,
        amount: u64,
    ) -> u32 {
        let index = CYCLE.iter().position(|leg| leg.0 == debtor).unwrap();
        let creditor = CYCLE[index].1;
        let mut amounts = [0; 3];
        amounts[index] = amount;
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        let payer = Wrapper::push_from(chain, debtor);
        payer
            .add_expense(
                id,
                group().revision,
                creditor,
                "meal".into(),
                asset,
                shares(&amounts),
            )
            .get()
            .unwrap();
        let pending = group();
        assert_eq!(pending.plan(), vec![(asset, debtor, creditor, amount)]);
        payer.stl_group(id, pending.revision, 0).get().unwrap()
    }

    fn pay_cycle_leg(
        chain: &psibase::Chain,
        id: u32,
        asset: u16,
        debtor: AccountNumber,
        amount: u64,
    ) {
        let invoice = cycle_invoice(chain, id, asset, debtor, amount);
        let creditor = PayRequest::get_assert(invoice).poster;
        offer_line(chain, creditor, debtor, asset);
        let route = seal_inv(chain, debtor, vec![hop(creditor, asset)], invoice);
        Wrapper::push_from(chain, debtor)
            .pay_inv(route, amount.into(), InvoiceId::Id(invoice))
            .get()
            .unwrap();
        assert!(ExpenseGroup::by_pk(&id).unwrap().plan().is_empty());
    }

    /// Compare positions rather than requiring one particular matching of debtors
    /// to creditors. Positive means the member is owed money, in raw asset units.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_group_expenses(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x6772_6f75;
        let mut pick = seeded_picker(SEED);
        let usd = settlement_net(&chain, [0; 3]);
        let assets = [usd, Asset::get_by_symbol_assert(account!("aud")).id];
        let users = [JOHN, BRANDON, MIKE];
        let id = cycle_group(&chain, "Trip");
        let group = || ExpenseGroup::by_pk(&id).unwrap();
        let member = |who| users.iter().position(|&u| u == who).unwrap();
        let currency = |asset| assets.iter().position(|&a| a == asset).unwrap();
        let mut expenses = [[0_i64; 3]; 2];
        let mut settled = [[0_i64; 3]; 2];

        // Interleave expenses with settlements, then clear the remaining plan.
        // Three members need at most two transfers per asset.
        for step in 0..68 {
            let current = group();
            let plan = current.plan();
            if step < 64 && (plan.is_empty() || pick(2) == 0) {
                let k = pick(2);
                let payer = pick(3);
                let parts = [pick(100) as u64, 1 + pick(100) as u64, pick(100) as u64];
                Wrapper::push_from(&chain, users[pick(3)])
                    .add_expense(
                        id,
                        current.revision,
                        users[payer],
                        "meal".into(),
                        assets[k],
                        shares(&parts),
                    )
                    .get()?;
                expenses[k][payer] += parts.iter().sum::<u64>() as i64;
                for (i, part) in parts.into_iter().enumerate() {
                    expenses[k][i] -= part as i64;
                }
            } else if !plan.is_empty() {
                let index = pick(plan.len());
                let (asset, debtor, creditor, amount) = plan[index];
                let sender = Wrapper::push_from(&chain, debtor);
                let invoice = sender.stl_group(id, current.revision, index as u32).get()?;
                assert_eq!(
                    group().plan(),
                    plan,
                    "invoice is not payment at step {step}"
                );
                offer_line(&chain, creditor, debtor, asset);
                let route = seal_inv(&chain, debtor, vec![hop(creditor, asset)], invoice);
                sender
                    .pay_inv(route, amount.into(), InvoiceId::Id(invoice))
                    .get()?;
                let k = currency(asset);
                settled[k][member(creditor)] += amount as i64;
                settled[k][member(debtor)] -= amount as i64;
            }

            let mut outstanding = [[0_i64; 3]; 2];
            for (asset, debtor, creditor, amount) in group().plan() {
                let k = currency(asset);
                let (d, c) = (member(debtor), member(creditor));
                assert!(
                    amount > 0 && expenses[k][d] < settled[k][d] && expenses[k][c] > settled[k][c],
                    "seed {SEED:#x}, step {step}: unexpected transfer {debtor} -> {creditor}"
                );
                outstanding[k][d] -= amount as i64;
                outstanding[k][c] += amount as i64;
            }
            for (k, &asset) in assets.iter().enumerate() {
                for (i, &user) in users.iter().enumerate() {
                    let mut booked = 0;
                    for &peer in &users {
                        if peer != user {
                            let (_, owed, owes) = Pair::snapshot(user, peer, asset);
                            booked += owed.value as i64 - owes.value as i64;
                        }
                    }
                    assert_eq!(
                        (booked, booked + outstanding[k][i]),
                        (settled[k][i], expenses[k][i]),
                        "seed {SEED:#x}, step {step}, {user}, asset {asset}"
                    );
                }
            }
        }
        assert!(group().plan().is_empty());
        assert!(settled.iter().all(|net| *net != [0; 3]));
        Ok(())
    }

    /// On a three-person ring the amount that can disappear is exactly the
    /// smallest cumulative leg. No search through the service's graph is needed.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_group_attribution(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use crate::tables::GroupDebt;
        const SEED: u32 = 0x6465_6274;
        let mut pick = seeded_picker(SEED);
        let personal = [17, 23, 41];
        let usd = settlement_net(&chain, personal);
        let groups = [cycle_group(&chain, "Trip"), cycle_group(&chain, "Home")];
        let mut gross = [[0_u64; 3]; 2];
        for step in 0..36 {
            let g = pick(2);
            let leg = pick(3);
            let amount = 1 + pick(200) as u64;
            pay_cycle_leg(&chain, groups[g], usd, CYCLE[leg].0, amount);
            gross[g][leg] += amount;

            for (i, &(debtor, creditor, _)) in CYCLE.iter().enumerate() {
                let mut total = personal[i];
                for (j, &id) in groups.iter().enumerate() {
                    let expected = gross[j][i] - gross[j].iter().min().unwrap();
                    let tagged = GroupDebt::by_pk(&(debtor, creditor, usd, id));
                    assert_eq!(
                        tagged.map(|row| row.amount),
                        (expected > 0).then_some(expected),
                        "seed {SEED:#x}, step {step}, group {id}, leg {i}"
                    );
                    total += expected;
                }
                assert_eq!(
                    Pair::exposure(creditor, debtor, usd).value,
                    total,
                    "seed {SEED:#x}, step {step}, leg {i}"
                );
            }
        }
        assert!(gross.iter().flatten().all(|&amount| amount > 0));
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_direct_fulfillment_nets_only_group_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [100, 0, 0]);
        let id = cycle_group(&chain, "Trip");
        pay_cycle_leg(&chain, id, usd, JOHN, 50);
        pay_cycle_leg(&chain, id, usd, BRANDON, 30);
        assert_cycle(&chain, usd, [150, 30, 0]);
        pay_cycle_leg(&chain, id, usd, MIKE, 40);
        assert_cycle(&chain, usd, [120, 0, 10]);

        let data = group_query(&chain, JOHN, id);
        assert_eq!(
            data["expenseGroup"]["settlements"],
            serde_json::json!([
                {"debtor": "john", "creditor": "brandon", "assetId": usd, "amount": "50"},
                {"debtor": "brandon", "creditor": "mike", "assetId": usd, "amount": "30"},
                {"debtor": "mike", "creditor": "john", "assetId": usd, "amount": "40"}
            ])
        );
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_cycle_isolated_by_group_id(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let trip = cycle_group(&chain, "Trip");
        let home = cycle_group(&chain, "Home");
        pay_cycle_leg(&chain, trip, usd, JOHN, 50);
        pay_cycle_leg(&chain, trip, usd, BRANDON, 30);
        pay_cycle_leg(&chain, home, usd, MIKE, 40);
        assert_cycle(&chain, usd, [50, 30, 40]);
        pay_cycle_leg(&chain, trip, usd, MIKE, 10);
        assert_cycle(&chain, usd, [40, 20, 40]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_repayment_and_forgiveness_consume_group_debt_first(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [100, 0, 0]);
        let id = cycle_group(&chain, "Trip");
        pay_cycle_leg(&chain, id, usd, JOHN, 50);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        brandon.deposit(JOHN, usd, 20.into(), None).get()?;
        brandon.forgive(JOHN, usd, 20.into()).get()?;
        assert_cycle(&chain, usd, [110, 0, 0]);
        Wrapper::push_from(&chain, JOHN)
            .deposit(BRANDON, usd, 40.into(), None)
            .get()?;
        assert_cycle(&chain, usd, [150, 0, 0]);

        // Restoring the pair balance does not restore the 40 already discharged.
        pay_cycle_leg(&chain, id, usd, BRANDON, 30);
        pay_cycle_leg(&chain, id, usd, MIKE, 40);
        assert_cycle(&chain, usd, [140, 20, 30]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_reverse_offset_tags_only_new_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        let id = cycle_group(&chain, "Trip");
        Wrapper::push_from(&chain, BRANDON)
            .deposit(JOHN, usd, 35.into(), None)
            .get()?;
        pay_cycle_leg(&chain, id, usd, JOHN, 50);
        assert_cycle(&chain, usd, [15, 0, 0]);
        // Make the live balance large enough to expose attribution of the gross 50.
        Wrapper::push_from(&chain, JOHN)
            .deposit(BRANDON, usd, 35.into(), None)
            .get()?;
        pay_cycle_leg(&chain, id, usd, BRANDON, 30);
        pay_cycle_leg(&chain, id, usd, MIKE, 40);
        assert_cycle(&chain, usd, [35, 15, 25]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_split_only_simplifies_the_direct_leg(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [100, 0, 0]);
        let id = cycle_group(&chain, "Trip");
        let invoice = cycle_invoice(&chain, id, usd, JOHN, 50);
        let via = account!("gary");
        chain.new_account(via)?;
        offer_line(&chain, BRANDON, JOHN, usd);
        offer_line(&chain, via, JOHN, usd);
        offer_line(&chain, BRANDON, via, usd);
        forward_any(&chain, via, usd);
        let until = chain_seconds(&chain) + 60;
        let routes = vec![
            seal_with(&chain, JOHN, vec![hop(BRANDON, usd)], 10, 10, until),
            seal_with(
                &chain,
                JOHN,
                vec![hop(via, usd), hop(BRANDON, usd)],
                40,
                40,
                until,
            ),
        ];
        Wrapper::push_from(&chain, JOHN)
            .pay_split(routes, 50.into(), 50.into(), Some(InvoiceId::Id(invoice)))
            .get()?;
        assert!(ExpenseGroup::by_pk(&id).unwrap().plan().is_empty());
        pay_cycle_leg(&chain, id, usd, BRANDON, 30);
        pay_cycle_leg(&chain, id, usd, MIKE, 40);
        assert_cycle(&chain, usd, [100, 20, 30]);
        assert_eq!(exp(&chain, via, JOHN, usd), 40);
        assert_eq!(exp(&chain, BRANDON, via, usd), 40);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_group_third_party_payment_does_not_tag_named_debt(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [100, 0, 0]);
        let id = cycle_group(&chain, "Trip");
        let invoice = cycle_invoice(&chain, id, usd, JOHN, 50);
        let gary = account!("gary");
        chain.new_account(gary).unwrap();
        offer_line(&chain, BRANDON, gary, usd);
        let route = seal(&chain, gary, vec![hop(BRANDON, usd)], 50.into());
        Wrapper::push_from(&chain, gary)
            .path_pay(route, 50.into(), 50.into(), Some(InvoiceId::Id(invoice)))
            .get()?;
        assert!(ExpenseGroup::by_pk(&id).unwrap().plan().is_empty());
        assert_eq!(exp(&chain, BRANDON, gary, usd), 50);
        pay_cycle_leg(&chain, id, usd, BRANDON, 30);
        pay_cycle_leg(&chain, id, usd, MIKE, 40);
        assert_cycle(&chain, usd, [100, 30, 40]);
        Ok(())
    }

    // (account, who they owe, who owes them). Debts below follow this order.
    const CYCLE: [(AccountNumber, AccountNumber, AccountNumber); 3] = [
        (JOHN, BRANDON, MIKE),
        (BRANDON, MIKE, JOHN),
        (MIKE, JOHN, BRANDON),
    ];
    const NETTING_SETTINGS: &str = "{ nettingSettings { assetId counterparty isGlobal allowed } }";

    fn settlement_net(chain: &psibase::Chain, debts: [u64; 3]) -> u16 {
        Wrapper::push(chain).init().get().unwrap();
        ensure_route_key(chain);
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;
        for who in [JOHN, BRANDON, MIKE] {
            chain.new_account(who).unwrap();
        }
        for ((debtor, creditor, _), debt) in CYCLE.into_iter().zip(debts) {
            if debt != 0 {
                Wrapper::push_from(chain, debtor)
                    .deposit(creditor, usd, Quantity::new(debt), None)
                    .get()
                    .unwrap();
            }
        }
        usd
    }

    fn allow_cycle(chain: &psibase::Chain, asset: u16) {
        for who in [JOHN, BRANDON, MIKE] {
            Wrapper::push_from(chain, who)
                .st_netting(None, asset, Some(true))
                .get()
                .unwrap();
        }
    }

    fn assert_cycle(chain: &psibase::Chain, asset: u16, debts: [u64; 3]) {
        for ((debtor, creditor, _), debt) in CYCLE.into_iter().zip(debts) {
            let balances = both(chain, creditor, debtor, asset);
            assert_eq!(balances, (debt, 0), "{debtor} owes {creditor} in {asset}");
        }
    }

    fn netting_settings(chain: &psibase::Chain, who: AccountNumber) -> Vec<serde_json::Value> {
        let reply = tally_gql_as(chain, who, NETTING_SETTINGS).unwrap();
        reply["data"]["nettingSettings"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .clone()
    }

    fn settlement_query(asset: u16) -> String {
        format!(
            "{{ settlementOpportunities(assetId: {asset}) {{
                assetId amount settlement expiresAt
            }} }}"
        )
    }

    fn settlement_amount(row: &serde_json::Value, asset: u16) -> Quantity {
        assert_eq!(row["assetId"], asset);
        let precision = Asset::get(asset).unwrap().precision;
        Quantity::from_str(row["amount"].as_str().unwrap(), precision).unwrap()
    }

    fn settlement_quote(
        chain: &psibase::Chain,
        who: AccountNumber,
        asset: u16,
    ) -> Option<(Quantity, String, i64)> {
        let reply = tally_gql_as(chain, who, &settlement_query(asset)).unwrap();
        let rows = reply["data"]["settlementOpportunities"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"));
        assert!(rows.len() <= 1, "{who}: {reply}");
        let row = rows.first()?;
        let proposal = row["settlement"].as_str().unwrap();
        let expires = row["expiresAt"].as_i64().unwrap();
        assert!(!proposal.is_empty() && expires > chain_seconds(chain));
        Some((settlement_amount(row, asset), proposal.to_string(), expires))
    }

    /// Enumerate every simple circle through the caller, independently of the
    /// query's widest-path search. Equal maxima may settle different edges.
    #[psibase::test_case(packages("Tally"))]
    fn randomized_circular_settlement(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const SEED: u32 = 0x6369_7263;
        type Ledger = [[u64; 5]; 5];
        fn enumerate(
            debt: &Ledger,
            allowed: &[bool; 5],
            path: &mut Vec<usize>,
            outcomes: &mut Vec<(u64, Ledger)>,
        ) {
            let at = *path.last().unwrap();
            if !allowed[at] {
                return;
            }
            for next in 0..5 {
                if debt[at][next] == 0 {
                    continue;
                }
                if next == path[0] {
                    let mut clear = debt[at][next];
                    for edge in path.windows(2) {
                        clear = clear.min(debt[edge[0]][edge[1]]);
                    }
                    let mut after = *debt;
                    after[at][next] -= clear;
                    for edge in path.windows(2) {
                        after[edge[0]][edge[1]] -= clear;
                    }
                    outcomes.push((clear, after));
                } else if !path.contains(&next) {
                    path.push(next);
                    enumerate(debt, allowed, path, outcomes);
                    path.pop();
                }
            }
        }

        let mut pick = seeded_picker(SEED);
        let usd = settlement_net(&chain, [0; 3]);
        let users = [JOHN, BRANDON, MIKE, account!("alice"), account!("bob")];
        for &user in &users[3..] {
            chain.new_account(user)?;
        }
        let snapshot = || -> Ledger {
            users.map(|debtor| {
                users.map(|creditor| {
                    if debtor == creditor {
                        0
                    } else {
                        Pair::exposure(creditor, debtor, usd).value
                    }
                })
            })
        };
        let mut allowed = [true; 5];
        for user in users {
            Wrapper::push_from(&chain, user)
                .st_netting(None, usd, Some(true))
                .get()?;
        }
        let mut debt = [[0; 5]; 5];
        let (mut competing, mut absent, mut cleared) = (0, 0, 0);
        for step in 0..32 {
            // A ring plus its five chords: every pair has only one direction.
            for n in 0..if step == 0 { 10 } else { 3 } {
                let edge = if step == 0 { n } else { pick(10) };
                let i = edge % 5;
                let j = (i + 1 + edge / 5) % 5;
                let draw = 1 + pick(200) as u64;
                Wrapper::push_from(&chain, users[i])
                    .deposit(users[j], usd, draw.into(), None)
                    .get()?;
                debt[i][j] += draw;
            }
            if step % 3 == 1 {
                let i = pick(5);
                allowed[i] = !allowed[i];
                Wrapper::push_from(&chain, users[i])
                    .st_netting(None, usd, Some(allowed[i]))
                    .get()?;
            }
            let caller = pick(5);
            let mut possible = Vec::new();
            enumerate(&debt, &allowed, &mut vec![caller], &mut possible);
            let best = possible.iter().map(|(amount, _)| *amount).max();
            let quote = settlement_quote(&chain, users[caller], usd);
            let context = format!("seed {SEED:#x}, step {step}, caller {}", users[caller]);
            assert_eq!(quote.as_ref().map(|q| q.0.value), best, "{context}");
            assert_eq!(snapshot(), debt, "{context}: discovery changed balances");
            let Some((amount, proposal, _)) = quote else {
                absent += 1;
                continue;
            };
            if possible.len() > 1 {
                competing += 1;
            }
            let sender = Wrapper::push_from(&chain, users[caller]);
            sender.settle(usd, amount, proposal.clone()).get()?;
            let after = snapshot();
            assert!(
                possible.contains(&(amount.value, after)),
                "{context}: unexpected settlement {after:?}"
            );
            debt = after;
            cleared += 1;
            assert!(
                sender.settle(usd, amount, proposal).get().is_err(),
                "{context}: replay"
            );
            assert_eq!(snapshot(), debt, "{context}: replay changed balances");
        }
        assert!(competing > 0 && absent > 0 && cleared > 0);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_private_discovery(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [50_000; 3]);
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        allow_cycle(&chain, aud);
        assert!(settlement_quote(&chain, JOHN, usd).is_none());
        allow_cycle(&chain, usd);
        assert_cycle(&chain, usd, [50_000; 3]);

        for (field, query) in [
            ("nettingSettings", NETTING_SETTINGS.to_string()),
            ("settlementOpportunities", settlement_query(usd)),
        ] {
            let reply = tally_gql(&chain, &query)?;
            assert!(
                reply["errors"][0].is_object() && reply["data"][field].is_null(),
                "{reply}"
            );
        }
        let outsider = Wrapper::push_from(&chain, alice);
        assert!(outsider
            .st_netting(Some(alice), usd, Some(true))
            .get()
            .is_err());
        assert!(outsider
            .st_netting(Some(JOHN), 0, Some(true))
            .get()
            .is_err());
        assert!(outsider
            .st_netting(Some(account!("missing")), usd, Some(true))
            .get()
            .is_err());
        assert!(netting_settings(&chain, alice).is_empty());
        outsider.st_netting(None, usd, Some(true)).get()?;
        assert!(settlement_quote(&chain, alice, usd).is_none());
        for who in [JOHN, BRANDON, MIKE] {
            let (amount, _, _) = settlement_quote(&chain, who, usd).unwrap();
            assert_eq!(amount.value, 50_000);
            assert!(settlement_quote(&chain, who, aud).is_none());
            assert!(activity_nodes(&chain, who)
                .iter()
                .all(|n| n["kind"] != "cycle_net"));
        }
        assert_cycle(&chain, usd, [50_000; 3]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_minimum_preserves_budget_and_rejects_replay(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0, 52_500, 70_000]);
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        let john = Wrapper::push_from(&chain, JOHN);
        let draw = Quantity::new(90_000);
        john.deposit(BRANDON, aud, draw, None).get()?;
        allow_cycle(&chain, usd);
        allow_cycle(&chain, aud);
        assert!(settlement_quote(&chain, MIKE, usd).is_none());
        assert!(settlement_quote(&chain, JOHN, aud).is_none());

        // The USD draw closes the cycle. The smallest debt is not John's.
        Wrapper::push_from(&chain, BRANDON)
            .st_crd_lne(JOHN, usd, Quantity::new(100_000), true)
            .get()?;
        let route = seal(&chain, JOHN, vec![hop(BRANDON, usd)], draw);
        john.path_pay(route, draw, draw, None).get()?;
        let remaining = || Pair::line(BRANDON, JOHN, usd).unwrap().remaining.value;
        assert_eq!(remaining(), 10_000);
        assert_cycle(&chain, usd, [90_000, 52_500, 70_000]);

        let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(amount.value, 52_500);
        john.settle(usd, amount, proposal.clone()).get()?;
        assert_cycle(&chain, usd, [37_500, 0, 17_500]);
        assert!(settlement_quote(&chain, JOHN, usd).is_none());
        assert!(john.settle(usd, amount, proposal).get().is_err());
        assert_cycle(&chain, usd, [37_500, 0, 17_500]);
        assert_cycle(&chain, aud, [90_000, 0, 0]);
        assert_eq!(remaining(), 10_000);
        assert_cycle_activity(&chain, usd, amount);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_largest_eligible_circle_first(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        // John -> Brandon -> Mike -> John can clear $5. Replacing Mike with
        // Alice would clear $7, but only after she also allows Brandon.
        let usd = settlement_net(&chain, [120_000, 50_000, 80_000]);
        allow_cycle(&chain, usd);
        let alice = account!("alice");
        chain.new_account(alice)?;
        let a = Wrapper::push_from(&chain, alice);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        brandon.deposit(alice, usd, 90_000.into(), None).get()?;
        a.deposit(JOHN, usd, 70_000.into(), None).get()?;
        a.st_netting(Some(JOHN), usd, Some(true)).get()?;
        let (five, old, _) = settlement_quote(&chain, BRANDON, usd).unwrap();
        assert_eq!(five.value, 50_000);
        assert_eq!(settlement_quote(&chain, JOHN, usd).unwrap().0, five);
        assert!(settlement_quote(&chain, alice, usd).is_none());

        a.st_netting(Some(BRANDON), usd, Some(true)).get()?;
        let (seven, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(seven.value, 70_000);
        Wrapper::push_from(&chain, JOHN)
            .settle(usd, seven, proposal)
            .get()?;
        assert_eq!(exp(&chain, alice, BRANDON, usd), 20_000);
        assert_eq!(exp(&chain, JOHN, alice, usd), 0);
        assert_cycle(&chain, usd, [50_000, 50_000, 80_000]);

        // The second circle is still worth $5, but its shared debt changed.
        assert!(brandon.settle(usd, five, old).get().is_err());
        let (amount, fresh, _) = settlement_quote(&chain, BRANDON, usd).unwrap();
        assert_eq!(amount, five);
        brandon.settle(usd, amount, fresh).get()?;
        assert_cycle(&chain, usd, [0, 0, 30_000]);
        assert!(settlement_quote(&chain, JOHN, usd).is_none());
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_wider_five_person_circle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [120_000, 50_000, 80_000]);
        allow_cycle(&chain, usd);
        let alice = account!("alice");
        let bob = account!("bob");
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        let john = Wrapper::push_from(&chain, JOHN);
        let a = Wrapper::push_from(&chain, alice);
        let b = Wrapper::push_from(&chain, bob);
        // A wider detour improves the path to Mike. Bob also owes Brandon,
        // forming a larger circle that doesn't include John.
        Wrapper::push_from(&chain, BRANDON)
            .deposit(alice, usd, 100_000.into(), None)
            .get()?;
        a.deposit(bob, usd, 90_000.into(), None).get()?;
        b.deposit(MIKE, usd, 70_000.into(), None).get()?;
        b.deposit(BRANDON, usd, 90_000.into(), None).get()?;
        for (who, peer) in [(alice, BRANDON), (alice, bob), (bob, BRANDON), (bob, MIKE)] {
            Wrapper::push_from(&chain, who)
                .st_netting(Some(peer), usd, Some(true))
                .get()?;
        }
        let (small, triangle, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(small.value, 50_000);
        b.st_netting(Some(alice), usd, Some(true)).get()?;
        let (amount, revoked, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(amount.value, 70_000);
        assert_eq!(revoked.len(), triangle.len());
        assert_eq!(
            settlement_quote(&chain, alice, usd).unwrap().0.value,
            90_000
        );

        b.st_netting(Some(alice), usd, Some(false)).get()?;
        assert_eq!(settlement_quote(&chain, JOHN, usd).unwrap().0, small);
        assert!(john.settle(usd, amount, revoked).get().is_err());
        b.st_netting(Some(alice), usd, Some(true)).get()?;
        let (_, stale, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        a.deposit(bob, usd, 1.into(), None).get()?;
        assert!(john.settle(usd, amount, stale).get().is_err());
        assert_cycle(&chain, usd, [120_000, 50_000, 80_000]);

        let (fresh, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(fresh, amount);
        john.settle(usd, fresh, proposal).get()?;
        assert_cycle(&chain, usd, [50_000, 50_000, 10_000]);
        assert_eq!(exp(&chain, alice, BRANDON, usd), 30_000);
        assert_eq!(exp(&chain, bob, alice, usd), 20_001);
        assert_eq!(exp(&chain, MIKE, bob, usd), 0);
        assert_eq!(exp(&chain, BRANDON, bob, usd), 90_000);
        Ok(())
    }

    #[test]
    fn test_settlement_long_seal_and_repeated_account() {
        use crate::route::Settlement;
        let key = crate::tables::RouteKey {
            secret: TEST_ROUTE_KEY.to_vec(),
            ..Default::default()
        };
        let mut circle = Settlement {
            debts: (1..=Settlement::MAX_DEBTS as u64)
                .map(|i| (AccountNumber::new(i), i))
                .collect(),
            asset_id: 1,
            expires_at: 60,
        };
        let encoded = circle.seal(&key, &[1; 24]).unwrap();
        assert!(encoded.len() > 4096);
        assert_eq!(
            Settlement::open(&key, &encoded, 0).unwrap().debts,
            circle.debts
        );
        circle.debts.push((AccountNumber::new(999), 1));
        assert!(circle.seal(&key, &[3; 24]).is_err());
        circle.debts.pop();
        circle.debts[200].0 = AccountNumber::new(2);
        let repeated = circle.seal(&key, &[2; 24]).unwrap();
        assert!(Settlement::open(&key, &repeated, 0).is_err());
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_equal_debts_and_pair_private_activity(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [50_000; 3]);
        for (who, creditor, debtor) in CYCLE {
            let owner = Wrapper::push_from(&chain, who);
            owner.st_netting(None, usd, Some(false)).get()?;
            for peer in [creditor, debtor] {
                owner.st_netting(Some(peer), usd, Some(true)).get()?;
            }
        }
        let (amount, proposal, _) = settlement_quote(&chain, MIKE, usd).unwrap();
        assert_eq!(amount.value, 50_000);
        Wrapper::push_from(&chain, MIKE)
            .settle(usd, amount, proposal)
            .get()?;
        assert_cycle(&chain, usd, [0; 3]);
        assert_cycle_activity(&chain, usd, amount);
        Ok(())
    }

    fn assert_cycle_activity(chain: &psibase::Chain, asset: u16, amount: Quantity) {
        for (who, creditor, debtor) in CYCLE {
            let events: Vec<_> = activity_nodes(chain, who)
                .into_iter()
                .filter(|n| n["kind"] == "cycle_net")
                .collect();
            assert_eq!(events.len(), 2, "{who}: {events:?}");
            for (peer, actor) in [(creditor, who), (debtor, debtor)] {
                let event = events
                    .iter()
                    .find(|n| n["counterparty"] == peer.to_string())
                    .unwrap();
                assert_eq!(event["actor"], actor.to_string());
                assert_eq!(settlement_amount(event, asset), amount);
                assert_eq!(event["netted"], event["amount"]);
                assert_eq!(event["otherAssetId"], asset);
                assert_eq!(event["requestId"], 0);
                assert_eq!(event["memo"], "");
            }
        }
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_all_six_consents(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [50_000; 3]);
        allow_cycle(&chain, usd);
        let john = Wrapper::push_from(&chain, JOHN);
        let global = netting_settings(&chain, JOHN);
        assert_eq!(global.len(), 1);
        assert_eq!(global[0]["assetId"], usd);
        assert_eq!(global[0]["isGlobal"], true);
        assert_eq!(global[0]["allowed"], true);

        for (who, creditor, debtor) in CYCLE {
            let owner = Wrapper::push_from(&chain, who);
            for peer in [creditor, debtor] {
                let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
                owner.st_netting(Some(peer), usd, Some(false)).get()?;
                let settings = netting_settings(&chain, who);
                assert_eq!(settings.len(), 2);
                assert!(settings.contains(&global[0]));
                assert!(settings.contains(&serde_json::json!({
                    "assetId": usd, "counterparty": peer.to_string(),
                    "isGlobal": false, "allowed": false
                })));
                let denied = format!("{who} denied {peer}");
                assert!(settlement_quote(&chain, JOHN, usd).is_none(), "{denied}");
                john.settle(usd, amount, proposal).get().expect_err(&denied);
                assert_cycle(&chain, usd, [50_000; 3]);
                owner.st_netting(Some(peer), usd, None).get()?;
                assert_eq!(netting_settings(&chain, who), global);
            }
        }
        let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        john.settle(usd, amount, proposal).get()?;
        assert_cycle(&chain, usd, [0; 3]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_rechecks_each_balance(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let mut debts = [70_000, 90_000, 50_000];
        let usd = settlement_net(&chain, debts);
        allow_cycle(&chain, usd);
        let john = Wrapper::push_from(&chain, JOHN);
        // The first two changes leave the maximum cancellation unchanged.
        for (i, (debtor, creditor, _)) in CYCLE.into_iter().enumerate() {
            let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
            assert_eq!(amount.value, 50_000);
            Wrapper::push_from(&chain, debtor)
                .deposit(creditor, usd, Quantity::new(1), None)
                .get()?;
            debts[i] += 1;
            assert!(john.settle(usd, amount, proposal).get().is_err());
            assert_cycle(&chain, usd, debts);
        }
        let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_eq!(amount.value, 50_001);
        john.settle(usd, amount, proposal).get()?;
        assert_cycle(&chain, usd, [20_000, 40_000, 0]);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_binds_signer_terms_purpose_and_expiry(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [50_000; 3]);
        let aud = Asset::get_by_symbol_assert(account!("aud")).id;
        allow_cycle(&chain, usd);
        let john = Wrapper::push_from(&chain, JOHN);
        let before = activity_nodes(&chain, JOHN);
        let (amount, proposal, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert!(Wrapper::push_from(&chain, BRANDON)
            .settle(usd, amount, proposal.clone())
            .get()
            .is_err());
        assert_cycle(&chain, usd, [50_000; 3]);
        assert!(john.settle(aud, amount, proposal.clone()).get().is_err());
        for raw in [0, amount.value - 1, amount.value + 1] {
            let wrong = Quantity::new(raw);
            assert!(john.settle(usd, wrong, proposal.clone()).get().is_err());
        }
        let mut bad: Vec<_> = proposal.chars().collect();
        let mid = bad.len() / 2;
        bad[mid] = if bad[mid] == '0' { '1' } else { '0' };
        let tampered = bad.into_iter().collect();
        assert!(john.settle(usd, amount, tampered).get().is_err());
        let payment = seal(&chain, JOHN, vec![hop(MIKE, usd)], amount);
        assert!(john.settle(usd, amount, payment).get().is_err());
        assert!(john.path_pay(proposal, amount, amount, None).get().is_err());
        assert_cycle(&chain, usd, [50_000; 3]);

        // A fresh nonce hides repeated lookups. Even reusing the same key
        // material must invalidate everything sealed under its old epoch.
        let (_, old, _) = settlement_quote(&chain, JOHN, usd).unwrap();
        assert_ne!(old, settlement_quote(&chain, JOHN, usd).unwrap().1);
        rotate_as_owner(&chain, TEST_ROUTE_KEY.to_vec()).get()?;
        assert!(john.settle(usd, amount, old).get().is_err());
        let (amount, proposal, expires) = settlement_quote(&chain, JOHN, usd).unwrap();
        pin(&chain, expires + 1);
        assert!(john.settle(usd, amount, proposal).get().is_err());
        assert_cycle(&chain, usd, [50_000; 3]);
        assert_eq!(activity_nodes(&chain, JOHN), before);
        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_settlement_forwarding_is_independent(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let usd = settlement_net(&chain, [0; 3]);
        offer_line(&chain, BRANDON, JOHN, usd);
        offer_line(&chain, MIKE, BRANDON, usd);
        let brandon = Wrapper::push_from(&chain, BRANDON);
        brandon.st_netting(Some(MIKE), usd, Some(true)).get()?;
        let consent = netting_settings(&chain, BRANDON);
        assert_eq!(
            consent,
            vec![serde_json::json!({
                "assetId": usd, "counterparty": "mike", "isGlobal": false, "allowed": true
            })]
        );
        assert!(netting_settings(&chain, MIKE).is_empty());
        let offers = tally_gql_as(
            &chain,
            BRANDON,
            r#"{ forwardOffers(poster: "brandon") { nextHop } }"#,
        )?;
        assert_eq!(offers["data"]["forwardOffers"], serde_json::json!([]));

        let john = Wrapper::push_from(&chain, JOHN);
        let send = Quantity::new(100);
        let route = seal(&chain, JOHN, vec![hop(BRANDON, usd), hop(MIKE, usd)], send);
        let unposted = john.path_pay(route, send, Quantity::new(0), None).get();
        assert!(unposted.is_err());
        brandon
            .set_forward(None, usd, Quantity::new(10), 0, None, true)
            .get()?;
        let (route, input, output, hops) = quote_route(&chain, JOHN, MIKE, usd, 90)?;
        assert_eq!((input, output, hops), (100, 90, 2));
        john.path_pay(route, send, Quantity::new(90), None).get()?;
        assert_eq!(exp(&chain, BRANDON, JOHN, usd), 100);
        assert_eq!(exp(&chain, MIKE, BRANDON, usd), 90);

        for fee in [1, 2] {
            brandon
                .set_forward(Some(MIKE), usd, Quantity::new(fee), 0, None, true)
                .get()?;
            assert_eq!(netting_settings(&chain, BRANDON), consent);
        }
        brandon
            .set_forward(Some(MIKE), usd, Quantity::new(2), 0, None, false)
            .get()?;
        assert_eq!(netting_settings(&chain, BRANDON), consent);
        brandon
            .set_forward(
                Some(MIKE),
                usd,
                1.into(),
                0,
                Some(TimePointSec::from_ticks(1)),
                true,
            )
            .get()?;
        assert_eq!(netting_settings(&chain, BRANDON), consent);
        let (_, input, _, _) = quote_route(&chain, JOHN, MIKE, usd, 90)?;
        assert_eq!(input, 100, "expired terms still fall back to global");
        brandon.rm_forward(Some(MIKE), usd).get()?;
        assert_eq!(netting_settings(&chain, BRANDON), consent);

        brandon.st_netting(None, usd, Some(false)).get()?;
        brandon.st_netting(Some(MIKE), usd, None).get()?;
        let settings = netting_settings(&chain, BRANDON);
        assert_eq!(settings.len(), 1);
        assert_eq!(settings[0]["allowed"], false);
        let (_, input, _, _) = quote_route(&chain, JOHN, MIKE, usd, 90)?;
        assert_eq!(input, 100, "setting consent must preserve the fee");
        brandon.rm_forward(None, usd).get()?;
        assert_eq!(netting_settings(&chain, BRANDON), settings);
        brandon.st_netting(None, usd, None).get()?;
        assert!(netting_settings(&chain, BRANDON).is_empty());
        Ok(())
    }

    /// Minimal Psibase service WASM whose `called` returns cleanly (accepts `on_inv_paid`).
    /// WAT: `(module (memory (export "memory") 1) (func (export "start") (param i64))
    ///   (func (export "called") (param i64 i64 i64 i32 i32))
    ///   (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024))`
    const ACCEPTING_CALLBACK_WASM: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x12, 0x03, 0x60, 0x01, 0x7e, 0x00,
        0x60, 0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x03, 0x04,
        0x03, 0x00, 0x01, 0x02, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x2b, 0x04, 0x06, 0x6d, 0x65,
        0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x05, 0x73, 0x74, 0x61, 0x72, 0x74, 0x00, 0x00, 0x06,
        0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64, 0x00, 0x01, 0x0d, 0x70, 0x73, 0x69, 0x62, 0x61, 0x73,
        0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x0a, 0x0d, 0x03, 0x02, 0x00, 0x0b,
        0x02, 0x00, 0x0b, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b,
    ];

    /// Minimal Psibase service WASM whose `called` traps (`unreachable`), rolling back the tx.
    const REJECTING_CALLBACK_WASM: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x12, 0x03, 0x60, 0x01, 0x7e, 0x00,
        0x60, 0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x03, 0x04,
        0x03, 0x00, 0x01, 0x02, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x2b, 0x04, 0x06, 0x6d, 0x65,
        0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x05, 0x73, 0x74, 0x61, 0x72, 0x74, 0x00, 0x00, 0x06,
        0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64, 0x00, 0x01, 0x0d, 0x70, 0x73, 0x69, 0x62, 0x61, 0x73,
        0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x0a, 0x0e, 0x03, 0x02, 0x00, 0x0b,
        0x03, 0x00, 0x00, 0x0b, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b,
    ];

    fn collect_inv_paid_calls(
        trace: &TransactionTrace,
    ) -> Vec<(AccountNumber, crate::hooks_structs::on_inv_paid)> {
        fn walk(
            at: &ActionTrace,
            out: &mut Vec<(AccountNumber, crate::hooks_structs::on_inv_paid)>,
        ) {
            if at.action.sender == Wrapper::SERVICE
                && at.action.method == MethodNumber::from("on_inv_paid")
            {
                let args: crate::hooks_structs::on_inv_paid =
                    psio::from_pssz(&at.action.rawData).expect("unpack on_inv_paid");
                out.push((at.action.service, args));
            }
            for inner in &at.inner_traces {
                if let InnerTraceEnum::ActionTrace(sub) = &inner.inner {
                    walk(sub, out);
                }
            }
        }
        let mut out = Vec::new();
        for at in &trace.action_traces {
            walk(at, &mut out);
        }
        out
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_notify_callback_full_and_partial(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        // Zero Gary's forwarding fee so sent == delivered in this test.
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        // Deploy a minimal callback receiver on `steve`.
        chain.deploy_service(steve, ACCEPTING_CALLBACK_WASM)?;

        // Non-notifying invoice emits no `on_inv_paid` inner call.
        let silent_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(100),
                "quiet".into(),
                None,
                Some(false),
                None,
                None,
            )
            .get()?;
        let res = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(
                &chain,
                alice,
                vec![hop(gary, usd), hop(steve, usd)],
                silent_id,
            ),
            Quantity::new(200),
            InvoiceId::Id(silent_id),
        );
        res.get()?;
        assert!(collect_inv_paid_calls(&res.trace).is_empty());

        // Notifying invoice emits `on_inv_paid` with cumulative `total_paid` on partial + final payments.
        let notify_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(gary), // Alice pays on behalf of the billed account.
                usd,
                Quantity::new(300),
                "notify".into(),
                None,
                Some(true),
                None,
                None,
            )
            .get()?;

        let part1 = Wrapper::push_from(&chain, alice).path_pay(
            seal(
                &chain,
                alice,
                vec![hop(gary, usd), hop(steve, usd)],
                Quantity::new(120),
            ),
            Quantity::new(120),
            Quantity::new(120),
            Some(InvoiceId::Id(notify_id)),
        );
        part1.get()?;
        let calls1 = collect_inv_paid_calls(&part1.trace);
        assert_eq!(calls1.len(), 1);
        assert_eq!(calls1[0].0, steve);
        assert_eq!(calls1[0].1.request_id, notify_id);
        assert_eq!(calls1[0].1.payer, alice);
        assert_eq!(calls1[0].1.ref_id, None);
        assert_eq!(calls1[0].1.asset_id, usd);
        assert_eq!(calls1[0].1.total_paid, Quantity::new(120));
        assert_eq!(calls1[0].1.total_invoiced, Quantity::new(300));

        let part2 = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(
                &chain,
                alice,
                vec![hop(gary, usd), hop(steve, usd)],
                notify_id,
            ),
            Quantity::new(200),
            InvoiceId::Id(notify_id),
        );
        part2.get()?;
        let calls2 = collect_inv_paid_calls(&part2.trace);
        assert_eq!(calls2.len(), 1);
        assert_eq!(calls2[0].0, steve);
        assert_eq!(calls2[0].1.request_id, notify_id);
        assert_eq!(calls2[0].1.payer, alice);
        assert_eq!(calls2[0].1.ref_id, None);
        assert_eq!(calls2[0].1.asset_id, usd);
        assert_eq!(calls2[0].1.total_paid, Quantity::new(300));
        assert_eq!(calls2[0].1.total_invoiced, Quantity::new(300));
        assert!(PayRequest::get(notify_id).is_none());

        // Callback rejection aborts and rolls back balances and invoice state atomically.
        let exp_before = exp(&chain, steve, gary, usd);
        chain.deploy_service(steve, REJECTING_CALLBACK_WASM)?;
        let reject_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(50),
                "reject".into(),
                None,
                Some(true),
                None,
                None,
            )
            .get()?;
        assert!(Wrapper::push_from(&chain, alice)
            .pay_inv(
                seal_inv(
                    &chain,
                    alice,
                    vec![hop(gary, usd), hop(steve, usd)],
                    reject_id
                ),
                Quantity::new(50),
                InvoiceId::Id(reject_id),
            )
            .get()
            .is_err());
        assert_eq!(exp(&chain, steve, gary, usd), exp_before);
        assert_eq!(PayRequest::get_assert(reject_id).remaining.value, 50);

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_settle_via_enforcement(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        chain.deploy_service(steve, ACCEPTING_CALLBACK_WASM)?;
        let dave = account!("dave");
        chain.new_account(dave).unwrap();
        // Add an alternate route alice -> dave -> steve and a direct line alice -> steve.
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(dave, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .set_forward(Some(steve), usd, Quantity::new(0), 0, None, true)
            .get()?;

        let inv_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(200),
                "via gary".into(),
                None,
                Some(true),
                Some(gary),
                None,
            )
            .get()?;

        // Direct 1-hop from alice (last_hop_debtor == alice != gary) is rejected.
        Wrapper::push_from(&chain, alice)
            .pay_inv(
                seal_inv(&chain, alice, vec![hop(steve, usd)], inv_id),
                Quantity::new(200),
                InvoiceId::Id(inv_id),
            )
            .match_error("invoice settlement account mismatch")?;

        // Multi-hop through dave (last_hop_debtor == dave != gary) is rejected.
        Wrapper::push_from(&chain, alice)
            .pay_inv(
                seal_inv(&chain, alice, vec![hop(dave, usd), hop(steve, usd)], inv_id),
                Quantity::new(200),
                InvoiceId::Id(inv_id),
            )
            .match_error("invoice settlement account mismatch")?;

        // Split where one leg arrives via dave is rejected.
        let leg_gary = seal_with(
            &chain,
            alice,
            vec![hop(gary, usd), hop(steve, usd)],
            100,
            100,
            chain_seconds(&chain) + 60,
        );
        let leg_dave = seal_with(
            &chain,
            alice,
            vec![hop(dave, usd), hop(steve, usd)],
            100,
            100,
            chain_seconds(&chain) + 60,
        );
        Wrapper::push_from(&chain, alice)
            .pay_split(
                vec![leg_gary, leg_dave],
                Quantity::new(200),
                Quantity::new(200),
                Some(InvoiceId::Id(inv_id)),
            )
            .match_error("invoice settlement account mismatch")?;

        // Multi-hop arriving via gary succeeds.
        let ok = Wrapper::push_from(&chain, alice).pay_inv(
            seal_inv(&chain, alice, vec![hop(gary, usd), hop(steve, usd)], inv_id),
            Quantity::new(200),
            InvoiceId::Id(inv_id),
        );
        ok.get()?;
        assert_eq!(collect_inv_paid_calls(&ok.trace).len(), 1);

        // 1-hop direct payment BY gary himself satisfies `settle_via == gary`.
        let inv2 = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(gary),
                usd,
                Quantity::new(50),
                "direct from gary".into(),
                None,
                None,
                Some(gary),
                None,
            )
            .get()?;
        Wrapper::push_from(&chain, gary)
            .pay_inv(
                seal_inv(&chain, gary, vec![hop(steve, usd)], inv2),
                Quantity::new(50),
                InvoiceId::Id(inv2),
            )
            .get()?;
        assert!(PayRequest::get(inv2).is_none());

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_invoice_ref_id_atomic_same_tx_and_lifecycle(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        Wrapper::push_from(&chain, gary)
            .set_forward(None, usd, Quantity::new(0), 0, None, true)
            .get()?;
        chain.deploy_service(steve, ACCEPTING_CALLBACK_WASM)?;

        // Quote route BEFORE the invoice even exists, then create and pay by ref_id in ONE tx.
        let route = seal_with(
            &chain,
            alice,
            vec![hop(gary, usd), hop(steve, usd)],
            250,
            250,
            chain_seconds(&chain) + 60,
        );
        let ref_id = 987_654_321_u64;
        let mut tx = Transaction::default();
        tx.actions.push(Wrapper::pack_from(steve).st_req(
            RequestKind::Invoice(()),
            Some(alice),
            usd,
            Quantity::new(250),
            "atomic".into(),
            None,
            Some(true),
            Some(gary),
            Some(ref_id),
        ));
        tx.actions.push(Wrapper::pack_from(alice).pay_inv(
            route,
            Quantity::new(300),
            InvoiceId::Ref(InvoiceRef {
                poster: steve,
                ref_id,
            }),
        ));
        chain.fill_tapos(&mut tx, 2);
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            ..Default::default()
        });
        chain.start_block();
        ChainEmptyResult {
            trace: trace.clone(),
        }
        .get()?;
        let calls = collect_inv_paid_calls(&trace);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, steve);
        assert_eq!(calls[0].1.payer, alice);
        assert_eq!(calls[0].1.ref_id, Some(ref_id));
        assert_eq!(calls[0].1.total_paid, Quantity::new(250));
        assert_eq!(calls[0].1.total_invoiced, Quantity::new(250));
        assert!(PayRequest::get_by_ref(steve, ref_id).is_none());

        // After fulfillment, the same ref_id can be opened again; duplicate while open fails.
        let open_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(100),
                "reused".into(),
                None,
                None,
                None,
                Some(ref_id),
            )
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(50),
                "dup".into(),
                None,
                None,
                None,
                Some(ref_id),
            )
            .match_error("request ref_id already open")?;

        // GraphQL requestByRef returns the open invoice with notify/settleVia/refId.
        let query = format!(
            r#"{{ requestByRef(poster: "steve", refId: "{ref_id}") {{ id notify settleVia refId }} }}"#
        );
        let reply = tally_gql_as(&chain, alice, &query)?;
        assert_eq!(reply["data"]["requestByRef"]["id"], open_id);
        assert_eq!(reply["data"]["requestByRef"]["notify"], false);
        assert!(reply["data"]["requestByRef"]["settleVia"].is_null());
        assert_eq!(reply["data"]["requestByRef"]["refId"], ref_id.to_string());

        // Cancelling frees ref_id.
        Wrapper::push_from(&chain, steve).rm_req(open_id).get()?;
        assert!(PayRequest::get_by_ref(steve, ref_id).is_none());

        // Expired invoice automatically releases ref_id when a new invoice reuses it.
        let exp_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(75),
                "short-lived".into(),
                Some(TimePointSec::from_ticks(1)),
                None,
                None,
                Some(ref_id),
            )
            .get()?;
        assert_eq!(PayRequest::get_by_ref_assert(steve, ref_id).id, exp_id);
        let expired = tally_gql_as(&chain, alice, &query)?;
        assert_eq!(
            expired.pointer("/data/requestByRef"),
            Some(&serde_json::Value::Null)
        );
        let replaced_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(75),
                "replacement".into(),
                None,
                None,
                None,
                Some(ref_id),
            )
            .get()?;
        assert!(PayRequest::get(exp_id).is_none());
        assert_eq!(PayRequest::get_by_ref_assert(steve, ref_id).id, replaced_id);
        let replacement = tally_gql_as(&chain, alice, &query)?;
        assert_eq!(replacement["data"]["requestByRef"]["id"], replaced_id);
        Wrapper::push_from(&chain, steve)
            .rm_req(replaced_id)
            .get()?;

        // pay_split resolves and fulfills by `(poster, ref_id)` and triggers notify.
        let dave = account!("dave");
        chain.new_account(dave).unwrap();
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(alice, usd, Quantity::new(500), false)
            .get()?;
        Wrapper::push_from(&chain, gary)
            .st_crd_lne(dave, usd, Quantity::new(500), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .set_forward(Some(gary), usd, Quantity::new(0), 0, None, true)
            .get()?;
        let split_ref = 42_u64;
        let split_id = Wrapper::push_from(&chain, steve)
            .st_req(
                RequestKind::Invoice(()),
                Some(alice),
                usd,
                Quantity::new(200),
                "split via gary".into(),
                None,
                Some(true),
                Some(gary),
                Some(split_ref),
            )
            .get()?;
        let leg1 = seal_with(
            &chain,
            alice,
            vec![hop(gary, usd), hop(steve, usd)],
            120,
            120,
            chain_seconds(&chain) + 60,
        );
        let leg2 = seal_with(
            &chain,
            alice,
            vec![hop(dave, usd), hop(gary, usd), hop(steve, usd)],
            80,
            80,
            chain_seconds(&chain) + 60,
        );
        let split_res = Wrapper::push_from(&chain, alice).pay_split(
            vec![leg1, leg2],
            Quantity::new(200),
            Quantity::new(200),
            Some(InvoiceId::Ref(InvoiceRef {
                poster: steve,
                ref_id: split_ref,
            })),
        );
        split_res.get()?;
        let split_calls = collect_inv_paid_calls(&split_res.trace);
        assert_eq!(split_calls.len(), 1);
        assert_eq!(split_calls[0].1.request_id, split_id);
        assert_eq!(split_calls[0].1.payer, alice);
        assert_eq!(split_calls[0].1.ref_id, Some(split_ref));
        assert_eq!(split_calls[0].1.total_paid, Quantity::new(200));
        assert_eq!(split_calls[0].1.total_invoiced, Quantity::new(200));

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_quote_path_and_payment_endpoint_filters(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, gary, steve, usd) = quoted_net(&chain);
        ensure_route_key(&chain);
        let dave = account!("dave");
        let bob = account!("bob");
        chain.new_account(dave).unwrap();
        chain.new_account(bob).unwrap();

        // Two disjoint paths: alice -> gary -> steve (fee 5) and alice -> dave -> steve (fee 0).
        Wrapper::push_from(&chain, gary)
            .set_forward(Some(steve), usd, Quantity::new(5), 0, None, true)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .st_crd_lne(alice, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, steve)
            .st_crd_lne(dave, usd, Quantity::new(1_000), false)
            .get()?;
        Wrapper::push_from(&chain, dave)
            .set_forward(Some(steve), usd, Quantity::new(0), 0, None, true)
            .get()?;

        // Unfiltered picks the cheaper route via dave (0 fee -> send 100 for 100 out).
        let q_free = format!(
            r#"{{ quotePath(from: "alice", to: "steve", amount: "0.01", fromAsset: {usd}, toAsset: {usd}, exactOut: true) {{ route amountIn amountOut }} }}"#
        );
        let r_free = tally_gql_as(&chain, alice, &q_free)?;
        assert_eq!(r_free["data"]["quotePath"]["amountIn"], "100");

        // Pinning lastHop: "gary" forces the 5-unit fee path via gary (send 105 for 100 out).
        let q_gary = format!(
            r#"{{ quotePath(from: "alice", to: "steve", amount: "0.01", fromAsset: {usd}, toAsset: {usd}, exactOut: true, lastHop: "gary") {{ route amountIn amountOut }} }}"#
        );
        let r_gary = tally_gql_as(&chain, alice, &q_gary)?;
        assert_eq!(r_gary["data"]["quotePath"]["amountIn"], "105");
        assert_eq!(r_gary["data"]["quotePath"]["amountOut"], "100");

        // Pinning firstHop: "gary" in quotePayment also selects gary (send 105 for 100 out).
        let qp_gary = format!(
            r#"{{ quotePayment(to: "steve", amount: "100", fromAsset: {usd}, toAsset: {usd}, exactOut: true, firstHop: "gary", lastHop: "gary") {{ amountIn amountOut legs {{ route }} }} }}"#
        );
        let rp_gary = tally_gql_as(&chain, alice, &qp_gary)?;
        assert_eq!(rp_gary["data"]["quotePayment"]["amountIn"], "105");
        assert_eq!(rp_gary["data"]["quotePayment"]["amountOut"], "100");

        // Pinning an unconnected hop returns no path.
        let q_none = format!(
            r#"{{ quotePath(from: "alice", to: "steve", amount: "0.01", fromAsset: {usd}, toAsset: {usd}, exactOut: true, lastHop: "bob") {{ route }} }}"#
        );
        let r_none = tally_gql_as(&chain, alice, &q_none)?;
        assert!(gql_error(&r_none).contains("no path"), "{r_none}");

        Ok(())
    }

    #[psibase::test_case(packages("Tally"))]
    fn test_request_notify_and_settle_via_validation(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init().get()?;
        let alice = account!("alice");
        let bob = account!("bob");
        let ghost = account!("nobody");
        chain.new_account(alice).unwrap();
        chain.new_account(bob).unwrap();
        let usd = Asset::get_by_symbol_assert(account!("usd")).id;

        Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::PleaseBook(()),
                Some(bob),
                usd,
                Quantity::new(10),
                "".into(),
                None,
                Some(true),
                None,
                None,
            )
            .match_error("notify is only supported on invoices")?;

        Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::PleaseBook(()),
                Some(bob),
                usd,
                Quantity::new(10),
                "".into(),
                None,
                None,
                Some(bob),
                None,
            )
            .match_error("settle_via is only supported on invoices")?;

        Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::Invoice(()),
                Some(bob),
                usd,
                Quantity::new(10),
                "".into(),
                None,
                None,
                Some(alice),
                None,
            )
            .match_error("invoice settle_via cannot be the poster")?;

        assert!(Wrapper::push_from(&chain, alice)
            .st_req(
                RequestKind::Invoice(()),
                Some(bob),
                usd,
                Quantity::new(10),
                "".into(),
                None,
                None,
                Some(ghost),
                None,
            )
            .get()
            .is_err());

        Ok(())
    }
}
