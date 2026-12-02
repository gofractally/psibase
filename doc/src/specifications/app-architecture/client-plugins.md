# Client plugins and their hosts (design)

**Status: the direction of the client side, decided on 1 December 2026, partly built.** This
page records the design and the reasoning behind each decision, so that nobody has to
rediscover them. Where it disagrees with the [Plugins](plugins.md) and
[Supervisor](supervisor.md) pages, those describe the *legacy* plugins that most apps still
ship; this page describes what replaces them. What is built and what is not is listed at the
end and must be kept current.

![One client plugin, any view](../../_img/client-plugin-architecture.svg)

## The goal

An app's client logic is written once, as wasm, and runs under any host: a browser tab, a
terminal, later a native window or a server-side agent. A page or a terminal screen is only a
view. The test for any rule on this page: *would it still make sense with no browser?*

The proof is a second host. `clpsi` (`rust/clpsi`) is a terminal client that runs the same
client plugin bytes a browser will. If something can be done from a page and not from a
terminal view under the same rules, a principle is being broken somewhere.

## The parts and their names

| File at the app's domain | What it is | Runs under |
|---|---|---|
| `/client-plugin.wasm` | the app's client side: state, logic, permissions, commands. One per app; the same bytes on every client. | any host |
| `/` (HTML, JS, CSS) | the web view | a browser tab |
| `/cli.view.wasm` | the terminal view | `clpsi` |
| `/gui.view.wasm` | the native window view (future) | `gupsi` |
| `supervisor.wasm` | the broker: the policy of who may talk to whom. One, shared by every host (`rust/psibase_broker`). | inside every host |
| `vault.wasm` | holds the user's keys and signs | its own security domain |

"Plugin" alone does not say what it plugs into, hence *client plugin*. A view holds no logic.
`psibase` (the existing tool) stays the tool for one-off operator commands, below this layer;
`clpsi` is the user's interactive client.

## The principles

1. **The client plugin's API is the UI.** Everything that is data model, storage, permission,
   local state and front-end business logic is in the client plugin. Every user action is a
   method on it; every display need is answered by it. A web page, a terminal view and a native
   window then share one data source and one command path, and a generic tool can drive an app
   with no view at all (`clpsi call`, `clpsi describe`).
2. **A view talks only to its own app's client plugin.** No other app's plugin, no fetch, no
   query text, no socket, no credential. *Why:* whatever a view can do, any other view can do,
   and the broker can enforce it with one comparison.
3. **Every message crosses `supervisor.wasm`.** View to plugin, plugin to plugin, plugin to a
   host service, host to the vault: all are messages the broker carries, stamps and may refuse.
   Plugins never call each other. *Why:* one place enforces and can log every interaction
   between apps; a callee can be loaded on demand; plugins can be moved to other workers or
   processes; and there is no re-entrancy.
4. **Only the host touches the outside**, and only as the broker directs: the network, the
   screen, storage, the vault. A plugin or a view has nothing to reach anything else with: its
   only imports are `psi.send`, `psi.log` and `psi.now_ms`.
5. **Keys live in a vault that no app code can reach.** The vault is its own security domain
   running `vault.wasm`: in a browser the origin `vault.<network>`, for `clpsi` a separate
   process. Only the broker can address it.
6. **Events go to the plugin; a view is told that something changed.** The host owns the one
   socket; decoding, folding events into state and deciding what is shown are plugin work.
7. **Nothing above the host knows it is in a browser.** No origins, cookies, redirect URLs,
   popups or `localStorage` in a client plugin or its interface.

## The client plugin: a live state machine that never blocks

- **Live.** One instance per app for the signed-in user, kept for as long as the user is
  signed in. It is not created per call. (Legacy plugins are disposed after every call, to get
  a clean state after an aborted prompt or a failed transaction; with nothing blocking and
  nothing aborted mid-call, that reason is gone.)
- **Never blocks.** Messages in, messages out; every function returns at once. *Why:* a
  blocking call inside a browser needs synchronous XHR (deprecated; **nothing new may depend on
  it**) or stack switching (JSPI, not in every browser). A plugin that never blocks needs
  neither, on any host.
