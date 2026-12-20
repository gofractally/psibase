//! The view's live queries, prepared when the view is built against the
//! schema psi's plugin publishes (`psi_client_api::live`). At run time
//! each is constant bytes (with the time, and for the two quotes the
//! payment, it is asked about);
//! its answers are read with the types made here. A query that no longer
//! fits the schema does not build.

// What everybody sees. `$now` is the view's clock when it asks: the
// plugin says what is open then, what each budget line is due then, and
// which bonds have matured then and which are still to.
psio_pql_macros::pql_query! {
    pub mod public,
    schema = "../client-plugin/api/schema.bin",
    query = "query($now: UInt64!) { config { token btc period precision btcPrecision } totals { reserves owed minted } open(at: $now) { closing closesAt pools { term paid bonds carried price priceTiny yearly yearlyAtLeast maturesAt } today { day btc psi carried price priceTiny endsAt } } lines { id beneficiary rate due(at: $now) } maturing(at: $now) { matured coming closings { maturesAt bonds } } }",
}

// The signed-in person's own.
psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ me { account bids { closing term paid bonds closesAt maturesAt } moreBids btcBids { day paid psi endsAt } moreBtcBids held { token amount } heldFailed bonds { maturity token name maturesAt amount } moreBonds } }",
}

// What an amount of psi typed for the pool of `$term` would buy as that
// pool stands at the time `$now`. Open while that amount stands typed.
psio_pql_macros::pql_query! {
    pub mod quote,
    schema = "../client-plugin/api/schema.bin",
    query = "query($now: UInt64!, $term: Int!, $amount: UInt64!) { quote(at: $now, term: $term, amount: $amount) { closing room fits price priceTiny yearly yearlyAtLeast bonds } }",
}

// The same of an amount of btc typed for the day's pool.
psio_pql_macros::pql_query! {
    pub mod btc_quote,
    schema = "../client-plugin/api/schema.bin",
    query = "query($now: UInt64!, $amount: UInt64!) { quoteBtc(at: $now, amount: $amount) { day price priceTiny psi } }",
}

// Where every psi is: the three parts of all that was issued or promised.
psio_pql_macros::pql_query! {
    pub mod supply,
    schema = "../client-plugin/api/schema.bin",
    query = "{ supply { liquid bonds retired whole } }",
}
