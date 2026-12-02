# ethbridge client plugin (`/client-plugin.wasm`)

The ETH bridge's client side: the bridge's state, the user's deposits and
withdrawals, the batches and their signatures, and the commands a user
gives. The same bytes under any client; today `clpsi` hosts it. A view (see
`../cli-view`) draws and asks, and holds no logic. The design is
`doc/src/specifications/app-architecture/client-plugins.md`.

| Where | What |
|---|---|
| `api/` (`ethbridge-client-api`) | the interface: methods, events, their records. What a view links |
| `src/logic.rs` | everything that needs no host: the text of the queries and the reading of their answers (the one module that knows what an answer looks like), amounts, the Ethereum calls |
| `src/lib.rs` | the methods; the one row it holds (the bridge's state, tagged with its block) |
| `tests/bridge.rs` | the plugin against a scripted host |

It is a plain wasm module for `wasm32-unknown-unknown` with no dependency on
the chain's crates (an action's arguments are packed by hand), and a cargo
workspace of its own.

## What it reads

A host sends a plugin's reads to `POST /graphql` of the plugin's own service:
the ETH bridge's query service answers them (`../query-service/src/graphql.rs`:
every list a connection, at most 100 rows, no counts; `owner` reads that
account's own stretch of the index). On a chain whose `EthBridge` package is
older than that every read fails and the summary says `stale`, with the
node's word.

## It is not live, and why

`ethbridge`, `ethrelay` and `signing` emit **no events**. That is a gap in the
SERVICES (a service whose state a client shows emits a UI event when it
changes): there is nothing to follow, so nothing here is kept current.

- The bridge's state is read when the plugin starts, after each of the user's
  own commands (what `makeBatch` or `gather` changed only the service can
  compute, so it cannot be written from what was sent), and when a view asks
  (`refresh`). An answer of an earlier block than what is held is dropped.
- Lists are read from the node a page at a time, at a block the page says
  (`Connection.block`), and are not kept.
- What somebody else did (a deposit proved by a relayer, a provider's
  signature published, a batch finalized) is seen at the next read, not
  before. Nothing polls.

The events the services need, with who is told, are in the bridge's port
(one service change): `depositCredited(id, owner, credited)` and
`withdrawalChanged(id, owner, status, batch)` to the owner;
`batchChanged(nonce, status, signatures, ready)`, `stateChanged()` and
`ethrelay.finalityChanged(slot, paused)` to everybody;
`signhash.signaturePublished(request, owner)` to the owner of the key.

## No Ethereum key, nothing sent to Ethereum

Three things happen on Ethereum: the deposit, executing a signed batch, and
collecting what a batch allocated. For each the plugin says exactly what the
transaction is (`EthCall`: to, value, data, chain id, a ready `cast send`
line) and the user's own Ethereum wallet sends it. In a terminal it is
printed. A plugin has no network, and no key store is invented here.

## Build and test

```sh
cd packages/user/EthBridge/client-plugin
cargo build --release --target wasm32-unknown-unknown   # -> ethbridge_client_plugin.wasm, served as /client-plugin.wasm
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"   # native: logic, and the plugin against a scripted host
rust/clpsi/tests/bridge_test.py                         # against a real node; see its header
clpsi --dev ethbridge=<dir> describe ethbridge
clpsi --dev ethbridge=<dir> call ethbridge deposit_request '{"amount":"0.1"}'
```

## Every action of the service, and where it is

| Service action | Client plugin method | Terminal screen / key | Tested in `bridge_test.py` |
|---|---|---|---|
| (read) the bridge, the relay, the signers | `summary`, `refresh`, `card` | Bridge (1); `r` | E1, E6 |
| (Ethereum) `vault.deposit(account)` | `deposit_request(amount)`: described, not sent | Deposit (2) `d` | E2, E7 |
| `deposit(block, fact)` + a `verify-eth` claim | NOT BUILT: a client plugin cannot attach evidence to a transaction yet (the runtime request R1). A relayer publishes it | | E3 (by the relayer) |
| (read) deposits | `deposits(mine, page)`, `deposit(id)` | Activity (4) `Tab`; Explorer (5) | E3 |
| `withdraw(address, amount)` | NOT BUILT: it moves tokens, and waits for the bridge's port from the legacy `tokens` to `tokens2` | Withdraw (3) says so | E4 (with the `psibase` tool) |
| (read) withdrawals | `withdrawals(mine, page)` | Activity (4); Explorer (5) | E4, E6 |
| `cancel(request)` | `cancel(request)` | Activity (4) `c` | E4 |
| `makeBatch()` | `make_batch()` | Relay (6) `m` | E5 |
| (read) batches, with each signer's state | `batches(page)`, `batch(nonce)` | Explorer (5), Enter | E5, E6 |
| `gather(batch, signer)` | `gather(batch, signer)` | a batch, `g` | E5 |
| (Ethereum) `vault.execute(...)` | `batch_call(nonce)`: described, not sent | a batch, `x` | E5 |
| (Ethereum) `vault.claimFor(recipient)` | `claim_call(recipient)`: described, not sent | Relay (6) `c` | E5 |
| `complete(batch, block, fact)` + claim | NOT BUILT (evidence, as `deposit`) | | E6 (by the relayer) |
| `relay(fact, child)` + claim | NOT BUILT (evidence) | | E3, E6 (by the relayer) |
| `requestKeys`, `init` | the service account's own, once: not a user's | | the test's setup |

Events to its views: `synced(block)`, `stale(reason)`, `state_changed`,
`activity_changed`. Table: `State` (transient, one row).

## What the user sees because of the token ledger

The bridge's token is in the legacy `tokens` ledger until the port: the
terminal wallet (`clpsi tokens2`) does not show it, and this plugin shows no
balance (a balance is the token service's to say). After the port it is an
ordinary `tokens2` token: in the wallet, live, and what the bridge holds for
the user is "held for me by ethbridge".
