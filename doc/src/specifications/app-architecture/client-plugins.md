# Overview of the Design: client plugins and their hosts

An app implements its client logic once, in a WebAssembly plugin. A web page and a
terminal screen are views of the same plugin. `clpsi` runs the same bytes as the browser.
The test for any design decision is: _would it still make sense without a browser?_

The design was adopted on 1 December 2026 and extended with schemas and live queries
on 17 December ([#2583](https://github.com/gofractally/psibase/issues/2583)).

## Dev Status

**The browser vault now holds the keys and signs, but transaction submission still
depends on the legacy [Supervisor](supervisor.md).** Even an app that uses only
client plugins needs the legacy `transact` plugin to submit a transaction in the
browser. The terminal (`clpsi`) submits without either legacy component.
The principles below describe the target design.

| Area / Component                                                                          | Status             | Notes                                                                                                                                                              |
| ----------------------------------------------------------------------------------------- | ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Shared broker](client-plugins/status.md#runtime-and-broker)                              | Implemented        | The browser and terminal build the same Rust code. A shared test suite for [behavioral parity](client-plugins/hosts.md#broker-behavioral-parity) is still planned. |
| [Terminal sign-in](client-plugins/handoff.md)                                             | Implemented        | Users can sign in to `clpsi` through the browser.                                                                                                                  |
| [Browser key custody and digest signing](client-plugins/hosts.md#the-vault)               | Implemented        | The vault holds the private keys and signs transaction digests (`ks/sign`). The broker enforces policy but does not sign.                                          |
| [Live queries](client-plugins/status.md#live-queries)                                     | Partly implemented | Profiles, Psi, Accounts and Contacts use live queries in both views. Plugin schemas support `Query`, but not yet `Mutation` or `Subscription`.                                              |
| [Browser transaction submission](client-plugins/browser.md#signing-and-the-legacy-bridge) | Legacy path only   | The broker coordinates actions, but `Supervisor.hostSubmit` still uses the legacy `transact` plugin to pack, hash and submit the transaction.                      |
| [Full-transaction signing in the browser vault](client-plugins/work.md#engineering-tasks) | Not implemented    | With `ks/sign-tx`, the vault would receive the full transaction from the broker, check it and compute the digest itself.                                           |
| [Browser confirmation](client-plugins/browser-status.md#consent)                          | Not implemented    | The browser host has no confirmation prompt, so it refuses transactions that require one.                                                                          |
| Desktop host                                                                              | Not implemented    | `gupsi` would run desktop app views outside the browser.                                                                                                           |

![One client plugin, any view](../../_img/client-plugin-architecture.svg)

## Read by topic

- [Plugin model](client-plugins/model.md) — lifetime, messages, schemas, live queries and block consistency.
- [Transactions](client-plugins/transactions.md) — shared actions, evidence, fuel, consent and signing.
- [Hosts and views](client-plugins/hosts.md) — browser and terminal integration, files, commands and sign-in.
- [What is built](client-plugins/status.md) — implementation, tests and gaps by subsystem.
- [Open work](client-plugins/work.md) — decisions, deferred observations and engineering tasks.

## The parts of an app (and their names)

An app publishes one client plugin and a separate view for each interface it supports.
Every view uses the same plugin.

| Component                  | Path on app domain           | What it is                                                      | Runs under          |
| -------------------------- | ---------------------------- | --------------------------------------------------------------- | ------------------- |
| Client plugin              | `/client/client-plugin.wasm` | The app's state, logic, permissions and commands.               | Any host            |
| Web view                   | `/`                          | A web page built with HTML, JS and CSS.                         | A browser tab       |
| Terminal view              | `/cli/cli.wasm`              | An interactive, full-screen terminal interface.                 | `clpsi`             |
| Desktop app view (planned) | `/gui.view.wasm`             | A graphical interface in a desktop window, outside the browser. | `gupsi` (not built) |

"Plugin" alone does not say what it plugs into, hence _client plugin_. A view holds no logic.
`psibase` (the existing tool) stays the tool for one-off operator commands, below this layer;
`clpsi` is the user's interactive client.

## Shared client infrastructure

Apps use these components without publishing them on their own domains.
Despite its name, `supervisor.wasm` is the broker, not the legacy Supervisor.

| Component                                             | What it does                                       | Browser                                                                                                         | Terminal (`clpsi`)                                   |
| ----------------------------------------------------- | -------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| [Broker](client-plugins/status.md#runtime-and-broker) | Routes messages and enforces who may talk to whom. | The host loads `supervisor.wasm`.                                                                               | `clpsi` links the same Rust code (`psibase_broker`). |
| [Vault](client-plugins/hosts.md#the-vault)            | Holds signing keys and signs transaction digests.  | A TypeScript site on `vault.<network>`.                                                                         | `vault.wasm` runs in a separate process.             |
| [Legacy Supervisor](supervisor.md)                    | Runs legacy plugins, including `transact`.         | Still required to [submit client-plugin transactions](client-plugins/browser.md#signing-and-the-legacy-bridge). | Not used.                                            |

## The principles

1. **The client plugin's API is the UI.** Everything that is data model, storage, permission,
   local state and front-end business logic is in the client plugin. Every user action is a
   method on it; every display need is answered by it. Web, terminal and desktop app views
   share one data source and one command path, and a generic tool can drive an app
   with no view at all (`clpsi call`, `clpsi describe`).
2. **A view talks only to its own app's client plugin.** No other app's plugin, no fetch, no
   query text, no socket, no credential. _Why:_ whatever a view can do, any other view can do,
   and the broker can enforce it with one comparison.
3. **Every message goes through the broker.** View to plugin, plugin to plugin, plugin to a
   host service, host to the vault: all are messages the broker carries, stamps and may refuse.
   Plugins never call each other. _Why:_ one place enforces and can log every interaction
   between apps; a callee can be loaded on demand; plugins can be moved to other workers or
   processes; and there is no re-entrancy.
4. **Only the host touches the outside**, and only as the broker directs: the network, the
   screen, storage, the vault. A plugin or a view has nothing to reach anything else with: its
   only imports are `psi.send`, `psi.log` and `psi.now_ms`.
5. **Keys live in a vault that no app code can reach.** The vault is its own security domain
   separate from the host. Only the broker can address it in the design.
   See [browser signing](client-plugins/browser.md#signing-and-the-legacy-bridge) for the current path.
6. **Events go to the plugin; a view's open queries are answered again.** The host owns the
   one socket; decoding, folding events into state and deciding what is shown are plugin work.
   A view declares what it needs as a query and gets a new answer whenever the answer changes
   (a live query; #2583, 2026-12-17: "A view declares what it needs as a query; the plugin
   answers from its memory and answers again when the answer changes"). It does not apply
   events itself and does not decide when to ask again.
7. **Nothing above the host knows it is in a browser.** No origins, cookies, redirect URLs,
   popups or `localStorage` in a client plugin or its interface.
8. **The broker must make the same decisions on every host.** Given the same state,
   inputs and capabilities, the broker must route messages, enforce permissions and
   require confirmation in the same cases. Keep policy in the shared Rust crate and
   test [behavioral parity](client-plugins/hosts.md#broker-behavioral-parity) across
   builds. Hosts need not run the same binary.
