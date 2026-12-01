# tokens2 terminal view (`/cli.view.wasm`)

The token wallet on a terminal, under `clpsi`. A view holds no logic: it
shows pages of what the client plugin (`../client-plugin`) holds, asks for
the next page when a list is scrolled, applies the plugin's events to the
page it shows (or asks for that page again), and turns keys into the
plugin's commands. It links only the plugin's interface
(`tokens2-client-api`) and `psibase_client_plugin` with the feature `view`:
`ratatui`, with a back end that draws into a frame the client puts on the
screen.

What it cannot do, because the client does not let it: draw outside its
region, draw in the client's reserved colour, see a key while the client
asks the user a question, call any plugin but its own app's. It never asks
for a confirmation or a passphrase: the client does, before it signs.

| File | What |
|---|---|
| `src/lib.rs` | the state (the pages loaded, the selection, the form), keys and mouse, the plugin's events |
| `src/draw.rs` | drawing that state with ratatui; changes nothing |

Screens: `1` Balances (live), `Enter` a token's details, `2` Waiting (`a`
accept, `d` decline, `c` take back), `3` Activity (paged history), `4`
Requests; `s` the send form; `:` a command line (`:send bob 5 psi lunch`,
`:burn 1 psi`, `:accept psi`, `:watch 3`, `:token psi`, `:q`); `q` leaves.
The mouse selects a row, switches tabs, scrolls.

## Build

```sh
cd packages/user
cargo build --release -p tokens2-cli-view --target wasm32-unknown-unknown
# -> <target>/wasm32-unknown-unknown/release/tokens2_cli_view.wasm, served as /cli.view.wasm
```

It imports `psi.send`, `psi.log`, `psi.now_ms` and nothing else.

## Test

```sh
cd packages/user && cargo test -p tokens2-cli-view --target "$(rustc -vV | sed -n 's/host: //p')"   # native: keys and events in, the frame's text out
clpsi --dev tokens2=<dir> open tokens2 --headless --keys 'until:PSI dump'
rust/clpsi/tests/wallet_test.py                        # the screens against a real node
```
