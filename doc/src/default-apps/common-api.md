# common-api

## Common endpoints

The common-api service endpoints start with the `/common/*` path across all domains. It handles RPC requests and serves files.

| Method | URL                              | Description                                                                                                            |
|--------|----------------------------------|------------------------------------------------------------------------------------------------------------------------|
| `GET`  | `/common/chainid`                | Returns the unique identifier for the chain (Chain ID)                                                                 |
| `GET`  | `/common/tapos/head`             | Returns [the head a signer reads](#tapos), one packed record                                                           |
| `GET`  | `/common/thisservice`            | Returns a JSON string containing the service associated with the domain. On the root domain it is an error (`Invalid host`) |
| `GET`  | `/common/rootdomain`             | Returns a JSON string containing the root domain, e.g. `"psibase.localhost"`                                           |
| `POST` | `/common/pack/Transaction`       | [Packs a transaction](#pack-transaction)                                                                               |
| `POST` | `/common/pack/SignedTransaction` | [Packs a signed transaction](#pack-signed-transaction)                                                                 |
| `GET`  | `/common/<other>`                | [Common files](#common-files)                                                                                          |

### Tapos

`GET /common/tapos/head` returns what a signer reads before it signs: the block a transaction
is to name, the head block's time, and the limits a transaction's proofs are counted in. All
of it comes from one state of the chain, the head. The bytes are defined in the source
tree, in `doc/consensus/claims.md` (section 8); to learn what naming a block is for, see
the [specification document](../specifications/blockchain/tapos.md).

The answer is one packed record of 67 bytes, `SigningHead`, with the content type
`application/octet-stream`. It is not JSON. Numbers are little-endian:

| Bytes | Member          | Meaning                                                             |
|-------|-----------------|---------------------------------------------------------------------|
| 1     |                 | `66`: the size of what follows (the record may gain members)        |
| 4     | `headNum`       | The head block's number                                             |
| 8     | `headTime`      | The head block's time, whole seconds: count an expiration from this |
| 1     | `refBlockIndex` | The block to name, as the transaction's header carries it           |
| 4     | `refBlockNum`   | That block's number                                                 |
| 32    | `refBlockId`    | That block's whole id: it goes into the hash a key signs            |
| 1     | `isFinal`       | `1` if the named block is final, else `0`                           |
| 8     | `claimGasLimit` | The limit the transaction's `claimBudget` is a pattern of           |
| 8     | `claimGasSetup` | The fixed part of that budget                                       |

The node names the newest final block while it can still be named (the head is less than 128
blocks past it), otherwise the head itself. A signature made for a block that is not final is
no signature on a fork without that block.

The answer carries `Cache-Control: no-store`: a head read from a cache names a block that may
be gone. While the chain has no head block the endpoint answers `404` with a plain text.

A reader checks the answer before it signs for it: the 67 bytes are the record, and with
`headNum` the index names the block `refBlockNum`. `SigningHead::of_packed` of the Rust
library and `readSigningHead` of the common library do this (its `fetchHead` asks and reads);
a program does not parse the bytes on its own.

Every transaction names a block. Its header has four members, 13 bytes packed:

| Member          | Meaning                                                                    |
|-----------------|----------------------------------------------------------------------------|
| `expiration`    | A time or a sequence number, by `flags` (below)                            |
| `flags`         | `1`: do not broadcast (a sign-in); `2`: sequenced                           |
| `refBlockIndex` | The block named. No part of the block's id is in the transaction           |
| `claimBudget`   | The budget for the transaction's proofs; `0` where it has no claim         |

The block's whole id is not sent: a key signs
`SHA-256("psibase:transaction:v1" | the named block's id | the transaction's id)`, so the
signature is good only on a chain that has that block.

The signer fills `expiration` and `flags` in one of two ways. Either way it counts from the
head's `headTime`, never from its own clock:

- **Hash mode** (`flags` 0): for software that signs and sends at once. `expiration` is a
  time, at most 10 seconds after the time of the block that takes the transaction; a signer
  uses `headTime` + 8 seconds.
- **Sequenced mode** (`flags` 2): for anything a person confirms. `expiration` carries a
  sequence number of the account that sends the first action, written as the time that many
  seconds after 1970: `max(headTime, the last sequence signed for the account + 1)`. It must
  be above the account's last and at most 3600 above the block's time. Naming one of the 128
  newest blocks, the transaction is good for 120 blocks after the block it names.

### Pack transaction

`POST /common/pack/Transaction` and `POST /common/pack/SignedTransaction` use [PSSZ](https://github.com/gofractally/psio/blob/main/docs/pssz-spec.md) to convert unsigned and signed transactions to binary. They accept JSON as input and return the binary data.

`Transaction` has these fields:
```json
{
  "tapos": {                // See [tapos](#tapos)
    "expiration": "...",    // Hash mode: when the transaction expires (UTC), in whole seconds
                            // Example value: "2022-05-31T21:32:23Z"
                            // Sequenced mode: the sequence, written the same way
    "flags": 0,             // Required. 0: hash mode; 2: sequenced mode
    "refBlockIndex": ...,   // The block named
    "claimBudget": ...      // The budget for the proofs; 0 where there is no claim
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
