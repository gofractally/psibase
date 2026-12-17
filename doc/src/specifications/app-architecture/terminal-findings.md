# The terminal app: findings

This page describes the terminal clients of psibase on this branch: the native terminal
client `clpsi` and the network's terminal page `cli.<network>`. It is a summary of what
the code and docs in the tree contain.

## Source

The terminal app is not in `avelsi-io/psibase`: no branch of that repository has
`rust/clpsi`, `rust/psibase_broker`, `packages/user/Cli`, `/cli/cli.wasm` views or
`client-plugins.md`. Everything below comes from this repository on the
`infra-doc-improvement` branch.

## What the terminal app does

An app's client logic is written once, as a client plugin (`/client/client-plugin.wasm`),
and runs under any host. A terminal screen is only a view. Each app that has a text screen
ships a terminal view, `/cli/cli.wasm`, which draws that app's screen and talks only to its
own app's client plugin.

- **`clpsi`** (`rust/clpsi`) is the user's interactive terminal client: the second host of
  an app's client side, beside the browser. It loads an app's client plugin and its terminal
  view, both plain wasm modules, and is the broker between them: it carries every message,
  enforces who may talk to whom, and owns the one event socket, the network, the user's keys
  and the terminal. Started with no command, it shows the network's landing page (the app
  `www`): sign in, and the user's apps as cards. It also drives apps with no view at all
  (`clpsi call`, `clpsi describe`, `clpsi session`) and runs an app's own commands
  (`clpsi <app> <command>`).
- **`cli.<network>`** (`packages/user/Cli`) is `clpsi` for a browser: the network's
  terminal page. It shows the same landing screen, uses the same keys and draws each app's
  screen with the same `/cli/cli.wasm` file `clpsi` loads from the app's site, byte for
  byte. A view runs as a wasm module in the page with the three imports of the wasm boundary
  (`psi.send`, `psi.log`, `psi.now_ms`) and cannot reach the page, the network or another
  view.

The relationship: the two share the apps' view files and the screen code. The page's shell,
`/cli-host.wasm`, includes `rust/clpsi/src/screen.rs` itself (by path, not copied), so
the frame, bars and reserved colour cannot drift. The page's navigation and view routing
(`packages/user/Cli/host/src/shell.rs`) is a port of clpsi's `tui.rs` and `views.rs`,
because clpsi's session code is written against its native driver (tokio, wasmtime, the
event socket, the vault process) and holds the broker itself. In the browser the broker is
the supervisor's.

## clpsi's commands

From `rust/clpsi/README.md`:

- `clpsi key import|generate|export|public|list`, `clpsi login <account>`,
  `clpsi logout`, `clpsi whoami`.
- `clpsi`: the landing page. `clpsi apps`: which apps have a client plugin and a terminal
  view. `clpsi <app>` (for example `clpsi tokens`): an app, full screen.
- `clpsi describe <app>`: methods, events and tables from the module's schema
  (`--typescript` gives the types a web view is checked with).
- `clpsi call <app> <method> [json]`: JSON in, JSON out.
- `clpsi session <app>`: lines on stdin: `call`, `wait`, `events`.
- `clpsi open <app> --headless`: a scripted terminal.
- `clpsi <app> <command>`: an app's own command; files named on the line count as chosen
  by the user.
- `clpsi send <amount> <token> to <name@network>`: a transfer to another network, finished
  on that network in the same run.
- `clpsi broker serve|status|stop`, `clpsi vault serve`.

