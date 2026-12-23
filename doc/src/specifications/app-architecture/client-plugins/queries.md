# Schemas and live queries

[Client plugins](../client-plugins.md) / [Plugin model](model.md)

## Every list is a connection

Whatever returns a list (a plugin's method, a table's range, a query to the node) follows the
GraphQL pagination protocol: `first` + `after` or `last` + `before`, an answer
of `edges { node, cursor }` and `pageInfo`, a page size that is always given and capped. A
cursor is the list's key, typed, never text: a transfer's number for history, the address for
a list of addresses, bytes where the key is internal (the owner, 2026-12-17: "sounds good, add
if necessary and merge as needed"; gofractally/psio#31; this replaces "opaque cursors"). There
is no "all of them" and there are no counts (a count reads every row: a view says "100+").
_Why:_ the node's rule is that linear scans are never an option and that lookups are open
while enumeration needs permission; the client must not reintroduce what the node refuses. A
plugin's working set is the pages its views have open, kept current by events.
(The node's own queries are still catching up with this rule: see [the wallet implementation](apps.md#wallet-and-payments).)

## The interface is a schema; a view reads through live queries

Decided 2026-12-17, gofractally/psibase#2583, whose body is the record. What of it is built
is under [live query support](status.md#live-queries).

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

## Where a plugin's state comes from

`host.subscribe(query)`: the query goes over the one WebSocket to the node's `x-events`
service and is answered as of a block. Then one of three things is true, and a plugin and its
host must tell them apart:

- **Followed.** The node says it is subscribed and sends exactly that service's events from
  the next block on. The plugin folds each event into its tables and tells its views; nothing
  polls.
- **Answered, not followed.** The node is at its limit of subscribers: the answer is good and
  is shown, but no events come, and the node closes the socket with code 1013 shortly after.
  This is not a dropped connection. The _host_ waits 30 to 60 seconds before asking again, for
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
transaction is one push; its effect arrives as events. See [Events](../events.md) and
gofractally/psibase#2311.

## Implementation

- **Transport.** A module of contract 2 (`export! { contract: 2, ... }`,
  `rust/psibase_client_plugin/src/macros.rs`) implements `fn live(query: Vec<u8>) -> Live`.
  `live::serve` sends the next item only when its packed bytes differ from the last;
  `live::open` and `live::watch` open another module's live query (`src/live.rs`). The
  broker's side for a page (`rust/psibase_broker/src/live.rs`) carries a page's live query of
  its own app's plugin only, of at most 64 KiB. The browser host
  (`Supervisor/ui/src/host/host.ts`) keeps at most 64 live queries a page. A page opens one
  with `clientPlugin().live(...)` (`common-lib/src/client-plugin.ts`). An answer is at most
  8 MiB (`MAX_ITEM_BYTES` in `rust/psibase_client_plugin/src/live.rs`,
  `LIVE_ITEM_MAX_BYTES` in `common-lib/src/messaging/client-plugin.ts` and
  `Home/ui/src/carry.ts`). Home carries it to the supervisor's frame and back in bytes
  (`Home/ui/src/carry.ts`).
- **Profiles.** `Live.followed`; a published schema with a `Query` root and descriptions
  (`packages/user/Profiles/client-plugin/api/schema.graphql`); `live` and pending state in
  the plugin; the service's public `Changed` event with bounded text and its fold; a page
  (`ui/src/plugin-live.ts`) and a terminal view (`cli-view`) on the same queries; the field
  `permission(what)` and the method `request_permission(what, why)`. In the list form
  `profiles(accounts)` of a live query, a miss is null at its place
  (`client-plugin/src/query.rs`). The plugin's call of the same name, which other apps'
  plugins use, answers a name that is no account with an empty profile.
- **Other apps.** The client plugins of Accounts, AuthDelegate, MultiAuth, Roles,
  VirtualServer, AppStore, Chat, Contacts, KeyRoots, Psi and Tokens serve live queries too,
  each with a `tests/live.rs`. The pages of Tokens, VirtualServer, AppStore and Psi have
  their queries prepared by the build step `psibase_page_queries` (`web-apps.cmake`). The
  pages of Profiles, Home, Contacts, Accounts, MultiAuth and AuthDelegate prepare theirs with
  a Vite plugin of their own (`pql-prepared.vite.ts`). The run time is the workspace package
  `packages/psio-pql-runtime`, imported as `psio/pql-runtime`; the example is
  `tools/page-queries-example`.
- **Walks.** `Profiles/ui/e2e/live.mjs` (the page) and `Profiles/ui/e2e/terminal.mjs` (the
  terminal view beside the open page, a change each way); `Psi/ui/e2e/live.mjs`,
  `AppStore/ui/e2e/live.mjs` and `Contacts/ui/e2e/live.mjs`.
- **Not built.** `Mutation` and `Subscription` roots in plugin schemas (intents are methods
  a page calls); a field resolved from another app's plugin. Who checks callers, the plugin or the broker, is an open design question.
