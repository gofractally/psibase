//! The view's live queries, prepared when the view is built against the
//! schema Mail's plugin publishes (`mail_client_api::live`). At run time
//! each is constant bytes with its parameters' values; its answers are
//! read with the types made here. A query that no longer fits the schema
//! does not build. (The texts select what the page's queries select,
//! `ui/src/queries/`: the bytes the plugin's tests keep for the page are
//! read by this view's tests too.)

psio_pql_macros::pql_query! {
    pub mod inbox,
    schema = "../client-plugin/api/schema.bin",
    query = "query { inbox { letters { id from to subject firstLine timeMs inReplyTo unread pending } unopened readMs } }",
}

psio_pql_macros::pql_query! {
    pub mod letter,
    schema = "../client-plugin/api/schema.bin",
    query = "query($id: String!) { letter(id: $id) { row { id from to subject firstLine timeMs inReplyTo unread pending } body } }",
}