- **Async Rust inside.** Authors write `async fn`; a small single-threaded executor in
  `rust/psibase_client_plugin` runs each incoming request as its own task and wakes it when the
  reply it awaits is delivered. Several requests are in flight at once and Rust keeps each
  one's state. `.await` is visible on purpose: it marks where another task may run. (Why the
  await cannot be hidden inside a proxy: a reply can only arrive as a new call into the plugin,
  so the plugin must return to the host first; either the compiler remembers where it was,
  which is `async`, or the host does by switching stacks, which is JSPI.)
- **Typed proxies, psio packing.** An interface is declared once; a proxy packs the arguments
  (pssz), sends, awaits and unpacks: `symbol.price(name).await`. Authors never see
  serialization. The transport is one generic "send" and one generic "deliver".
- **Written like a service**, so front end and back end are one developer experience:

  | On the chain (service) | In the client (client plugin) |
  |---|---|
  | actions | methods |
  | tables with primary and secondary keys | the same declarations and calls; *transient* tables in linear memory, *persistent* tables kept by the host, one API (`.await` on each call) |
  | `emit().ui().name(args)` to sockets | `emit().name(args)` to its views |
  | a query answered at a block, then events | a read answered at a point, then events |
  | schema of actions, tables, events | schema of methods, tables, events (reflection drives `clpsi call`) |
  | `getSender` | `host.sender()` (who sent this message) and `host.origin()` (which view started the chain of messages) |

- **Every message carries its instance and request.** The broker drops a reply addressed to an
  instance that has ended or a request that timed out, so a plugin never sees a stale message.
  The sender and origin belong to the task handling a message, not to the plugin.
- **One user per broker (invariant).** Every plugin and view under one broker acts for the
  same user; a plugin for one user never exchanges a message with a plugin for another. A
  change of account is another broker with its own instances. So a plugin only ever asks
  *which app* is calling, never which user. The first message an instance receives, once, is
  `login(user, service, chain)`: the code is generic and is told its own name and network, as
  a service learns its name from `getReceiver`.
- **It can always rebuild from the node.** Linear memory is a cache. After a trap, an upgrade
  of the wasm, or a restart of the host, the plugin asks again. A flow that must survive that
  puts its progress in a persistent table.
- **No automatic rollback.** Tasks interleave, so a plugin records "asked for" and "confirmed"
  in its rows (a `Request` table) instead of relying on a transaction being undone. Between
  two awaits another task may have changed a row: re-check, or use the host's conditional and
  grouped writes.

### Every list is a connection

Whatever returns a list (a plugin's method, a table's range, a query to the node) follows the
GraphQL pagination protocol: `first` + `after` or `last` + `before`, opaque cursors, an answer
of `edges { node, cursor }` and `pageInfo`, a page size that is always given and capped. There
is no "all of them" and there are no counts (a count reads every row: a view says "100+").
*Why:* the node's rule is that linear scans are never an option and that lookups are open
while enumeration needs permission; the client must not reintroduce what the node refuses. A
plugin's working set is the pages its views have open, kept current by events.
(The node's own queries are still catching up with this rule: see "What is built".)

### Where a plugin's state comes from

`host.subscribe(query)`: the query goes over the one WebSocket to the node's `x-events`
service and is answered as of a block. Then one of three things is true, and a plugin and its
host must tell them apart:

- **Followed.** The node says it is subscribed and sends exactly that service's events from
  the next block on. The plugin folds each event into its tables and tells its views; nothing
  polls.
- **Answered, not followed.** The node is at its limit of subscribers: the answer is good and
  is shown, but no events come, and the node closes the socket with code 1013 shortly after.
  This is not a dropped connection. The *host* waits 30 to 60 seconds before asking again, for
  every plugin; a host that reconnects at once is the storm that close code exists to stop.
- **Broken.** A reset or a gap (the chain switched forks, or the node no longer has the blocks
  since the answer) means "query again"; a socket closed as too slow (1008) or lost is
  reopened on the ordinary schedule.

Reads a plugin does not keep (a page of history) are `host.query`, which returns the answer's
text. The plugin must know what block such an answer was read at, to tell whether it is behind
what its tables have reached: a service's query says so itself (tokens2 answers a root field
`headBlock` beside `history`, and the plugin reads the page again while that is behind). A
transaction is one push; its effect arrives as events. See [Events](events.md) and
gofractally/psibase#2311.

### One transaction across plugins

A plugin opens a transaction and adds actions **of its own service only**. It may pass the
handle to another app's plugin in a message, which adds its own service's actions; only the
opener submits. So "buy a symbol and pay for it" is one transaction built by two plugins, and
the rule that a plugin acts only on its own service holds.

