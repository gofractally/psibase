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

## How it stays current

For a signed-in user `login` starts one task: it sends the state's query with
`host::subscribe`; the node answers at a block and follows with the bridge's
events from the next block. `stateChanged` (reserve, locked, the outstanding
batch, paused) is folded into the one row the plugin holds, tagged with the
block; `depositCredited`, `withdrawalChanged` (both sent to their owner only)
and `batchChanged` say `activity_changed`: a view reads the page it shows
again (lists are read at a block and not kept). A deposit credited and a
withdrawal allocated are also said in words (`notice`). When the subscription
ends it says `stale(reason)` and subscribes again at once (the host paces);
the new answer stands whatever its block. With nobody signed in (a host sends
no subscription for a guest), or when the node is at its limit of subscribers,
the state is as of the block it was read at (`sync` = `read`) and `refresh`
reads it again. Nothing polls.

**Two things no event of the bridge's says**, because a subscription carries
ONE service's events: that a signing provider published its signature
(`signhash`'s fact), and that Ethereum's finality moved (`ethrelay`'s). Both
are read when asked for: a batch that is opened shows each signer's state as
of that read, and `refresh` reads the relay. Two possible remedies, for the
owner: `signhash` calls the key's owner back when a signature is published
(the bridge then emits it); or the relay is driven only through
`ethbridge.relay`, which then emits the new slot.

## Where the money is

The bridge's token is a `tokens2` token. What the bridge credits (a deposit,
a cancelled allowance) is HELD FOR THE ACCOUNT BY THE BRIDGE
(`ethbridge.<account>.16`): it is not in the account's balance; the wallet
shows it as held for them by ethbridge, to take into their balance, and
`held()` says it here. `withdraw` takes the amount and the fee from it. When
it is not enough, the wallet's plugin adds a deposit of exactly what is
missing (`tokens2.deposit_into`), in ONE transaction with this service's
`withdraw` that this plugin opens: a plugin adds only its own service's
actions, and the client shows the user a transaction that crosses apps before
it is signed. (A browser host refuses such a transaction until it can show
it: there the page deposits in the wallet first.)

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
# The package takes both modules from client-plugin/dist (not in git): after building this and ../cli-view,
#   mkdir -p dist && cp <target>/wasm32-unknown-unknown/release/ethbridge_client_plugin.wasm dist/client-plugin.wasm
#   cp <view target>/wasm32-unknown-unknown/release/ethbridge_cli_view.wasm dist/cli.view.wasm
# `cargo-psibase ... -p ethbridge-pkg package` fails at packaging in a tree where that was not done.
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
| `withdraw(address, amount)` (after, when needed, `tokens2.transfer` into `ethbridge.<user>.16`, added by the wallet's plugin) | `withdraw(address, amount)` | Withdraw (3) `w` | E4, E7 |
| (read) what the bridge holds for the user | `held()` | Withdraw (3) | E3, E4 |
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
`activity_changed`, `notice(text)`. Table: `State` (transient, one row).
