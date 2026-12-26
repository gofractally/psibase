//! The view's live queries, prepared when the view is built against the
//! schema the exchange's plugin publishes (`ex_client_api::live`). At run
//! time each is constant bytes and its variables; its answers are read
//! with the types made here. A query that no longer fits the schema does
//! not build. The page's are the same selections (ui/src/queries).

psio_pql_macros::pql_query! {
    pub mod list,
    schema = "../client-plugin/api/schema.bin",
    query = "{ markets { id base { id name precision } quote { id name precision } baseName quoteName feePpm shareToken pool { base quote } last { m x text } prevClose { m x } day { base quote } } }",
}

psio_pql_macros::pql_query! {
    pub mod market,
    schema = "../client-plugin/api/schema.bin",
    query = "query($id: Int!) { market(id: $id) { id base { id name precision } quote { id name precision } baseName quoteName feePpm shareToken pool { base quote feeBase feeQuote shares } bestBid { m x } bestAsk { m x } last { m x text } prevClose { m x } day { high { text } low { text } base quote } } book(market: $id) { side price { m x } remaining } trades(market: $id, last: 12) { seq side base px { text } time cover } }",
}

psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ orders { id market side kind price { m x } remaining claimable open expires auto } stops { id market side trigger { quote base } amount state here watching tx collected unread unknown } autoPermission balances { token { id name precision } wallet spot inOrders claimable } }",
}

psio_pql_macros::pql_query! {
    pub mod history,
    schema = "../client-plugin/api/schema.bin",
    query = "{ history(last: 20) { seq time what market side order token amount incoming base quote avg { quote base } borrowed repaid interest loanToken to fee feeToken } historyState { behind failed } }",
}

psio_pql_macros::pql_query! {
    pub mod position,
    schema = "../client-plugin/api/schema.bin",
    query = "query($market: Int!) { positions(market: $market) { market held { base quote } owes { token amount interestDay level holds at { base quote } inADay { base quote } near profit { amount loss ppm } } } marginMarket(market: $market) { openMarginPpm } }",
}

psio_pql_macros::pql_query! {
    pub mod price,
    schema = "../client-plugin/api/schema.bin",
    query = "query($market: Int!, $side: String!, $text: String!) { parsePrice(market: $market, side: $side, text: $text) { limit { quote base } restsAt { m x } shown } }",
}

psio_pql_macros::pql_query! {
    pub mod quote,
    schema = "../client-plugin/api/schema.bin",
    query = "query($market: Int!, $side: String!, $amount: UInt64!, $limitQuote: UInt64!, $limitBase: UInt64!, $kind: String, $atLeast: UInt64) { quote(market: $market, side: $side, amount: $amount, limitQuote: $limitQuote, limitBase: $limitBase, kind: $kind, atLeast: $atLeast) { base quote fee restsAt { m x } rests returned minimum leastTake refused } }",
}

psio_pql_macros::pql_query! {
    pub mod entry,
    schema = "../client-plugin/api/schema.bin",
    query = "query($market: Int!, $base: UInt64!, $quote: UInt64!) { poolEntry(market: $market, base: $base, quote: $quote) { shares paidIn { base quote } returned { base quote } fee refused } }",
}
