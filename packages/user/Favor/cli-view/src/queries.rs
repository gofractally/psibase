//! The view's live queries, prepared when the view is built against the
//! schema Favor's plugin publishes (`favor_client_api::live`). At run time
//! each is constant bytes (the history's with how many entries it asks
//! for), and its answers are read with the types made here. A query that
//! no longer fits the schema does not build.

// The people the account has a tie with, its settings, and why the
// answers do not follow the chain where they do not: open for as long as
// the view is.
psio_pql_macros::pql_query! {
    pub mod people,
    schema = "../client-plugin/api/schema.bin",
    query = "{ ties { rows { peer unit shownToYou shownByYou youExtend theyExtend canFlowToYou canFlowToThem yourFeePpm theirFeePpm yourForwarding theirForwarding pending } more } settings { requestOnly routingReady pending } notFollowed { kind text } }",
}

// What was recorded, the newest `$first`: open while the history is shown.
psio_pql_macros::pql_query! {
    pub mod history,
    schema = "../client-plugin/api/schema.bin",
    query = "query($first: Int!) { history(first: $first) { rows { id kind unit peer amount from to received sent earned memo time pending } more } }",
}

// The requests the account made: open while they are shown.
psio_pql_macros::pql_query! {
    pub mod requests,
    schema = "../client-plugin/api/schema.bin",
    query = "{ requests { rows { name unit amount expiresAt from secret pending } more chainTime } }",
}
