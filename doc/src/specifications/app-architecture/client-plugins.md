# Client plugins and their hosts (design)

An app implements its client logic once, in a WebAssembly plugin. A web page and a
terminal screen are views of the same plugin. `clpsi` runs the same bytes as the browser.
The test for any design decision is: _would it still make sense without a browser?_

The design was adopted on 1 December 2026 and extended with schemas and live queries
on 17 December ([#2583](https://github.com/gofractally/psibase/issues/2583)).
See [app support](client-plugins/apps.md) for current availability. [Plugins](plugins.md) and [Supervisor](supervisor.md) describe the
legacy system that still ships alongside it.

![One client plugin, any view](../../_img/client-plugin-architecture.svg)

## Read by topic

- [Plugin model](client-plugins/model.md) — lifetime, messages, schemas, live queries and block consistency.
- [Transactions](client-plugins/transactions.md) — shared actions, evidence, fuel, consent and signing.
- [Hosts and views](client-plugins/hosts.md) — browser and terminal integration, files, commands and sign-in.
- [What is built](client-plugins/status.md) — implementation, tests and gaps by subsystem.
- [Open work](client-plugins/work.md) — decisions, deferred observations and engineering tasks.

## The parts and their names

| File at the app's domain     | What it is                                                                                               | Runs under                                                              |
| ---------------------------- | -------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `/client/client-plugin.wasm` | the app's client side: state, logic, permissions, commands. One per app; the same bytes on every client. | any host                                                                |
| `/` (HTML, JS, CSS)          | the web view                                                                                             | a browser tab                                                           |
| `/cli/cli.wasm`              | the terminal view                                                                                        | `clpsi`                                                                 |
| `/gui.view.wasm`             | the native window view (future)                                                                          | `gupsi`                                                                 |
| `supervisor.wasm`            | the broker: the policy of who may talk to whom. One, shared by every host (`rust/psibase_broker`).       | inside every host                                                       |
| Vault                        | holds signing keys and signs                                                                             | [browser origin or terminal process](client-plugins/hosts.md#the-vault) |

"Plugin" alone does not say what it plugs into, hence _client plugin_. A view holds no logic.
`psibase` (the existing tool) stays the tool for one-off operator commands, below this layer;
`clpsi` is the user's interactive client.

## The principles

1. **The client plugin's API is the UI.** Everything that is data model, storage, permission,
   local state and front-end business logic is in the client plugin. Every user action is a
   method on it; every display need is answered by it. A web page, a terminal view and a native
   window then share one data source and one command path, and a generic tool can drive an app
   with no view at all (`clpsi call`, `clpsi describe`).
2. **A view talks only to its own app's client plugin.** No other app's plugin, no fetch, no
   query text, no socket, no credential. _Why:_ whatever a view can do, any other view can do,
   and the broker can enforce it with one comparison.
3. **Every message crosses `supervisor.wasm`.** View to plugin, plugin to plugin, plugin to a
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
