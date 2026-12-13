//! Actual-chain regressions and remaining review findings.
//! Keep the escrow audit in every case: execution quality and API completeness
//! can fail even when physical quantity accounting remains balanced.
use super::*;

#[psibase::test_case(packages("Exchange"))]
fn review_reproduction_unrelated_stop_changes_sublot_routing(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let market = Wrapper::push_from(&chain, account!("lp"))
        .create(f.base, f.quote, 10_000, 1_000_000, 100, 100)
        .get()?;
    Wrapper::push_from(&chain, account!("bob"))
        .limit(market, true, 100, 10_000)
        .get()?;
    let armed = chain.fork();
    Wrapper::push_from(&armed, account!("bob"))
        .stop(market, true, 50, 100)
        .get()?;
    let ordinary = Wrapper::push_from(&chain, account!("alice"))
        .trade(market, true, 99, 0, 16)
        .get()?;
    let stop_aware = Wrapper::push_from(&armed, account!("alice"))
        .trade(market, true, 99, 0, 16)
        .get()?;
    assert_eq!((ordinary.0, ordinary.1), (99, 9_802));
    assert_eq!((stop_aware.0, stop_aware.1), (0, 0));
    let books = |c: &Chain| {
        c.open::<_, PoolTable>()
            .get_index_pk()
            .iter()
            .find(|p| p.market == market && p.bid)
            .unwrap()
            .outgoing
    };
    assert_eq!((books(&chain), books(&armed)), (10_000, 10_000));
    audit(&chain);
    audit(&armed);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn review_reproduction_unarmed_zero_output_consumes_input(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let market = Wrapper::push_from(&chain, account!("lp"))
        .create(f.base, f.quote, 2, 2, 1, 1)
        .get()?;
    let before = native_market_balance(&chain, market, f.base);
    let result = Wrapper::push_from(&chain, account!("alice"))
        .trade(market, true, 1, 0, 16)
        .get()?;
    assert_eq!((result.0, result.1), (1, 0));
    assert_eq!(native_market_balance(&chain, market, f.base), before + 1);
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn pagination_native_funded_101st_market_is_accessible(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let lp = account!("lp");
    let mut last = f.market;
    for _ in 0..100 {
        last = Wrapper::push_from(&chain, lp)
            .create(f.base, f.quote, 2, 2, 1, 1)
            .get()?;
    }
    let native_count = chain.open::<_, MarketTable>().get_index_pk().iter().count();
    assert_eq!(native_count, 101);
    assert_eq!(native_market_balance(&chain, last, f.base), 2);
    // The list of markets is a connection: a hundred rows a page, and the
    // 101st on the next.
    let first = asked(
        &chain,
        Some(lp),
        "{markets(first:100){edges{node{id}} pageInfo{hasNextPage endCursor}}}",
    );
    assert!(!was_refused(&first), "{first}");
    let page = &first["data"]["markets"];
    assert_eq!(page["edges"].as_array().unwrap().len(), 100);
    assert_eq!(page["pageInfo"]["hasNextPage"], true);
    let cursor = page["pageInfo"]["endCursor"].as_str().unwrap();
    let rest = asked(&chain, Some(lp), &format!("{{markets(first:100, after:\"{cursor}\"){{edges{{node{{id}}}} pageInfo{{hasNextPage}}}}}}"));
    let rows = rest["data"]["markets"]["edges"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(digits(&rows[0]["node"]["id"]), last.to_string());
    assert_eq!(rest["data"]["markets"]["pageInfo"]["hasNextPage"], false);
    // Asking for more than a page gives no more than a page.
    let greedy = asked(&chain, Some(lp), "{markets(first:101){edges{node{id}}}}");
    assert!(
        was_refused(&greedy) || greedy["data"]["markets"]["edges"].as_array().unwrap().len() <= 100,
        "{greedy}"
    );
    let point = asked(
        &chain,
        Some(lp),
        &format!("{{market(id:{last}){{id baseFunded}}}}"),
    );
    assert_eq!(digits(&point["data"]["market"]["id"]), last.to_string());
    audit(&chain);
    Ok(())
}

/// From origin/exchange-solvent-routing (John Williamson): an issuer's
/// recall of one token of a book touches what would be paid in that token
/// and nothing else. An order whose funds are the other token still cancels.
#[psibase::test_case(packages("Exchange"))]
fn review_reproduction_recalled_quote_still_cancels_base_order(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    Wrapper::push_from(&chain, account!("alice"))
        .limit(f.market, false, 110, 1_000)
        .get()?;
    Wrapper::push_from(&chain, account!("bob"))
        .limit(f.market, true, 90, 9_000)
        .get()?;
    let quote_cash = native_market_balance(&chain, f.market, f.quote);
    let base_cash = native_market_balance(&chain, f.market, f.base);
    recall(&chain, f.quote, book_of(f.market), quote_cash)?;
    let deficits = [(f.market, f.quote, quote_cash)];
    audit_with_deficits(&chain, &deficits);
    let (refund, paid) = Wrapper::push_from(&chain, account!("alice"))
        .cancel(f.market, false, 110)
        .get()?;
    assert_eq!((refund, paid), (1_000, 0));
    assert_eq!(
        native_market_balance(&chain, f.market, f.base),
        base_cash - 1_000
    );
    assert_eq!(native_market_balance(&chain, f.market, f.quote), 0);
    // (It was: Bob's bid, which is quote alone, could not be cancelled and
    // stayed open. By the recourse rule it leaves: all the quote was taken,
    // so nothing is paid and his 9,000 are written down for him, a claim
    // against the issuer.)
    assert_eq!(
        Wrapper::push_from(&chain, account!("bob"))
            .cancel(f.market, true, 90)
            .get()?,
        (9_000, 0)
    );
    assert_eq!(owed(&chain, account!("bob"), f.market, f.quote), (0, 9_000));
    assert_eq!(native_market_balance(&chain, f.market, f.quote), 0);
    let before = state(&chain);
    // Nothing new is committed to a book either of whose tokens is short.
    assert!(Wrapper::push_from(&chain, account!("alice"))
        .limit(f.market, false, 110, 1_000)
        .trace
        .error
        .is_some());
    assert_eq!(state(&chain), before);
    audit_with_deficits(&chain, &deficits);
    Ok(())
}
