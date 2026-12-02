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
| `src/pages.rs` | the cursor of a list past the tables: the tables hold each list as far as the plugin's view does (the subscription's first page, kept current by events); what is after it is read with `host.query` from the service's same connections, a page at a time at a block (`logic::list_page_query` / `list_page_from_json`), starting after the last key the view holds (`logic::held_through`: no query to learn where), ONE query a call, and is not kept or folded with events. Such a cursor is `n:<list>:<the service's cursor>`; such a list is read forward only. `summary()` says `more_*` where the counts are of a first page |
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

## The whole of it

Reads: `summary`, `balances`, `waiting`, `held_for_me`, `token`,
`find_token`, `owned_tokens` (a table kept current), `history`,
`permissions`, `requests`, `symbols`, `symbol_price`. Commands: `send`,
`accept`, `decline`, `cancel`, `withdraw`, `deposit`, `deposit_for`, `burn`,
`set_token_state`; the issuer's `create`, `accept_ownership`, `mint`,
`recall`, `set_flag`, `set_icon`, `remove_icon`, `buy_symbol`, `name_token`,
`unname_token`; on this device `watch`, `allow`, `revoke`. For other apps'
plugins: `balances_of_user` and `request_permission` (each decided by the user
IN THE WALLET'S OWN VIEW: the request is a row of the persistent table `Asked`,
the caller is answered `needs-user`, the client brings the wallet's view
forward and the broker delivers the call again when `decide` was given; the
view's `decisions`, `decision`, `decide`, `readers`, `forget_reader`), `pay`,
`my_permission`, `give_up`,
`to_units`, `to_decimal`, `deposit_into`.

What is another service's is done by that service's plugin, in ONE
transaction this plugin opens and hands over (`host::open_transaction`):
`buy_symbol` (this service's payment, then `symbol.buy_for`), `name_token`
and `unname_token` (`symbol.assign` / `unassign`, which hand on to `nft`),
`set_icon` (`sites.store`, this service's `setIcon`, `sites.remove`),
`accept_ownership` (`nft.accept`). The user is asked before such a
transaction is signed, by the client, with each action's arguments decoded.

A standing permission (`standing.rs` of the legacy plugin, reused unedited)
is a row of the persistent table `Standing`, on this device and nowhere
else. `pay` counts a payment before it is sent (conditionally on what it
read, so two at once cannot both count from the same total) and submits it
with `submit_under`: nobody is asked, the permission is the check.

`sync` is `starting`, `live`, `answered` (read at a block; the node sends
no events now; still shown) or `stale`. A failed `Request` has its kind.

## Not built yet

- Paging toward the node for balances and escrows (the service's root
  connections are landing separately): the plugin pages over what the
  subscription's answer holds. `history` is paged by the service.
- `Owned` is read again on a token's change, a movement, and the user's
  own commands; a change of owner made elsewhere is seen at the next of
  those (the service emits no event for it).
- The native tests (`tests/wallet.rs`) cover what was there before; the
  rest is covered against a node by `rust/clpsi/tests/wallet_test.py`.
