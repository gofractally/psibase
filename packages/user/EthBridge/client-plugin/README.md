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
| `deposit(block, fact)` + a `verify-eth` claim | `prove(steps)`: a receipt's step with `block` and no `batch`. The transaction carries the evidence (`host.submit_with`: the claim is the fact's commitment, the proof its witness) | Relay (6) `p`, a file's path | E3 (through the plugin, by a third account) |
| (read) the signed-in user's own deposits (there is no list of everybody's) | `deposits(page)`, `deposit(id)`: this app's own view only | Activity (4) `Tab` | E3 |
| `withdraw(address, amount)` (after, when needed, `tokens2.transfer` into `ethbridge.<user>.16`, added by the wallet's plugin) | `withdraw(address, amount)` | Withdraw (3) `w` | E4, E7 |
| (read) what the bridge holds for the user | `held()` | Withdraw (3) | E3, E4 |
| (read) the signed-in user's own withdrawals (there is no list of everybody's) | `withdrawals(page)`: this app's own view only | Activity (4) | E4, E6 |
| `cancel(request)` | `cancel(request)` | Activity (4) `c` | E4 |
| `makeBatch()` | `make_batch()` | Relay (6) `m` | E5 |
| (read) batches, with each signer's state and the payments as Ethereum will see them (not whose they are) | `batches(page)`, `batch(nonce)`: anybody | Explorer (5), Enter | E5, E6 |
| `gather(batch, signer)` | `gather(batch, signer)` | a batch, `g` | E5 |
| (Ethereum) `vault.execute(...)` | `batch_call(nonce)`: described, not sent | a batch, `x` | E5 |
| (Ethereum) `vault.claimFor(recipient)` | `claim_call(recipient)`: described, not sent | Relay (6) `c` | E5 |
| `complete(batch, block, fact)` + claim | `prove(steps)`: a receipt's step with `block` and `batch` | Relay (6) `p` | E6 (from the terminal view) |
| `relay(fact, child)` + claim | `prove(steps)`: a finality update's step, or a block header's with `child` | Relay (6) `p` | E6 (the finality update, from the terminal view; a header's step: native test of its packing only, the fixture has none) |
| `requestKeys`, `init` (with its two claims), `ethrelay.init` (the bootstrap's claim) | the service accounts' own, once: not a user's. `prove` refuses a bootstrap or an account proof in words | | the test's setup (the relayer) |

### Who is answered what

The chain's content is private: only what is listed as public is answered to anybody.

| What | The query service (`ethbridge+1`) | The client plugin |
|---|---|---|
| An account's deposits, one deposit, its withdrawals, one withdrawal, what the bridge holds for it | to THAT account, signed in on the bridge's own host (not through another app's host or `/proxy/`): `deposits(owner!)`, `deposit(id)`, `withdrawals(owner!)`, `withdrawal(id)`, `heldFor(owner)`, REST `/held`. `owner` is required: there is no list of everybody's for anybody, and no REST list at all | to this app's own view, for the signed-in user: `deposits`, `deposit`, `withdrawals`, `held`; and `deposit_request` (it names the account) and every command (`withdraw`, `cancel`, `make_batch`, `gather`, `prove`). Any other app that calls the plugin is refused |
| Who is signed in | | `summary().user`, `refresh().user`: to this app's own view; empty for any other caller |
| The bridge's settings and totals, custody keys, the relay, a relayed header | anybody: `state`, `header`, `/snapshot`, `/header?hash=` | anybody: `summary`, `refresh`, `card` (the landing page) |
| Batches: status, digest, total, which signers published / were gathered, the call's data, the payments (Ethereum address, amount) | anybody. NOT in it: the request ids, so no payment is linked to an account (an account finds its own by its withdrawal's `batch`) | anybody: `batches`, `batch`, `batch_call`, `claim_call` |
| Whether the vault's deposit N was proved here | anybody: `depositCredited(id)` (no account, no amount; what a publisher of proofs must know, and what the `deposit` action tells any sender by refusing a second proof) | |

Why a batch's payments are public: the three signing providers must see what they sign (the
digest is of these addresses and amounts), and the call that executes it, which anybody may
send to Ethereum, carries them. Why the request ids are not: nobody but the owner needs the
link from a payment to an account, and the owner has it in their own withdrawal.

The service's action `heldFor(account)` answers only its query service's account
(`ethbridge+1`). A package's install makes that account, like every account of the package,
an `auth-delegate` account OWNED BY THE ACCOUNT THAT INSTALLED THE PACKAGE: whoever controls
the app's accounts can act as it (and can replace the app's code); nobody else can.

### Proofs

`prove(steps)` takes what a proof source answers (one step, a list, or
`{"steps": [...]}`; a step is `{"fact", "witness", "block"?, "batch"?,
"child"?}`) and publishes each step as ONE transaction of the bridge's
own action with ONE piece of evidence, the next when the one before was
applied. The plugin has no source of a proof (it reaches nothing outside
its host): the user, or a feeder, hands it the bytes. The terminal view
reads them from a file the user names (the client's `file` service, at
most 512 KiB).

- The verify service named is always `verify-eth`. A host allows it
  because the chain says it is `ethbridge`'s: an account of the package
  that installed `ethbridge`, owned by the same owner (on the test chain
  the client reads exactly `ethbridge`, `ethbridge+1` (its query service),
  `ethrelay`, `verify-eth`). Nothing here can name another.
- The claim is the fact's commitment (32 bytes), computed by
  `ethrelay-core`, the code the service recomputes it with.
- Sizes: the chain's own bound on a witness is 196608 bytes
  (`ethrelay_core::MAX_WITNESS`, enforced by `verify-eth`), which the
  plugin enforces too, so the host's bounds (8 pieces, 1 MiB a proof,
  1 MiB together, a claim of 1 to 64 bytes) are never approached: one
  piece, at most 192 KiB, a claim of 32 bytes. The fixture's largest
  witness (a finality update with the next committee's 512 keys) is
  105155 bytes; a receipt's about 1 KiB.
- A BROWSER'S HOST does not carry evidence yet: there `prove` fails with
  the host's words ("no verify service is known to be ethbridge's:
  evidence is refused") and nothing is sent. The page says so where its
  proof buttons were.

Events to its views: `synced(block)`, `stale(reason)`, `state_changed`,
`activity_changed`, `notice(text)`. Table: `State` (transient, one row).