Options include `-a <node>`, `--proxy unix:<socket>`, `--ca <directory>`,
`--dev <service>=<dir>` (load modules from a directory instead of the app's site),
`--local` and `--private`. State is under `~/.clpsi` (`$CLPSI_HOME`): `session.json`,
`keys/`, `cache/`, and a plugin's persistent tables under `<chain id>/<user>/<service>/`.

## Main components and structure

### Native client: `rust/clpsi`

| File | Role |
|---|---|
| `rust/clpsi/README.md` | The client's own documentation: commands, signing in, more than one network, the parts, the broker, the vault, the broker process. |
| `rust/clpsi/src/main.rs` | Command-line entry and subcommands. |
| `rust/clpsi/src/wasm.rs` | Runs a module under wasmtime (no component model, no WASI) with the `psi` imports and the three exports; a module importing anything else does not load. |
| `rust/clpsi/src/driver.rs` | The host's services behind the broker: GraphQL of the plugin's own service, subscriptions, transactions, questions, persistent tables, the screen. |
| `rust/clpsi/src/events.rs` | The one event socket (`x-events`). |
| `rust/clpsi/src/node.rs` | HTTP and WebSocket to the node. |
| `rust/clpsi/src/vaultd.rs` | The vault as its own process, `clpsi vault serve`, running `vault.wasm`. |
| `rust/clpsi/src/lock.rs`, `keep.rs` | The vault's lock and the passphrase clpsi keeps. |
| `rust/clpsi/src/brokerd.rs` | The broker as a process of its own, `clpsi broker serve`, and a terminal's side of the channel to it. |
| `rust/clpsi/src/screen.rs` | The frame around the view's region, questions, the reserved colour. Shared with the web terminal. |
| `rust/clpsi/src/tui.rs` | The terminal itself (crossterm), navigation, and the headless mode. |
| `rust/clpsi/src/views.rs` | View routing. |
| `rust/clpsi/src/reflect.rs` | `call`, `describe` and `session`: a plugin with no view, driven by its schema. |
| `rust/clpsi/src/apps.rs` | Where modules come from: the app's site, or `--dev`. |
| `rust/clpsi/src/files.rs` | The user's own files for an app: clpsi's chooser and the handles an app is given. |
| `rust/clpsi/src/signin.rs`, `handoff.rs` | clpsi's sign-in screen, and the terminal's half of signing in through the browser. |
| `rust/clpsi/src/networks.rs`, `across.rs` | More than one network in one home, and finishing a transfer on another network. |
| `rust/clpsi/src/appkeys.rs`, `outside.rs`, `pql.rs`, `refusal.rs`, `floor_record.rs`, `config.rs` | An app's key in the terminal; requests to hosts outside the network; compiling GraphQL text to pql; refusals of pushed transactions; the session's floor kept across commands; what clpsi keeps on the device. |
| `rust/clpsi/tests/` | Live tests: `pty_test.py`, `wallet_test.py`, `exchange_test.py`, `two_networks_test.py`, `sign_in_phase.py`, `landing_many_apps.py`, and echo test plugin and view. |

There is no `rust/clpsi/src/command.rs`.

### Shared crates

| Path | Role |
|---|---|
| `rust/psibase_broker/` | The broker policy, shared by every host, with no I/O (`src/broker.rs`), and the schema-driven JSON conversion (`src/reflect.rs`). clpsi links it; built for `wasm32-unknown-unknown` it is `supervisor.wasm` (`src/wasm.rs`). |
| `rust/psibase_vault/` | `vault.wasm`: holds the user's keys and signs; no imports at all. |

### Browser terminal: `packages/user/Cli`

| Path | Role |
|---|---|
| `packages/user/Cli/DEMO.md` | "The web terminal: clpsi in a page": how to try it, what was verified, what matches clpsi and what does not yet, shipped size, the parts, the one trust allowance, the user's files. |
| `packages/user/Cli/listing/appstore/listing.md` | The app's listing: a terminal in the browser that shows what clpsi shows in a real terminal. |
| `packages/user/Cli/ui/src/main.ts` | The page: xterm.js with its WebGL renderer, keys, pointer, paste, the browser's file chooser, and the supervisor's frame. |
| `packages/user/Cli/ui/src/shell.ts` | Drives `cli-host.wasm`; moves bytes between the shell and the views. |
| `packages/user/Cli/ui/src/link.ts` | The page's side of the supervisor's frame. |
| `packages/user/Cli/ui/src/module.ts` | Loads a terminal view (or a plugin's schema) as a module, with the same rules as `rust/clpsi/src/wasm.rs`. |
| `packages/user/Cli/ui/src/apps.ts` | Which apps the terminal offers: a fixed list of names whose sites serve `/cli/cli.wasm`. |
| `packages/user/Cli/ui/src/keys.ts`, `files.ts` | Keys and pointer; the user's files. |
| `packages/user/Cli/host/src/lib.rs`, `shell.rs`, `paint.rs`, `wasm.rs` | The shell, built as `/cli-host.wasm`: clpsi's `screen.rs`, the port of navigation and routing, and painting the grid as escape sequences for xterm.js. |
| `packages/user/Cli/ui/e2e/terminal.mjs`, `page.mjs`, `live/both-hosts.sh` | Browser tests, and a check that the same view files run in clpsi. |
| `packages/user/Supervisor/ui/src/host/shell.ts` | The browser host's rule for pages and the one allowance for the origin of the account `cli`. |

### Terminal views: `/cli/cli.wasm`

Each view is a Rust crate in the app's `cli-view/` directory, built for
`wasm32-unknown-unknown` and copied to the app's `client-plugin/dist/cli/cli.wasm`.
Crates with a `cli-view`:

- `packages/user/`: Bridge, Chat, Contacts, Exchange, Favor, Forum, Hosts, Invite, Ipfs,
  KeyNotes, Mail, Mailbox, Profiles, Symbol, Teams, Tokens, UnionVote, Www.
- `packages/system/`: Accounts, AuthSig, MultiAuth, VirtualServer.
- `packages/deprecated/EthBridge/cli-view`, `apps/eth-bridge/cli`, `examples/todo/cli`.

The top-level `CMakeLists.txt` builds Contacts, Www and Ipfs separately, builds the
`CLI_VIEW_APPS` list (Tokens, Symbol, Profiles, Bridge, Forum, Invite, Favor, Hosts,
Mailbox, Chat, Teams, Mail, Accounts), copies KeyNotes' one view to both of its apps, and
builds the web terminal's shell `cli-host.wasm`.

## How it fits the client-plugin architecture

- **`/client/client-plugin.wasm`**: the app's client side (state, logic, permissions,
  commands), the same bytes on every client. In clpsi it runs under wasmtime; in the browser
  it runs in the supervisor's host, as for every page.
- **`/cli/cli.wasm`**: the terminal view, run by clpsi and by `cli.<network>`.
- **`supervisor.wasm`**: the broker, the policy of who may talk to whom, one shared by every
  host (`rust/psibase_broker`). Every message crosses it: view to plugin, plugin to plugin,
  plugin to a host service, host to the vault. A view talks only to its own app's plugin.
- **`vault.wasm`**: keys and signing, in its own security domain: the origin
  `vault.<network>` in a browser, a separate process (`clpsi vault serve`) for clpsi. Only
  the broker can address it.
- **psio schema reflection** (`rust/psibase_broker/src/reflect.rs`): reads a module's schema
  back, so methods can be called with JSON, results and events shown as JSON, and the
  interface printed as text or TypeScript. It drives `clpsi call`, `describe` and
  `session`. In the web terminal, the supervisor's host gives the page the plugin's schema
  with the view's file, and the page converts a view's packed messages to the supervisor
  frame's JSON and back with the same code, so the supervisor's message path stays JSON.
- **The `cli` origin allowance** (`packages/user/Supervisor/ui/src/host/shell.ts`): a page
  reaches its own app's client plugin and no other, and the app is read from the page's
  origin, never from a message. For the origin of the account `cli`, and no other, a channel
  opened with `view: <app>` is that app's view. `cli` is the network's own client,
  installed at boot like the supervisor. The channel still acts as who `cli` is entered as.
  Signed without asking for such a channel: the named app's own actions and the pinned fuel
  refill; never a standing permission, never evidence, never an account-control service's
  action. Only that page is given the app's `/cli/cli.wasm`, the plugin's schema, and the
  user's own files for a plugin that asks. From any other origin a request that names a view
  is refused whole.

### Request path in the web terminal

view → shell (refused unless it is for the view's own app's plugin) → the supervisor's frame,
on a channel the page opened as that app's view → the broker → the plugin. Signing happens
where it does for every page: the supervisor's frame and the vault. No key and no token is
in the `cli` page. Signing in, out and switching accounts are the browser's own rounds;
clpsi's sign-in screen, hand-off and vault have no part in the page.

## Plugin handling

- **Loading.** A module is fetched when an app is first opened in a run, and kept by its
  hash. Plugins are loaded strictly on demand, with no prefetch and no plugin lists; the
  browser host likewise dropped the legacy supervisor's plugin loader, prefetch and plugin
  lists. Each app's `/cli/cli.wasm` in the web terminal is fetched when the app is first
  opened. Which apps are offered is found by asking each candidate site whether it serves
  `/cli/cli.wasm`, without starting a plugin.
- **Shared broker process.** A signed-in user's `clpsi open` (also `--headless`) is a
  terminal of that user's broker process, `clpsi broker serve`, started on demand by the
  first clpsi that finds none. The process holds the user's lock
  (`<home>/<chain>/<user>/broker.lock`), listens on
  `<home>/broker/<digest of chain and user>.sock`, and runs the broker, the plugins and the
  views. A terminal sends keys, pointer presses and its size, receives composed frames, and
  runs no wasm. The process stays for a grace (3 s) after its last terminal has gone. `--private`
  runs a broker of the process's own; a guest's session is always private.
  `clpsi call` and `clpsi session` are private too; attaching them is not built.
  Every attended terminal of a signed-in user (`clpsi open`) attaches to the one process,
  with one instance of each plugin, one event socket and one vault client for all of them;
  each terminal keeps its own screen, questions and navigation.
- **Terminal views vs `clpsi call` / `clpsi describe`.** A terminal view is a screen a
  person uses; `clpsi call`, `describe` and `session` drive the same plugin with no view,
  through its schema. A view reaches its plugin as an envelope routed by the broker;
  `clpsi call` reaches it through `Broker::request_as`, as the app's own view.
- **Web terminal limits.** What needs the user's confirmation is declined by the browser's
  host, as for every page, so a transaction that crosses apps shows its "not approved"
  sentence though nobody was asked. The page has no sign-in screen of clpsi's. App commands
  (`clpsi <app> <command>`) have no place in the page. One app asking another for the
  user's data is not brought to the front. Not tried in real Safari, a phone or Firefox.
- **Legacy coexistence.** The file name selects: `/plugin.wasm` is legacy,
  `/client/client-plugin.wasm` is the new kind, and the module's imports confirm. An app may
  ship both. A legacy plugin may call a client plugin; a client plugin never calls a legacy
  plugin, because legacy plugins block. Apps move one at a time.

## Cross-network calls

- A home has one network of its own (`session.json`) and may be signed in on others beside
  it, named by address (`clpsi login <account> --network <address>`; `whoami` lists all;
  `logout --network`).
- `clpsi send <amount> <token> to <name@network> [--from account@network]` sends on the
  network it leaves and receives the transfer on the other network as the person's own
  account there, in the same run. It shows where from, where to and what before anything is
  signed, and asks once. The bridge's full-screen view does the same after its own send: it
  asks the client to `carry` (`carry(network, seq, body) -> Carried { arrived, text }` in
  `psibase_client_plugin::term`), and clpsi asks the person once for that network.
- No plugin and no view has a call that reaches another network. On the other network,
  clpsi itself calls only that network's own `bridge` plugin, and only its `follows` and
  `receive_given`. If nobody is signed in there, nothing is tried there, and the person is
  told, with the link.
- **Browser limitation.** A carry in a browser host is not built: the web page is expected
  to finish a transfer in the other network's own window. Signing in on a second network
  through the browser is also not built; on a second network the key comes from
  `clpsi key import`. "Build cross-network carry for the browser" is an open task in
  `client-plugins.md`.

## Navigation paradigm

The terminal navigation paradigm is explicitly designated Vim-inspired. Whenever
an opportunity arises to navigate with a Vim paradigm—such as modes,
keybindings, buffer-style switching, or similar conventions—it should be taken.

## Related documentation

| Path | What it covers |
|---|---|
| `rust/clpsi/README.md` | The native terminal client: commands, signing in, more than one network, the parts, the broker, the vault, the broker process. |
| `packages/user/Cli/DEMO.md` | The web terminal: how to try it, verification, differences from clpsi, the parts, the `cli` allowance, files. |
| `packages/user/Cli/listing/appstore/listing.md` | The web terminal's listing for users. |
| `doc/src/specifications/app-architecture/client-plugins.md` | The design of client plugins and their hosts: the parts, the principles, the hosts, the terminal in a page (`cli.<network>`), the terminal's host as a process of its own, more than one network, legacy coexistence, what is built, open questions and open tasks. |
| `doc/src/specifications/app-architecture/client-plugins-finding-cleanup.md` | Checks of `client-plugins.md` against the code, with proposed edits. |
| `doc/src/specifications/app-architecture/plugins.md`, `supervisor.md` | The legacy component-model plugins and supervisor. |
| `packages/user/Supervisor/ui/src/host/shell.ts` | The browser host's page rule and the `cli` allowance, in comments. |
