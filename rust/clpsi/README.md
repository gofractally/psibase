# clpsi

The interactive terminal client for psibase: the second host of an app's
client side (the first is a browser). It loads an app's **client plugin**
(`/client-plugin.wasm`) and its **terminal view** (`/cli.view.wasm`), both
plain wasm modules, and is the broker between them: it carries every
message, enforces who may talk to whom, owns the one event socket, the
network, the user's keys and the terminal.

```sh
clpsi -a https://psibase.example key import alice.pem --name alice   # into the vault, under a passphrase
clpsi -a https://psibase.example login alice                         # the node gives a token; remembered
clpsi tokens2                                                        # the wallet, full screen
clpsi describe tokens2                                               # methods, events, tables (from the module's schema)
clpsi call tokens2 balances '{"page":{"first":10}}'                  # JSON in, JSON out
clpsi call tokens2 send '{"token":1,"to":"bob","amount":"5","memo":"","require_ack":false}' --yes
clpsi session tokens2 --yes          # lines on stdin: `call <method> [json]`, `wait <event> [s]`, `events`
clpsi open tokens2 --headless --size 100x30 --keys 'until:PSI 3 dump'
clpsi key generate|import|export|public|list ;  clpsi whoami ;  clpsi logout
```

Options, before or after the command: `-a <node>`, `--proxy unix:<socket>`,
`--cacert <pem>`, `--dev <service>=<dir>` (load `client-plugin.wasm` and
`cli.view.wasm` from a directory instead of the app's site), `--local`.
State is under `~/.clpsi` (`$CLPSI_HOME`): `session.json`, `keys/` (each key
encrypted under the passphrase, 0600), `cache/`, and a plugin's persistent
tables under `<chain id>/<user>/<service>/`. `$CLPSI_PASSPHRASE` answers the
vault's question where nobody can be asked; `$CLPSI_LOG` names a file for
what modules log.

## The parts

| File | What it is |
|---|---|
| `../psibase_broker` | **its own crate, shared by every host**: the policy, with no I/O (`broker.rs`): one user per broker; `login` first; `from` stamped; a view talks only to its own app's plugin; instance and request ids; stale replies dropped; origin; timeouts; one transaction across plugins; when the user is asked. And the schema-driven JSON conversion (`reflect.rs`). clpsi links it; built for `wasm32-unknown-unknown` it is `supervisor.wasm` (`wasm.rs` there says the interface) |
| `wasm.rs` | a module under wasmtime (no component model, no WASI): the `psi` imports, the three exports. A module importing anything else does not load, except the few imports of Rust's standard library a `wasm32-wasip1` build has, which get inert stand-ins |
| `driver.rs` | the host's services behind the broker: GraphQL of the plugin's own service, subscriptions on the event socket, transactions, questions, persistent tables, the screen |
| `events.rs` | the one event socket (`x-events`): queries answered at a block and followed by events; reset, gap, 1013, 1008 and reconnecting; the chain's head for tapos |
| `node.rs` | HTTP (sign-in, queries, push, an app's files) and the WebSocket, over TLS or a unix socket |
| `vault.rs` | the vault: a narrow trait, one back end (passphrase-encrypted key files) |
| `screen.rs` | what is on the terminal: clpsi's frame around the view's region, questions, the reserved colour |
| `tui.rs` | the terminal itself (crossterm), and the headless mode |
| `reflect.rs` | `call`, `describe` (`--typescript`: the types a web view is checked with), `session`: a plugin with no view, by its schema |
| `apps.rs` | where modules come from: the app's site, or `--dev` |

## Build

```sh
rust/clpsi/dev-build.sh            # clpsi + the tokens2 modules + the echo test plugin -> /tmp/clpsi-dev
```

(`TARGET` chooses where cargo builds; the tree needs `external/psio`.)

## Test

```sh
cd rust && cargo test -p clpsi -p psibase_client_plugin -p psibase_broker    # the screen, the vault, the runtime, the broker
rust/clpsi/tests/wallet_test.py [--tcp]                    # against a real node; see its header
```

`wallet_test.py` boots a chain from `$CLPSI_NODE` (psinode, the `psibase`
tool, the packages), makes and funds two accounts, and checks the runtime
(echo plugin), the wallet's reads live, its commands, and the terminal
wallet through the headless mode. It is not wired into ctest.

## The headless mode

`--keys` is keys and waits, separated by spaces: a key (`a`, `:`, `Enter`,
`Esc`, `Tab`, `Up`, `Down`, `Space`, ...), `text:alice` (the characters;
`_` is a space), `wait:500` (ms), `until:TEXT` / `gone:TEXT` (wait, at most
30 s, until the screen shows / no longer shows it), `dump` (write the screen
now, then a line `----`), `colours` (write where the reserved colour is).
The final screen is always written.

## When the user is asked

Being signed in is the approval for what the user's own view asks its own
app's plugin to do on that app's own service: no question per transaction.
The vault is unlocked once per run (its passphrase, when the key needs it).
clpsi asks, in its reserved colour and naming the app, for what crosses
apps (another app's view started the transaction, or another app's plugin
added to it; unattended that needs `--yes`) and for what a plugin itself
asks (`host.ask`). The rule is the broker's (`must_confirm`), not clpsi's.

## One transaction across plugins

`host::open_transaction()` gives a plugin a transaction it adds its own
service's actions to; it may pass the handle, as an argument, to another
app's plugin, which `host::join_transaction(handle)`s and adds actions of
ITS own service. The broker writes each action's service (a plugin cannot
name one), lets another plugin add only while it serves a request the
opener made, lets only the opener submit, and ends the transaction with
the request the opener was serving.

## Prototype shortcuts

- **Transactions are assembled, signed and pushed by clpsi** (`driver.rs`,
  with the `psibase` library). In the design that is the `transact` and
  `auth-sig` client plugins' work; a plugin can only name actions of its own
  service, so the rule "a plugin adds actions of its own service only" holds.
- **The vault is in this process.** A separate process (and the OS keychain,
  hardware) comes behind the same trait.
- **What is signed is shown as `service.method` and the size of its
  arguments**, not decoded by the service's schema.
- **No hash to ask the node for**: a module is fetched each start; `cache/`
  only keeps what ran.
- Sign-in is by a key in the vault; the hand-off from a browser is not built.
