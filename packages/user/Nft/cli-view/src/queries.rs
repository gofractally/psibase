//! The view's live query, prepared when the view is built against the
//! schema the nft plugin publishes (`nft_client_api::live`). At run time
//! it is constant bytes; its answers are read with the types made here. A
//! query that no longer fits the schema does not build.

// The signed-in account's own: what it owns (and whom each is on offer
// to), what is offered to it, and the issuers whose NFTs it accepts at
// once. (What it offered is said by `owned`'s `offeredTo`: `outgoing` is
// not selected.)
psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ mine { account owned { id issuer offeredTo } incoming { id issuer from } autoAccept more } }",
}
