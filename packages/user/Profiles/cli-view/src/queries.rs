//! The view's live queries, prepared when the view is built against the
//! schema the Profiles plugin publishes (`profiles_client_api::live`). At
//! run time each is constant bytes; its answers are read with the types
//! made here. A query that no longer fits the schema does not build.

psio_pql_macros::pql_query! {
    pub mod me,
    schema = "../client-plugin/api/schema.bin",
    query = "{ me { account displayName bio picture provider } }",
}

psio_pql_macros::pql_query! {
    pub mod decisions,
    schema = "../client-plugin/api/schema.bin",
    scalars(UInt64 = u64),
    query = "{ permissions { app since } declined { app since } requests { id app origin account why } }",
}
