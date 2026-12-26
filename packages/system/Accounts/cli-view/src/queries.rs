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

// The same two about an account's pages: the requests to publish them or to
// take them down, and the apps always trusted to publish them.
psio_pql_macros::pql_query! {
    pub mod page_requests,
    schema = "../client-plugin/api/schema.bin",
    query = "{ pageRequests { id app account question note always folderId askedAt } }",
}

psio_pql_macros::pql_query! {
    pub mod trusted_pages,
    schema = "../client-plugin/api/schema.bin",
    query = "{ trustedPages { account app kind since } }",
}
