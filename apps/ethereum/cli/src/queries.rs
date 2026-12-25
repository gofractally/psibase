//! The view's live queries, prepared when the view is built against the
//! schema the bridge's plugin publishes (`ethereum_client_api::live`,
//! ../client-plugin/api/schema.bin). At run time each is constant bytes
//! (with, for a batch, its number); its answers are read with the types
//! made here. A query that no longer fits the schema does not build.

// What everybody sees: the bridge's terms and ETH's totals, every coin of
// the bridge (what it is called here, its contract, its places, what is in
// the vault of it and what is locked; `said` is what its contract calls
// itself, a stranger's word), and the batches with what each pays coin by
// coin.
psio_pql_macros::pql_query! {
    pub mod public,
    schema = "../client-plugin/api/schema.bin",
    query = "{ bridge { token chainId vault paused feeBps publisherBps nextFeeBps nextPublisherBps nextFeeAt withdrawalFee batchSize signers { index provider address } reserve locked batch } coins { token name label contract places reserve locked said } batches { nonce status gathered ready count sums { coin { token label places } count total } block } }",
}

// The signed-in account's own: who it is, what the bridge holds for it of
// each coin, its deposits and its withdrawals, each with its coin, and
// what the vault keeps for the addresses its paid withdrawals went to.
psio_pql_macros::pql_query! {
    pub mod mine,
    schema = "../client-plugin/api/schema.bin",
    query = "{ user mine { held { coin { token label places } amount } deposits { id coin { token label places } amount credited fee bounty publisher block } withdrawals { id coin { token label places } address amount fee created status batch canCancel pending } kept { coin { token label places } address amount } } }",
}

// One batch: what it pays, each payment with its coin, and how it is
// signed. Open while that batch is in front.
psio_pql_macros::pql_query! {
    pub mod batch,
    schema = "../client-plugin/api/schema.bin",
    query = "query($nonce: UInt64!) { batch(nonce: $nonce) { nonce payments { coin { token label places } address amount } digest published call } }",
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

// The deposits the account brings over itself (kept on this device), each
// with how far it has come and the plugin's words of it; and the account's
// own Ethereum node and beacon node, which a proof of one is asked of.
psio_pql_macros::pql_query! {
    pub mod moves,
    schema = "../client-plugin/api/schema.bin",
    query = "{ moves { kept deposits { hash token units account state block steps transactions said bringing } reading said } servers { own } beacons { own } }",
}
