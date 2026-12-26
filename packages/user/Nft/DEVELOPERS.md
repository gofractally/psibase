# Integrating the NFT protocol · @nft

The [client plugin](client-plugin/api/src/lib.rs) exposes imperative calls. It has no LiveQuery subscription interface. The [query service](query-service/src/lib.rs) at `nft+1` supplies PQL data such as `nftDetails` and `nftStatus`. Prepare those queries against the service schema. A missing detail may mean an unused ID or a burned NFT. Use status to distinguish them. Re-read after confirmation or invalidation. Account-scoped lists require appropriate authorization.

## Transfer an existing NFT

1. The owner offers the NFT to another account. The plugin’s `offer` appends a `credit` action.
2. The recipient accepts the offer. The plugin’s `accept` appends a `debit` action.
3. Until acceptance, the issuing app may request withdrawal through `withdraw`, which appends `uncredit`. Check the latest state before showing available actions.

A plugin acting for its own page can add an authorized action to an open transaction. This example assumes a signed-in recipient, an open transaction `tx`, an NFT ID and a memo.

```rust
use nft_client_api as nft;
use psibase_client_plugin::Remote;

let assets = nft::api::Proxy(Remote::new(nft::SERVICE));
if let Err(error) = assets.accept(tx.handle(), id, memo).await {
    tx.drop().await?;
    return Err(error);
}
// The caller submits the transaction after adding any remaining actions.
```

For a purchase, `prepare_accept(id, memo)` can obtain the NFT decision before Wallet reviews a payment. It leaves the approval available for `accept`. Keep the ID and memo identical across retries. A successful append alone says nothing about the final transaction outcome.

## Who decides

[The NFT plugin](client-plugin/src/lib.rs) checks the broker’s sender, originating app and signed-in account. Only the NFT view may call `offers`, inspect a pending `request` or `answer_request`. Forward `needs-user` so the host can present the [approval page](approval/approve.html). A decline ends the attempt.

For requests using that page, one pending record per account binds the requesting app, operation, NFT ID, recipient and memo. A different request replaces it. The record expires five minutes after creation. Approval is consumed before the authorized action is appended, even if submission later fails. A non-issuer offer uses a separate host question and the regular transaction path. Only the issuer’s app may request a withdrawal through this plugin.

## Package and listing

The [package](Cargo.toml) provides protocol services. Its [site manifest](service/Cargo.toml) installs the plugin and approval page in Files. This package has no standalone collection browser or App Store listing. An app using NFTs should provide its own asset view and describe the dependency in its listing.
