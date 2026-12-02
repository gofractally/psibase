# tokens2 client plugin (`/client-plugin.wasm`)

The token wallet's client side: the user's holdings as tables kept current
by the service's events, the reads a view shows, the commands a user gives.
The same bytes under any client; today `clpsi` hosts it. A view (see
`../cli-view`) draws and asks, and holds no logic.

It is a plain wasm module on `psibase_client_plugin` (`rust/`), written the
way a service is: tables, `async` methods, events.

| Where | What |
|---|---|
| `api/` (`tokens2-client-api`) | the interface: methods, events, their records. What a view links; no dependency on the chain's crates |
| `src/state.rs` | the tables (`Token`, `Balance`, `Waiting`, `Held`, `Sync`, `Request` transient; `Watched` persistent) and the task that keeps them current |
| `src/plugin.rs` | the methods: reads from the tables (or the node, for what is not kept), commands (one transaction each) |
| `../plugin/src/logic.rs`, `errors.rs` | **reused by path, unedited**: the query text, parsing the answers, folding events into a `View`, the wallet's lines, history |
| `error-enum-shim/` | lets `errors.rs` compile here: it derives `psibase_plugin::ErrorEnum` on wasm, which belongs to the component model. This crate is named `psibase_plugin` in `Cargo.toml` and its derive adds nothing |

## How it stays current

`login` (the broker's first message) starts one task. It sends the wallet
query with `host::subscribe`: the node answers at a block and follows with
the service's events from the next block. `logic::view_from_snapshot` and
`logic::apply_bodies` fold them into a `View`; after each step the view is
written out as rows, compared with what the tables hold, and what changed
is written in one batch and told to the views (`balance_changed`,
`escrow_changed`, `token_changed`, then `synced(block)`). When the
subscription ends (the connection dropped, a fork, the node could not keep
up) it says `stale(reason)` and subscribes again; the host answers when the
node is reachable. Nothing polls.

Every list is a connection (`Page` in, `Connection<T>` out, at most 100
rows): `balances`, `waiting`, `held_for_me`, `owned_tokens`, `history`,
`requests`, `permissions`. `summary()` is the small rest: who, as of which
block, live or not, how many of what.

`history` asks the node (it is not kept). Its answer names the block it was
read at (`headBlock`); the page is asked again while that is older than the
block the tables have reached, so a view never shows a balance that has
moved beside a history that has not.

A command (`send`, `accept`, `decline`, `cancel`, `withdraw`, `deposit`,
`burn`, `set_token_state`) records a `Request`, submits one transaction of
one action of this service (`host::transaction()`), and replies when it was
applied or failed; `request_changed` says each step. Only the wallet's own
views may give them (`host::origin()` must be this service).

## Build

```sh
cd packages/user
cargo build --release -p tokens2-client-plugin --target wasm32-wasip1
# -> <target>/wasm32-wasip1/release/tokens2_client_plugin.wasm, served as /client-plugin.wasm
```

`wasm32-wasip1`, not `wasm32-unknown-unknown`: the `psibase` crate (for the
service's action packers, `tokens2::Wrapper`) pulls `wasm-bindgen` imports
on the latter. The price is five imports of Rust's standard library
(`fd_write`, `environ_get`, `environ_sizes_get`, `clock_time_get`,
`proc_exit`), which a host satisfies with inert stand-ins. `rust/clpsi/dev-build.sh`
builds this, the view and `clpsi` together.

## Test

```sh
cd packages/user && cargo test -p tokens2-client-plugin --target "$(rustc -vV | sed -n 's/host: //p')"   # native (the workspace builds for wasm by default): the plugin against a scripted host
rust/clpsi/tests/wallet_test.py                              # against a real node, through clpsi
clpsi --dev tokens2=<dir> describe tokens2
clpsi --dev tokens2=<dir> call tokens2 balances '{"page":{"first":10}}'
```

## Not built yet

- Standing permissions (`permissions` answers an empty page; `allow`,
  `revoke`, `pay`, `request_permission` are not in the interface): the
  legacy plugin's `standing.rs` is still what is in force in a browser.
- The issuer's commands (`create`, `mint`, `recall`, flags, icon), symbols,
  `deposit_for`, and the methods for other apps' plugins (`balances_of_user`, ...).
- `owned_tokens` is asked of the node on each call and is not kept current
  by events.
- Paging toward the node: the service's `wallet` query answers all of the
  user's holdings and escrows, and `ownedTokens` all tokens; the plugin
  pages over what it holds. Only `history` is paged by the service.
