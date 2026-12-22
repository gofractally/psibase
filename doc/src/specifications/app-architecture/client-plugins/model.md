# Plugin model

[Client plugins](../client-plugins.md)

A plugin lives for a session. It handles a message, changes its state and returns
control to the host. The broker delivers replies as new messages.

- [Module boundary and versioning](modules.md) — how hosts run a plugin.
- [Schemas and live queries](queries.md) — what a view asks for and how the plugin answers.
- [Block consistency](blocks.md) — which answers the plugin can use after a write or a fork.
- [Memory and loading questions](work.md#plugin-lifetime-and-loading) — where the model still needs measurements.

## The client plugin: a live state machine that never blocks

- **Live.** One instance per app for the signed-in user, kept for as long as the user is
  signed in. It is not created per call. (Legacy plugins are disposed after every call, to get
  a clean state after an aborted prompt or a failed transaction; with nothing blocking and
  nothing aborted mid-call, that reason is gone.)
- **Never blocks.** Messages in, messages out; every function returns at once. _Why:_ a
  blocking call inside a browser needs synchronous XHR (deprecated; **nothing new may depend on
  it**) or stack switching (JSPI). A plugin that never blocks needs neither, on any host.
  (JSPI, as checked on 2026-12-16: in Chrome 137, Firefox 153 and Safari 27 and later, the
  last since September 2026 and on an iPhone only with iOS 27; absent in Safari and iOS 26 and
  older. So "no browser can" is not the reason. The reasons that hold whatever a browser
  supports are the [design principles](../client-plugins.md#the-principles): every message crosses the broker, there is no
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

  | On the chain (service)                   | In the client (client plugin)                                                                                                               |
  | ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
  | actions                                  | methods                                                                                                                                     |
  | tables with primary and secondary keys   | the same declarations and calls; _transient_ tables in linear memory, _persistent_ tables kept by the host, one API (`.await` on each call) |
  | `emit().ui().name(args)` to sockets      | `emit().name(args)` to its views                                                                                                            |
  | a query answered at a block, then events | a live query: answered as of a block, and again whenever the answer changes (#2583)                                                         |
  | schema of actions, tables, events        | schema of methods, tables, events (reflection drives `clpsi call`)                                                                          |
  | `getSender`                              | `host.sender()` (who sent this message) and `host.origin()` (which view started the chain of messages)                                      |

- **Every message carries its instance and request.** The broker drops a reply addressed to an
  instance that has ended or a request that timed out, so a plugin never sees a stale message.
  The sender and origin belong to the task handling a message, not to the plugin.
- **One user per broker (invariant).** Every plugin and view under one broker acts for the
  same user; a plugin for one user never exchanges a message with a plugin for another. A
  change of account is another broker with its own instances. So a plugin only ever asks
  _which app_ is calling, never which user. The first message an instance receives, once, is
  `login(user, service, chain)`: the code is generic and is told its own name and network, as
  a service learns its name from `getReceiver`.
- **It can always rebuild from the node.** Linear memory is a cache. After a trap, an upgrade
  of the wasm, or a restart of the host, the plugin asks again. A flow that must survive that
  puts its progress in a persistent table.
- **No automatic rollback.** Tasks interleave, so a plugin records "asked for" and "confirmed"
  in its rows (a `Request` table) instead of relying on a transaction being undone. Between
  two awaits another task may have changed a row: re-check, or use the host's conditional and
  grouped writes.
