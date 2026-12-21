//! The view's live queries, prepared when the view is built against the
//! schema the bridge's plugin publishes (`ethereum_client_api::live`,
//! ../client-plugin/api/schema.bin). At run time each is constant bytes
//! (with, for a batch, its number); its answers are read with the types
//! made here. A query that no longer fits the schema does not build.

// What everybody sees: the bridge's terms and totals, and the batches.
psio_pql_macros::pql_query! {
    pub mod public,
    schema = "../client-plugin/api/schema.bin",
    query = "{ bridge { token chainId vault paused feeBps publisherBps withdrawalFee batchSize signers { index provider address } reserve locked batch } batches { nonce status gathered ready count total block } }",
}

// The signed-in account's own: who it is, what the bridge holds for it,
// its deposits and its withdrawals.
psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ user mine { held deposits { id amount credited fee bounty publisher block } withdrawals { id address amount fee created status batch canCancel pending } } }",
}

// One batch: what it pays and how it is signed. Open while that batch is
// in front.
psio_pql_macros::pql_query! {
    pub mod batch,
    schema = "../client-plugin/api/schema.bin",
    query = "query($nonce: UInt64!) { batch(nonce: $nonce) { nonce payments { address amount } digest published call } }",
}

// The account's own Ethereum wallet, as far as a terminal has one: the
// vault's state in the plugin's words. (A terminal has no vault: the one
// line the view shows says so.)
psio_pql_macros::pql_query! {
    pub mod wallet,
    schema = "../client-plugin/api/schema.bin",
    query = "{ wallet { vault vaultSaid } }",
}

// The Ethereum relay, as its own app says it.
psio_pql_macros::pql_query! {
    pub mod relay,
    schema = "../client-plugin/api/schema.bin",
    query = "{ relay { current slot kept capacity paused reason headers { number } } }",
}
