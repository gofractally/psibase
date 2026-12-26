# Integrating Wallet · @tokens

Use the [client API](client-plugin/api/src/lib.rs) from your own plugin. The [dispatch table](client-plugin/src/callers.rs) checks the broker’s sender and origin for each method. The [live resolvers](client-plugin/src/live.rs) check each selected field separately. These checks take precedence over older interface comments about caller access.

## Add one payment to an app transaction

The calling app opens a transaction. Ask Wallet to add its transfer, then append the app action, then submit once. The service must validate that the actual transfer satisfies the order, including token, payer, recipient, amount and settlement conditions. Bind a payment to one order and reject duplicate use.

This fragment assumes a validated token ID, integer units and destination `to` of type `tokens_client_api::Address`. An empty source address selects the user’s own balance.

```rust
use psibase_client_plugin::{host, kind, Error, Remote};
use tokens_client_api as tokens;

let wallet = tokens::api::Proxy(Remote::new(tokens::SERVICE));
let amount = wallet.to_decimal(token, units).await?;
let tx = host::open_transaction().await?;
let decision = wallet.request_payment(
    tx.handle(), token, amount, tokens::Address::default(), to,
    memo, None, "/".to_string(),
).await;
match decision {
    Ok(true) => {} // Wallet added the transfer. Continue assembling the order.
    Ok(false) => {
        tx.drop().await?;
        return Err(Error::of(kind::DECLINED, "Payment declined"));
    }
    Err(error) => {
        tx.drop().await?;
        return Err(error);
    }
}
```

Propagate `needs-user` unchanged. Wallet displays the request and Home can resume the operation after a decision. Rebuild the same order on retry. A decline ends this attempt. `None` requests no new standing permission. An existing grant covering the app, token and destination may already permit the payment. Handle errors during assembly by dropping the transaction. See the [complete PSI caller](../Psi/client-plugin/src/lib.rs) and [request protocol](APP-REQUESTS.md).

## Read only what the page uses

A plugin may look up public token metadata with `token` or `find_token`. For a user balance, request the [read grant](APP-READ-GRANT.md) from the app’s own page with `request_read()`. Handle `granted`, `refused` and a pending `needs-user`. A read grant conveys no payment authority.

Prepare this selection against the [binary schema](client-plugin/api/schema.bin) and [field descriptions](client-plugin/api/schema.graphql). The numbers are example token IDs.

```graphql
query {
  userBalances(tokens: [1, 2]) { units text waiting }
}
```

Send its prepared bytes to `live` and decode each answer with the matching generated reader. Up to 100 token IDs are allowed. A missing token has a null entry. Check field errors for `not-granted`. Pending amounts in `waiting` are separate from spendable `units`. Cancel subscriptions and discard account-specific results at logout or account change. The plugin’s `heldBy` field covers rows held by the calling app for the user. Wallet’s own `balances` method and `pql` endpoint on the plugin are restricted to its view.

## Two frequently misunderstood ledger actions

- `setState(token_id, state)` changes the caller’s policy for future third-party arrivals after accepting the token. Wire values are 0 **Ask**, 1 **Accept**, 2 **Reject**. A transfer can explicitly request a wait. Existing pending transfers remain unchanged. The [service](service/src/lib.rs) converts the byte to `State` and rejects other values.
- `setHalves(token_id, a, b)` is issuer-supplied display metadata, often for a pool share. Two distinct token IDs label the pair. Passing two zeros clears it. The association gives no guarantee of reserves, redemption rights or pricing.

## Package and listing

[Tokens](Cargo.toml) ships the [Wallet listing](listing/appstore/listing.md) under `/site/listing` in Files. The [App Store scripts](../AppStore/service/Cargo.toml) register it because the Store depends on Tokens. Keep both scripts and [profile.json](listing/profile.json) aligned when editing listing metadata.