### Asking the user

- **The user's own app acting on its own service asks nothing.** Being signed in means the
  host can have the vault sign.
- **A request about another app's data is shown by the app that owns the data, in its own
  view**, as with OAuth (only Google can explain what Slack is asking of Google Docs). The
  owning plugin saves the request in a persistent table and has the broker bring its own
  app's view forward; that view explains and takes the answer; the caller then gets the data
  and the permission is remembered and can be revoked there. The host's frame (in a terminal,
  drawn in a colour no view may use; in a browser, the address bar) says who asked and which
  app the user is now in. *Why saved:* in a browser this is a page navigation, and nothing in
  memory may be assumed to survive it.
- **`host.ask` is only for the host's own questions**, such as the vault's passphrase.
- **While the user decides, no caller's clock runs.** The broker holds the request that needs
  the decision, and tells its requester and every requester up the chain (to the view that
  started it) that their own waits are not timed meanwhile (`held`); when the decision is
  made each is a request between modules again, timed from then.

### The landing page is an app; signing in is the host's

- **The landing page is an app's view, as on the web.** The network's `www` has a client
  plugin and a view for each client, like any app. Signed out it shows the network, its head
  block ticking, "Sign in" and "Create an account"; signed in, the user's apps as cards. A
  client started with no app opens it, and one key always comes back to it. It is not host
  chrome: the host only says which apps it can open (`apps`), opens one (`open`), and frames
  whatever is in front.
- **A card is the app's own to say.** A client plugin may have the method
  `card() -> { title, lines, notice }` (a convention, documented in
  `rust/psibase_client_plugin/src/card.rs`; the successor of legacy `host:home/view`). The
  landing page's plugin asks each app's plugin for it through the broker; a plugin without it
  gets a card that is its name. A plugin answers `card` to its own view and to the landing
  page without asking the user (it is the user's own summary on the user's own home) and to
  nobody else. An app's events go to its own views only, so the landing page asks the cards
  again every second or two while it is looked at; a card is answered from what a plugin
  holds, with no request to the node.
- **What needs no account needs none.** A broker for nobody (the guest) gives every plugin
  `login("", service, chain)`; public reads work; nothing reaches the vault. The chain's head
  is a host subscription that asks nothing of any service (`host.subscribe_head`), so a
  plugin whose app has no service of its own can show that the network is alive. On a node
  that answers only whom it can tell apart, the host asks for a guest's token with a key it
  makes for the occasion (the user's keys have no part in it); such a node tells a guest of
  blocks only and closes the socket of one that asks a service's query, so the host does not
  send a guest's subscription: it fails as `not-signed-in`, paced like any that came to nothing.
- **Signing in is the host's own screen.** No view draws it and no module sees a key, a key
  file's path or a passphrase: a view asks for it (`sign_in`), and the host draws it, takes
  the key from its vault or from a file, asks the node whether that key is the account's, and
  on success ends the session and starts that user's (one user per broker). Signing out and
  signing in as somebody else go the same way.

## The wasm boundary

A client plugin and a view are plain wasm modules, not components:

```
imports (module "psi"):  send(ptr, len)       one packed envelope out; returns at once
                         log(ptr, len)
                         now_ms() -> u64
exports:                 alloc(len) -> ptr
                         deliver(ptr, len)    one packed envelope in; runs tasks until all wait
                         schema(out) -> len   methods, events, tables
envelope (pssz): { instance, request, in_reply_to?, from, to, method, body, … }
```

*Why not the component model:* with every message packed by psio and one way in and one way
out, WIT typing adds nothing; a plain module needs no WASI, no `cargo component`, and no
transpiling in a browser. The typed interface is the psio schema.

## The hosts

- **`supervisor.wasm`** is the policy and is the same code everywhere; a host only
  instantiates modules and carries bytes. That is what makes a browser, a terminal and a
  native window enforce the same rules.
- **`clpsi`**: full-screen terminal. It owns the frame around the view in front, the event
  socket, HTTP, storage under `~/.clpsi`, and its vault process. Keys in its vault are
  exportable to start with.
- **Browser** (not built): one code base, two modes chosen by feature detection.
  *Plan A,* a shared worker per signed-in user: one set of plugins and one socket for all of
  that user's tabs. *Plan B,* one elected tab (Web Locks and BroadcastChannel); the others
  relay; when it closes another takes over and plugins rebuild. Nothing may assume the host
  survives a navigation. Shared workers are recent on Chrome for Android (2026), and whether
  one worker is shared across a network's app subdomains must be tested per browser.
- **Signing in to `clpsi` with an account made by passkey in a browser** is a hand-off as
  `gh auth login` does: the terminal shows a code and opens the sign-in page; the page seals
  the account's active key to a one-time key and delivers it to a port on `127.0.0.1` (which
  is what stops a remote attacker who sends a victim the link and the code). Not built; a key
  file can be imported meanwhile.

