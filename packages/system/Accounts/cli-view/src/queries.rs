//! The view's live queries, prepared when the view is built against the
//! schema accounts' plugin publishes (`accounts_client_api::live`). At run
//! time each is constant bytes; its answers are read with the types made
//! here. A query that no longer fits the schema does not build.

psio_pql_macros::pql_query! {
    pub mod requests,
    schema = "../client-plugin/api/schema.bin",
    query = "{ requests { id app account codeHash size question always askedAt } }",
}

psio_pql_macros::pql_query! {
    pub mod trusted,
    schema = "../client-plugin/api/schema.bin",
    query = "{ trusted { account app since } }",
}
