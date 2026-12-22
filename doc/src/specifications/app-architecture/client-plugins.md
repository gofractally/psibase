# Client plugins and their hosts (design)

**Status: the direction of the client side, decided on 1 December 2026, partly built.** This
page records the design and the reasoning behind each decision, so that nobody has to
rediscover them. Where it disagrees with the [Plugins](plugins.md) and
[Supervisor](supervisor.md) pages, those describe the *legacy* plugins that most apps still
ship; this page describes what replaces them. What is built and what is not is listed at the
end and must be kept current.

**Extended on 17 December 2026 (gofractally/psibase#2583):** a plugin's interface is a schema,
and a view reads through live queries. The passages changed for that say so and name their
source; everything else stands as decided.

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
| `/client/client-plugin.wasm` | the app's client side: state, logic, permissions, commands. One per app; the same bytes on every client. | any host |
| `/` (HTML, JS, CSS) | the web view | a browser tab |
| `/cli/cli.wasm` | the terminal view | `clpsi` |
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
6. **Events go to the plugin; a view's open queries are answered again.** The host owns the
   one socket; decoding, folding events into state and deciding what is shown are plugin work.
   A view declares what it needs as a query and gets a new answer whenever the answer changes
   (a live query; #2583, 2026-12-17: "A view declares what it needs as a query; the plugin
   answers from its memory and answers again when the answer changes"). It does not apply
   events itself and does not decide when to ask again.
7. **Nothing above the host knows it is in a browser.** No origins, cookies, redirect URLs,
   popups or `localStorage` in a client plugin or its interface.

## The client plugin: a live state machine that never blocks

- **Live.** One instance per app for the signed-in user, kept for as long as the user is
  signed in. It is not created per call. (Legacy plugins are disposed after every call, to get
  a clean state after an aborted prompt or a failed transaction; with nothing blocking and
  nothing aborted mid-call, that reason is gone.)
- **Never blocks.** Messages in, messages out; every function returns at once. *Why:* a
  blocking call inside a browser needs synchronous XHR (deprecated; **nothing new may depend on
  it**) or stack switching (JSPI). A plugin that never blocks needs neither, on any host.
  (JSPI, as checked on 2026-12-16: in Chrome 137, Firefox 153 and Safari 27 and later, the
  last since September 2026 and on an iPhone only with iOS 27; absent in Safari and iOS 26 and
  older. So "no browser can" is not the reason. The reasons that hold whatever a browser
  supports are the others on this page: every message crosses the broker, there is no
  re-entrancy, the instance is live, and a plugin's imports are three.)
- **Async Rust inside.** Authors write `async fn`; a small single-threaded executor in
  `rust/psibase_client_plugin` runs each incoming request as its own task and wakes it when the
  reply it awaits is delivered. Several requests are in flight at once and Rust keeps each
  one's state. `.await` is visible on purpose: it marks where another task may run. (Why the
  await cannot be hidden inside a proxy: a reply can only arrive as a new call into the plugin,
  so the plugin must return to the host first; either the compiler remembers where it was,
  which is `async`, or the host does by switching stacks, which is JSPI.)
- **Typed proxies, psio packing.** An interface is declared once; a proxy packs the arguments
  (pssz), sends, awaits and unpacks: `profiles.profile(account).await`. Authors never see
  serialization. The transport is one generic "send" and one generic "deliver".
- **Written like a service**, so front end and back end are one developer experience:

  | On the chain (service) | In the client (client plugin) |
  |---|---|
  | actions | methods |
  | tables with primary and secondary keys | the same declarations and calls; *transient* tables in linear memory, *persistent* tables kept by the host, one API (`.await` on each call) |
  | `emit().ui().name(args)` to sockets | `emit().name(args)` to its views |
  | a query answered at a block, then events | a live query: answered as of a block, and again whenever the answer changes (#2583) |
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
GraphQL pagination protocol: `first` + `after` or `last` + `before`, an answer
of `edges { node, cursor }` and `pageInfo`, a page size that is always given and capped. A
cursor is the list's key, typed, never text: a transfer's number for history, the address for
a list of addresses, bytes where the key is internal (the owner, 2026-12-17: "sounds good, add
if necessary and merge as needed"; gofractally/psio#31; this replaces "opaque cursors"). There
is no "all of them" and there are no counts (a count reads every row: a view says "100+").
*Why:* the node's rule is that linear scans are never an option and that lookups are open
while enumeration needs permission; the client must not reintroduce what the node refuses. A
plugin's working set is the pages its views have open, kept current by events.
(The node's own queries are still catching up with this rule: see "What is built".)

### The interface is a schema; a view reads through live queries

Decided 2026-12-17, gofractally/psibase#2583, whose body is the record. What of it is built
is under "What is built".

- **A client plugin publishes one schema, and that is its whole interface.** `Query`: what a
  view can read; a view declares what it needs as a query, the plugin answers from its memory
  and answers again when the answer changes. `Mutation`: what a view, or another app's plugin,
  can ask it to do; for the app's own view the plugin opens a transaction, adds its service's
  action and submits; for another app's plugin it adds its action to the transaction that
  caller has open. A plugin only ever adds actions of its own service. `Subscription`: the
  events the plugin sends its views. (The owner, 2026-12-17: "the client-plugin needs an
  interface to other client-plugins and the mutation could be just the way to express 'add
  action'".)
- **Two schemas per app:** the query service's, on the node; and the client plugin's, which
  also has the fields the plugin derives and the fields it resolves from other apps' plugins
  (a contact's name, a profile's picture). Each field says which of the three it is.
- **Asking is explicit.** `hasPermission` is a query. `requestPermission(what, why)` and
  `requestPayment(invoice)` are mutations that carry everything the person needs to decide. A
  query never causes a prompt. (The owner, 2026-12-17: "a request permission is a legit
  mutation, the query is 'has permission'".)
- **Each field states who may call it:** the app's own view, another app, or anyone. The
  broker refuses before the plugin runs.
- **Every lookup by key has a list form**, so a page of rows is one request: capped, answered
  in the order asked, a miss null at its index. (The owner, 2026-12-17: "the query service
  should allow batch queries, vs individual point queries".)
- **Queries are prepared when a view is built; bytes travel as bytes.** A view ships each
  query as prepared bytes with the types of its variables and of its answer; nothing parses or
  compiles a query at run time, and neither a query nor an answer is text on the way. JSON is
  a convenience at the last step only. (The owner, 2026-12-13: "within Home and the Supervisor
  we never use JSON or Hex... the only time pssz should go to json is at the final GUI display
  layer"; 2026-12-10: "keep things in binary when passing around, and especially going to the
  network".)
- **One answer says three things beside its bytes:** the block it is as of; `pending`, that it
  includes what the user did and the chain has not yet said; and `followed`, whether the node
  sends the plugin its service's events now.
- **The same queries serve the web page and the terminal view.** The pattern is proven only
  when both work. (The owner, 2026-12-16: "it will be proven when the CLI also works in this
  new model".)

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
  Meanwhile nothing is read because time passed: a live query's answer says it is not
  followed, and data is read again when the person acts or navigates. (The owner, 2026-12-17:
  "if the server runs out of websocket room; then the client needs to revert to a refresh on
  action/navigation rather than live updates"; and, by board reply the same day: "Yes, keep
  the spaced retry; data still refreshes only when the person acts or navigates.")
- **Broken.** A reset or a gap (the chain switched forks, or the node no longer has the blocks
  since the answer) means "query again"; a socket closed as too slow (1008) or lost is
  reopened on the ordinary schedule.

Reads a plugin does not keep (a page of history) are asked of the node as compiled queries
and answered packed (`host.query_as` with the compiled content type; `host.subscribe_pql` on
the event socket), not as query text answered as JSON (#2583, 2026-12-17: "Queries are
prepared when a view is built; bytes travel as bytes"). `host.query`, which sends text and
returns the answer's text, is what most plugins still call: it is not the end state, and
nothing new is written on it. The plugin must know what block such an answer was read at, to tell whether it is behind
what its tables have reached: a service's query says so itself (tokens answers a root field
`headBlock` beside `history`, and the plugin reads the page again while that is behind). A
transaction is one push; its effect arrives as events. See [Events](events.md) and
gofractally/psibase#2311.

### One transaction across plugins

A plugin opens a transaction and adds actions **of its own service only**. It may pass the
handle to another app's plugin in a message, which adds its own service's actions; only the
opener submits. So "give a token an icon" (the file stored by sites' plugin, the icon set by the
wallet's) is one transaction built by two plugins, and
the rule that a plugin acts only on its own service holds.

### Evidence in a transaction

A service may accept an action only if the transaction carries *evidence*: a claim that one
of the chain's verify services checks against a proof before any action runs (a finality
proof of another chain, a receipt's inclusion). The claim sits among the transaction's
claims and its proof at the same place among the proofs, as the signer's key and signature
do. A client plugin adds it with `host.submit_with(actions, evidence)`
(`Transaction::evidence(verify_service, claim, proof)`), and these rules hold on every host:

1. **Which verify service is the host's to say, from the chain.** A plugin of app `a` may
   name `a`'s own account, or an account that ONE installed package INSTALLS AS A SERVICE
   together with `a`'s own service (both are among that package's `services` and its
   `accounts`) where that package's owner is the account that owns `a` (the `packages`
   service's installed packages; the owner by `auth-delg`). **A package that only NAMES
   accounts never counts** (gofractally/psibase#2461): `ReservedNames` lists a thousand
   accounts, every app and every verifier among them, and installs none as a service; read
   as an app's package it would make every account in it one package with every other. The
   ownership half matters:
   `packages.postinstall` records what its sender says under the sender's own name, so only
   the owner of an app speaks for it. And a package's row is of the day it was installed:
   such an account is allowed only if its owner NOW, read from `auth-delg`, is still `a`'s
   owner AND its auth service NOW, read from `accounts` (`getAccount(accountName) {
   authService }`), is `auth-delg`: that service answers an owner row whether or not the
   account still uses it, so a row alone does not prove control, and the same holds for
   `a`'s own owner (an account with no owner there is not allowed). Nothing is cut: a package that
   installs more than 64 services beside the app gets no list at all, every evidence of
   that app is refused, and the client says why. The broker has no I/O: the host reads the list
   (`Broker::set_allowed_verifiers`; the broker asks for it with the host call `verifiers`
   and the transaction waits) and the broker refuses anything else. With no list, every
   evidence is refused. The chain's key verifiers (`verify-sig`, `verify-k1`, `verify-r1`,
   `verify-br1`) are refused whatever a package lists. That list is the `psibase` crate's
   allowed verifiers of every key type (`KeyType::allowed_verifiers`,
   `rust/psibase/src/verifier.rs`; a test in `clpsi` holds the two together). A new key
   type is added to it in the same change as its verifier.
2. **Only on a transaction that needs no question: the view that started it is the opener's
   app's, and every action is the opener's app's or was added by its own service's plugin
   with its word that the user allowed it** (`add_allowed`, gofractally/psibase#2463). A
   transaction under a standing permission (`submit_under`) carries none, and one with
   evidence that would need the user's word (another app's view started it, or it holds
   another app's action that nobody said the user allowed) is refused, not asked about.
   Evidence authorizes nothing by itself and names no sender: it is consumed only by an
   action that recomputes the claim and requires it. There are two doors:
   - `submit_with`: the plugin's own transaction of its own service's actions, with its own
     evidence.
   - **`SharedTransaction::evidence(verify_service, claim, proof)`** (the host call
     `tx_prove`): a piece ATTACHED to a shared transaction, and no action with it. Who may
     attach is who may add (`tx_add`): the opener, or a plugin serving a request the opener
     made for that transaction; the handle alone is not enough. **Each piece is the
     attaching plugin's**: the broker stamps it with that plugin's app (`Submit.evidence_by`;
     a plugin cannot say whose a piece is) and rule 1 is applied for THAT app, so a plugin
     that was handed a transaction brings only what its own package's verify service checks,
     and the opener cannot name the other package's verifier itself. This is how one app's
     action carries a proof another app's verify service checks: bridge's plugin opens its
     transaction with `bridge.receive(...)` and hands it to relay's plugin, which attaches
     `verify-rly`'s claim, as an exchange hands its transaction to the wallet for a deposit.
   - **Attached evidence needs no question**, because it adds no action: the transaction is
     still only the page's own app's actions, which are signed unasked with or without a
     proof.
   - **Attached evidence and another app's ACTION cannot share one transaction.** A joiner
     that adds an action (the wallet's `deposit_into`, `accept_into`) makes the transaction
     cross apps: it then has to be confirmed or be under a standing permission, and with
     evidence it is refused. An app that needs both does them in two transactions.
   The bounds of rule 3 are the transaction's, over everybody who attaches.
3. **Bounds, in the contract, checked by the broker and again by the host before it signs:**
   at most 8 pieces in a transaction; a proof at most 1 MiB; the proofs of one transaction at
   most 1 MiB together; a claim 1 to 64 bytes (`host::MAX_EVIDENCE`, `MAX_PROOF`,
   `MAX_PROOFS_TOTAL`, `MAX_CLAIM`). **A host's signer may take less, and a plugin author
   should size a proof for the smallest:** in the BROWSER, until signing is the vault's,
   the key store signs through the legacy `transact` plugin, whose `add-evidence` takes a
   proof of at most **262,144 bytes** (256 KiB) and the claims AND proofs of one
   transaction together at most **1,048,576 bytes** (`open_tx_table.rs`, `add_evidence`;
   `host/consent.ts`, `SIGNER_MAX_PROOF`, `SIGNER_MAX_EVIDENCE_BYTES`). So four proofs of
   256 KiB, which the contract allows, are four bytes of claims too many in a browser. The
   browser host refuses what is over either in its own words ("more than this browser's key
   store signs with") before the transaction is started; the terminal signs up to the
   contract's bounds. The bounds are the client's because a node does not
   bill a proof to the sender today (gofractally/psibase#2367): a proof is checked in a
   context of its own under the node's proof watchdog (`ForkDb.hpp`, `proofBC.verifyProof`;
   `BlockContext::verifyProof`), while `transact` bills the packed transaction's bytes,
   which hold the claims and not the proofs, and the transaction's own time
   (`Transact.cpp`, `useNetSys` / `useCpuSys`). For the same reason the fuel app is asked
   nothing about evidence: a quote for a charge the chain does not make would mislead.
4. **Opaque.** The claim and the proof are the plugin's bytes. No host interprets them and
   they have no part in which keys sign: claims = the signer's key claim, then the
   evidence's claims; proofs = the signature, then the evidence's proofs; in the plugin's
   order. What is signed is the transaction with those claims.
5. **The signer's key claim always comes first.** An auth service finds the signer's claim
   among the transaction's claims, so evidence never stands where it would be: a
   transaction WITH evidence always has the signer's key claim at claim 0. An account
   whose auth service asks for no key (`auth-any`) therefore sends no evidence through the
   browser host (its transactions without evidence are signed as before); if an app must
   take evidence from such an account, that is a case to design, not one that works by
   accident.

### Fuel

*What storage costs* is asked of the same plugin by any other: `vserver`'s client plugin has
`disk_cost(bytes)`, which answers the price now, written with the billing token's decimals
and label (`0.0153 psi`), of taking that many billed bytes of objective storage from the
market. A plugin can query only its own service, so this is how one shows a price before the
user stores something. A transaction is charged once, for the net of the rows it adds and
removes, and a row is billed what the node counts it as: with `n = key + value`,
`n + 12 + n*n/256` up to 178 bytes and `n + 136` above (`psibase::storage_cost`; the resource
service's `rowCost` query works it out and `storageCost` says the three numbers;
gofractally/psibase#2509). Bytes an account stores are
taken from its reservation first and cost nothing then; freeing storage pays no tokens: the
bytes return to the account's reservation (gofractally/psibase#2445). The same plugin's
`quote(bytes)` says the price in its three parts (the curve's, the network's surge, the
account's own surge) and what giving reserved disk back pays; `overview()`, `holding()`,
`history()`, `reserve(bytes)` and `give_back(bytes)` are what `vserver`'s page and terminal
view show and do (`packages/system/VirtualServer/client-plugin/README.md`).

A network bills every transaction to the account that sends it, from that account's fuel
(tokens the resource service holds for it). Keeping it up is client work, and it is the
resource app's own: **before a transaction is signed the broker asks the fuel app's client
plugin** (`top_up(tx)`) whether it adds anything. If the user has auto-fill and their fuel is
low, that plugin adds its service's `refresh_res` and has the wallet's plugin add the transfer
into the user's fuel (`tokens.refuel`: a plugin adds only its own service's actions), both to
a handle the broker holds; they go first in the transaction. *Which app is asked* is a host
setting (the resource service's name, `vserver`; `clpsi`: `$CLPSI_FUEL_APP`), not something a
plugin or a view can say. *The user is not asked about what is added:* their auto-fill setting
on the device is their word for it, and whether a transaction needs their approval is decided
by what was asked for before anything was added. The plugin has a few seconds; if it fails, is
late or does not exist, the transaction goes on as it was: keeping fuel up never fails the
transaction it travels with. A transaction the chain refuses for want of fuel fails with the
kind `out-of-fuel`.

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
- **Under the dock, the owning app's approval page is put on top and the call is held.** (The
  owner, 2026-12-08: "in root home.app then home just loads token iframe on top and there are
  no redirects through bridge and back.") A request made on a docked page's channel is one for
  which another app's view CAN be shown: the supervisor tells the dock whose plugin asks and
  that plugin's id for its record, and holds the caller. The dock puts that app's own approval
  page in a slot of its own; the address is the dock's (the app from the supervisor's word, a
  fixed path, the id, the dock's account) and the dock draws only the bar over it. When the
  owning plugin says the decision is made the page comes down and the call is answered. If the
  person closes it, the supervisor only relays the close to the owning plugin and keeps no
  decision of its own: the call that waited is answered with that PLUGIN's own refusal. One at
  a time. Nobody navigates. (`Supervisor/ui/src/host/host.ts:1344-1361` at `243cf76d99`, with
  `dock-present` sent at `:1359`; the release at `:1421-1430`; the close at `:607-617`.)
- **For a page on a host of its own in a browser, a request made for another app's page
  comes back to that page, with its id.** (This was "in a browser ... always"; it is narrowed
  by the dock, above; `host.ts:1362-1384` at `243cf76d99`.) The user is looking at the asking
  app's tab, and a page cannot bring another app's page to the front. So there `present`, asked while serving a chain of requests that
  ANOTHER app's page started (the broker's stamp of the origin is not the plugin's own app),
  is never a presentation, whether or not a page of the asked app happens to be open: the
  broker records nothing and holds nothing for it, by any answer of the host or none
  (`Broker::set_presents_own_only`, which `supervisor.wasm` sets), the plugin hears at once
  that its view was not shown, and its `needs-user` with the id is the asking page's answer
  at once. The asking page then sends the user to the asked app's own page with that id.
  Open pages of the asked app are TOLD that a request waits, as a HINT: an event of the
  host's own (`host:request-waiting`, a name no plugin's event is passed on under) carrying
  the asked plugin's own route, the id, and who asked as the broker stamped it; no text,
  title or address of the asker's. A page may say so ("a request from shop is waiting"); it
  is not `present`, and **a page that navigates on a hint has let another app steer the
  user's wallet**. Bringing a view to the front from another app's page is not built. A
  chain the asked app's OWN page started is a real presentation there as everywhere: held
  until `dismiss`. The terminal presents across apps (it can bring a view to the front). A
  plugin does not know which host it is under: the difference is only in what `present`
  answers.
- **A plugin awaits `present` before it refuses its caller.** Then the refusal is sent
  knowing whether a view is being shown. **Nothing is replayed without a decision.** A
  presentation the HOST ends with nothing decided (the view could not be shown: the browser's
  glue says so when the host answers `present` with an error, the terminal when nobody is
  there; or, in the terminal, the user left the view or the terminal is gone) delivers
  NOTHING to the plugin again (`Broker::presentation_undecided`): a refusal sent afterwards
  is the caller's answer at once, and one that was parked is released to the caller as the
  plugin sent it, once. The call is delivered once more in ONE case: the plugin's own
  `dismiss`, which says a decision was made, so that its answer now is another (the data, or
  `declined`).
- **`host.ask` is only for the host's own questions**, such as the vault's passphrase.
- **While the user decides, no caller's clock runs.** The broker holds the request that needs
  the decision, and tells its requester and every requester up the chain (to the view that
  started it) that their own waits are not timed meanwhile (`held`); when the decision is
  made each is a request between modules again, timed from then.

### The user's own files

A client plugin and a view have no file system (principle 4: only the host touches the
outside). A file of the device reaches an app in one way: **the user chooses it in the
HOST's own chooser, and the plugin is given a number that stands for it.** These are host
services of a client plugin (`psibase_client_plugin::host`); a view has none of them, and
asks its plugin.

| Service | What it does |
|---|---|
| `pick_files(PickOptions { title, multiple, files, folders }) -> [Picked]` | the host shows its chooser; the answer is what the user chose there, each `Picked { handle, name, path, size }`. A chosen FOLDER comes as the plain files beneath it, `path` being the folder's name and the names down to the file (`site/css/main.css`). Nothing chosen: an empty list |
| `file_info(handle) -> Picked` | the same record again |
| `read_file(handle, offset, length) -> bytes` | at most 4 MiB a call (`host::MAX_READ`), fewer where the file ends. A plugin reads in pieces and keeps none: a file may be gigabytes |
| `save_file(suggested_name) -> Picked?` | the host asks the user where a file is to be kept; none: nowhere. Of the app's proposal only a name is taken |
| `write_file(handle, offset, bytes)`, `finish_file(handle)` | the file's bytes, in pieces; until `finish_file` they are beside the place under a name that says it is a part (`.<name>.part`), then the file takes its name and the handle is over |

**The rule, which every host keeps** (in `clpsi`: `rust/clpsi/src/files.rs`, `Grants`):

1. **An app never names a file.** No service takes a path, and no answer contains one: a
   plugin knows a name, a place beneath what was chosen, a size and a number. There is no
   starting directory an app can say either: the chooser opens where the user is (the
   terminal's current directory, then wherever they last chose).
2. **A handle is good for exactly what the user chose**, for the app whose plugin was given
   it, while the host's session lasts. Any other number is refused in the same words
   ("that is not a file you chose for this app"), whether it was never given or was given to
   another app. Nothing is kept across sessions.
3. **A chosen folder is the plain files that were beneath it when it was chosen.** Links are
   not followed (a link out of the folder brings nothing in); names that begin with `.` are
   left out unless the user had the chooser show them; a file that was replaced by a link
   afterwards is not read. At most 65,536 files, 32 folders deep.
4. **What was chosen to be read is not written, and the reverse.**
5. **The chooser is the host's own screen**, as signing in is: no view draws it, and it is
   shown in the host's colour with the name of the app that asked. It is shown only for a
   request that the app's OWN view started, at the terminal whose view asked (as a question
   is): a plugin acting of its own accord, or serving another app's request, is refused, and
   no chooser comes up under another app's page. Where nobody is at a screen the refusal is
   the host's own (`needs-user: no-terminal`), never an empty choice.
6. **Naming a file on the host's own command line is choosing it.** `clpsi <app> <command>
   <file>…` (below) takes each named file or folder as chosen by the user, and they are what
   the plugin's next `pick_files` answers, once; `-o <file>` likewise answers its next
   `save_file`. The plugin sees handles, as ever.

*The terminal's chooser* (`files.rs`, `Picker`): one directory at a time, folders first, with
sizes; ↑ ↓ PageUp PageDown Home End move, → or Enter opens a folder, ← goes up; what is typed
filters the list, or, once it has a `/` or begins with `~`, is a path that Tab completes as
far as the names agree and Enter goes to (a folder) or takes (a file); Space marks (several,
across folders; a folder is marked whole, and the first row of a chooser that takes folders
is "this folder, whole"); Enter takes what is marked, or the file the arrow is on; Ctrl-T
shows the names that begin with `.`; Esc clears what is typed, then leaves with nothing
chosen. Keeping a file is the same screen with a name to type; a file that is there is
replaced only after Enter was pressed a second time.

*In a browser* the same six services are answered by the browser's own chooser: the file
input and a drop (`pick_files`; the browser's `File` objects stay with the page that showed
the chooser and are read with `slice`), and a download (`save_file`). **Built for the
network's terminal page** (`cli.<network>`, below under "The hosts"), which is the one page
that is the client's own: the supervisor's host asks that page, the page shows ITS OWN
question first, in the client's colour and naming the app, and opens the browser's chooser
on the user's Enter (a browser shows one only inside the user's own key press); files
dropped onto the terminal while that question is open are what was chosen. A handle is the
host's own number, good for the app it was given to while that page is open; another number
and another app's are refused in the same words (`host/host.ts`, FILES;
`host/shell.test.ts`). **Not built for an app's own page:** there the host still answers "no
such method", and a
web page hands its plugin a file's bytes itself (the ipfs plugin's `upload_hash` /
`upload_send` take them from the page), which works because a page CAN read a file the user
gave it. That path stays; the one to move to is the plugin pulling from the host, because
then a terminal view, a page and a script use the same plugin methods, the view is not in
the path of the bytes, and the rule above is the host's on every client. A host without
these services answers "no such method", and a plugin says so in words.

(`term.file(path)`, a VIEW's request for the bytes of a file whose path the user typed into
the view, is older and is not this: the view names the path. It is bounded to 512 KiB of a
plain file and is used by the wallet's icon form and the contacts' import. It should be
replaced by a plugin's `pick_files`; until then, in `clpsi`, a view is trusted with what its
user types into it. The network's terminal page does not read a path at all: there the same
request brings up the client's question and the browser's chooser, and the view is given the
bytes of what the user chose, whatever was typed.)

### What an account is called

An account is a 64-bit number. A name that compresses into 55 bits is read back from its
number alone. Every other name is HASHED: the number does not give the name back, its own
text is `#` and 13 characters (`#jjd2ptpohohaa`), and the spelling is kept only in the
account's row in Accounts. So **a plugin holds numbers and compares numbers, and asks for
text only to word something for a person.** A sentence worded from a hashed number reads
"only @#jjd2ptpohohaa moves it"; an account's text compared with the user's name is unequal
for the user's own account when it is hashed. These are host services of a client plugin
(`psibase_client_plugin::host`); a view has neither, and asks its plugin.

| Service | What it does |
|---|---|
| `account_names(numbers: [AccountNumber]) -> [String]` | what each account is called, in the order asked. At most 64 numbers a call (`names::MAX_ACCOUNT_NAMES`): more is refused (a failure of the kind `host`) and nothing is asked of the node. A number whose name is read from it is that name, with no request. A hashed one is the spelling Accounts stores for it; a numbered account (`+N`) is its primary's spelling and `+N`. An account with NO stored spelling is answered with the text of its number (`#...`): an answer like any other, so the call does not fail for it and the rest is answered |
| `account_of(spelling: String) -> AccountNumber?` | the account a person means by a name they typed: its number, only where a row is stored under EXACTLY that spelling (a name, or a name with `+N`). None: nobody registered it; or the row of that number has another spelling (two spellings can have one hashed number, and the first registered holds it); or the text is no name (a capital letter, a space, a `#...` text, nothing), for which the node is not asked |
| `rt::user_number() -> AccountNumber` | NOT a host service: the signed-in user's number, computed in the plugin from the name the host signed it in with. No host is asked. With nobody signed in it is the null account, 0, as `rt::user()` is empty; no account has that number, so nothing compares equal to it |

`AccountNumber` is the plugin library's own (`psibase_client_plugin::AccountNumber`, one
`value: u64`): the same 8 bytes as the chain's. Between a module and a host that is not Rust
the broker writes a number as a string of digits (a JSON number where it fits one), both
ways.

**The rule, which every host keeps.** It is written once in Rust
(`psibase_client_plugin::names`: `Directory`, `typed_number`, `account_of_answer`; `clpsi`'s
driver and a played host answer by it) and once in the browser
(`shared-ui/lib/account-resolver.ts`, `names` and `numberOf`), and one file of cases holds
all of them to it (`rust/psibase_client_plugin/tests/data/host-account-names.json`):

1. **One read at most.** The hashed numbers of a call whose spelling is not known are ONE
   request to Accounts (`accountNames`, answered row by row from the key, 64 at most), made
   as the signed-in user and at the floor, as every read is. `account_of` is one read each
   time it is asked.
2. **The node's word is checked.** A spelling is taken only if it is a name whose number is
   the number asked. Anything else is treated as not stored: the `#` text is answered, and
   the spelling is neither shown nor kept. A node cannot make a client word another
   account's name.
3. **What was read is kept FOR THE ASKING APP ONLY**, 2048 spellings an app, the oldest
   dropped first. Never one store for all apps: a plugin has a clock, and an answer that
   needs no request comes sooner than one that does, so with one store an app could tell
   which accounts ANOTHER app had named. The app is the one the BROKER says asked, never a
   word of the plugin's. A number another app already asked about costs this app its own
   request. In the browser the same holds for every name the host reads (`host/pql.ts`): an
   app's reads, its subscriptions and what its plugin answers its pages use that app's part,
   and the host's own questions a part no app shares.
4. **A miss is not kept.** An account with no stored spelling is read again the next time it
   is asked (it may have been registered since). `account_of` keeps nothing. A spelling
   never changes once it is stored, so what is kept is not refreshed, and a plugin may keep
   what it was answered.
5. **A fork drops everything kept, for every app** (the browser with its floors; `clpsi`
   when a subscription ends with the kind `reset` or the event socket is gone). An answer
   that was on its way is given to the plugin that asked and is not kept.
6. **Said with nobody to answer** (a notification), nothing is read.

A host without the two services answers "no such method" (`Error::is_unknown_method`): then
the text of the number (`AccountNumber::text`) is all there is. A plugin's own tests are
answered by `names::testing::Played`, which is the rule above over the rows a test gives it.

### An app's commands

A convention (`psibase_client_plugin::command`), like `card`: a client plugin may have
methods `cmd_<word>(...) -> Progress { lines, done }`, made to be asked in one line by a
person or a script, with nothing drawn. `clpsi <app> <word> …` is such a line:

- a REQUIRED parameter of the method is the next word of the line; an OPTIONAL one is an
  option by its name (`--to @me/docs`, `--to=@me/docs`);
- **the words left over are files or folders of the device, named by the user**: the host
  takes each as chosen (rule 6 above). The user's own shell completes them (Tab) and expands
  them (`*.png`, `~/site`); clpsi does neither;
- `-o <file>` is where a file the command keeps goes; `--yes` approves its transactions; `--`
  ends the options;
- the lines are printed as they come. A command that takes long does a part of its work in
  each call and answers `done: false`; the host asks `cmd_next()` until it is done. No call
  waits longer than a request may, and nothing is polled;
- a failure is the call's failure, in the plugin's words, and the process's exit status.

`cmd_help` is the app's own word on its commands; a word that is no command lists them.
`clpsi call <app> <method> [json]` is unchanged and names no file.

### The check where a transaction is signed

The broker decides whether the user is asked. The host that reaches a key checks once more,
from the bytes it is about to sign: one function, taking the PACKED transaction and labelled
claims, with its stores behind an interface, so that the check, the stores and the consent
page can move together to the origin that holds the key. (Browser:
`checkHostTransaction(packed, claims, stores)` in `Supervisor/ui/src/host/consent.ts`, made by
the host, by the frame of the page that asked, and by the key store's side before it starts
the transaction.) The claims and whose word each is: the page's app `p` (the origin the
browser recorded for the page that asked), the user `u` (who the host runs as), the opener
(the plugin that submitted: the broker's), and the broker's three words about the
transaction: `confirm`, `under` (the service whose plugin submitted under a standing
permission, set only when that is why nobody is asked) and `fuel` (how many leading actions
the broker itself obtained from the fuel app's plugin). No plugin can set any of them.

A transaction for a page of `p` as `u` is signed if and only if every action's sender is
`u`, the key store has `p` entered as `u`, at least one action is not fuel, the fuel prefix
(if any) is as below, and EXACTLY ONE of:

- **OWN**: `confirm` false, no `under`; every non-fuel action's service is `p`.
- **STANDING**: `confirm` false, `under` = `s` (not `p`); every non-fuel action's service
  is `s`; `s` is not on the denylist; the key store has `s` entered as `u` too (*a kept grant
  needs its app's session*: this is where the one-app-logout condition is enforced for a
  transaction). `under` is the broker's word that `s`'s own plugin built every action and
  said its standing permission covers them: that word is why they are signed unasked (*whose
  the decision is*, below). `under` = the file store signs a write into `p`'s own folder in
  its pinned shape and nothing else.
- **CONFIRMED**: `confirm` true. REFUSED until the consent page exists; then a one-use,
  short-lived grant for exactly the bytes about to be signed.
- **BACKGROUND**: for a transaction NO PAGE ASKED FOR, and for no other (the host's own
  mark, set only where no page's call is at the root): `confirm` false, `under` = `p`
  itself, nothing joined, no evidence; NO fuel prefix (`fuel` 0: nothing buys fuel while
  nobody is there, until an app has a fuel budget of its own, gofractally/psibase#2531;
  where a refill would be needed it is refused and the plugin is told it needs fuel);
  every action's service is `p`; `p` is not on the denylist; nothing is published with
  it; and the user has "Background transactions" switched ON for `p` on this device, read
  at that moment from the host's own record, which no plugin and no page of an app can
  write. A page of `p` must be open WHERE THE PERSON CAN BE TOLD: in the browser a page
  of `p` that the dock (Home) carries, and it is signed through that page (the app open
  at its own address only is refused). *Every one is told to the person*, once, when the
  network has answered: the app, the time, applied or not, and the words the plugin gave
  `submit_under`, shown as the app's own (the browser host posts it to the dock's top
  page and to no other window). The whole rule, the calls an app asks and is woken by,
  and where the switch is kept: `packages/user/Supervisor/BACKGROUND-SEND.md`. Without
  the mark, `under` = `p` is refused as before.

The branches are exclusive on the broker's fields: `under` with `confirm` true is refused,
not resolved.

*Group trust is about entry only.* The vault may let every app of a trusted group (a named
set of apps with an owner; the network's own apps are the first) be entered without a
question at the vault. That is a rule of ENTRY, decided by the vault. It does not make one
member's request to another member's service pass without confirmation, creates no standing
permission and touches no spending: STANDING is still the row `s`'s own plugin keeps for
that one pair of apps, made by the user in `s`'s own view, and that plugin's decision.
Whether a group should ever be the unit of a standing permission is an open question of this
design, to be decided once for both.

*A limit on WebKit (Safari), and it is one of function, not of speed:* who an app is entered
as is read from the key store's sealed record, which a frame cannot read there (the client
key is in a cookie). For the page's own app the legacy key store is asked instead, so OWN
works; for the app that keeps a standing permission nothing can establish its session, so
STANDING is REFUSED on WebKit until signing and these records are at the vault's origin.

*What Safari keeps apart, as checked on Safari itself* (26.3.1, macOS, HTTPS on a registered
domain; gofractally/psibase#2376 has the table; iOS, a private window and the removal of
script-written storage after seven idle days were not checked). A document of the
supervisor's origin framed under one app's page wrote to every kind of storage; the same
document framed under ANOTHER app's page, and opened as a page of its own, then saw: no
`localStorage`, no IndexedDB, another `SharedWorker` of the same name, not the Web Lock, no
`BroadcastChannel` message; cookies, set by script or by the server, it saw, and they were
sent with its requests. A second tab of the same app saw everything. So on Safari the
partition is per top-level ORIGIN (two subdomains of one domain are apart), the frame's
storage is not even what the supervisor's own top-level pages have, and **cookies are the
only thing in the browser that is one for all apps' pages.** What follows for what is
described on this page, each a FAULT against the rule that the supervisor's origin is one
store for every app's page, not a limit to accept:

- the host's record of a standing permission (IndexedDB) written under the page of the app
  that keeps it is not there under the asking app's page: a second reason STANDING is
  refused there. A record that is not found is never a permission, and no other top-level
  page's copy is trusted: this refusal is the interim, fail-closed behaviour;
- a client plugin's persistent tables (IndexedDB) and the lock that makes a table's
  read-modify-write exclusive hold within one app's pages only;
- the floor record and every `storage` event (`localStorage`) stay within one app's pages:
  a reload of the same app's page is covered, another app's page is not, and nothing in the
  browser tells one app's frame that the user signed out under another's;
- "one host per user" is one host per user AND app there (tabs of one app share it): one
  event socket per app the user has open, a floor per host, each app's transactions
  serialised only among themselves, and a plugin that another app addresses is NOT loaded
  because its own app's tab happens to be open;
- the sealed records of the legacy key store are in that same `localStorage`: a frame reads
  only what a supervisor frame under the same app's page wrote.

Where these records should live so that they are one on every engine is open
(gofractally/psibase#2376; upstream moved the legacy store's records to the node for this
reason, gofractally/psibase#2134, not on this line). A run on the WebKit build that
Playwright ships is NOT evidence for Safari: that build shares `localStorage` and delivers
`storage` events across top-level pages, which Safari does not.

*A limit where there is no SharedWorker, and on Safari between two apps' pages (their
workers are apart: above):* each tab's frame then has a host of its own, so a
write in one tab is not a floor for a host ALREADY running in another tab: that tab may be
answered, for about a block, as of the block before the other tab's write. A host started
or joined after the write is covered (the signing frame's record of the receipt's block,
below: "The floor outlives the host"), and with a SharedWorker the user's tabs share one
host and one floor.

*Whose the decision is.* A standing permission is the CLIENT PLUGIN's that keeps it. The
plugin of `s` writes it down when the user gives it, in its own saved rows (it reads and
writes them through the host's tables), and decides each time whether it covers what is
asked. The host keeps no record of its own that a permission was given, and there is no
host service that tells it of one: a second copy of "there is a grant" outside the plugin
would be a second place that decides, knowing nothing of the grant's terms. So a
transaction `under` `s`, and a joined action said to be `standing`, are signed on `s`'s own
plugin's word, exactly as a joined action said to be allowed `once` is. What the host and
the broker still hold is everything that is not the plugin's to say: WHOSE plugin built
which action (a plugin speaks for its own service's actions, and those of a service it is
the front of, and no other), that `s` is entered as `u`, which services may be spoken for
this way at all (the denylist below, and the one of them that may join), and the pinned
shapes. `clearHostState()` removes the plugins' tables, the permissions among them; on a new
device the plugin has no row, so the user gives the permission again there.

*Fuel is the one case where another service's action is signed unasked.* The `fuel` leading
actions are accepted only if they conform to a PINNED SHAPE, checked from the bytes alone
(so it survives a move to an origin that cannot ask a plugin). *The shape is the protection,
and the only one.* The broker obtains these actions in a transaction of its own from the fuel
app's plugin (`top_up`, asked by the host, with the fuel app as the origin: nothing on the
asking page's chain can add to it), and `fuel` is its word for how many they are; but the
check does not compare the prefix with "what the host obtained": every place that checks is
handed the prefix inside the request it checks, so that comparison would compare the prefix
with itself. Whatever is marked as fuel must be exactly these two actions with these
arguments, whoever made them:

| # | service | method | arguments (pssz) | what is required |
|---|---|---|---|---|
| 1 | `tokens` | `transfer` | `token_id: u32, from: Address, to: Address, amount: Quantity { value: u64 }, memo: String (max 80), data: bytes, flags: TransferFlags, terms: Terms` (each one byte; flags: 1 a merkle event is asked for, 2 the transfer waits; terms: the terms the sender expects of the escrow it pays into, 0 for nothing stated), with `Address { trustee: Account, beneficiary: Account, kind: Kind (one byte), tag: Tag (a 64-bit number, 0 for none) }`, 25 bytes | `from` = `{ u, u, 0, 0 }` (the user's own balance); `to` = `{ vserver, u, 31, 0 }` (the user's OWN fuel: the billing service's kind for it); `0 < amount <= bufferCapacity` of the user's own auto-fill setting on the chain, which must be ON (`autoFillThresholdPercent` not 0); `token_id` = the network's billing token; `memo` EXACTLY `Refilling resource buffer` (the text the resource app's plugin writes: no text a page chose); `data` empty; `flags` 0; `terms` 0; the bytes are the canonical packing of those arguments |
| 2 | `vserver` | `refresh_res` | none: the one byte `00` that packing no arguments gives | exactly that byte |

Exactly these two, in this order, each sent by `u`; and no other action of `vserver` later
in the transaction. The setting is the DEVICE'S: one row the resource app's client plugin
keeps in the host's own table for the user (`AutoFill`: on, percent, top-up level; changed
with no transaction), which the host reads from its table itself, never from what the plugin
says in passing. With no row: on, below 20%, up to the account's initial amount, which is
the oldest movement into its fuel in the token service's history (one query of `tokens`).
Whether the network bills and in which token is one query of the resource service
(`getBillingConfig { enabled token }`). All are read only when there is a prefix. *The bound
is an integer of the token's smallest unit*, from the row or from the history's raw amount,
never from a decimal's text. A row that is not exactly the plugin's row is refused, not
replaced by the defaults. When
the network cannot be asked, the refusal says that, not that auto-fill is off. The memo is
one constant of the resource app's client plugin (`REFILL_MEMO`), which a test holds equal
to the pinned text. *Why this is safe:* both actions
move the user's own tokens into the user's own fuel and raise the user's own limits, by an
amount the user's own setting bounds; nobody else gains, and a user who has turned
auto-fill off on the device is never refilled. (The setting is a row the resource app's own
plugin writes: that app is trusted with it, as it was trusted to ask for the action that
changed the setting on the chain.)

*The denylist* (policy, by service, in the check): STANDING is refused for, and CONFIRMED
will never approve, actions of the account-control services: every service whose name
begins `auth-` (`auth-sig`, `auth-any`, `auth-delg`, `auth-dyn`, `auth-none`, `auth-rcovr`),
`accounts`, `setcode`, `staged-tx`, `packages`, `transact`. Their actions are sent only from
their own apps' pages (OWN). The `auth-` rule is a match on the name's beginning: an account
anybody creates with such a name (`auth-foo`) is denied STANDING too, whatever it is. That
errs on the safe side: its own pages still send its own actions, and nothing is signed for it
under another app's page without the user.

*Nothing is added after the check.* The check answers the exact list of actions it allowed,
and whoever signs compares what it is about to send with that list, action for action and
byte for byte (expiration, tapos and claims are the signer's and are outside the
comparison). In the browser, while the legacy key store signs: the legacy `finish-tx` would
ask the legacy resource plugin to add a refill of its own; for a host transaction that call
is answered "nothing to add" (the fuel is already the checked prefix), and the transaction
that is pushed is unpacked and compared with the checked list before it leaves; one that
differs is not sent, and exactly one push must have been seen to pass that comparison: a
legacy plugin that sent nothing, or sent by a path the comparison does not see, has not sent
the checked transaction and the request fails. *The claims and the proofs are inside the
comparison* (`whyNotSigned`): what leaves has the key store's own claim and proof and then
EXACTLY the checked evidence, claim for claim and proof for proof, in order; a transaction
checked with no evidence leaves with none. The key store's own is ONE claim of a key
verifier, and it must be THE KEY THE KEY STORE SIGNED WITH, its proof THE SIGNATURE IT
MADE: every signature of the legacy path is made by the frame's own `sign`, which keeps
both for the comparison, and exactly one must have been made. Or it is NONE, for an
account whose auth service asks for no key, and then the transaction has no evidence
either. The bytes must be one signed transaction in its one form, with no subjective data.
Outside the comparison are the tapos, which key the user's account has on the chain (the
claim is compared with the key that signed, not with a key read from the chain), and the
hash the signature is over (the chain's verify service checks it against the transaction
it receives).

**An account that signs another way cannot use the host.** The browser host signs for an
account whose auth plugin answers one key claim (`auth-sig`, `auth-recover`) or none
(`auth-any`). An account whose auth plugin answers a claim of a verify service that is not
a key verifier, or more than one claim, is refused for EVERY client plugin's transaction,
and only where the transaction leaves, after its signature was made and dropped; the
refusal says so ("this account signs with ...; the host signs for an account that signs
with ONE key ... or with none ..., so this account cannot use an app's client plugin
here"). No auth service in the tree does that today (`auth-delg`'s plugin answers neither
and `auth-dyn` has none of its own); one that is added must be met by the host's
comparison first.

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

### Finding the way: keys, pointing, and what is the client's

- **The way home is the client's.** One key (in `clpsi`: F1, also Ctrl-G) goes from any app to
  the landing page, and from the landing page back to the app the user came from. The client
  never sends that key to a view, so no view can take the way home away; the client's bar
  says it. The bar itself is the client's too: pointing at its name is the home key, pointing
  at the account opens the client's sign-in screen.
- **Esc is the view's: back one level.** At its top level a view leaves (`quit`), and the
  client shows the landing page. *Enforced:* a view that does nothing with Esc twice in a row
  is left by the client.
- **Pointing is a key.** A frame carries *hit regions*: for a part of what it drew, the key
  that part stands for (`Hit { x, y, cols, rows, key }`; in a terminal view
  `term::hit(area, key)` while drawing). The client turns a press inside a region into the
  same `key` message that key would send, so a view has one path for what the user asks, and
  a client with no keyboard (a window, a page) drives a view written for keys. A key may be a
  word of the view's own that no keyboard sends (`row:7`). A press outside every region
  reaches the view as a `mouse` message. Regions are of the view's region only: nothing a
  view declares reaches the client's frame, as nothing it draws can use the client's colour.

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

### Everything read is tagged with its block; nothing polls

- **Every answer says the block it was read at.** A subscription's answer and its events by
  their number (one ordered channel); an answer over HTTP by the node's reply headers
  `Psibase-Block` and `Psibase-Block-Id` (`host.read` gives them with the bytes); an applied
  transaction by the block it was applied in (`Applied.block`).
- **A write's block is not a read's.** A read's block is `Psibase-Block` with its id: the
  head the answer was read at. A write's block is the block the transaction is IN: `block`
  (number and id) in the body of the push's reply, which the node answers at the level
  `block`: when that block is published and a query reads it (gofractally/psibase#2419;
  `packages/system/Transact/PUSH-LEVELS.md`). It is the node's own word, on every host: a
  reply whose outcome is not `ok` names no block and gives no receipt, and a block is never
  guessed from the reply's `Psibase-Block`. The receipt's block is the floor of the
  session's next reads.
- **"In block N" is a published block** (gofractally/psibase#2419): the node answers the
  push when block N is its head, so a row the client wrote is tagged with N (and the
  block's id where the host hands it on: clpsi does, the browser host gives the number
  only) as a row that was read is, and follows the one rule below: a read at N or above replaces it, one
  below N is dropped, N under another id (where both are known) is a reset, and `EventsReset` makes it stale at
  once (block N can still be undone until it is final). No row is held on a time limit.
- **State is tagged, and only moves forward.** What a plugin keeps of the chain carries the
  block it is as of (`psibase_client_plugin::stamp`): what is of a higher block replaces it;
  what is of a lower block is dropped (an answer that was on its way while something newer
  arrived); the same number under another id is a reset; an answer that says no block is
  older than anything tagged.
- **A query says the block it wants, and the host says it by itself**
  (gofractally/psibase#2425). Every query a host makes carries the request header
  `Psibase-At-Least-Block: N`: "answer at N or later if you can". A node that knows the
  header waits for N for a bounded time and then answers with what it has (a parked answer
  says `Psibase-Waited`); a node that does not know it answers at once. The header is a
  request to wait, never a condition. N is the FLOOR, and it is the host's: no plugin, view
  or page supplies it.
  - *The floor belongs to a page view* (browser: `host/floor.ts`, `host.ts` "the floor of a
    page view"), not to the host, which in a shared worker outlives a page. A new page view
    has none and takes the node's head from its first answer. It rises with the block of
    every event the host delivers while the page is open (and of what the legacy relay in
    the page's own frame sends that page), the block the user's own transaction is in (for
    the pages open, and for ten seconds for a page opened right after), and the stamp of
    every answer used. A plugin's read is for the pages of its app and for the page whose
    call it is serving.
  - *An answer below the floor is judged in one place* (`floor.ts` `judge`; the same rule
    and numbers in `psibase_client_plugin::stamp::against_floor`). At or above, or with no
    stamp: used. 1 to 3 blocks short: the plugin's call stays open, so what is shown is
    kept, and the node is asked again: 3 more times 350 ms apart after an answer the node
    did not wait for, once more at once after one it parked; then the answer is given as it
    is and the floor comes down to it. More than 3 short (the chain the page knew is gone,
    or another node answered): every floor is dropped, the answer is taken, and the
    plugins' subscriptions end with the kind `reset`, at most once in ten seconds. The
    floor is also dropped on `EventsReset` and when the chain's id is another (asked when a
    lost socket speaks again).
  - *Why:* the node sends a transaction's events when it is applied, which on a producer is
    before its block is the head a query is answered from. A read made because of an event
    of block N was answered at N−1 and nothing asked again: a page did not show another
    account's transaction until it was reloaded. With the floor the read asks for N: one
    request against a node that waits, one more a moment later against one that does not.
  - *What does not carry it:* an app's `/client/client-plugin.wasm` (a file, not a query), the
    head's stamp (asked to learn where the node is), a subscription (its answer is the
    socket's), and the legacy plugins' requests, which are synchronous: a parked one would
    stop the supervisor's frame for the node's whole wait.
- **A fork is learned of from the socket.** A lower number on another branch cannot be told
  from an older answer by an HTTP reply alone. The event socket says it (`EventsReset`: the
  host ends the subscription with the kind `reset`): every row tagged from that subscription
  is then stale until read again, and the plugin's state says so (`stale`) while it
  re-subscribes; the new answer replaces what was held whatever its block.
- **A plugin never reads again to learn of its own write.** When its transaction is applied
  it changes what it holds from what it wrote, tagged with that block. Where a service emits
  an event for the change, the event does it. Where a service emits none (Profiles'
  `setProfile`, `vserver`'s fuel being used) that is a gap in the SERVICE: a service whose
  state a client shows emits a UI event when it changes.
- **Reading one's own write from another process** (`clpsi call` after `clpsi call`): the
  first says the block its transaction was applied in, the second passes it
  (`--at-least-block N`). Every read made for a block names it to the node
  (`Psibase-At-Least-Block: N`, issue 2425, as the browser's host does): a node that honours
  the header waits for block N itself, for a bounded time, and answers with it. (A query
  this client compiles goes to `/pql`, which no node waits with yet: issue 2791.) Where the
  answer is of an earlier block all the same, the CLIENT asks once more: when the node's
  event socket has said block N as its head, and on no clock (issue 2776). That wait is
  bounded in blocks, never in time: an answer more than 3 blocks short of N when it comes
  (by the socket's head; by the answer's own block where the socket has said none) waits for
  nothing, and one that waits is given as it is when the socket has said 3 blocks and none
  was N (3: the blocks beyond which the node itself does not wait for one). An app that only
  reads has the socket opened for this. It costs the node one socket for a terminal that
  ever met an early answer, and its block event on that socket each block from then on; the
  socket closes when the terminal ends, as a subscription's does, and not sooner. An answer
  that is early again is given as it is and the terminal says that it is ("not live" on its
  title bar, a line on a command's error stream); so is the first answer while the socket is
  down.
  The node keeps nothing of it but the request it waits with.
- **A transaction is trial-run against the node's last head**, always, in parallel with
  others; that head can be older than the block whose events this client already has. What a
  trial says is speculative: nothing is shown to the user from it but "not applied", with the
  reason. The client's rule: a push says the block the client's own state is of
  (`push_transaction?after=N`, gofractally/psibase#2368) and the NODE holds the transaction,
  untried, until its head is there (N is the host's: no page and no plugin supplies it or any
  part of it); so a refusal is a refusal, reported once in the
  service's words, and nothing is sent a second time. A node that does not hold it (its head
  did not get there in the node's time, N is too far ahead, it holds enough already, or the
  push came without an account's session) says "Not tried: …": that is reported in the
  node's words as something that did not happen, and is not sent again either. A push
  without an account's session names no block.
- **Nothing polls.** That a plugin's state changed is said by its runtime (`card_changed` to
  the host, when a table was written, at most about once a block; a write marked as
  bookkeeping does not count); the broker passes it to the landing page's plugin, which asks
  that app's card again then and at no other time.

### The contract has a version, and grows by adding

Views and plugins are deployed by app authors; clients are upgraded by users; neither waits
for the other. So:

- **A version.** A module says the contract it was built for with one more export,
  `contract() -> u32` (`psibase_client_plugin::CONTRACT`, today 1; a module without the
  export is of version 1). A module that answers a request more than once (a live query), or
  asks another module such a request, is of contract 2 (`CONTRACT_STREAMS`): everything of 1,
  one more answer to a request being served, and the host's word that the asker let go. A
  client carries more than one answer only from such a module and only to one. A host checks it once, right after instantiating the module and
  before anything is delivered to it.
- **A host refuses what it does not know, in words.** A module of a version the host does not
  run is not started. Where the app would have been shown the host says, in its own words
  and its own region, which side is behind ("built for a newer client: update the client" /
  "built for an older contract: ask the app's author"); the way home is the host's; every
  other app keeps working. Never a garbled screen, never silence.
- **Changes are additive, and then the number stays.** A new member of a record is a
  *trailing optional* (pssz records carry their writer's header: a reader that does not know
  the member skips it, and a record without it reads as none); a new method or host service
  is one more name (something older answers "no such method", which the asker handles); a
  new failure kind is one more word. A frame's hit regions were added this way: a client
  built before them shows the views of now, and the client of now shows views built before.
  The number changes only for what an older reader cannot ignore.
  **One limit of "a trailing optional"** (found by test, `host/wasm-module.test.ts`): a pssz
  record whose size is BOUNDED (every member of fixed or bounded size) writes its offsets as
  wide as that bound allows, and a reader takes the width from the record it knows. So the
  rule holds for a record that is already of unbounded size (it has text, bytes or a list
  without a bound), and for a bounded record when the added member is itself bounded within
  the old offset width. Appending a member of unbounded size to a bounded record changes the
  width of its header, an older reader cannot read it, and that IS a contract change. On the
  event socket the bounded records today are `EventsSubscribed`, `EventsReset`, `EventsGap`,
  `EventFilterRequest`, `UiEventBody` (its data is at most 2048 bytes) and `BlockEvent`;
  `EventsOfBlock`, `QueryResult`, `EventQueryRequest` and `EventSocketRequest` are unbounded.

Every host follows the same rule: the browser host checks the same export.

### When an app's client plugin changes on the network

A host runs the client plugin it fetched from the app's site, and the app's author can store
another file there at any time. No host compares on a clock. The node tells that a site
changed, the host notes it, and the file is asked for when somebody next arrives at the app
(issue 2705 for the browser host, issue 2717 for the terminal).

- **Two events say that a site changed, and both go to everybody.** `ipfs`, its UI event of
  index 1, "this account's site changed": the account and the 32 bytes of its new site folder,
  a record of fixed size; it does not say which file. `sites`, its UI event of bit 1,
  `SiteFileChanged { site, path, contentHash }`: one file of a site was stored, replaced or
  removed. Of that one only the plugin's own path counts, `/client/client-plugin.wasm`, or an
  empty path (the event of a file whose path did not fit). Data that is no such record,
  another event of either service and another file's path say nothing. An event says that
  the SITE changed, not that the plugin did.
- **A host's own listeners travel on its one event socket, one filter a service.** The node
  keeps ONE filter for a service on a socket (`packages/local/XEvents`: a `subscribe` and a
  `query` each replace the socket's filter for the service, an `unsubscribe` removes it
  whoever asked). So a host keeps a registry of its own listeners, each a service, a mask of
  its events and the kinds; the reader of the node's block event is the first of them and
  one like any other. What is sent for a service is one filter: the bits and the kinds of
  ALL its listeners, OR-ed, never one listener's alone. That filter matches more than any
  one of them asked for, so an event is handed to a listener only when its service, its
  kind bit and its event bit are the listener's, under whatever number it arrives. A
  plugin's subscription to such a service is a `query` with no mask, which the node reads as
  every event of the service: it IS the service's one filter while it lasts, the listeners'
  events are read from under its number, and when it is over (ended by the plugin, a fork
  switch, a gap) the listeners' filter is put back in its place instead of the service
  being unsubscribed. Only an account's session listens for sites: a node that asks who is
  asking tells a guest of blocks only, and closes the socket of one that asks for more.
- **An event only marks.** Every host that listens is told of every such change on the
  network, and anybody can cause one by writing to their own site. For an app whose plugin
  the host does not run, nothing is done and nothing is kept. For one it runs, the block is
  noted. Nothing is fetched on an event, and nothing is started again.
- **The file is asked for when somebody arrives, and at no other time.** In the browser: when
  a page of the app connects. In the terminal: when a view of the app is opened or entered
  (named on the command line, picked from the list, come back to with the home key, opened
  at a view's request, the landing page when the way leads home). If the node may have
  another file by then, the host asks for the plugin's file once, with the tag of the file
  that runs and the block the answer is to be of (`If-None-Match` and
  `Psibase-At-Least-Block`; the second is a request to wait, as for a query, never a
  condition). The same arrival asks for every running plugin that has no
  page, or no view, of its own: one that another app's plugin addressed, the fuel app's.
  What somebody is looking at is left alone: an open page, and a view that stays in front,
  keep the plugin they have.
- **What a host could not hear, it does not assume.** A file is known as of the block of the
  answer it came in. It may be another when the node told of a change in a later block, when
  the host hears from a later block than that, and whenever the host does not hear of sites
  at all: with no event connection (a host has one once a plugin of it subscribed; a guest
  never listens), after a connection dropped, after a gap in what the node sent for either
  service (for the rest of that connection), and after a fork switch (what was known was of
  the branch that is gone). In each of those every running plugin counts as marked.
- **What the answer does.** *The same file* (the node's 304, or the same bytes under another
  tag): nothing is started, nothing a plugin holds is touched, and the file is known as of a
  later block. A 304 names no block: it counts as of the block the node had told of when it
  was asked, and an answer asked for before a fork switch settles nothing. *Another file:*
  a plugin is started from it in the place of the one that runs, a new instance that gets
  its `login` and rebuilds from the node. *The node could not be asked, or the new file does
  not start:* nothing changes, what runs keeps running, and the next arrival asks.
  - *In the browser* the connect waits for the answer, and the page that connected is
    answered by the new plugin. Every other open page of the app was built for the plugin
    before: it is told so in a state `stale` with the words "`<app>` was updated on the
    network: reload this page", and its calls are refused in those words from then on.
    Earlier, when the event came, the app's open pages were sent the host's own message
    `app-updated { block }`, once until the file has been asked for again: the site changed
    and nothing was restarted for it (the page library of today does not read the message).
    An app whose file is gone where a plugin ran is as an app that never had one.
  - *In the terminal* the entry does not wait: the request runs beside it and its answer
    comes as a message. On another file every terminal's view of the app is started again,
    from the view file the app has then, and the frame says "`<app>` was updated on the
    network: it was started again". A `clpsi session` or `clpsi call` run enters no view,
    so it keeps the plugin it started. A file that is gone (the node's 404) is no answer
    there: what runs keeps running. A plugin of a `--dev` directory is a file on disk,
    which nothing tells of: it is read again at every entry, and the node is asked nothing
    for it. The terminal compares the bytes that came with those that run (the browser goes
    by the tag alone, and starts a whole file that came under another tag). Where they are
    the same bytes under another tag, that tag is the one held from then on: the next ask
    is answered with a 304 again, and not with the whole file at every ask.

## The hosts

- **`supervisor.wasm`** is the policy and is the same code everywhere; a host only
  instantiates modules and carries bytes. That is what makes a browser, a terminal and a
  native window enforce the same rules.
- **`clpsi`**: full-screen terminal. It owns the frame around the view in front, the event
  socket, HTTP, storage under `~/.clpsi`, and its vault process. Keys in its vault are
  exportable to start with.
- **Browser** (`packages/user/Supervisor/ui/src/host/`; the first part is built): one code
  base, written against the things a host is given (`HostDeps`), so that where it runs is a
  choice and not a rewrite. It instantiates `supervisor.wasm` (the broker, the same bytes of
  policy `clpsi` links) and each app's `/client/client-plugin.wasm`, owns the one event socket and the
  persistent tables, and answers the pages through the supervisor's frame. Two modes, chosen
  by feature detection:
  - ***Plan A, built:* a shared worker per signed-in user** (`host/worker.ts`, named for the
    chain and the user): one set of plugins and ONE event socket for all of that user's tabs.
    A tab's frame connects to it and relays (`host/remote.ts`); an event a plugin emits
    reaches every tab's page of that app. A frame says who its page's app is entered as
    (the device's record) and the host says whether it needs that user's token: only the
    FIRST frame of a user reads the key store; a second tab, or a later page, loads nothing
    to learn who it is. The worker ends when its last tab is gone, so
    nothing may assume the host survives a navigation. A frame's port has no "closed" event:
    each frame holds a Web Lock for as long as it lives and the worker is granted that lock
    exactly when the frame is gone.
  - ***Plan B, not built:* one elected tab** (Web Locks and BroadcastChannel) carrying the
    same messages; the others relay; when it closes another takes over and plugins rebuild.
    Until then a browser without `SharedWorker` gets a host in each tab's frame (the same
    code, `?host=frame` forces it): tabs agree because each follows the chain, and share the
    persistent tables, but not what is only in memory.
  - Shared workers are recent on Chrome for Android (2026), and whether one worker is shared
    across a network's app subdomains must be tested per browser (it is in Chromium: the
    supervisor's frame is same-site with every app's page; it is NOT in Safari, where a
    worker of one name is another worker under another app's page: "What Safari keeps
    apart", above).
  - *What only a document of the supervisor's origin has stays with the frame* in either
    plan, and the host asks the frame for it: who an app is entered as and their token, the
    key store that signs, and any table bound to a store a worker cannot read (below). A
    worker has no `localStorage` and, on WebKit, no cookie. When no tab is open no page is
    asking either, so nothing is needed then.
  - *Two frames of the supervisor's origin.* A page that uses only `clientPlugin()` gets the
    HOST-ONLY frame (`/host.html`, `src/host-entry.ts`): the relay to the worker and nothing
    of the legacy supervisor's startup (no plugin loader, no prefetch, no plugin lists; its
    one request besides its script is the chain id). A page that also uses the legacy
    supervisor shares that supervisor's frame (`/`, `main.ts`), which answers the same
    messages. The page side chooses (`common-lib/src/client-plugin.ts`): the host-only frame
    says `CLIENT_HOST_READY` with the version of the messages it speaks, and a page that
    hears another version or nothing removes it and uses the legacy frame. It never fails
    for it. The host-only frame has a content policy of its own (`default-src 'none'`,
    scripts and connections as the legacy frame's, no styles, images, fonts, frames or
    forms): the legacy path may still be loaded INTO it, see the next two points. For that
    one reason its `script-src` and `connect-src` are as wide as the legacy frame's,
    `blob:` included (the legacy loader imports transpiled plugin modules from `blob:`
    URLs). They narrow (no `blob:`, connections to this origin and the event socket only)
    when signing moves to the vault's origin, or to a nested legacy frame of its own (then
    `frame-src 'self'`).
    Both frames take messages only from this network's origins IN THEIR OWN SCHEME AND PORT
    (`host/origin.ts`): on an https network an `http://<app>.<root>` page, the one origin
    somebody on the path can produce, is not the app.
  - *The token is read from the legacy key store's own records, directly*
    (`host/token-reader.ts`), by the host-only frame, when the host asks for it: `host:db`'s
    sealed records of who the app is entered as and of that user's query token, opened with
    WebCrypto under the device's client key. It is a second READER and no more: it writes
    nothing (no item, no database, no re-sealing), takes the writer's Web Lock in shared
    mode, keeps nothing between calls, derives its keys non-extractable, and answers either
    exactly what `Supervisor.hostIdentity` would or nothing, in which case the frame loads
    the legacy path and asks it (a missing record, another version or layout of the store, a
    record that does not open, another user than the device's record says, a token that is
    not that user's, WebKit, where the client key is in a cookie). The format is stated
    once, as named constants beside the names of the Rust items they mirror, and those
    items point back. This lasts until the vault has its own origin.
  - *Signing in the browser stays where it is for now:* the user's keys are in the legacy key
    store, and a client plugin's transaction is handed to it (`Supervisor.hostSubmit`). The
    vault as its own origin (`vault.<network>`, running `vault.wasm`) is the design and is
    not built. In the host-only frame the legacy supervisor is imported at the FIRST
    transaction (`src/legacy-start.ts`): that one transaction pays for the legacy plugin
    loader and `transact`'s plugins, the next ones do not.
  - *The token is the user's on every app's host.* The node accepts a login token whose
    audience is the network's ROOT host (`RTransact.cpp`, `decoded.aud == rootHost`), not an
    app's; which account an app is entered as is the device's record, not something the node
    binds a token to. So one host uses one token for every app of its user, and takes the
    newest token any of that user's frames states. If the node ever binds a token to an app
    host, `host/deps.ts` is the one place that sends it (`sibling(app, ...)` with the
    `Authorization` header) and would send each app its own.
  - *When the node no longer takes the token* (it was retired: the user signed out
    elsewhere), the host asks its frames for it again, at most once in five seconds. A
    frame that states a DIFFERENT token (somebody signed in again, in any tab) is believed:
    the host's socket is made again as that token says and every plugin subscribes again.
    That is a renewal, not a loss: the new connection is made at once (no pause, and it does
    not count as a failure of the connection), a page is `starting` until it speaks and is
    never told `stale` for it, and a page whose plugin's file the node refused for the old
    token stays `starting` while the frames are asked (it is told of the refusal only if
    neither a token nor the session's end followed within four seconds).
    If none does within three seconds the session is OVER: every page is told so (its state
    says nobody is signed in, with a reason that begins `signed-out:`; `onSession` fires
    and what was open is rejected), the socket is closed, and the refused token is
    forgotten and never taken again. Nothing is retried in a loop. When a frame later
    states another token, a new host starts and every page still attached is served by it
    with no reload.
  - *What stands between a page and the key* (`host/frame.ts`, then `Supervisor.hostSubmit`):
    the page's app is read from the origin of the window that posted, never from a message;
    the broker writes each action's service as the plugin's own that added it, and marks a
    transaction that crosses apps as needing confirmation; the frame refuses every
    transaction that needs confirmation (there is no surface to ask on yet) and every
    unconfirmed one with an action that is not the page's own app's; `hostSubmit` requires
    that the key store has the app entered as the same account the host was started for,
    and has each action added by `transact` as its own service. Before any of that the host
    itself establishes WHICH PAGE asked (`pageThatAsked`, `host.ts`): a transaction is signed
    only for a page that has a call of its own open, it goes to the frame that owns that
    page and to no other frame, and if that frame is gone it is refused, not sent elsewhere.
    The broker says which of the calls the host started a transaction answers
    (`HostCall.root`), and the host knows which page made that call, so two tabs of one app
    in the middle of a command each get their own. A transaction with no page's call at its
    root (one a plugin starts of its own accord, from an event or a timer) is refused,
    with one exception the user switches on for one app at a time, off by default: the
    app's own plugin's `submit_under` of the app's own service's actions, while a page of
    the app is open (the check's branch BACKGROUND, below;
    `packages/user/Supervisor/BACKGROUND-SEND.md`). Nobody is asked at that moment, and
    every other such transaction is refused as before, in words that say which condition
    failed.
    What this cannot see: if A's plugin serves its page's request by calling B, and the
    broker mislabels B's action as A's, the host cannot tell. That is the wasm's own
    correctness, and it is as far as a guard in JS can go.
  - *A module is started only under an account's name* (`valid_app` in the broker, the same
    rule in each host before anything is fetched for a name): a letter first, then lowercase
    letters, digits and single hyphens, ten characters at most, no `/`. It is at least as
    strict as the chain's rule for an account's name (the chain also takes a digit first and
    sub-accounts, `name+N`; neither is an app here). An address is an app's name, or that with `/view`; a plugin under a name
    of a view's form would be taken for a view and its requests for a page's. A name beginning
    `x-` is a node-local service (one operator's node, not the chain): no client plugin is
    loaded from one. Default deny; revisit only if someone needs it. A transaction an add fails in
    is not sent: nothing is finished, and the next call starts by emptying what is open.
- **Signing in to `clpsi` with an account made by passkey in a browser** is a hand-off as
  `gh auth login` does: the terminal shows a link and a code; the sign-in page seals the
  account's active key to a one-time key and delivers it to a port on `127.0.0.1`. The next
  section is its specification. The terminal's half is built; the page is not.

## Signing in to the terminal client through the browser

Accounts are made on the web with passkeys; a terminal gets the account's active key from the
browser where the account is. This section is the contract between `clpsi` (built:
`rust/clpsi/src/handoff.rs`, `signin.rs`) and the page `cli-login.html` (built:
`packages/user/Vault/ui/src/cli-login`; the supervisor's address of that name only sends the
visitor on to the vault's). The screen is the host's own: no app's view draws it.

**What the terminal does.** It asks FIRST which account it is to act as (the person types the
name; the terminal takes no record for another). Then it makes a one-time P-256 key pair and a
16-byte nonce, listens on `127.0.0.1` (never `localhost`, never `::1`, never another address)
on a port from 1024 to 65535, and shows:

```
https://supervisor.<root>/cli-login.html#v=3&k=<K>&p=<port>&n=<N>&m=<machine>
```

- `<root>` is the network's root as a browser names it: its host, with the port where the
  node's address has one (a development chain: `psibase.localhost:8713`).
- `k`: the one-time public key, the uncompressed SEC1 point (65 bytes, `04 || X || Y`),
  base64url without padding. `n`: the nonce, base64url without padding. `p`: the port, decimal.
- `m`: the name the terminal's machine gives itself (its host name), 1 to 63 characters of
  `A-Z a-z 0-9 . -` (any other character is written `-`; no name at all is `unnamed`). The
  page shows it as THE TERMINAL'S OWN CLAIM, never as a fact: whoever made the link chose it.
- `v`: the version, 3. A page given another version says in words that the page and the
  terminal are of different versions, names both, and says to update the older one; so does
  the terminal of a record of another version.
- Everything is in the FRAGMENT: it reaches no server and no log. `cli-login.html` is a real
  file, not a route (a site answers an unknown route with its index page).
- It tries to open the link with the system's opener (`open`, `xdg-open`); `--no-browser`
  only shows it. BEFORE the link the screen says: *if your browser cannot reach this terminal,
  the page will offer a text to paste; paste it HERE, in this terminal, and nowhere else: not
  in a chat, not in a form, not to a person.* Then, under the link: *The page asks for this
  terminal's code for `<account>`. Type it there: XXXX-XXXX-XXXX*, and *(This terminal tells
  the page it is on "`<machine>`". A page that takes another code is not this sign-in's.)*,
  and a countdown (5 minutes). Esc cancels.

**The code binds the approval to this terminal.** It is made of the terminal's one-time key
and of the account, and the page asks for it BEFORE the passkey:

```
h    = SHA-256( "psibase cli-login v2" || K (65 bytes) || N (16 bytes) || port (2 bytes, big-endian)
                || len(machine) (1 byte) || machine || len(account) (1 byte) || account )
code = ( the first 8 bytes of h as a big-endian number ) mod 31^12, written as 12 letters of the
       alphabet 23456789ABCDEFGHJKMNPQRSTUVWXYZ (base 31, most significant first),
       shown in three groups of four: XXXX-XXXX-XXXX
```

That is 59.45 bits. The alphabet has no `0`, `1`, `I`, `L` or `O`; the page takes it in either
case, with or without the hyphens. The person reads it on the terminal they started and types
it into the page. The page computes the code of the key IN ITS OWN LINK for the account typed,
and seals nothing unless the two are equal: a link that carries somebody else's key (a
look-alike link, a link sent by a person, a link a local program rewrote on its way to the
browser) has another code than the one the person's own terminal shows, and the person cannot
type a code they were not shown. What it costs to defeat: a key whose code for that account
equals the terminal's, about 2^59 key generations for one sign-in that lasts five minutes.

**What the page does.** Nothing the user reads as a fact comes from the address: the fragment
supplies the key, the port, the nonce and the machine's claimed name.

0. The page refuses to work inside a frame (it is also served with
   `Content-Security-Policy: frame-ancestors 'none'`, so a browser does not draw it in one)
   and when another page opened it (`window.opener`): *open the link from your terminal
   yourself*. Its button is disabled in the HTML and enabled only by the page's own script
   after those checks.
1. The user TYPES the account's name and the terminal's code. The page says which network
   this is, which machine the terminal CLAIMS to be on, and plainly what is given: *the
   terminal whose code you type will be able to act as `<account>` until you replace the
   account's signing key. It will also be able to read everything sealed to `<account>` on
   this network, in every app, including apps you have not opened yet … Replacing the signing
   key does not take that back. There is no way yet to take this back.* A code that is not
   the link's for that account is refused THERE: no passkey is asked, nothing is sealed,
   nothing is sent. Then the page checks that this browser holds a passkey for the account and
   has the user approve with it. (Two kinds of account cannot be handed off, and the page says
   so: one signed in to this browser from an imported key file, and one whose passkey does not
   hold its owner key.)
2. It derives the account's ACTIVE key (secp256k1 for a passkey account; the owner key stays
   with the passkey and is never handed off), takes the account's vault secret, and seals the record below to `K`
   through ONE function (`sealForTerminal` in `Vault/ui/src/cli-login/cli-login-link.ts`), which
   compares the code again itself and is the only sealing the module gives out.
3. It delivers by a form POST in a NEW TAB (a top-level navigation: the one thing every
   browser lets through from an https page to loopback) to exactly
   `http://127.0.0.1:<port>/cli-login`, port a number from 1024 to 65535, the address built by
   the page itself: `Content-Type: application/x-www-form-urlencoded`, fields `b` (the sealed
   record, base64url without padding) and `n` (the nonce as it was in the link). Never a GET:
   a query string stays in the browser's history.
4. The original page stays and says *look at your terminal*. Only there, behind a button
   (*Show a text to paste into it*), does the page show **the text to paste** (the same `b`),
   with the warning: *this text lets whoever has it act as `<account>` until its signing key
   is replaced, and read everything sealed to `<account>`, in every app, which cannot be taken
   back; paste it only into the terminal that showed you the code; anybody who asks you to
   send it to them is trying to take the account. If a website, a message or a person gave
   you the link or the code, stop: only a terminal you started yourself shows them.* It is
   never shown up front.

**The record** is JSON, UTF-8, these members, all required:

```json
{"v":3,"chain":"<the network's chain id, hex>","account":"alice","keyType":"secp256k1","privateKey":"<WIF, or a PKCS #8 PEM document>","expires":<seconds since 1970>,"secret":"<32 bytes, hex>"}
```

`secret` is THE ACCOUNT'S VAULT SECRET: what the passkey gives for this account on this
network (`P` in `packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 2), and what everything
the browser's vault holds for the account is made from: the two key roots and the master the
account's key in every app comes from, each app's secret and settings key, the wallets. The
owner's ruling is that a terminal is trusted like a browser, so it is handed the same thing.
(Version 2 of the record carried the two roots and the master instead; version 3 carries the
secret alone and the terminal's vault derives those three from it. The label in `h` and in
`info` below is still the text "psibase cli-login v2": it names the sealing, which did not
change.)

The terminal hands the secret to its VAULT PROCESS and to nothing else. That process holds it
IN MEMORY ONLY: no file, no passphrase and no keychain entry holds it; while the terminal's
vault is locked it lies in a box sealed to the lock's public key, in that process's memory;
it is gone when that process ends or the account is signed out of the terminal, and only the
next sign-in through the browser hands it over again. It is NEVER EXPORTED: no operation of
the vault process answers it or anything derived from it but public keys, signatures, a
box's secret and an app's sealed or opened bytes. From it the vault process answers its
plugins' `app_decap`, `app_sign`, `app_pub` and `app_xpub`, and seals and opens an app's own
data of the account (`app_seal`, `app_open`: the same key, bound text and wrapping as the
browser vault's, so a file sealed in the browser opens in the terminal and the reverse), as
the browser's vault does. Those calls are made to clpsi, THE CLI SUPERVISOR, which asks its
vault: no key of the account goes into a view's or a plugin's wasm.

A record without `secret`, or with one that is not 32 bytes, is refused: a sign-in through
the browser always hands it over (an account signed in from a KEY FILE has none, and a
plugin that asks for its key in an app is told `vault-locked`, with the way on). What
`secret` gives whoever opens the record is more than the signing key and outlives it:
everything sealed to the account in every app, its apps' sealed data and settings, and its
wallets could be derived from it; replacing the signing key takes none of that back. clpsi
overwrites its own copies of the private key and of the secret when it is done with the
record, and the sign-in and the vault process set their core-file limit to 0 before they hold
any of it.

`expires` should be a few minutes ahead. It limits how long a sealed record that was made but
not delivered (a tab left open, a text copied and not pasted) can still sign a terminal in: a
record past it is refused. The TERMINAL's clock judges it (the page's clock only wrote it), so
a terminal whose clock is far off refuses good records or takes old ones: the terminal says
"expired" in words, and the remedy is to start the sign-in again.

**The sealing** is HPKE (RFC 9180) in base mode with the suite of the RFC's own appendix A.3:
DHKEM(P-256, HKDF-SHA256), HKDF-SHA256 and AES-128-GCM (`kem_id` 0x0010, `kdf_id` 0x0001,
`aead_id` 0x0001), all of it in WebCrypto: `info = "psibase cli-login v2" || N` (the 16
bytes), no associated data, one message (sequence number 0). What is sent is `enc || ciphertext || tag`: the
page's ephemeral public key (65 bytes, uncompressed), then the AES-GCM output with its 16-byte
tag. A record sealed for another sign-in (another nonce) or another terminal does not open.

**What the terminal's listener answers.** `POST /cli-login` with the form, and nothing else:
any other method or path (a GET, a favicon) gets 404 and does not count. No CORS headers, no
preflight: nothing fetches it. Every answer is a small complete HTML page with no script and no
outside resource, `Cache-Control: no-store`:

- a POST whose `n` is not this sign-in's nonce: 403, "This did not sign the terminal in. Look
  at the terminal…"; the terminal goes on waiting;
- the first POST with the right nonce is THE delivery. It opens the record, checks the
  version, the expiry, that `chain` is the network it is connected to and that `account` is
  the account this sign-in was started for (*the response is for the account X, and this
  sign-in was started for Y; nothing was signed in*), shows the account and the key type it
  received, and asks the node for a sign-in signed with the key, which is
  the check that the key is that account's key on chain. Only a key that passed is kept in
  the vault; one that did not is put aside and signs nothing. (The vault's passphrase is
  asked BEFORE the link is shown, so that a delivery never arrives with nowhere to go and the
  tab can be answered with the real verdict without waiting for somebody to type.)
  Then the tab is answered: "The terminal is signed in as `<account>` on `<network>`. You can
  close this tab." (both from the record it unsealed, never from the request), or the same
  "did not sign the terminal in" page; the terminal says why in words (expired; another
  network; another account; another version of the sign-in; not that account's key; not made
  for this sign-in);
- after that delivery nobody listens: a second POST is refused by the system.

**The paste** is a fallback, never offered up front: the waiting screen offers it after a
short while (20 s) or when the wait ran out or the terminal could not listen, on a screen of
its own that names the code and says what the text is (*this account's signing key and what
reads everything sealed to it, sealed for this terminal; paste it only here; anybody who asks you to send it to them is trying to
take the account; if a website, a message or a person gave you the link or the code, stop:
only a terminal you started yourself shows them*). It is the same record with the same checks. Whichever comes first, the
POST or the paste, is the one; the other then reaches nobody.

**Afterwards.** The one-time key is gone with the screen. Taking the terminal's SIGNING back
is replacing the account's active key in the browser; the terminal then says "this account's
key was replaced; sign in again". What it was given besides (the vault secret) is not taken back
by that: the terminal forgets it when the account is signed out there or its vault stops; see `APP-KEYS-DESIGN.md`, "Open, for the owner", revocation.

**Conformance and the test vector.** The suite is one RFC 9180 prints test vectors for
(Appendix A.3.1, "DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-128-GCM", base mode). clpsi's
HPKE is written out over P-256, HMAC-SHA-256 and AES-GCM, and a unit test
(`hpke_is_rfc_9180s_by_its_appendix_a_3_1` in `rust/clpsi/src/handoff.rs`) holds every step to
the published numbers: DeriveKeyPair for both key pairs, the encapsulated key and the shared
secret from both sides, the key schedule (context, secret, key, base nonce, exporter secret),
the encryptions with sequence numbers 0, 1, 2, 4, 255 and 256 with their associated data, and
the exported values. The Python stand-in checks itself against the same appendix
(`cli_login_page.py --rfc`). The page's JavaScript should be held to the appendix the same
way, and then to this vector of the sign-in itself (`rust/clpsi/tests/cli-login-vector.txt`,
printed by `cli_login_page.py --vector`; a test holds clpsi's Rust to the same bytes):

```
suite     DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-128-GCM, base mode (0x0010 / 0x0001 / 0x0001)
recipient (one-time) private key  1111111111111111111111111111111111111111111111111111111111111111
k    BAIX5hfwtkQ5KCePlpmeaaI6TywVK99tbN9m5bgCgtTtGUp968uXcS0t2jyoWqh2Wlb0X8dYWZZS8ol8ZTBuV5Q
n    AAECAwQFBgcICQoLDA0ODw          (nonce 000102030405060708090a0b0c0d0e0f)
port 49152
machine laptop.local
account alice
code G5WA-4WR3-7J6H
info 7073696261736520636c692d6c6f67696e207632000102030405060708090a0b0c0d0e0f
ephemeral private key             2222222222222222222222222222222222222222222222222222222222222222
plaintext {"v":3,"chain":"c0ffee","account":"alice","keyType":"secp256k1","privateKey":"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn","expires":2000000000,"secret":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}
b    BNZak5d8qj0bCBhS_1ennkZfFmBXcwS66tUF3TpIWJzzUBheiVNy32Ih6joTdVfkc_3bZ1XwW9UHw8Uz_OnJEoWPqnaQTXug
     pKHUUuJWcr9SCLWWnnbeaATswKtqfvrl7_zjpiHAYU6kt8zTFsR69aDr4CFpMW8zOhSW4SctNDO9ddmjG5-2H8kl2kgzlX1e
     is_Xdb85oBnKA8fd4IrmHfaDMqEriujVKjyktK0vZ3tcYpr1RE4-YhXn6CPr4o_cH4a7CUEbGgm562GRYJOU1B-1WGHNL94o
     96CcYBe9sdCYEHGLkFWTqyU4RHGD6dbzcfstYQxsFVaOjbBLr7Nsqesm_fpcK-aGvpLrq2iOSmrVQ7i8w9X28Ht1i46EWUDE
     QcuYQ-oCX5rvd_KIw2GBX_wMjrSK7A
     (one line; `sealed` in the file is the same bytes in hex; the ephemeral key is random in use)

```

**Tools for the page's tests.**

- `rust/clpsi/tests/cli_login_page.py`: the page's part with Python's standard library only
  (P-256, HKDF, AES-GCM, the code, the POST): a reference to compare JavaScript against, and
  the stand-in `wallet_test.py` uses. `--rfc` checks it against RFC 9180's appendix A.3.1;
  `--vector` prints the vector above.
- `CLPSI_TEST_SIGN_IN=1 clpsi sign-in --test-key <file> --port <n> --account <name>
  [--machine <name>] [--nonce <N>] [--chain <id>] [--root <host>] --json`: the REAL listener and unsealing with a GIVEN one-time key (a PKCS #8
  PEM file or 64 hex digits) and port. It prints one JSON line with the link and the code,
  then one with the record that arrived (`chain`, `account`, `keyType`, `publicKey` of the
  private key, `expires`) or why it was refused; it answers the tab as the real one does. It
  touches no vault and no node, and refuses to run without the environment variable.

**What this does and does not defend against** (written for a reader who is not a
cryptographer; the first item is the one that matters most).

- *Somebody gives a user a link that is not their terminal's* (a look-alike link in a message,
  a web page that opens the real sign-in page with the attacker's key in it, a local program
  that rewrites the link between the terminal and the browser, a local program that listens
  on the port). The page seals only to the key in its link, and only after the person typed
  the code of THAT key for the account. The person's own terminal shows the code of ITS key;
  the two differ, the page refuses before the passkey, and nothing is sealed. Held by
  `cli-login-link.test.ts` ("another key and the right code") and, in a browser, by
  `Supervisor/ui/e2e/cli-login.mjs` (the other terminal's link with this terminal's code: no
  passkey prompt, no tab, no text, both listeners still waiting); both were seen failing with
  the comparison taken out.
- *The danger that remains: somebody talks a user through the whole of it.* An attacker
  starts a sign-in on HIS OWN terminal for the victim's account, shows the victim his link to
  the REAL page AND tells them his code ("type G5WA-… when it asks"). The code is not a
  secret between the person and their terminal: whoever made the link knows its code. If the
  victim has no terminal of their own in front of them and types a code a person gave them,
  approves with the passkey and then sends "the text the page shows", the attacker has the
  account's signing key and its roots. What stands in the way is what the two screens SAY,
  which is why the wording is part of this specification: the page asks for the code *your
  terminal shows*, names the machine the link claims, shows the text only behind a button
  after the delivery, with the warning that names the scenario (*if a website, a message or a
  person gave you the link or the code, stop: only a terminal you started yourself shows
  them*). The delivery itself goes to the victim's own `127.0.0.1`, where the attacker is
  not: without the paste he gets nothing.
  What would remove the risk and not only warn of it: having no paste at all (then a terminal
  on another machine than the browser needs a key file); or the TERMINAL making its own key
  and the browser merely approving its public half: then no secret is ever shown to the user.
- *The page inside another page, or opened by one.* Refused: served with
  `frame-ancestors 'none'`, and the page itself shows nothing in a frame and nothing when it
  has an opener (the walk holds both).
- *A program already running as the user on the same machine* can read the terminal's files
  and memory: it is not stopped, here or by any sign-in. Listening on the port first no longer
  gives it the record unless it also put its own key in the link, which the code catches.
- *An old or misdirected record.* The nonce is part of the sealing (`info`), so a record made
  for another sign-in does not open; the chain id, the account and the expiry are inside the
  record (the terminal's clock judges the expiry) and the terminal refuses a record for
  another account than the one it asked for; and the node decides whether the key is the
  account's before anything is kept.

## Adopting the host in a web page

A page is a view: it draws what its app's client plugin answers and tells it what the user
did. Everything a page has is `clientPlugin()` of `@psibase/common-lib` (the file
`common-lib/src/client-plugin.ts` is the reference and says every rule):

```ts
import { clientPlugin } from "@psibase/common-lib";

const tokens = clientPlugin<Methods, Events>();   // this page's own app; nothing names a service

// Subscribe first, then read: events are not replayed, and both come through one ordered channel.
tokens.on("balance_changed", ({ balance }) => apply(balance));
tokens.on("synced", ({ block }) => asOf(block));        // the plugin's state is current as of `block`
tokens.on("stale", ({ reason }) => banner(reason));     // what is shown is from before; it recovers by itself
tokens.onState((s) => banner(s.status, s.reason));      // "starting" | "live" | "stale" | "not live"
tokens.onSession(() => readEverythingAgain());           // another account, or the plugin was started again

const page = await tokens.call("balances", { page: { first: 20, after: null, last: null, before: null } });
// page.edges[].node, page.pageInfo.hasNextPage ("more"), page.block (the block it was read at)

const receipt = await tokens.call("send", { token: 1, to: "bob", amount: "1.5000", memo: "", require_ack: false });
// resolves when the transaction was APPLIED in a block; rejects with the reason (a ClientPluginError)
```

- **A page holds no credential and opens no connection.** No `fetch`, no GraphQL, no socket,
  no other plugin. The supervisor reads the app from the page's origin.
- **What is read is a live query, in bytes** (#2583, 2026-12-17). The page opens it on its
  own app's plugin and is handed every answer, the first at once and the next whenever what
  the query reads changes:

  ```ts
  live(preparedBytes: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
  ```

  `preparedBytes` is a query prepared when the page was built; an item's `answer` is a
  `Uint8Array` the page reads with the types made for that query; the function returned stops
  it. Neither is ever text. The `on(event)` handlers and the `call` that reads a page of rows,
  in the example above, are the form from before live queries: they still work, and a page on
  the model reads nothing that way.
- **A `call`'s arguments and results are still JSON by the plugin's schema** (`clpsi describe
  <service> --typescript` writes the two type maps): bytes are hex text there, except a
  `Uint8Array` among the arguments, which travels beside them; an absent optional is `null`,
  and is written, not left out. This is what is built, not the end state: an intent is to
  travel packed as a live query does (#2583: "JSON is a convenience at the last step only").
- **Every list is a connection**: `edges`, `pageInfo.hasNextPage` / `hasPreviousPage` (the
  "more" flags), and `block`, the block the answer is as of. A page that also holds events
  never replaces what it has with an answer of an earlier block.
- **Nothing is shown from a trial run.** A command resolves when its transaction was applied;
  what the page shows changes by the plugin's events, which come from blocks. "Sent" is not
  "done".
- **Stale is shown as stale.** `state().status` other than `"live"` means what is on screen may
  be behind; the page says so and does not hide it.
- **An app without `/client/client-plugin.wasm`** gets the state `stale` with the reason "no client
  plugin", and every call fails as `unavailable`. Nothing else on the page is affected: the
  legacy supervisor and its plugins work beside the host, in the same frame.
  A 404 is the ONLY answer that means "this app has no client plugin": a refused token (401,
  403) asks the frames for the token again and the page is served again when it is renewed,
  and any other answer fails the load and says its status (`host/deps.ts`, `loadPlugin`).
- **A page that uses only `clientPlugin()` loads none of the legacy supervisor** until its
  first transaction (the host-only frame, under "The hosts"). A page that uses both asks for
  the legacy supervisor (`getSupervisor()`) BEFORE `clientPlugin()`: then they share one
  frame. The other order works and pays for two frames.
  What that removes is more than a load: a legacy plugin's call is a SYNCHRONOUS request on
  the page's own thread (the supervisor's frame shares it; `src/plugin/plugin-host.ts`,
  `sendRequestNow`), so whatever delays that one request freezes the tab, and nothing in the
  page can time it out. A test that routes requests is one such thing: a route on a browser
  context pauses every request of it until the test's process lets it go, and a legacy
  page navigated on meanwhile did not move for 30 s and more. So
  `packages/user/Supervisor/ui/e2e/client-host.mjs` routes nothing; a script that opens a
  legacy page should not either. A client plugin's requests are made by the host, off the
  page's thread, and are never synchronous.
- **The page's own chrome (its account menu) needs no legacy plugin either.** Beside
  `clientPlugin()`'s calls: `session()` answers `{ user, accounts }`, who this app is entered
  as and the accounts connected to it, read FRESH at each call by the supervisor's frame from
  the legacy key store's own records (`host/session-reader.ts`: the token reader's rules;
  read-only, never a repair, fails closed), or `{ unavailable: true }`, on which the page
  asks the legacy supervisor. **`unavailable` is always the answer on WebKit** (the key the
  records are sealed under is in a cookie there), so a Safari page with an account menu
  still pays for the legacy startup at first render: a limit until the vault has its own
  origin. `onSessionChanged` says the list may have changed; a change of the USER moves the
  page to that user's host and is `onSession` (the frame hears of both by the `storage`
  event of the two records). `networkName()` is the host's own stamped query of the branding
  service. `account` (common-lib) holds the rounds of the sign-in pages and their addresses,
  spelled once, always for the page's own app: signing in, switching, connecting and logging
  out are visits there, never calls.
- **A request about this app's data that this app's own page started** (through another
  app's plugin and back) arrives as `onPresent`: only this app's page can explain it, so the
  page shows it from what its plugin recorded and tells the plugin the decision. A request
  ANOTHER app's page started never arrives so: that page is answered at once with the id and
  sends the user here (see "Asking the user"); an open page of this app hears only the hint,
  `plugin.on("host:request-waiting", ({ route, request, asker, origin }) => ...)`, which it
  may show and must not navigate on. (Bringing this app's page to the front from another
  app's page is a navigation and is not built.)

To prove a page against a node: `packages/user/Supervisor/ui/e2e/client-host.mjs` (Chromium,
a virtual passkey, harness pages at the apps' origins).

### A table kept by another store

A persistent table is kept by the host in IndexedDB, per user and app, unless it is **bound**
to an adapter (`createTableStore(...).bind(app, table, adapter)`, `host/tables.ts`): three
calls (`rows`, `get`, `put`) over records that already exist elsewhere, read and written in
place. It is how a client plugin and a legacy plugin of one app share ONE store with no copy
and no migration. The case it is for: tokens' standing permissions, which are `host:db`
records in the supervisor origin's `localStorage` (HMAC-named, AES-GCM, under the device's
client key). The adapter lives in the supervisor's frame, because only a document there can
read that storage; a host in a worker reaches it through the frame. A read-modify-write of
one record is made under a Web Lock named for the record, and an app served by the host does
not reach the legacy plugin for the same record. **The binding is built; that adapter is
not.**

### The terminal in a page: `cli.<network>`

(gofractally/psibase#2439; `packages/user/Cli`.) The network's terminal page is `clpsi` for a
browser: the same landing screen, the same keys, and each app's screen drawn by THE SAME
`/cli/cli.wasm` file `clpsi` loads from the app's site, byte for byte. A view is a wasm
module in the page with the three imports of the wasm boundary and nothing else; it cannot
reach the page, the network or another view.

- **The shell** is `/cli-host.wasm` (`packages/user/Cli/host`): `rust/clpsi/src/screen.rs`
  itself (included by path: clpsi's frame, bars and reserved colour), and a port of clpsi's
  navigation and view routing (`tui.rs`'s `App`, `views.rs`). It hands the page what to
  write to the terminal (xterm.js) and what to do.
- **The broker is the supervisor's**, as for every page. The page opens, in the supervisor's
  frame, a channel per app AS THAT APP'S VIEW, and carries on it what that app's view sends
  to that app's plugin; the shell refuses anything else before it leaves. A view's packed
  messages are converted to the frame's JSON and back by the plugin's own schema
  (`rust/psibase_broker/src/reflect.rs`, the code the broker converts with), which the
  host gives the page with the view's file.
- **The one allowance.** Everywhere else the app a page speaks for is read from its origin
  and never from a message. For the origin of the account `cli`, and for no other, a channel
  may name the app it is the view of: `cli` is the network's own client, installed at boot
  like the supervisor, not an app author's code. The rule it is an allowance to, why that
  rule exists, and everything the allowance is, are written in
  `packages/user/Supervisor/ui/src/host/shell.ts`; "The check where a transaction is signed"
  holds for such a channel with the terminal page's own session, the named app's OWN actions
  only, no standing permission, no evidence, and never an account-control service.
- **No key hand-off.** Who the terminal acts as is who `cli` is entered as in this browser;
  signing in, out and switching are the browser's own rounds; a transaction is signed where
  every page's is. `clpsi`'s sign-in screen, hand-off and vault have no part in it.
- It asks no question of its own yet except the one before the file chooser: what would
  need the user's confirmation is declined by the browser's host, as for every page.

### The user's preferences, and an app's settings

Two things a page keeps for a person, and one rule for each (2026-12-10). The builder's side of
both is in `packages/user/Supervisor/DOCK-APPS.md`, sections 10 and 11.

**The user's preferences are the person's, and every page honours them.** They are chosen in one
place, the dock's Settings, per account: today `appearance` (`dark`, `auto`, `light`; `auto` is
the device's scheme, live). A later key is one more name in the same object. A page asks the
shared library (`preferences.current`, `preferences.scheme`, `preferences.subscribe`), in the
dock and at its own address; an app never sets them. The answer has no wait: the dock keeps the
preferences of the account in front in a cookie of the network's domain, which the page's first
script (`/common/preferences.js`) reads before the page is drawn, and it says them to each page
under its bar. The library then makes the page's ordinary questions of the device
(`prefers-color-scheme` in its style sheets, the shared theme's root class, `color-scheme`) come
out as the person chose, so a page written for the device with both palettes needs no code. The
cookie is the device's carrier and nothing else: any page of the network can write it, so it
holds nothing that matters to anybody's safety. Alternative not taken: a host call answered by
the supervisor's frame. It is the right owner of the answer on a device where the dock was never
opened (below), but its answer comes after the first picture, so it cannot be the only path.

**An app's settings for a user are a sealed file of the user's own.** `files.<network>/@<user>/
apps/<app>/<name>` (the folder `apps` of an account's files is kept for apps), sealed by the vault
with a key of that app's own for that account: the user's files are public, so the file is
ciphertext. **All encryption and decryption is done in the vault and the result passed back**: an
app sends bytes and gets sealed bytes, and the reverse; it never holds the key. The vault takes
the key from who asks (the app's origin, as the supervisor's host reports it) and binds the
account, the app and the name into what it seals. The key comes from the passkey (the vault
secret is `H(8, root, account)` since 2026-12-10), so the settings follow the account to every
device that has the passkey. Browser storage is the cache for the first picture, never the store
of record; the store is an interface (Files on the network now; a provider's store, or the
person's own local app, later). The shared library's `openSettings` is the one implementation:
a pjson document; `get` at once from the cache; one write after a burst of `set`s (a write is a
transaction the user's fuel pays for); `load` reconciles with the file, which is the truth
unless the device holds a change it never wrote; a locked vault never holds the page up. The
user-wide preferences above are Home's settings file (`@<user>/apps/home/preferences`): the dock
is where they are chosen and what tells every other page; no other app can read that file, by
design.

*Not built (the helper keeps the device's copy only until they are):* the supervisor's call
that carries an app's bytes to the vault's `ks/seal` / `ks/open` and back (the app named by its
origin); a write of a user's file with no question per write (the design book's Files has a
grant of a tier and a quota per app, given once; the tree's service has none yet); the bridge for
an account's second passkey (the Vault's README); the supervisor answering the preferences from
Home's file on a device where the dock was never opened. The vault change itself is in the tree
and tested, and is on no chain yet.

## While legacy plugins exist

The file name selects (`/plugin.wasm` is legacy; `/client/client-plugin.wasm` is this), the module's
imports confirm, and a view's API decides which it talks to. An app may ship both. A legacy
plugin may call a client plugin. **A client plugin never calls a legacy plugin**: legacy
plugins block. Apps move one at a time; an app that a client plugin depends on gets a client
plugin first.

## The terminal's host is a process of its own

(Decided. STAGE 1 IS BUILT: the process, and one terminal attached to it; STAGES 2a AND 2b
are built: every attended terminal of a user in the one process; see "What is built" for
exactly what, and for the one place the built thing departs from this text: the socket's
path.)

The broker is a process of its own, as the vault is: `clpsi broker serve`, one per (home,
chain, user). It is started on demand by the first clpsi that finds none; it takes the
user's lock (`<home>/<chain>/<user>/broker.lock`) and listens on
`<home>/<chain>/<user>/broker.sock`; a start race is settled by the lock. It runs the
broker, every plugin instance, and every terminal's view instances. EVERY attended clpsi,
the first included, is a thin terminal attached to it: it sends keys, pointer presses and
its size, receives composed frames, and runs no wasm. The process exits when its last
terminal has gone, after a grace of a few seconds (so that a `clpsi call` right after
another finds it warm). No terminal owns the plugins, so there is no takeover and no
election: if the broker process dies, each terminal says so in words and offers to start
it again (plugins rebuild from the node; persistent tables are on disk; calls in flight
fail as `instance-ended`).

- Protocol: length-prefixed pssz records. First a hello with a protocol version and the
  terminal's size. Terminal to broker: `key`, `mouse`, `resize`, `bye`. Broker to
  terminal: `frame` (the grid), `notice`, `ended(why)`. It grows by new message kinds and
  trailing optional members; a version the other side does not know is refused in words.
- Plugins are one per user (one state, one subscription at the node). Views and
  navigation state (the app in front, the home screen's selection, what is typed) are per
  terminal. A plugin's events go to every terminal's views: an open screen in one
  terminal shows what was done in another without a key.
- A host question (approve a transaction, a passphrase) is shown only at the terminal
  whose input caused it and cannot be answered from another. A presentation for another
  app's request goes to the terminal whose call needed it. The vault process is unchanged
  and only the broker process talks to it; the passphrase question for unlocking is a
  host question like the others, so it goes to the terminal whose input needed the key
  (for a `clpsi call`: that process's own terminal, or the failure "the key is locked"
  where nobody is there).
- `clpsi call` and `clpsi session` attach by DEFAULT when a broker process runs and START
  one when none does; `--private` runs a broker of the process's own, as before (tests
  that need isolation use it and say why). A script's call behaves the same attached or
  private: same answers, same failure kinds, `--at-least-block` unchanged.
- Another user on the same home has their own lock, socket and broker process. The
  home's session still names one user: when it changes, the broker process of the user
  that was ends its terminals with step A's notice (whole screen, Enter).
- Security: the directory 0700, the socket 0600; the peer's uid is checked on accept and
  anything else refused; the sender of every message is the connection, never a field; a
  terminal can send only input, never envelopes.
- Tests (two or more real processes): one plugin instance and one subscription at the
  node; a permission given in terminal A appears on B's open screen without a key; a
  question raised in A cannot be answered from B; the broker process outlives the
  terminal that started it while another is attached; it exits after the last one and the
  grace; killing it leaves both terminals saying so and able to start it again; a
  connection from another uid is refused; `clpsi call` attached changes what an open
  screen shows, at once, with no read; a call attached and a call `--private` give the
  same answers and failure kinds.

## What is built (keep this current)

On `bytemaster/head` as of 2 December 2026:

- **The interface as a schema and live queries (#2583, 2026-12-17).**
  *Built, on head since `66c491e06c`:* the transport. A module of contract 2
  (`export! { contract: 2, ... }`, `rust/psibase_client_plugin/src/macros.rs`), `fn
  live(query: Vec<u8>) -> Live`, `live::serve` (the next item is sent only when its packed
  bytes differ from the last), `live::open` and `live::watch` for another module
  (`src/live.rs`); the broker's side for a page (`rust/psibase_broker/src/live.rs`: the app's
  own view only, a query of at most 64 KiB); the browser host (`Supervisor/ui/src/host/host.ts`,
  at most 64 a page); the page's `clientPlugin().live(...)` (`common-lib/src/client-plugin.ts`);
  an answer of at most 8 MiB (`rust/psibase_client_plugin/src/live.rs:45`, `MAX_ITEM_BYTES`;
  `common-lib/src/messaging/client-plugin.ts:58` and `Home/ui/src/carry.ts:96`,
  `LIVE_ITEM_MAX_BYTES`); Home carrying it to the supervisor's frame and back in bytes
  (`Home/ui/src/carry.ts`). The dock's approval slot with the call held (`host.ts`,
  `dock-present` / `dock-dismiss`; `Home/ui/src/main.ts`, "ASKING").
  *On the Profiles branch (`claude/profiles-live`, `243cf76d99`), not on head:* `Live.followed`;
  Profiles as the first app: a published schema with a `Query` root and descriptions
  (`packages/user/Profiles/client-plugin/api/schema.graphql`), `live` and pending state in the
  plugin, the service's public `Changed` event with bounded text and its fold, a page
  (`ui/src/plugin-live.ts`) and a terminal view (`cli-view`) on the same queries, a list form
  (`profiles(accounts)` in a live query: a miss is null at its place,
  `client-plugin/src/query.rs:183-188`; the plugin's CALL of the same name, which other apps'
  plugins use, still answers a miss as an empty profile until a follow-up aligns it), the field `permission(what)` and the method
  `request_permission(what, why)`. Its page prepares its queries with a Vite plugin of its own
  (`ui/pql-prepared.vite.ts`), which is interim. Its walks: `ui/e2e/live.mjs` (the page) and
  `ui/e2e/terminal.mjs` (the terminal view beside the open page, a change each way).
  *On that branch's base, with the train (`a822760a17`), not on head:* the page build step
  `psibase_page_queries` (`web-apps.cmake:266`), the workspace package for the run time
  (`packages/psio-pql-runtime`, imported as `psio/pql-runtime`) and the example
  `tools/page-queries-example`. No app's page uses the step yet.
  *Not built:* `Mutation` and `Subscription` roots (intents are methods a page calls, in
  JSON); the caller class of a field refused by the broker (Profiles decides it inside the
  plugin); a field resolved from another app's plugin; typed cursors in the pinned PSIO (gofractally/psio#31: not
  established); any app but Profiles. Most plugins still send
  query text and read JSON (`host.query`).
- **Evidence in a transaction (a candidate, not on head when this was written):**
  `host.submit_with` and its bounds in the runtime; the broker's rules (the host's list of
  an app's verify services, the key verifiers refused, the app's own transaction only) with
  tests; `clpsi` reads the list from `packages` and `auth-delg`, puts the claims after
  the key's claim and the proofs after the signature, and says what a transaction carried;
  `packages/deprecated/EthBridge/tests/evidence_test.py` (out of the build with the bridge) publishes an ETH bridge deposit with its proof from a
  client plugin against a node. *The browser host's side (a candidate):* `supervisor.wasm`
  exports `host_lists_verifiers` and `set_verifiers` and hands the host call `verifiers`
  (`{"app"}`) and a submit's `evidence` to the host as JSON; the host reads the list from
  the chain with nothing of the plugin's (`host/verifiers.ts`, the terminal's rule and
  requests: `accounts` `getAccount`, `auth-delg` `owner`, `packages` `installed`, the auth
  services and the owners now), answers the
  broker, and THE CHECK reads it again at each of its three places (the host, the frame of
  the page that asked, the key store's side) and treats a transaction with evidence as a
  case of its own (own actions only, never under a standing permission, never asked about,
  the bounds again). The key store's side adds each checked piece through the legacy
  `transact` plugin's `add-evidence` and compares what is pushed with what was checked,
  claims and proofs included; the key claim in front must be the key the key store signed
  with and its proof the signature it made, and a transaction with evidence always has it.
  *Limits there:* the legacy plugin takes a proof of at most 262,144 bytes and claims and
  proofs of at most 1,048,576 bytes together (the contract allows more: what is over is
  refused in the host's words until signing is the vault's); an account that signs with no
  key sends no evidence, and one that signs with anything but one key cannot use the host;
  and the list is kept by the broker until the host ends (the terminal forgets it when the
  app's module changes; the check's own reads are of the moment). A plugin can send a host
  call named `verifiers` itself: all it obtains is a new read of its own app's list (the
  app is the broker's stamp, never an argument; one read at a time for an app).
  `e2e/client-host.mjs` reads the pushed claims and proofs from the bytes, and with the
  test service `VerifyMirror` (`packages/psibase_tests`, a service carrying the verify
  flag) deployed on the test app's account it shows a transaction with evidence APPLIED
  through the browser host and a wrong proof refused by the chain.
- `rust/psibase_client_plugin` (runtime), `rust/clpsi` (terminal host), the tokens client
  plugin and terminal view (`packages/user/Tokens/client-plugin`, `cli-view`): live balances,
  paged lists, history, sending and settling transfers, tested against a node by
  `rust/clpsi/tests/wallet_test.py` (not in ctest).
- `rust/psibase_broker`: the broker as its own crate, linked by `clpsi` and built as
  `supervisor.wasm`; no question per transaction for a user's own view on its own service; one
  transaction across plugins.

In the browser (covered by `Supervisor/ui/e2e/client-host.mjs` against a node, and by
`src/host/*.test.ts`):

- `packages/user/Supervisor/ui/src/host/`: `supervisor.wasm` driven as wasm (it had only been
  linked natively before), a client plugin over the plain boundary with the six inert WASI
  imports, the one event socket (packed, not JSON), persistent tables in IndexedDB with
  binding to an adapter, and the frame's side: who is signed in from the device's record and
  their token from the legacy key store each time a host starts, a transaction signed by the
  legacy key store.
- **Nothing of a credential is kept at rest by the host.** The token is read from the legacy
  store when a host starts and held in memory. What the host does keep is named in
  `host/storage-keys.ts` (the plugins' persistent tables, in IndexedDB, keyed by chain, user
  and app), and `clearHostState(app?)` there removes it: all of it when the browser is signed
  out or the network's chain id changes. With an app it removes one app's; logging one app
  out does NOT call it (the next point says when it must).
- `clientPlugin()` in common-lib: calls, events, state, sessions, `onPresent`.
- **Logging one app out does not clear what its plugin keeps on this device** (the user's
  kept choices survive signing back in). Some of what is kept are grants another app relies
  on: tokens' standing permissions, profiles' Permission table. That is safe only because
  a grant is honoured only while the user is signed in to the app that keeps it. For a
  TRANSACTION under a kept grant that is enforced where it is signed (the check, STANDING:
  the granting app must be entered as the same user, and the host must hold its own record
  of the grant), with tests. For a READ under a kept grant (profiles' Permission) it is not
  yet enforced by the host: a plugin no page opened is not loaded in the browser host, so
  nothing can exercise one; it MUST be enforced (a check of the granting app's session
  before any cross-app delivery, with a test) in the same change that builds loading such a
  plugin. If that check is ever not possible, the one-app logout must call
  `clearHostState(app)` instead.
- **Reads and receipts say their block in the browser host too** (host.ts, as
  `rust/clpsi/src/driver.rs`): `host.read` answers the bytes with the node's `Psibase-Block`
  and `Psibase-Block-Id`; `query`, `read` and `host.read_at(query, block)` are asked for at the
  floor of the page views they are for (`Psibase-At-Least-Block`, gofractally/psibase#2425;
  `read_at` at its own block where that is higher), and an answer below it is judged by
  `host/floor.ts` as "Everything read is tagged with its block" says: asked again at most 3
  times 350 ms apart (once, at once, after an answer the node parked), then given as it is
  with its stamp; more than 3 blocks short drops the floor. (Before #2425 a read was held
  for up to 34 asks 300 ms apart under the session's floor alone, and a read made because
  of ANOTHER account's event was not held at all.) Tests: `host/host-floor.test.ts` (a
  played node that ignores the header and one that honours it), `host/deps.test.ts`,
  `host/host-read.test.ts`. *The floor of the user's own transaction holds for a write too:* a receipt
  names the block its transaction is in while that block is still being produced, and the
  node tries the next transaction against its last head, so a transaction that depends on
  the one before would be refused for a state that does not have it yet; the host does not
  send one until it has seen the node's head at or above the floor (nothing is asked when a
  read or an event already showed it; otherwise the event socket's blocks say it, or one
  small stamped request of the supervisor's own origin, asked again 34 times 300 ms apart,
  and at that bound the transaction fails as the host's, not sent). Nothing refused is re-sent
  blind from the browser, and no transaction is pushed twice: so a receipt's block is always
  that of a first push (a node names a later block when a transaction already applied is
  pushed again, gofractally/psibase#2368; a host that re-sends must keep the first reply's). *A host transaction waits for its block, not
  for finality:* its push is sent with `wait_for=block` (what counts for a plugin is that
  the transaction is in a block that queries read; finality is a later status), and
  `Applied.block` is `block` of that reply's body (read where the legacy `transact`
  plugin's push is answered: `Supervisor.pushAnswered`), the node's own word. A reply
  that names no block gives no receipt: the block is never guessed.
- **A receipt through the host is of APPLICATION; a legacy page's is of finality.** A
  transaction a client plugin submits through the browser host returns when it is applied,
  in the block being produced; the same action sent by a legacy page returns at finality
  (the legacy `transact` plugin asks for no wait and the node's default is `final`). So a
  page that shows such a receipt treats it as PROVISIONAL (gofractally/psibase#2357, "A
  write's block"): block N is still being produced when the reply is sent, and may never be
  finished or may be replaced; it is confirmed by a read or an event stamped at or above N.
  What the plugin runtime already does about it: a row a plugin changed by its own write is
  tagged (N, no id) and is provisional; a read stamped below N is dropped, one at or above
  N replaces it and supplies the id; and if nothing at or above N has come within the bound
  (5 s) the row is read again rather than kept on the write's word. What is NOT built: the
  status stream that would say `final` (or that the block was replaced) for a transaction
  (#2311, section 9a): today nothing tells a page that a receipt's block became final.
  *The floor outlives the host:* the host that holds the session's floor ends with its last
  tab, so the only tab loaded again right after a receipt would start a host that reads
  below the user's own write; the frame that had the transaction signed therefore writes
  the receipt's block and the time at the supervisor's origin (`localStorage`,
  `psibase-client-host-floor:<chain>:<user>` = `{ floor, at }`: a block number and a time,
  no credential, removed by `clearHostState()`), a frame that greets a host within ten
  seconds of it states that block in its hello, and a host started or joined with one takes
  the higher of it and its own (floor-record.ts; an older or malformed record is never
  stated: a stale block would hold every read until the bound). (On Safari that record is
  seen only under pages of the same app: "What Safari keeps apart".)
  A host service this host does not have is refused
  as `no such method: <name>`, the one form a plugin recognises
  (`Error::is_unknown_method`), in the browser host and in the broker's own arm.
- **Consent step one (on head since 806d30335, 2 December 2026; the plugins' side and the standing-permission steps since dbf0298eb):** the check above in
  host.ts, frame.ts and `Supervisor.hostSubmit`; the broker's
  `under`, `fuel`; in the browser the broker asks the fuel app's plugin,
  having the host load `vserver`'s and `tokens`'s plugins when a transaction first needs
  them. *Since that commit, what is signed for a client plugin through the browser host is
  what was checked, on a network that bills too.* (Before it, the legacy `finish-tx` asked
  the legacy resource plugin for a refill, `auto-fill-gas-tank`, and appended its actions
  AFTER every check: the gap this closes.) The refill is in the checked list, the legacy
  refill is answered "nothing" for a host transaction, and the pushed transaction is compared
  with the checked list; `e2e/client-host.mjs` holds it to a billed chain (its FUEL steps
  read the pushed transaction's actions: a page's own transaction with a refill due is
  exactly the two pinned fuel actions and the page's, the fill being what is missing to the
  level kept on the device; changing the setting pushes no transaction; a legacy page's
  transaction carries no refill; with auto-fill off on the device nothing is added). What
  remains, by name: a transaction under a STANDING
  permission is refused on WebKit (the session of the app that keeps the permission cannot
  be established there); a plugin that no page has opened is not loaded, so a payment under
  a standing permission needs a page of the app that keeps the permission open in the same
  browser; and CONFIRMED (the user is asked by the host) is not built: such a transaction
  is refused, not sent unasked.
  The plugins' side: a standing permission is a row of the plugin's own table and nothing
  else (tokens' `Standing` and `StandingTo`, Profiles' `Permission`, accounts' `Trusted`):
  written on a request the plugin's own view started, removed when it is taken back or
  given up, and read by the plugin each time it decides. No host is told of one (the host's
  record of them, and `host::vouch` / `host::unvouch`, were removed on 16 December 2026).
- **What step two owes for a standing permission to work without a tab of the app that
  keeps it: loading a plugin no page has opened.** Today the shop's payment starts only
  while a page of the wallet is open in the same browser (`e2e/client-host.mjs` keeps one
  open and says so); otherwise the shop is answered "no client plugin tokens". The design,
  the same as the fuel app's path today (`load_fuel` / `fuel_loaded`): when a request is
  addressed to an app whose plugin is not loaded, the broker PARKS that request (a bounded
  number, for a bounded time) and tells the host by the notification host call `load`
  { app }; the host asks `sites` for the version of that app's `/client/client-plugin.wasm`,
  fetches it by version with the user's token, starts it under the SAME user's host, and
  answers `loaded(app, added)`; the broker then delivers the parked request, or fails it
  "no client plugin <app>". The condition that comes in the same change: before another
  app's request is delivered to a plugin loaded this way, the host checks that the key
  store has that app entered as the same user ("a kept grant needs its app's session"),
  and loads nothing otherwise.
- The shared worker (plan A): two tabs of one user are one host and one session; a
  transaction is signed by the frame of a tab that has a page of the app that started it.
- **Not built in the browser:** the elected tab (plan B); the vault as its own origin; the question to the user for a transaction that crosses
  apps (such a transaction is refused, not sent unasked), and with it its NAMED CONDITION,
  "a kept grant needs its app's session": before any request of one app is delivered to
  another app's plugin, the host checks that the user is signed in to that other app in
  this browser, with a test (see the point on logging one app out, above) and `host.ask`; bringing another
  app's page to the front for `present`; loading a plugin that another plugin addresses and no
  page has opened; a query in a form
  other than GraphQL text on the socket (a pql request is carried on `claude/forum`: see
  "pql" below).

Also on head, terminal only (every item is covered by `wallet_test.py` against a node):

- **The user's own files, in the terminal** (gofractally/psibase#2430; see "The user's own
  files" and "An app's commands"): the six host services (`pick_files`, `file_info`,
  `read_file`, `save_file`, `write_file`, `finish_file`) in the runtime
  (`psibase_client_plugin/src/host.rs`) and in clpsi (`driver.rs`; the rule and the chooser
  in `files.rs`), the chooser as a question of the terminal whose view asked (`tui.rs`,
  `screen.rs`), and `clpsi <app> <command> <file>…` (`reflect.rs`, `command.rs`). The first
  app on them is `ipfs`: its plugin's `api::local` (`choose`, `send_chosen`, `keep`, `work`,
  the commands `ls`, `upload`, `publish`, `download`) and its terminal view
  (`packages/user/Ipfs/cli-view`, installed as `/cli/cli.wasm`). Tests: `files::tests` (the
  chooser's keys, completion, marking; the rule) and three in `driver::tests` (a number that
  was not given, another app's, a request another app's view started, nobody at a screen,
  files named on the command line), `tui::tests` (the chooser on a terminal: clpsi's bar,
  every key its own), `reflect::tests` (a command line), the plugin with a
  played host (`Ipfs/client-plugin/tests/files.rs`: a file of 5 MiB read in pieces, stored
  and kept again byte for byte) and the view (`Ipfs/cli-view/tests/screen.rs`). `packages/user/Ipfs/live/terminal.py` is
  the same against a node (a real clpsi: sign in, upload, list, download and compare,
  publish, unpin, and the view with keys); it was WRITTEN AND NOT YET RUN. NOT built:
  the browser's half; a chooser on a terminal ATTACHED to a broker process is drawn by that
  process (same machine, same user) from the directory the terminal said it was started in;
  a folder kept on the device whole; a clipboard.
- Client plugins for nft, sites and profiles, each in `packages/user/<App>/client-plugin`
  (interface in `api/`), and a terminal view for profiles (`cli-view`).
- The tokens client plugin complete: the issuer's commands, an icon (stored through the Files app, `ipfs`), ownership (through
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
  *Profiles asks once (2026-12-10, Forum in the dock):* its approval page is `/approve.html` (the
  question and two buttons, one press; `packages/user/Profiles/ui/approve.html`); both answers are
  kept by its plugin in persistent tables (`Permission`, `Declined`) and neither is asked for
  again; the calls an app makes together are ONE request, each joining the one presentation; a
  question the user put off ("Not now": the host ended the presentation undecided) is not raised
  again by the app's next calls, the request waits in Profiles and comes up by itself no sooner
  than a day later (`Raised`, `RAISE_AGAIN_MS`). The dock joins a `present` said again for the
  request it is showing (it used to answer it `undecided`, which released every waiting call).
  NOT DECIDED: whether reading what `profiles+1` answers anybody should need a permission at all.
- **The dock is one bar (2026-12-10; `packages/user/Home`, its README decisions 3, 4, 17 to 20).**
  The dock's bar is the only bar around an app: the network (a button that opens the account's
  favourite apps), which app is open, the account with its fuel as a line under the name. It shows
  only what the dock and the supervisor know; an app has no way to put anything in it, and draws no
  header of its own in its frame (Forum is the example; `packages/user/Supervisor/DOCK-APPS.md`
  section 3). Everything the bar opens, the dock's notes and another app's approval page hang from
  under the bar. The bar's two figures (fuel in percent, the balance of the billing token) are
  read through the one supervisor from the apps that own them, on channels the dock opens AS THOSE
  APPS' VIEWS (`vserver`: `fuel()`; `tokens`: `token`, `balances`), which the owner confirmed as
  the rule: a bundled app may act as a view of another app where the query permission is granted,
  because it only reports what the source app says; an app that is not bundled needs that grant.
  No change to the supervisor. A change of the dock's account loads every app's frame anew at the
  same address. NOT BUILT: the notifications bell (its data is undecided); favourites kept
  anywhere but on the device; Files, Contacts and Resources dropping their own header in a frame.
- **What an account is called (a candidate, #2699, 18 December 2026; not on head; see "What
  an account is called"):** `host::account_names`, `host::account_of` and
  `rt::user_number` in the runtime (`psibase_client_plugin/src/host.rs`, `rt.rs`; the rule
  every host answers by and the played host in `names.rs`). The broker carries both calls
  with no change of its own. Answered by the browser's host (`Supervisor/ui/src/host/host.ts`
  through `pql.ts` and `shared-ui/lib/account-resolver.ts`, where the one store of names
  behind every app's reads became one for each app and one for the host) and by `clpsi`
  (`driver.rs`, `Naming`). Tests: the cases of
  `psibase_client_plugin/tests/data/host-account-names.json` in all three
  (`psibase_client_plugin/tests/names.rs`, `driver::tests`, `host/account-names.test.ts`),
  `psibase_broker/tests/names.rs` (two apps' plugins, the app the broker names), and
  `host/live-wasm.test.ts` (a real plugin through the real `supervisor.wasm`: the wire).
  With a played node only: NOT yet run against a node, in a browser or under a real `clpsi`.
  *Not built:* a wording helper for a plugin's sentences; one request shared by two calls of
  an app that ask the same number at the same time (each makes its own).
- **Contacts (a candidate, gofractally/psibase#2436; not on head, not covered by
  `wallet_test.py`, in no default package set):** `packages/user/Contacts`: a client plugin
  whose state is NOT a mirror of the chain: the user's contacts are a persistent table kept
  by the host (this device, this user), never on chain; the list moves to another device as
  a text (`export_list` / `import_list`). Its service has no table and no action: it
  answers the one query the plugin needs (does an account exist), since a plugin queries
  only its own service. Another app gets one contact the user chooses in Contacts' own view
  (`pick`: `host.present`, `needs-user`, the choice kept in a persistent table until the
  app's call is delivered once more) or a name resolved (`resolve`, under a permission
  asked once, as profiles'). A terminal view. Tested against a played host and a played
  plugin only (`client-plugin/tests`, `cli-view/tests`): NOT yet run under `clpsi` or the
  browser host against a node (`packages/user/Contacts/test/contacts_clpsi_test.py` is
  written for that and has not been run). *Not built:* the page (a layout to review:
  `packages/user/Contacts/ui/MOCK.md`); a way for an app's page in a browser to send the
  user to Contacts for a `pick` and back (the general gap of `present` across apps'
  pages, above); carrying over the legacy Profiles plugin's list (a client plugin cannot
  read the legacy store).
- What a plugin asks its own service is opaque to the host and the broker: `host.query` and
  `host.subscribe` take a content type and bytes and give the answer's bytes (today GraphQL
  text and JSON; a compiled query with a packed answer is another content type). Query text
  and answer parsing are in one module per plugin.
- **pql (a candidate on `claude/forum`, 10 December 2026; not on head).** A service that
  answers pql (a GraphQL query compiled against the schema it publishes: `POST /pql`,
  answered in pssz; `GET /pql-schema`) parses no GraphQL text. All conversion is in two
  places, and neither a service nor a plugin has any:
  - **The host compiles.** A plugin sends GraphQL text and reads a GraphQL answer (JSON), as
    before (`host::query`, `read`, `read_at`, `subscribe`). The host asks each service once
    whether it publishes a schema; if it does, the host compiles the text, sends the compiled
    query to `/pql` (for a subscription: on the event socket) and writes the answer as JSON;
    if not, the text goes to `/graphql` as it always did. A service that says the query was
    compiled for other field definitions has its schema fetched again and the query sent
    again, once. `host/pql.ts` in the Supervisor (psio's JS client) and `rust/clpsi/src/pql.rs`
    (psio's Rust client); `host/pql-fixture.json` holds what the terminal's host sends and
    reads, and the browser's host is tested to the same bytes.
  - **`http` has a virtual `/graphql`** for what has no host (curl, a script): for a service
    that publishes a pql schema, GraphQL text POSTed to its `/graphql` is compiled on the
    chain (the `http+2` service, `GraphqlProxy`: psio's C++ client), the service's `/pql` is
    asked as the request would have been delivered, and the answer is a GraphQL response.
    A service that answers `/graphql` itself is untouched.

  A published schema is not a promise that it holds every field: a service that answers both
  doors itself (one on its way from text to pql) may have at its own `/graphql` fields its pql
  schema lacks (Tokens before it was pql only: `history`, `tokenHistory`, `accepted`). So a
  text that does not compile against the schema the service publishes now is not refused by a
  host: it is sent as text to `/graphql` (a subscription likewise), and the node's virtual
  door, when the text does not compile there either, asks the service's OWN `/graphql` before
  it answers with the compiler's words (only a service with no text door gets those). Both
  hosts and `http` did refuse such a text until 10 December 2026, which made every account's
  history unreadable in the Wallet on a chain with such a Tokens.
  A query compiled before it reaches the host is carried as it is: `application/x-pql` to
  `/pql`, `application/x-pql-schema` (an empty body) is the service's `GET /pql-schema`
  (`host::door` in `rust/psibase_client_plugin`, `host/door.ts` in the Supervisor; the same
  session, floor and block stamp). Forum's query service serves `/pql` and `/pql-schema`
  only; its client plugin sends text. Not run against a node or in a browser yet.
  The query services of Tokens, Nft, Profiles and Contacts serve `/pql` and
  `/pql-schema` only as well (no async-graphql, `serve_graphql` or GraphiQL in them); their
  plugins and pages send the same text as before. For them the psibase Rust library has the
  pql forms of its two pagers: `TableQuery::pql()` and `EventQuery::pql()`
  (`psibase::pql::EventConnection`), the same rows, cursors and `pageInfo` as the
  async-graphql ones. *Not migrated:* Ipfs (its client plugin fetches a chunk by POSTing
  `application/x-ipfs-chunk` to `/graphql`, and the virtual `/graphql` of a service with a
  pql schema refuses a body that is not GraphQL: that request needs a door first), and after
  it Bridge and Relay. Chain tests only; not run against a node or in a browser.
- Failures carry a kind (`declined`, `chain`, `unknown-outcome`, `instance-ended`,
  `not-signed-in`, `host`, `needs-user`, `refused`; `needs-user: no-terminal: …` is the
  terminal host's word for "nobody is there to be asked", which is not `declined`); a subscription's end too (`no-place`,
  `lost`, `too-slow`, `reset`), and the wait before a full node is asked again is the host's.

On the branch `claude/clpsi-next` (terminal only; each covered by `wallet_test.py` and native
tests):

- tokens' `request_permission` and `balances_of_user` are redirects to the wallet's own view
  (the same mechanism as profiles: a persistent request table, `host.present`, `needs-user`,
  the broker delivering the caller's request once more). The wallet's view explains the limits
  and takes the decision; a request can be decided in another run of the program; a decision
  waits on record until the app that asked has heard it. Nothing of tokens uses `host.ask`.
- tokens' `request_payment` is the same redirect for a movement of the user's tokens into a
  transaction the ASKING app opened (`tx_open` / `tx_add` / `tx_submit`): approved once (the
  approval covers exactly the recorded request and is used up by the asker's retry) or with a
  standing permission scoped to (app, token, destination), the wallet's plugin adds its own
  `transfer` and the asker submits one transaction. The record is read by its id, which is
  128 random bits, by the wallet's own view only (`request(id)`; one refusal, `no-request`,
  for every id nothing is under). The wallet's plugin adds its `transfer` WITH ITS WORD that
  the user allowed it (`SharedTransaction::add_allowed`, `Once` or `Standing`:
  gofractally/psibase#2463), and both hosts then sign the asker's one transaction with no
  further question: `clpsi` asks nothing after the wallet's screen, and the browser host
  signs it under its check's JOINED branch (each other app's service named by the broker with
  how its own plugin said the user allowed it, `once` or `standing`, on that plugin's word). An
  action another app's plugin adds WITHOUT that word is asked about in the terminal and
  refused in a browser, as before: the wallet's `deposit_into`, `withdraw_from` and
  `accept_into`, and every joining method of nft and sites, are such today. The rule,
  what the host now trusts, and the list of every such method are in
  `packages/user/Supervisor/SHARED-TRANSACTION.md`; `rust/psibase_broker/tests/allowed_sites.rs`
  holds the list of the lines that say the word. See `packages/user/Tokens/client-plugin/README.md`.
- The landing page as an app: `packages/user/Www/client-plugin` and `cli-view`; `card()` in
  the tokens and profiles client plugins; `clpsi` with no app opens `www`, F1 comes
  back to it, Enter on a card opens the app; the head block ticks with nobody signed in. The
  host's sign-in screen (`rust/clpsi/src/signin.rs`): an account whose key is in the vault
  (the passphrase asked by the host), or an account name and a key file; a key that is not
  the account's, or an account that does not exist, is said in words. Signing in through the browser, the terminal's
  half (the first entry of that screen; "Signing in to the terminal client through the
  browser" above is its specification): the one-time key, the link and the checksum code,
  the listener on 127.0.0.1 for the page's form POST, the paste as a fallback only, the
  checks, the key into the vault, "this account's key was replaced; sign in again" when the
  node no longer takes the terminal's key; with a stand-in for the page
  (`rust/clpsi/tests/cli_login_page.py`) and a test mode of the real listener for the page's
  own tests (`clpsi sign-in --test-key`). NOT built: the page itself
  (`supervisor`'s `cli-login.html`, its owners'), and creating an account from the terminal:
  accounts are made in the browser with a passkey, and the landing page says so. Where a chain's `www` has no client plugin
  and terminal view yet, clpsi shows its own list of apps as before.
- A caller's wait while a presentation is open: held, as said under "Asking the user".
- A subscription the node refuses, or whose answer the plugin cannot read, is no longer waited
  on forever: the plugin's sync state says `failed` with the node's word, reads that waited
  for the first answer fail with the kind `refused`, the plugin asks again at once and the
  HOST holds an app's next subscription back after one came to nothing. The terminal host
  (`clpsi`) passes it on by a schedule (3 s, doubling, at most a minute). The browser host
  sets no timer for it: a subscription that failed is not asked for again because time
  passed. Its call stays open until a person's moment in that app (a page of the app
  connects, calls its plugin, opens a live query on it, or comes to the front) that comes
  not sooner than the wait (2 s, doubling, at most a minute); a moment of another app's page
  passes nothing on, except for an app that has no page and no dock channel of its own in
  that host (its plugin runs because another app's plugin addressed it): a moment of any
  page there is taken for it. WHICH of the app's next subscriptions the browser host holds:
  after one the node refused, one whose query could not be made ready, and a guest's, every
  one, whatever it asks. After one its plugin let go of within a second of its answer, only
  THE SAME QUERY asked again (the request as the plugin made it, content type and body,
  compared exactly): that answer was of no use to the plugin, and the same question would
  get the same. A DIFFERENT query is passed on at once and is no failure: a plugin that
  keeps one subscription for all it follows opens it anew, wider, each time a view asks for
  one more part, and lets go of the one before, answered a moment ago and of use. So that a
  plugin which changes its query in every turn does not ask the node in every turn, the
  eighth short-lived one in a row (`SHORT_ROW`) holds the app's next ones whatever they
  ask; one that was kept for a second ends the row. A replacement by a query not yet let go
  of in the row does not lengthen the wait: the same query asked again, and the first hold
  at the bound, wait 2 s. WHILE one is held the browser host SAYS SO, for the plugin is told
  nothing new and its page would go on saying it is live: it tells that app's pages the
  state "not live", with the reason in words, from the hold until the subscription is passed
  on AND answered, then "live" again; each change once. Not the dock's own channel to the
  app's plugin (there "not live" is a host that lost the network), and not a guest's page;
  and while the socket's own word is not "live", that word is what a page is told.
  The terminal host does not tell a replacement from a failure yet:
  there every subscription let go of before its answer, or within 2 s of it, delays the
  app's next one by its schedule, whatever that asks.
  A stream a plugin lets go of is cancelled at the node (`cancel`).
- The vault takes both curves the chain's signature service accepts: P-256 (PEM) and secp256k1
  (PEM or WIF), keeping a secp256k1 public key's point in the form the key says; `clpsi key
  import` / `export [--pem|--wif]`. Signing in is signed through the broker like everything
  else (`Broker::sign_in`: for the broker's user, once). The exception had been made because
  no module is part of signing in; that is no reason for the vault to be reached any other way.
- Fuel: `packages/system/VirtualServer/client-plugin` (`fuel()`, `top_up(tx)`), tokens'
  `refuel`, the broker's question to the fuel app before a transaction is signed
  (`Broker::set_fuel_app`), and the failure kind `out-of-fuel`. On a chain with billing an
  account whose fuel is below its threshold has it refilled in the same transaction, whatever
  app the transaction is of.
- A running client plugin learns that its app's file changed (issue 2717; a candidate on
  `claude/clpsi-site-changed`, not on head when this was written; see "When an app's client
  plugin changes on the network"). The terminal's own listeners on its event socket
  (`rust/clpsi/src/events.rs`: one filter a service, the block event's reader the first of
  them; `rust/clpsi/src/site_changed.rs`: the two events, decoded with psio's records); an
  event marks an app whose plugin runs and nothing else (`Driver::site_changed`); the file is
  asked for when a view is opened or entered (`tui::App::open` calls `Driver::entered`;
  `Apps::plugin_again`: the site's ETag makes that a request without a body when nothing
  changed, the block the answer is to be of goes with it, and the SHA-256 of the bytes
  decides); a changed client plugin is started again as a new instance that rebuilds from
  the node, its views are started again, and the frame says so. Nothing is compared on a
  clock any more: `$CLPSI_MODULE_CHECK_MS` is gone. Tests, none of which opens a port: the
  socket's messages and the node's answers for the apps' files are played
  (`events::tests`, `site_changed::tests`, `apps::tests`, the `driver::tests` under "A
  plugin that was upgraded on the network", `tui::tests`); `tests/wallet_test.py` C8 walks a
  `--dev` file that changes while its view is in front, and was not run for this change.
  The browser host's side is PR 2715 (issue 2705): `Supervisor/ui/src/host/events.ts` (the
  listener registry), `site-changed.ts`, and in `host.ts` `siteChanged`, `mayHaveChanged`,
  `fresh`, `askAgain` and the message `app-updated`.

- tokens' node queries are connections (landed in e74e0cce0 and 6dc0f9d60): `mine`,
  `heldByMe` and `ownedTokens`, with stored keys token-first;
  a view holds the first page of each list and knows how far it reaches. The client plugin's
  subscription is that first page, kept current by events; what is beyond it is read with
  `host.query` from the same connections. Two known shortcuts: a live view does not yet read
  past its first page (rows beyond it are a read at a block, asked again when a movement is
  taken, not folded with events), and `ownedTokens` still finds its rows by a bounded scan of
  nft, awaiting the decision on how tokens learns who owns a token.

- The way home and pointing (see "Finding the way"): the client's home key with a way back,
  Esc as the view's "back" with the client leaving a view that ignores it, the bar's own
  regions, and hit regions in a frame (the wallet's tabs, the landing page's cards).
- A transaction is pushed at the level `block` and its outcome told at once (a failure within
  seconds, not when it expires). The node trial-runs a transaction against its last head,
  which can be older than the block whose events the client already has; so clpsi pushes
  ONCE, with `after=N` (gofractally/psibase#2368), N the higher of the session's floor (its
  own last applied transaction, `--at-least-block`) and the highest block the event socket
  has told this client of, and the node holds the transaction until its head is at N. N
  never comes from anything a page, a view or a plugin supplies: its only sources are the
  node's own reply to this session's last transaction, the node's event socket, and the
  command line of whoever started clpsi. The block a plugin names for a read
  (`host.read_at`) is used for that read and for nothing else. A
  refusal is reported once; the node's "Not tried: …" (401, 409, 413, 429, 503) is reported
  in its words as the host's failure "the node did not try the transaction, so nothing was
  applied"; nothing is sent again. Without an account's session a push names no block.
- The contract's version (`contract()`, refused in words on a mismatch) and `Frame::hits`
  as a trailing optional, with a test that an older clpsi runs today's views and today's
  clpsi runs older views.
- Resources (`vserver`'s client plugin: `fuel`, `card`, `fill`, `set_auto_fill`; its terminal
  view; a card on the landing page). It is NOT live: `vserver` emits no event when fuel is
  used, so the page reads when opened, after a command, and on `r`. That is a gap in the
  service against "a service whose state a client shows emits a UI event when it changes".
- Block tags (`stamp`, `host.read`, `Applied.block`), used by Profiles and Resources so that
  neither reads again to learn of its own write; `clpsi call` prints the applied block and
  takes `--at-least-block`; `card_changed` from the runtime through the broker, and the
  landing page without its timer. NOT the end state: reads still travel by HTTP (stamped);
  they move onto the event socket with the protocol revision that adds the pql body
  (gofractally/psibase#2311). No refused transaction is re-sent: a push names the block it is
  to be tried at or after, and the node holds it until then (#2368). `host.read_at(query, block)`
  is a read of that block or later (it names the block to the node, which waits for it; the
  client asks once more where the node answers below it all the same, when the node's blocks
  say that block); a session never reads below the block of its
  own last applied transaction. No timed
  re-read remains in the wallet: its owned tokens follow the service's `OwnedSet` event (a
  token new to the list is read with `read_at` for the event's block), its list pages past
  the tables and its history take their block from `host.read`'s stamp, and a receipt says
  the block its transaction is in. `www` still keeps the head by a subscription that asks
  no service, and waits 2 s before asking again when that ends.
- For other apps' plugins, tokens' client plugin also has `withdraw_from(tx, token, kind,
  amount_units, memo)` (the mirror of `deposit_into`: out of what the CALLING app holds for
  the user, to the user's own balance; the custodian is never an argument) and
  `balance_of_user(token)` (one balance, under the same decision as `balances_of_user`).
  `sub_accounts_of(token, page)` lists one token's sub-accounts with the service's
  `mine(user, tokenId, trustee: user)`; a sub-account is looked up with `address(...)`.
- An app whose plugin holds no subscription is not said to be "connecting": the title bar
  says nothing of a connection until one is opened. The landing page lists a candidate app
  only where its modules exist (a candidate without modules is not listed).
- Sub-accounts in the wallet (the client plugin's `sub_accounts`, `create_sub_account`,
  `sub_deposit`, `sub_withdraw`, `sub_move`, `name_sub_account`, `set_offer`; the terminal
  wallet's screen 7): an amount set apart under a name is an escrow the user holds for
  themselves. With it every write action of tokens' service has a client method and a
  screen: the table is in `packages/user/Tokens/client-plugin/README.md`.

Built but not exercised by any host: `supervisor.wasm`'s interface for a host that is not Rust
(`rust/psibase_broker/src/wasm.rs`); it does not yet carry `Broker::sign` or
`end_presentation`. Written and not wired to anything: the view API for a web page
(`client-plugin.ts`, on the side branch `claude/web-view-api`).

Not started: the browser host; moving the web wallet onto the client plugin; serving the
modules from packages (a script uploads them to a test chain: `tools/clpsi-demo`); the passkey
hand-off; `gupsi`.

Known shortcuts and gaps in the prototype:

- `clpsi` assembles and pushes transactions itself (the design gives that to client plugins
  for `transact` and `auth-sig`).
- A refill takes up to what is missing from the user's balance of the billing token, as the
  legacy path does: the transaction it travels with can then find less than it meant to spend.
  Nothing serves `vserver`'s `/client/client-plugin.wasm` from a package yet (`--dev vserver=<dir>`
  meanwhile; without it clpsi says once that fuel is not kept up).
- The client plugins that pack a service's actions are built for `wasm32-wasip1` with six
  inert WASI imports because the `psibase` crate needs them.
- Standing permissions have two stores while both kinds of plugin exist: the legacy plugin's (the
  browser) and the client plugin's persistent table (`clpsi`).
- The tokens client plugin keeps the first page of each list current by events; rows beyond
  it are read from the node at a block and not folded with events. A list goes on after the
  last key the plugin's view holds of it (its reach), one query a call. Its table of owned tokens
  is read again on a token's change, a movement and the user's own commands, not on a change
  of owner made elsewhere.
- **The terminal's host as a process of its own, stage 1** (`rust/clpsi/src/brokerd.rs`;
  `wallet_test.py` C19 and the whole wallet run through it). A signed-in user's `clpsi open`
  (also `--headless`) is a terminal of `clpsi broker serve`, started on demand: the terminal
  sends `hello`, `key`, `mouse`, `resize`, `bye` and is sent `frame`, `notice`, `ended`
  (pssz records behind a 4-byte length; a frame says how many of the terminal's records it
  answers, so a script's screen is never the one before its key). The process holds the
  user's lock, checks the peer's uid before it reads anything, stays for a grace (3 s) after
  its terminal has gone, and ends at once when its session is over (signed out, signed in as
  another). *The socket is not beside the lock:* a socket's path is bounded (104 bytes on
  macOS), and `<home>/<chain id>/<user>/broker.sock` does not fit; it is
  `<home>/broker/<digest of chain and user>.sock`, in a directory of its own (0700; the
  socket 0600). *Settings:* a terminal's hello names what it would start a process with (the
  node, `--dev`, the `CLPSI_*` variables, who is signed in, the session's token as a digest);
  a process started with something else ends if no terminal is attached (a new one starts)
  and otherwise refuses in words that name the setting. *The passphrase* a terminal's
  process was given (`$CLPSI_PASSPHRASE`) is in its hello only when the directory and the
  socket are the user's alone, is held for that connection's questions and dropped with it;
  otherwise the key counts as locked for that terminal. A guest's session and `--private`
  (`$CLPSI_PRIVATE`) run a broker in the terminal's own process. If the process ends under a
  terminal, the terminal says so on the whole screen and starts another on Enter. A
  terminal waits for a process it started by listening for the line the process writes
  when its socket is bound (at most 30 s), and for a lock to be let go of by waiting for the
  lock (at most 2 s): nothing is tried again on a timer.
  *The process is no terminal's:* it is started in a session of its own (`setsid`), with no
  controlling terminal, its input nothing, its error stream (and its output, once it has
  said that its socket is bound) its log, `<home>/broker/<digest>.log` (0600). A hang-up
  of the terminal that started it is not its to hear. (Before this, the process was a
  child in that terminal's session: closing that terminal's window ended the process
  under whoever was attached, and left its socket behind.) *An app that does not open*
  inside the process is said to the terminal that asked, in the words a private clpsi
  says; the process and its plugins stay for the next terminal.
  *The interactive terminal is tested in a real pseudo-terminal*
  (`rust/clpsi/tests/pty_test.py`, against a node; not in ctest): the bytes of arrows,
  Enter, Esc, F1, Ctrl-G, Ctrl-C and presses of the pointer; the window's size changed;
  the window closed (a hang-up); a second terminal while one is attached; the process
  killed under a terminal and started again on Enter; an app that does not open; and the
  same with `--private`. It holds that a terminal leaves its tty as it found it (termios
  equal, the alternate screen left, the cursor shown, the mouse let go of) and that after
  the last terminal and the grace there is no process, no socket, and the lock is free.
  *What the pty test found besides:* a clpsi that runs wasm in the terminal's own process
  (`--private`, a guest; every clpsi before stage 1) ended at a resize of its window in
  one run of ten, on macOS, with `mach_msg failed with 268451845`: wasmtime's thread for
  traps there waits in `mach_msg` and aborts the process when a signal (here SIGWINCH)
  interrupts that wait. Every engine of clpsi is now made without that thread
  (`wasm::config`: traps by signal handlers, as on every other unix).
  *The vault process is NOT detached this way* (unchanged here): where a terminal's own
  process starts it (`--private`, a guest, `clpsi login`, `clpsi key`, `clpsi call`), it
  is a child in that terminal's session and a hang-up of that terminal ends it (seen in a
  pty with `--private` and with `clpsi key list`: its keys are locked again; nothing is
  lost). Started by the broker process, it is
  in the broker process's session and a terminal's hang-up does not reach it.
  *What a plugin keeps in memory now outlives a terminal* (it lasts as long as the process:
  "declined, not again in this session" holds for the next terminal within the grace).
  NOT built (stages 2 to 4): a second terminal attached (today it runs a broker of its own,
  as below), views per terminal outside the broker, `clpsi call` and `session` attached, a
  host question routed to the terminal whose input caused it, and the tests with several
  processes. A connection from another uid is refused by one comparison that a unit test
  holds; no test makes such a connection (it needs a second account on the machine).
- **The terminal's host as a process of its own, stage 2a and 2b: every terminal of a user in
  ONE process** (`rust/clpsi/src/views.rs`, `driver.rs` `Terminal`, `brokerd.rs` `serve`).
  Nobody is told `busy`: a second, third `clpsi open` of a signed-in user attaches to the
  process that runs, and there is one instance of each plugin, one event socket and one
  vault client for all of them. *Views* are run by the process OUTSIDE the broker, a set per
  terminal (the broker has room for one view per app); to the broker the process is an
  outside requester whose requests it stamps as the app's view's. *What is a terminal's
  own:* its screen (what its views drew), what is in front, its sign-in screen, its
  notice, its questions, and what its person gave beforehand (`--yes`, the passphrase of
  its hello, `--at-least-block`, whether a browser may be opened). *Whose a host call is:*
  the terminal whose view made the request at the root of the chain of requests the call
  serves (the broker's `root`; the process keeps which terminal's view made it, also for
  a message a view sent without wanting an answer). A question (`host.ask`, "Sign this
  transaction?", the passphrase of the key) is put before THAT terminal and is answered
  only there; a view is presented (`host.present`) on that terminal; `--yes` and the
  passphrase one terminal gave are never used for another terminal's transaction; a
  read's and a push's block (`--at-least-block`) is the asking terminal's. *What is
  nobody's* (a plugin acted of its own accord, on an event or a timer; or the terminal has
  left) is never put before whoever is attached, and it is not the user's "no" either.
  *A transaction no view asked for is not signed*, whatever kind it is (one that crosses
  apps, one under a standing permission, one a plugin sends of its own accord with
  `--yes` given): it is refused whole before anything is packed or asked, as the browser
  host refuses one no page asked for, `host: no view asked for this transaction` (the
  broker's `root` is 0), or, where the view's request it answers has ended since or was
  another app's view's, with the sentence that says so (`driver.rs` `view_that_asked`).
  *The one way through for it is the BACKGROUND branch* (above), which the terminal host
  keeps as the browser does (`driver.rs` `in_background`): the app's own plugin's
  `submit_under`, the user's switch on for the app (`clpsi background`), and a view of the
  app open at a terminal of this run, whose transaction it then is; nobody is asked
  anything for it, and `--yes` does not stand for the switch. What that rule refuses is
  told `host: no view asked for this transaction: ` and which condition failed. What it
  lets through is TOLD TO THE PERSON at that terminal when the network's answer is known
  (`driver.rs` `acted`): clpsi's own sentence, and the app's words apart from it; on the
  screen's bars in clpsi's colour until the person lets it go, or one line on the error
  stream of a command's run.
  A question (`host.ask`, a chooser), and "Sign this transaction?" or a locked key's
  passphrase that was open when its terminal left, are refused
  with the host's OWN refusal, `needs-user: no-terminal: <sentence>` (the kind
  `needs-user`; `Error::needed()` is none for it; the word is the ONE constant
  `psibase_client_plugin::NO_TERMINAL`, built by `no_terminal(..)` and read by
  `Error::is_no_terminal()`, for the host and for plugins alike; a kind of its own when
  the contract next changes, gofractally/psibase#2382), never `declined`; a presentation is
  answered `needs-user` "no view can be shown now". Nobody-to-ask consumes nothing (no
  question shown, nothing approved or signed, the transaction forgotten whole) and
  leaves the request askable: the same call for a terminal that is there is asked there.
  (Before, with no terminal attached, such a question waited for the next terminal that
  came.) *Told to
  every terminal:* a plugin's events (each terminal's views of the app, and its notice),
  a module that changed on the network (each starts its own view again), a replaced key,
  a decision made (`host.dismiss`: each looks whether it is the one it shows), and the
  home's session changed by another process (the whole-screen notice; each goes on when
  its own person presses Enter). *A terminal that leaves* takes its open questions (they
  are refused as nobody's, `no-terminal`: its person did not say no), what it lent (its
  passphrase, what it lent of the passphrases clpsi keeps), its undecided presentations and its views with it; the others go on.
  *A terminal that signs out or in as another* ends with that; the process was that
  session's, takes no terminal with other settings meanwhile, and ends with its last
  terminal (the others are told by the home's session, as above) with no grace. *Still
  the process's, not a terminal's:* the pause of WAITS while a question is open (ANY
  terminal's open question stops the time a module has to answer another, 120 s, and the
  fuel app's 8 s; these are the only deadlines the pause moves), and the vault's unlocked
  key (once a passphrase has unlocked it, the key is unlocked for the user, as with one
  terminal). *Never paused, by any terminal's question:* what EXPIRES. The one expiry on
  the broker's clock, a request held for a decision in a presented view (30 minutes, with
  the requests it was made for), is not moved by `Broker::expire`'s pause, and the host
  tells the broker the time also while a question is open; the others never were on that
  clock (a plugin's own request lifetimes read the system's time; the sign-in link's
  countdown; a transaction's expiration). *A terminal's own, carried with it and in no
  variable of the process:* whether a browser is opened for its sign-in (from its hello
  to its sign-in screen), what its sign-in came to (the app to open next, the passphrase
  to keep), and what it lent of the passphrases clpsi keeps (tried for its own
  transaction and on its own sign-in screen only; every terminal of the user lends from
  the same store, so "the other terminal is asked" holds only for typed passphrases). NOT built: `clpsi call` / `clpsi session`
  attaching (stage 2d); the tests with two real terminals beyond `wallet_test.py` C18's
  (one is asked, the other is not and its passphrase signs nothing) and `pty_test.py` P1's
  second terminal (stage 2c: a permission given in A shown on B's open screen, a question
  raised in A not answerable from B through real keys, the process killed under two).
  Unit tests: `views.rs` (9, a real broker and fake modules), `driver.rs` (a driver
  with two terminals: whose question, nobody's, a terminal that leaves, `--yes`, the
  screen, events, the floor, the clock, a clpsi with a broker of its own unchanged; and
  nobody-to-ask as the host's own refusal, consuming nothing, askable again; an expiry
  passing while another terminal sits at a question, a wait not), `brokerd.rs` (two
  hellos that differ in the browser setting, down to each one's sign-in screen; what a
  terminal lent gone when it detaches from a live driver), `psibase_broker` (the pause
  moves waits and never what is held). `pty_test.py` P10: two real terminals of one
  process, with and without `--no-browser`.
- Two `clpsi` of one user AT ONCE in their own processes (`--private`, a guest) are still two brokers; they share only the plugins' persistent tables
  (a file, written whole under a lock). What was built
  toward one broker per user before stage 1 (step A): the first attended `clpsi` of a user on a home holds that user's
  lock (`<home>/<chain>/<user>/broker.lock`, held while its session lasts; `clpsi call`
  and `clpsi session` take none); a second says on its title bar that it is a second,
  separate view (a broker and plugin instances of its own: what one writes to a
  persistent table the other's plugin reads next, but an open screen is not told; seen
  with two processes: a permission given in one did not appear on the other's open
  Permissions screen, nor when that screen was left and entered again in the same run);
  and when another process signs the home out, or in, an attended `clpsi` says so on the
  whole screen in its own colour ("this home is now signed in as bob (changed in another
  terminal)") and waits for Enter: no key reaches a view, a question or a command
  meanwhile, and what was open is discarded with the session, never carried over to the
  other user. Two such processes still each ask their own fuel plugin before signing
  (not observed side by side); that ends with the one broker.
- A plugin's change is told by the chain (the two site events) and asked for when a view is
  opened or entered. What that leaves: a view that stays in front is told nothing while its
  app's site changes (the browser's pages get `app-updated`; the terminal has no such notice
  yet); a view's own file is not compared by itself, a view is started again with its
  plugin; a `clpsi session` keeps the plugin it started; and a terminal with no event
  connection (no plugin of it subscribed, or a guest) asks at every entry, a request with no
  body when nothing changed.

- **The terminal client on more than one network** (gofractally/psibase#2449; `rust/clpsi/src/networks.rs`,
  `rust/clpsi/src/across.rs`; the README's "More than one network"). A home keeps its own session
  and others beside it, by the network's address (`clpsi login <account> --network <address>`;
  `whoami` lists all; `logout --network`). `clpsi send <amount> <token> to <name@network>
  [--from account@network]` sends on one network and receives on the other as the person's own
  account there, in one run; the bridge's terminal view asks the client for the same after its own
  send (the screen request `carry(network, seq, body) -> Carried { arrived, text }` in
  `psibase_client_plugin::term`). No plugin and no view gains a call on another network: clpsi
  itself, on the other network, calls only that network's own `bridge` plugin and only its
  `follows` and `receive_given`, after the person said yes once for that network on clpsi's own
  question. Nobody signed in there: nothing is tried there, and the person is told, with the link.
  Run live on a pair of networks with no carrier program (`rust/clpsi/tests/two_networks_test.py`).
  NOT built: signing in on a second network through the browser (the key comes from
  `clpsi key import`); a carry in a browser host (the web page finishes a transfer in the other
  network's own window).

- **Forum's terminal view (a candidate on `claude/forum`, 10 December 2026; not on head, not
  yet run under `clpsi` against a node).** `packages/user/Forum/cli-view`, built as
  `/cli/cli.wasm` beside Forum's client plugin (`CLI_VIEW_APPS`). It calls only
  `forum-client-api`: the directory, the user's communities and invitations, a community's
  front page (for a members-only community seen from outside: its name, description, member
  count and how to join, and no topic is asked for), topics, a topic's posts, likes, members,
  a member, notifications, the review queue and the staff log, each a screen; and every
  command of the plugin from a command line (`:`; `help` lists them). Every list is read a
  page at a time with the cursor the plugin gave (`more`, `earlier`, `latest`); showing a
  topic calls `mark_read`, showing notifications `mark_seen`; the plugin's five events make
  the screen that can be about them ask again. What other people wrote is drawn through one
  function that turns control and text-reordering characters into `�`; an account's name is
  drawn by one function (`draw::account`), and inside a post's text only for the post's
  `mentions`. Tests: `cli-view/tests/screen.rs`, against a played plugin. *Not built:*
  drafts, a composer of more than one line (`\n` in the line stands for a new line), a
  community's hue as a colour, opening a topic AT a post (the plugin has no page "around
  post N", so a notification opens its topic from the top).

## Where legacy code departs from these principles

Recorded so that new work does not copy it: pages calling other apps' plugins and fetching
other services (principle 2 is a convention in legacy code, not enforced); supervisor
JavaScript calling non-host plugins by the name `"supervisor"`; keys held in the supervisor's
own origin; raw events relayed to a page; prompts as web pages reached by a redirect that
abandons the call; sessions as cookies; sign-in logic in TypeScript; synchronous XHR under
every legacy plugin call.