## While legacy plugins exist

The file name selects (`/plugin.wasm` is legacy; `/client-plugin.wasm` is this), the module's
imports confirm, and a view's API decides which it talks to. An app may ship both. A legacy
plugin may call a client plugin. **A client plugin never calls a legacy plugin**: legacy
plugins block. Apps move one at a time; an app that a client plugin depends on gets a client
plugin first.

## What is built (keep this current)

On `bytemaster/head` as of 1 December 2026:

- `rust/psibase_client_plugin` (runtime), `rust/clpsi` (terminal host), the tokens2 client
  plugin and terminal view (`packages/user/Tokens2/client-plugin`, `cli-view`): live balances,
  paged lists, history, sending and settling transfers, tested against a node by
  `rust/clpsi/tests/wallet_test.py` (not in ctest).
- `rust/psibase_broker`: the broker as its own crate, linked by `clpsi` and built as
  `supervisor.wasm`; no question per transaction for a user's own view on its own service; one
  transaction across plugins.

Also on head, terminal only (every item is covered by `wallet_test.py` against a node):

- Client plugins for symbol, nft, sites and profiles, each in `packages/user/<App>/client-plugin`
  (interface in `api/`), and terminal views for symbol and profiles (`cli-view`).
- The tokens2 client plugin complete: the issuer's commands, a symbol bought in one transaction
  with its payment (through symbol's plugin), an icon (through sites'), ownership (through
  nft's), deposits and withdrawals, standing permissions for other apps with payments under
  them, another app's read of balances; and its terminal view with a screen or a command for
  each. `clpsi` shows a transaction that crosses apps with its arguments decoded by the
  services' schemas.
- `clpsi` as a shell: a home screen of the apps that have a terminal view, apps live in the
  background, a notice on the frame, `clpsi apps`, switching account (a new session).
- The vault as its own domain: `rust/psibase_vault` is `vault.wasm` (no imports), run by a
  separate process (`clpsi vault serve`) behind a unix socket; no module can address it; a
  plugin's transaction reaches it as a digest the broker released (`Broker::sign`).
- A decision about another app's data is shown by that app's own view: `host.present` /
  `host.dismiss`, the failure kind `needs-user`, the broker holding the caller's request and
  delivering the call once more. Built for profiles (the wallet asking for a display name).
- What a plugin asks its own service is opaque to the host and the broker: `host.query` and
  `host.subscribe` take a content type and bytes and give the answer's bytes (today GraphQL
  text and JSON; a compiled query with a packed answer is another content type). Query text
  and answer parsing are in one module per plugin.
- Failures carry a kind (`declined`, `chain`, `unknown-outcome`, `instance-ended`,
  `not-signed-in`, `host`, `needs-user`, `refused`); a subscription's end too (`no-place`,
  `lost`, `too-slow`, `reset`), and the wait before a full node is asked again is the host's.

On the branch `claude/clpsi-next` (terminal only; each covered by `wallet_test.py` and native
tests):

