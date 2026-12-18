//! The view's live queries, prepared when the view is built against the
//! schema the Contacts plugin publishes (`contacts_client_api::live`). At
//! run time each is constant bytes with its parameters' values; its answers
//! are read with the types made here. A query that no longer fits the
//! schema does not build.

psio_pql_macros::pql_query! {
    pub mod list,
    schema = "../client-plugin/api/schema.bin",
    query = "query($skip: Int!, $first: Int!, $prefix: String) { status { contacts profilesOn profilesRefused waiting } contacts(skip: $skip, first: $first, prefix: $prefix) { rows { account nickname note displayName } total } }",
}

psio_pql_macros::pql_query! {
    pub mod requests,
    schema = "../client-plugin/api/schema.bin",
    query = "{ requests { id app origin what text askedAt } }",
}

psio_pql_macros::pql_query! {
    pub mod permissions,
    schema = "../client-plugin/api/schema.bin",
    query = "{ permissions { app what since } }",
}
