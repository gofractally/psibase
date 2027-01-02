# common-api

## Common endpoints

The common-api service endpoints start with the `/common/*` path across all domains. It handles RPC requests and serves files.

| Method | URL                              | Description                                                                                                            |
|--------|----------------------------------|------------------------------------------------------------------------------------------------------------------------|
| `GET`  | `/common/chainid`                | Returns the unique identifier for the chain (Chain ID)                                                                 |
| `GET`  | `/common/tapos/head`             | Returns [the head a signer reads](#tapos), one packed record                                                           |
| `GET`  | `/common/thisservice`            | Returns a JSON string containing the service associated with the domain. On the root domain it is an error (`Invalid host`) |
| `GET`  | `/common/rootdomain`             | Returns a JSON string containing the root domain, e.g. `"psibase.localhost"`                                           |
| `GET`  | `/common/account-exists?name=N`  | Returns the JSON `true` or `false`: [whether an account holds the name](#account-exists)                              |
| `POST` | `/common/set-host-cookie`        | [Sets a cookie of the host](#set-a-hosts-cookie), for a page of the supervisor's                                       |
| `POST` | `/common/pack/Transaction`       | [Packs a transaction](#pack-transaction)                                                                               |
| `POST` | `/common/pack/SignedTransaction` | [Packs a signed transaction](#pack-signed-transaction)                                                                 |
| `GET`  | `/common/<other>`                | [Common files](#common-files)                                                                                          |

### Tapos

`GET /common/tapos/head` returns what a signer reads before it signs: the block a transaction
is to name, the head block's time, and the limits a transaction's proofs are counted in. All
of it comes from one state of the chain, the head. The bytes are defined in the source
tree, in `doc/consensus/claims.md` (section 8); to learn what naming a block is for, see
the [specification document](../specifications/blockchain/tapos.md).

The answer is one packed record, `SigningHead` (67 bytes today; the record may gain members), with the content type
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

A reader checks the answer before it signs for it: the bytes are one packed `SigningHead`, and
with `headNum` the index names the block `refBlockNum`. `SigningHead::of_packed` of the Rust
library and `readSigningHead` of the page library's `/common/tapos.js` do this (its `fetchHead`
asks and reads); a program does not parse the bytes on its own.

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

- **Hash mode** (`flags` 0): for a signer that signs and sends at once, with nothing asked
  of a person between the head and the push. So sign, among others, the `psibase`
  command-line client (unless `--sequenced` is given or a key is a device's) and, in the
  browser, the Supervisor for an account's owner-key transaction from the sign-in pages,
  where the passkey is used before the head is read, for the removal of a published key,
  and for a plugin's `push-pre-approved`, which nothing signs. `expiration` is a
  time, at most 10 seconds after the time of the block that takes the transaction; a signer
  uses `headTime` + 8 seconds.
- **Sequenced mode** (`flags` 2): among others, for a client plugin's transaction in the
  browser (made by the Supervisor's host, or by the `transact` plugin for a signed-in
  account) or in the terminal client `psicl`, for the node's admin page, and for the
  `psibase` command-line client with `--sequenced` or a device's key. `expiration` carries a
  sequence number of the account that sends the first action, written as the time that many
  seconds after 1970: `max(headTime, the last sequence signed for the account + 1)`. It must
  be above the account's last and at most 3600 above the block's time. Naming one of the 128
  newest blocks, the transaction is good for 120 blocks after the block it names.

### Account exists

`GET /common/account-exists?name=<name>` says whether an account holds a name. The answer is
`200`, `application/json`, and the bare `true` or `false`:

- `true`: an account exists whose name, as it is written, is exactly `name`. A name too long
  for an account's number is kept as a hash, and is compared as it is written.
- `false`: no account has that name. A text that cannot be an account's name is nobody's:
  other letters, a space, an account's number written out (`#` and 13 characters).
- No `name`, or an empty one: `400`.

The answer carries `Cache-Control: no-store`: a name is free until the block that makes its
account. It carries no CORS header, so a page has to ask at its own host; every host that
answers `/common/` gives the same answer. Nobody has to be signed in to ask.

What the answer does not say: who holds the name, or that it is an app. An account that has
published nothing answers `true`.

The answer is there for a page to ask before it offers to enter an app of that name. No page
asks it for that yet: the pages' half of
[gofractally/psibase#3443](https://github.com/gofractally/psibase/issues/3443) follows in its
own commits. One page asks it today, for a new account: the Vault's page for a new account's
passkey asks whether the name is already an account's before the device is asked for a passkey,
and has none made for a name that is one (Vault `ui/src/passkey/name-asked.ts`).

The node goes by the same rule itself. The three requests that set a host's session
(`POST /common/enter`, `POST /common/accept-session`, and `POST /common/set-host-cookie` for
the cookie `SESSION` with a max age above 0) answer `404`, "No account holds this host's
name", at a host that reaches these doors and whose label under the network's name no account
holds. The status is `404` and not `403`: `403` is what `/common/set-host-cookie` answers for
a token that is no session, a browser's sign-in code reads that status as the token's end (it
drops the token it kept and signs a log-in anew), and this refusal says nothing about the
token. A host of the node's own services (a label that begins with `x-`) is refused before
that, with `403` and in its own words ("No session is set at a host of the node's own
services"); `x-admin`'s host is the exception and takes a session. Taking a session away (a
max age of 0, `POST /common/end-session`) is answered at every host that reaches the doors,
and so is the form that sets only the identity usage is counted under (`visitorOnly`).

`GET /common/enter` is answered at a host whose name no account holds as at any other host,
because it sets no cookie (its page only sends the browser on to the sign-in page), and the
place to tell a person that nobody holds the name is the sign-in page, by the question above.

Three things to know of the rule:

- A host that an operator gives one of the node's own servers (registered with `x-http`:
  `x-proxy`, for one) is answered by the node's copy of the doors, which asks the chain in the
  same way: where that host's label is no account of the chain, its doors refuse too.
- The question and the doors read the chain as this node has it, at its newest block: a node
  that has not yet received the block that made an account answers `false` for its name, and
  refuses at its host, until that block arrives.
- Both read the account service's record of the name as a typed value (`getAccount`), so a
  change to the form of that record is a change to this service too.

Where a host reaches neither the question nor the doors. No session is set there either: none
of these answers sets a cookie, and a request that is sent on is answered at the host it
arrives at, by that host's own name.

- The network's own name: every request under `/common/` is sent on to the front page's host
  (`307`, the address kept).
- A name too long for an account's number that nobody holds: the chain's HTTP service finds no
  account of that spelling behind the number, and sends the request on to the front page's
  host (`307`).
- A label that can be no account's name (one in capital letters, for example): `x-http` sends
  the request on to the network's own name (`302`).
- A host whose account has a redirect set (`setRedirect`): the request is sent on to where the
  redirect points (`307`) before `/common/` is routed.

And a node with no chain has no accounts: it gives anything but `200` to the question.

### Set a host's cookie

`POST /common/set-host-cookie` sets a cookie of the host the request is sent to. Only a page of
the supervisor's origin may ask: any other origin, and a request that names none, is answered
`403` ("Only the supervisor sets a host's cookies") before the body is read. The body is JSON
(`Content-Type: application/json`):

| Member     | Type    | Meaning                                                                    |
|------------|---------|----------------------------------------------------------------------------|
| `name`     | string  | The cookie's name without its prefix: the cookie set is `__Host-<name>`    |
| `value`    | string  | The value to set                                                           |
| `maxAge`   | number  | How long the cookie lasts, in seconds. `0` removes it                      |
| `httpOnly` | boolean | Whether the cookie is kept from scripts (`HttpOnly`)                       |
| `keep`     | boolean | May be left out. `true`: [keep a value that stands](#keep-a-value-that-stands) |

The first four members are in every request: a body without one of them is not read. A name
or a value that cannot be a cookie's, or a max age below 0, is answered `400`.

The cookie is set with `Path=/`, `SameSite=Strict` and `Secure`. Without `keep` the answer is
`200` with an empty body, and the request's value is set whatever the browser holds. The cookie
`SESSION` with a max age above 0 is set only to a session of this network (`403`, "Not a
session of this network", for a value that is none) and only at a host that takes a session
([above](#account-exists)).

#### Keep a value that stands

Two pages that both find no cookie each set one, and the later request wins. A page that seals
what it stores under a key kept in such a cookie is then left with records that no key opens.
With `"keep": true` the route goes by the cookie the request itself carried under the name,
which is the browser's own word of what it holds:

| The request carried | What is set                                                    | `stood` | `value`               |
|---------------------|----------------------------------------------------------------|---------|-----------------------|
| no such cookie      | The request's value                                            | `false` | The request's value   |
| the same value      | That value again, which renews it                              | `true`  | That value            |
| another value       | The value that stands, with the request's max age. The request's value is **not** set | `true` | The value that stands |

The answer is `200`, `application/json`, with `Cache-Control: no-store`:

```json
{"stood":true,"value":"the value the browser holds once it has taken this answer"}
```

So a page that makes a key and sets it with `keep` takes the answer's `value` for its key,
whatever it made. No request with `keep` replaces a value that stands. An empty value is no
value that stands: the request's value is set over it. Two requests that both left the browser
before any cookie was set are still answered `false` each, and the later wins: that much
remains, and only at a browser's first cookie.

The answer names a cookie's value, and the value that stands is set again as a cookie that
scripts are shown. So `keep` is only for a cookie that pages read, asked for by a page that
reads it. It is taken for a name on this list, written exactly so, and for no other:

| `name`       | The cookie                                                                                         |
|--------------|----------------------------------------------------------------------------------------------------|
| `HOSTDB-KEY` | The supervisor's client key, in a browser where a cookie set by a server is the storage that lasts |

The list is of names, and of the names that are taken, for a reason. A request does not say
whether a cookie it carries was set `HttpOnly`, and the body's own `httpOnly` is the asking
script's word for what is to be set, not the cookie's. A list of the names that are refused
would be open to every name it does not know: a cookie that scripts are not shown, added later
or never listed, would be told to a script in the answer and set again without `HttpOnly`. A
name is added to the list when a cookie is made for scripts to read.

A request with `keep` is refused with `400`, the reason in the body as text and nothing set:

| Refused                                                                  | The body                                                             |
|--------------------------------------------------------------------------|----------------------------------------------------------------------|
| Sent to another host than the asking page's own                          | Only a page of this host itself keeps what stands                    |
| A name that is not on the list above                                     | keep is only for a cookie that pages are meant to read               |
| `httpOnly` is `true`                                                     | keep is not for an HttpOnly cookie                                   |
| `maxAge` is `0`                                                          | keep removes nothing: a max age of 0 is refused with it              |
| The request carries the cookie more than once, with different values     | The request carries this cookie more than once with different values |
| The request carries a value that this route would not set                | The request carries a value that is no cookie value                  |

The supervisor's page may set a cookie of any host, and is shown none of them. That is why
`keep` is answered only at the page's own host: a cookie that a host's pages read is for those
pages, and at another host the supervisor's page is none of them. None of these refusals is a
`403`, which a browser's sign-in code reads as "the token is no session".

A node from before this member does not know it and reads the body as one without it: it sets
the request's value and answers an empty body. A page that sends `keep` tells the two apart by
the answer's body.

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
  "verifier": "...",    // The code which verifies the proof meets the
                        // claim, named by the hash of that code as the
                        // chain stores it: 32 bytes, a hex string of
                        // 64 digits. Never an account's name.
  "rawData": "..."      // Hex string containing the claim data.
                        // e.g. the code of `verify-k1` expects a public
                        // key (the DER bytes of a SubjectPublicKeyInfo).
}
```

A claim names code, not the account that holds it. Each of the chain's checker accounts handles one kind of key: `verify-k1` checks secp256k1 signatures, and `verify-r1` (the default) and `verify-br1` check secp256r1 (P-256) signatures. Which code each of them holds now is answered by every host at `GET /common/checkers`, as bytes: 40 bytes an entry, the account's number (64 bits) and the hash of its code (32 bytes), with nothing before, between or after. `fetchCheckers` and `checkerOf` of the common library read it. A signer reads it for one signing and keeps nothing of it: the code an account holds may be replaced at any block. An account with no entry means this chain cannot check that kind of key, and nothing is signed with one.

Which checker account a key goes with: `auth-sig` stores one beside each key of an account (`account(name) { active { key verifier } owner { key verifier } }` in its GraphQL API), the default for the kind of key unless another was given when the key was stored. The `verifierFor` function of the common library gives the default; `allowedVerifiers` lists every checker account a key may use.

`Proof` is a hex string containing data which proves the claim. e.g. `verify-k1` expects a signature (64 bytes, `r || s`, low-S). See [Signing (js)](#signing-js) to fill claims and proofs.

### Pack signed transaction

> ➕ TODO

### Common files

There are special rules in the standard psibase HTTP server that allow for common files to be accessed at a special path on any subdomain. Any files added to the `common-api` subdomain by the infrastructure providers can be served from any subdomain through this mechanism.

Default common files:

| Path                          | Description                                                                                                                                                                                                                                                                                                                                                                                                                           |
|-------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `/common/SimpleUI.mjs`        | Default page for services under development: the service's name and its actions with their argument templates; it sends nothing ([Learn more](../development/services/cpp-service/minimal-ui/))                                                                                                                                                                                                                                       |
| `/common/common-lib.js`       | [Simple RPC wrappers](../development/front-ends/reference/js-libraries.md#rpc-wrappers)<br/>[Conversions](../development/front-ends/reference/js-libraries.md#conversions)<br/>[Transactions](../development/front-ends/reference/js-libraries.md#transactions)<br/>[Signing](../development/front-ends/reference/js-libraries.md#signing)<br/>[Key Conversions](../development/front-ends/reference/js-libraries.md#key-conversions) |
| `/common/useGraphQLQuery.mjs` | [React GraphQL hooks](../development/front-ends/reference/js-libraries.md#react-graphql-hooks-js)                                                                                                                                                                                                                                                                                                                                     |