- tokens2's `request_permission` and `balances_of_user` are redirects to the wallet's own view
  (the same mechanism as profiles: a persistent request table, `host.present`, `needs-user`,
  the broker delivering the caller's request once more). The wallet's view explains the limits
  and takes the decision; a request can be decided in another run of the program; a decision
  waits on record until the app that asked has heard it. Nothing of tokens2 uses `host.ask`.
- The landing page as an app: `packages/user/Www/client-plugin` and `cli-view`; `card()` in
  the tokens2, profiles and symbol client plugins; `clpsi` with no app opens `www`, F1 comes
  back to it, Enter on a card opens the app; the head block ticks with nobody signed in. The
  host's sign-in screen (`rust/clpsi/src/signin.rs`): an account whose key is in the vault
  (the passphrase asked by the host), or an account name and a key file; a key that is not
  the account's, or an account that does not exist, is said in words. NOT built: signing in
  through the browser (the first entry of the screen, which says so) and creating an account
  from the terminal (the landing page says so). Where a chain's `www` has no client plugin
  and terminal view yet, clpsi shows its own list of apps as before.
- A caller's wait while a presentation is open: held, as said under "Asking the user".
- A subscription the node refuses, or whose answer the plugin cannot read, is no longer waited
  on forever: the plugin's sync state says `failed` with the node's word, reads that waited
  for the first answer fail with the kind `refused`, the plugin asks again at once and the
  HOST holds an app's next subscription back on a schedule (3 s, doubling, at most a minute)
  after one came to nothing. A stream a plugin lets go of is cancelled at the node (`cancel`).
- The vault takes both curves the chain's signature service accepts: P-256 (PEM) and secp256k1
  (PEM or WIF), keeping a secp256k1 public key's point in the form the key says; `clpsi key
  import` / `export [--pem|--wif]`. Signing in is signed through the broker like everything
  else (`Broker::sign_in`: for the broker's user, once). The exception had been made because
  no module is part of signing in; that is no reason for the vault to be reached any other way.
- A running instance learns that its module changed: clpsi compares what it started with what
  the app has now (the site's ETag makes that a request without a body when nothing changed;
  the SHA-256 of the bytes decides), every minute; a changed client plugin is started again
  as a new instance that rebuilds from the node, its view is started again, and the frame
  says so.

- tokens2's node queries are connections (landed in e74e0cce0 and 6dc0f9d60): `holdings`,
  `heldForMe`, `waitingForMe`, `waitingFromMe` and `ownedTokens`, with stored keys token-first;
  a view holds the first page of each list and knows how far it reaches. The client plugin's
  subscription is that first page, kept current by events; what is beyond it is read with
  `host.query` from the same connections. Two known shortcuts: a live view does not yet read
  past its first page (rows beyond it are a read at a block, asked again when a movement is
  taken, not folded with events), and `ownedTokens` still finds its rows by a bounded scan of
  nft, awaiting the decision on how tokens2 learns who owns a token.

Built but not exercised by any host: `supervisor.wasm`'s interface for a host that is not Rust
(`rust/psibase_broker/src/wasm.rs`); it does not yet carry `Broker::sign` or
`end_presentation`. Written and not wired to anything: the view API for a web page
(`client-plugin.ts`, on the side branch `claude/web-view-api`).

Not started: the browser host; moving the web wallet onto the client plugin; serving the
modules from packages (a script uploads them to a test chain: `tools/clpsi-demo`); the passkey
hand-off; `gupsi`.

Known shortcuts and gaps in the prototype:

- `clpsi` assembles and pushes transactions itself (the design gives that to client plugins
  for `transact` and `auth-sig`), and does not refill fuel as the legacy `transact` path does
  (`virtual-server`'s auto-fill): an account that only uses `clpsi` runs dry in the end.
- The client plugins that pack a service's actions are built for `wasm32-wasip1` with six
  inert WASI imports because the `psibase` crate needs them.
- Standing permissions have two stores while both kinds of plugin exist: the legacy plugin's (the
  browser) and the client plugin's persistent table (`clpsi`).
- The tokens2 client plugin keeps the first page of each list current by events; rows beyond
  it are read from the node at a block and not folded with events. A list goes on after the
  last key the plugin's view holds of it (its reach), one query a call. Its table of owned tokens
  is read again on a token's change, a movement and the user's own commands, not on a change
  of owner made elsewhere.
- Two `clpsi` of one user are two brokers; they share only the plugins' persistent tables
  (a file, written whole under a lock). One broker per user that others attach to is not built.
- A module's change is found by asking (a minute apart), not told by the chain: there is no
  notice of a site's file changing yet.

## Where legacy code departs from these principles

Recorded so that new work does not copy it: pages calling other apps' plugins and fetching
other services (principle 2 is a convention in legacy code, not enforced); supervisor
JavaScript calling non-host plugins by the name `"supervisor"`; keys held in the supervisor's
own origin; raw events relayed to a page; prompts as web pages reached by a redirect that
abandons the call; sessions as cookies; sign-in logic in TypeScript; synchronous XHR under
every legacy plugin call.
