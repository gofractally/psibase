# common-api

## Common endpoints

The common-api service endpoints start with the `/common/*` path across all domains. It handles RPC requests and serves files.

| Method | URL                              | Description                                                                                                            |
|--------|----------------------------------|------------------------------------------------------------------------------------------------------------------------|
| `GET`  | `/common/chainid`                | Returns the unique identifier for the chain (Chain ID)                                                                 |
| `GET`  | `/common/tapos/head`             | Returns [TaPoS](#tapos) for the current head block                                                                     |
| `GET`  | `/common/thisservice`            | Returns a JSON string containing the service associated with the domain. On the root domain it is an error (`Invalid host`) |
| `GET`  | `/common/rootdomain`             | Returns a JSON string containing the root domain, e.g. `"psibase.localhost"`                                           |
| `POST` | `/common/pack/Transaction`       | [Packs a transaction](#pack-transaction)                                                                               |
| `POST` | `/common/pack/SignedTransaction` | [Packs a signed transaction](#pack-signed-transaction)                                                                 |
| `GET`  | `/common/<other>`                | [Common files](#common-files)                                                                                          |

### Tapos

`GET /common/tapos/head` returns the TaPoS information for the current head block. To learn more about TaPoS and its purpose, see the the [specification document](../specifications/blockchain/tapos.md).

The endpoint answers with the head block as a signer needs it, all four members of one block:
```json
{
  "refBlockIndex": 7,                       // Identifies block
  "refBlockSuffix": 3141592653,             // Identifies block
  "blockNum": 135,                          // The head block's number
  "time": "2027-01-15T08:00:00Z"            // The head block's time, as its header has it (whole seconds)
}
```

While the chain has no head block it answers `404` with a plain text.

TaPoS must be attached to every transaction submitted to a psibase network. In addition to the `refBlockIndex` and `refBlockSuffix`, a transaction's header has an `expiration` and `flags`, which the signer fills in one of two ways. Either way it counts from the head block's `time`, not from its own clock:

- **Hash mode** (`flags` 0): for software that signs and sends at once. `expiration` is a time, at most 10 seconds after the time of the block that takes the transaction; a signer uses the head's `time` + 8 seconds.
- **Sequenced mode** (`flags` 2): for anything a person confirms. `expiration` carries a sequence number of the account that sends the first action, written as the time that many seconds after 1970: `max(the head's time in seconds, the last sequence signed for the account + 1)`. It must be above the account's last and at most 3600 above the block's time. The transaction is good for 120 blocks after its reference block.

### Pack transaction

`POST /common/pack/Transaction` and `POST /common/pack/SignedTransaction` use [PSSZ](https://github.com/gofractally/psio/blob/main/docs/pssz-spec.md) to convert unsigned and signed transactions to binary. They accept JSON as input and return the binary data.

`Transaction` has these fields:
```json
{
  "tapos": {                // See [tapos](#tapos)
    "refBlockIndex": ...,   // Identifies block
    "refBlockSuffix": ...,  // Identifies block
    "expiration": "...",    // Hash mode: when the transaction expires (UTC), in whole seconds
                            // Example value: "2022-05-31T21:32:23Z"
                            // Sequenced mode: the sequence, written the same way
    "flags": 0              // Required. 0: hash mode; 2: sequenced mode
  },
  "actions": [],            // See Action
  "claims": []              // See Claim
}
```

`SignedTransaction` has these fields:
```json
{
  "transaction": {},    // The Transaction object (above)
  "proofs": []          // See Proof
}
```


`Action` has these fields. To pack the action arguments, see `pack_action` in the [service-provided endpoints](#service-provided-endpoints).
```json
{
  "sender": "...",      // The account name authorizing the action
  "service": "...",     // The service name to receive the action
  "method": "...",      // The method name of the action
  "rawData": "..."      // Hex string containing packed action arguments
}
```

`Claim` has these fields. See [Signing (js)](#signing-js) to fill claims and proofs.
```json
{
  "service": "...",     // The service which verifies the proof meets
                        // the claim, e.g. "verify-k1"
  "rawData": "..."      // Hex string containing the claim data.
                        // e.g. `verify-k1` expects a public key
                        // (the DER bytes of a SubjectPublicKeyInfo).
}
```

Each verifier service handles one kind of key: `verify-k1` verifies secp256k1 signatures, and `verify-r1` (the default) and `verify-br1` verify secp256r1 (P-256) signatures. A claim for an account's key must name the verifier stored with that key in `auth-sig` (`account(name) { active { key verifier } owner { key verifier } }` in its GraphQL API), which is the default for the kind of key unless another was given when the key was stored. `signTransaction` and the `verifierFor` function of the common library give the default; `allowedVerifiers` lists every verifier a key may use.

`Proof` is a hex string containing data which proves the claim. e.g. `verify-k1` expects a signature (64 bytes, `r || s`, low-S). See [Signing (js)](#signing-js) to fill claims and proofs.

### Pack signed transaction

> ➕ TODO

### Common files

There are special rules in the standard psibase HTTP server that allow for common files to be accessed at a special path on any subdomain. Any files added to the `common-api` subdomain by the infrastructure providers can be served from any subdomain through this mechanism.

Default common files:

| Path                          | Description                                                                                                                                                                                                                                                                                                                                                                                                                           |
|-------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `/common/SimpleUI.mjs`        | Default UI for services under development ([Learn more](../development/services/cpp-service/minimal-ui/))                                                                                                                                                                                                                                                                                                                             |
| `/common/common-lib.js`       | [Simple RPC wrappers](../development/front-ends/reference/js-libraries.md#rpc-wrappers)<br/>[Conversions](../development/front-ends/reference/js-libraries.md#conversions)<br/>[Transactions](../development/front-ends/reference/js-libraries.md#transactions)<br/>[Signing](../development/front-ends/reference/js-libraries.md#signing)<br/>[Key Conversions](../development/front-ends/reference/js-libraries.md#key-conversions) |
| `/common/useGraphQLQuery.mjs` | [React GraphQL hooks](../development/front-ends/reference/js-libraries.md#react-graphql-hooks-js)                                                                                                                                                                                                                                                                                                                                     |
