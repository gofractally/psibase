//! The query service's GraphQL over a chain: what it answers about funds,
//! claims and tokens, to whom, and that it asks the token ledger only
//! through declared actions.
use super::*;

fn ask(chain: &Chain, token: Option<&str>, query: &str) -> Value {
    chain
        .graphql_auth(crate::SERVICE, query, token.unwrap_or(""))
        .expect("a GraphQL reply")
}

fn refused(reply: &Value) -> bool {
    reply["errors"].as_array().is_some_and(|e| !e.is_empty())
}

#[psibase::test_case(packages("Exchange"))]
fn graphql_funds_are_the_trading_balance_and_only_their_owners(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    let token = chain.login(alice, crate::SERVICE)?;
    let funds = format!(
        "{{funds(user:\"alice\",tokenIds:[{},{},{}]){{token held}}}}",
        f.quote, f.base, f.base
    );
    let reply = ask(&chain, Some(&token), &funds);
    assert!(!refused(&reply), "{reply}");
    // Each token once, by number, with what the ledger holds for her.
    let rows = reply["data"]["funds"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let id = row["token"].as_u64().unwrap() as u32;
        assert_eq!(row["held"], held(&chain, alice, id).to_string());
    }
    // It follows an action of the exchange and her own withdrawal.
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 90, 90_000)
        .get()?;
    withdraw(&chain, alice, f.quote, 10_000)?;
    let reply = ask(
        &chain,
        Some(&token),
        &format!("{{funds(user:\"alice\",tokenIds:[{}]){{held}}}}", f.quote),
    );
    assert_eq!(
        reply["data"]["funds"][0]["held"],
        (1_000_000_000_u64 - 100_000).to_string()
    );
    // A token she never held: nothing, not an error; no token at all: a
    // call each, so at most 16.
    let reply = ask(
        &chain,
        Some(&token),
        "{funds(user:\"alice\",tokenIds:[]){held}}",
    );
    assert_eq!(reply["data"]["funds"], json!([]));
    let many: Vec<String> = (1..=17).map(|n| n.to_string()).collect();
    assert!(refused(&ask(
        &chain,
        Some(&token),
        &format!(
            "{{funds(user:\"alice\",tokenIds:[{}]){{held}}}}",
            many.join(",")
        )
    )));
    // Nobody else's: not another account's, not with no session, not on
    // another host that serves the same query service.
    let other = funds.replace("alice", "bob");
    assert!(refused(&ask(&chain, Some(&token), &other)));
    assert!(refused(&ask(&chain, None, &funds)));
    let alias = account!("fundalias");
    chain.new_account(alias)?;
    psibase::services::http_server::Wrapper::push_from(&chain, alias)
        .registerServer(exchange_pkg::r_exchange::SERVICE)
        .get()?;
    let elsewhere: Value = chain.graphql_auth(alias, &funds, &token)?;
    assert!(refused(&elsewhere), "{elsewhere}");
    let _ = bob;

    // A token's details are the ledger's; whether the exchange takes it.
    let reply = ask(
        &chain,
        None,
        &format!("{{token(id:{}){{id precision symbol}} offered:tokenOffered(id:{}) none:token(id:9999){{id}} no:tokenOffered(id:9999)}}", f.base, f.base),
    );
    assert_eq!(
        reply["data"]["token"],
        json!({"id":f.base,"precision":4,"symbol":""})
    );
    assert_eq!(reply["data"]["offered"], true);
    assert!(reply["data"]["none"].is_null());
    assert_eq!(reply["data"]["no"], false);

    // A market by its number says whether the ledger holds what the book's
    // accounts say; a list's rows do not ask.
    let reply = ask(
        &chain,
        None,
        &format!("{{market(id:{}){{baseFunded quoteFunded baseToken{{precision}}}} markets(first:1){{edges{{node{{id baseFunded}}}}}}}}", f.market),
    );
    assert_eq!(reply["data"]["market"]["baseFunded"], true);
    assert_eq!(reply["data"]["market"]["quoteFunded"], true);
    assert!(reply["data"]["markets"]["edges"][0]["node"]["baseFunded"].is_null());
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn graphql_market_says_when_the_ledger_is_short_of_a_books_funds(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    recall(&chain, f.quote, book_of(f.market), 1)?;
    let reply = ask(
        &chain,
        None,
        &format!("{{market(id:{}){{baseFunded quoteFunded}}}}", f.market),
    );
    assert_eq!(
        reply["data"]["market"],
        json!({"baseFunded":true,"quoteFunded":false})
    );
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn graphql_claims_page_through_orders_loans_and_stops_with_what_each_would_pay(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    Wrapper::push_from(&chain, account!("lender"))
        .lend(f.market, false, 100_000_000)
        .get()?;
    let a = Wrapper::push_from(&chain, alice);
    a.limit(f.market, true, 90, 900_000).get()?;
    a.limit(f.market, false, 120, 1_000).get()?;
    a.borrow(f.market, true, 80, 100).get()?;
    let stop = a.stop(f.market, true, 95, 10_000).get()?;
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 900_000)
        .get()?;
    let token = chain.login(alice, crate::SERVICE)?;
    let page = |first: u32, after: Option<&str>| -> Value {
        let after = after.map(|c| format!(",after:\"{c}\"")).unwrap_or_default();
        ask(
            &chain,
            Some(&token),
            &format!("{{claims(user:\"alice\",first:{first}{after}){{pageInfo{{hasNextPage endCursor}} edges{{cursor node{{action market side price generation base baseAmount quote quoteAmount}}}}}}}}"),
        )
    };
    // Nothing has happened to any of them: four rows, each paying nothing.
    let all = page(10, None);
    assert!(!refused(&all), "{all}");
    let edges = all["data"]["claims"]["edges"].as_array().unwrap();
    assert_eq!(
        edges
            .iter()
            .map(|e| e["node"]["action"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["settle", "settle", "claim", "claimstop"]
    );
    assert!(edges
        .iter()
        .all(|e| e["node"]["baseAmount"] == "0" && e["node"]["quoteAmount"] == "0"));
    assert_eq!(all["data"]["claims"]["pageInfo"]["hasNextPage"], false);
    // A sale fills the bid, triggers the stop and liquidates the cohort.
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 500_000, 0, 256)
        .get()?;
    // A row at a time, to the end: the cursor is the row's place.
    let mut after: Option<String> = None;
    let mut rows = vec![];
    loop {
        let reply = page(1, after.as_deref());
        assert!(!refused(&reply), "{reply}");
        let edges = reply["data"]["claims"]["edges"].as_array().unwrap();
        assert!(edges.len() <= 1);
        rows.extend(edges.iter().map(|e| e["node"].clone()));
        if reply["data"]["claims"]["pageInfo"]["hasNextPage"] != true {
            break;
        }
        after = Some(
            reply["data"]["claims"]["pageInfo"]["endCursor"]
                .as_str()
                .unwrap()
                .to_string(),
        );
        assert!(rows.len() < 10);
    }
    assert_eq!(rows.len(), 4);
    let amount = |row: &Value, field: &str| row[field].as_str().unwrap().parse::<u64>().unwrap();
    // The figures an owner folds the events into: an order's shares and
    // debt with its level's offer, shares and index give, by the shared
    // arithmetic, what the service itself says of the order.
    let own = ask(
        &chain,
        Some(&token),
        "{orders(user:\"alice\",first:10){edges{node{bid shares debt levelOutgoing levelShares levelIndex remaining proceeds}}}}",
    );
    let own = own["data"]["orders"]["edges"].as_array().unwrap().clone();
    assert_eq!(own.len(), 2);
    for edge in &own {
        let figure = |field: &str| {
            edge["node"][field]
                .as_str()
                .unwrap()
                .parse::<u128>()
                .unwrap()
        };
        assert_eq!(
            exchange_core::claims::proceeds(
                figure("shares") as u64,
                figure("levelIndex"),
                figure("debt")
            )
            .map(u128::from),
            Some(figure("proceeds"))
        );
        assert_eq!(
            exchange_core::claims::remaining(
                figure("shares") as u64,
                figure("levelOutgoing") as u64,
                figure("levelShares") as u64
            ) as u128,
            figure("remaining")
        );
    }
    assert!(own
        .iter()
        .any(|e| e["node"]["bid"] == true && e["node"]["proceeds"] != "0"));
    // What each says is what its action then pays, in the token it names.
    let bid = rows
        .iter()
        .find(|r| r["action"] == "settle" && r["side"] == true)
        .unwrap();
    assert!(amount(bid, "baseAmount") > 0 && amount(bid, "quoteAmount") == 0);
    assert_eq!(
        a.settle(f.market, true, 90).get()?,
        amount(bid, "baseAmount")
    );
    let ask_row = rows
        .iter()
        .find(|r| r["action"] == "settle" && r["side"] == false)
        .unwrap();
    assert_eq!(
        (
            amount(ask_row, "baseAmount"),
            amount(ask_row, "quoteAmount")
        ),
        (0, 0)
    );
    let loan = rows.iter().find(|r| r["action"] == "claim").unwrap();
    assert_eq!(loan["price"], "80");
    assert_eq!(
        a.claim(f.market, true, 80).get()?,
        amount(loan, "quoteAmount")
    );
    let stopped = rows.iter().find(|r| r["action"] == "claimstop").unwrap();
    assert_eq!(stopped["generation"], stop.to_string());
    assert_eq!(
        a.claimstop(stop).get()?,
        (
            amount(stopped, "baseAmount"),
            amount(stopped, "quoteAmount")
        )
    );
    // Claimed: the loan's and the stop's rows are gone; the orders stay.
    let left = page(10, None);
    assert_eq!(left["data"]["claims"]["edges"].as_array().unwrap().len(), 2);
    // Read from its start only; a cursor of another list is refused; and
    // nobody's but the account's own.
    for query in [
        "{claims(user:\"alice\",last:1){edges{cursor}}}",
        "{claims(user:\"alice\",first:1,before:\"s:1\"){edges{cursor}}}",
        "{claims(user:\"alice\",first:1,after:\"7\"){edges{cursor}}}",
        "{claims(user:\"bob\",first:1){edges{cursor}}}",
    ] {
        assert!(refused(&ask(&chain, Some(&token), query)), "{query}");
    }
    assert!(refused(&ask(
        &chain,
        None,
        "{claims(user:\"alice\",first:1){edges{cursor}}}"
    )));
    audit(&chain);
    Ok(())
}
