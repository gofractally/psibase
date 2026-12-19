//! The view's live queries, prepared when the view is built against the
//! schema psi's plugin publishes (`psi_client_api::live`). At run time
//! each is constant bytes (with the one time the first is asked about);
//! its answers are read with the types made here. A query that no longer
//! fits the schema does not build.

// What everybody sees. `$now` is the view's clock when it asks: the
// plugin says what is open then and what each budget line is due then.
psio_pql_macros::pql_query! {
    pub mod public,
    schema = "../client-plugin/api/schema.bin",
    query = "query($now: UInt64!) { config { token btc precision btcPrecision } totals { reserves owed minted } open(at: $now) { closing closesAt pools { term paid price yearly maturesAt } today { day btc psi price endsAt } } lines { id beneficiary rate due(at: $now) } }",
}

// The signed-in person's own.
psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ me { account bids { closing term paid bonds closesAt maturesAt } moreBids btcBids { day paid psi endsAt } moreBtcBids held { token amount } heldFailed bonds { maturity token name maturesAt amount } moreBonds } }",
}
