# Browser implementation

[Client plugins](../client-plugins.md) / [What is built](status.md)

In the browser (covered by `Supervisor/ui/e2e/client-host.mjs` against a node, and by
`src/host/*.test.ts`):

- `packages/user/Supervisor/ui/src/host/`: `supervisor.wasm` driven as wasm, a client plugin over the plain boundary with the six inert WASI
  imports, the one event socket (packed, not JSON), persistent tables in IndexedDB with
  binding to an adapter, and the frame's side: who is signed in from the device's record and
  their token from the legacy key store each time a host starts, a transaction packed by the
  legacy supervisor runtime and signed by the vault.

`supervisor.wasm`'s interface for a host that is not Rust (`rust/psibase_broker/src/wasm.rs`)
is what the browser host drives (`host/broker.ts`); it does not carry `Broker::sign` or
`end_presentation`.

The page entry point is `packages/user/CommonApi/common/packages/common-lib/src/client-plugin.ts`.
Examples include `packages/shared-ui/lib/host-session.ts`, `host-only.ts`, `supervisor.ts`
and `packages/user/Chat/ui/src/identity.ts`.

## Browser transaction submission

Use a client plugin for a normal transaction. The page asks Home, which carries
the request to its Supervisor frame. Supervisor checks the transaction and
uses the ordinary approval and Vault path. The browser host refuses an arbitrary plugin push.
The legacy Transact plugin may finish the transaction Home called it
to send. A request to send a pre-approved action still requires Home
and the dedicated checks for that action.

For independent signatures, a signed-in foreground app can ask
`dock.submitSigned(bytes)` with a complete signed transaction of up to
16 KiB. This gives the app no key. Home identifies the app by its window
and origin, shows the senders and actions from the bytes, and explains
what independent signing permits. Allow once covers one submission.
Trust or refusal is scoped to that account and open frame. Settings →
Apps can revoke it. A new document or account starts without a grant.
The browser host records the app, shell, local account, actual actions and
node response through the existing Activity log. A recorded node response
by itself does not establish finality. This local log covers sends through
that Supervisor. It cannot identify a separate client's submissions.

While nobody is signed in, Home takes `dock.submitSigned(bytes)` from one
foreground app only: the app this host names as its sign-up app, for the
new account that app began in this tab with `dock.enroll`. Nobody is
asked and no trust is kept: there is no person, and the host's naming of
the app stands in their place. Which app the host names, Home asks its
Supervisor frame each time. Home sends the bytes only where all of this
holds:

- this tab holds that app's round, and a vault was made for its name;
- no first transaction of the new account that the app had begun with
  `dock.activate` is under way. (The chain's record of the name is read
  only for a round with one begun: where it holds the new account's two
  keys, nothing further is sent);
- the bytes are one signed transaction of up to 16 KiB with exactly one
  action, whose service is the asking app's own account;
- no signed transaction of this tab is on its way;
- none of the round's was answered as applied.

Where one does not hold, Home refuses with a code and its sentence, and
sends nothing. The rule is `Home/ui/src/enroll.ts` (`submit`);
`Supervisor/DOCK-APPS.md`, section 16, has the round, the states, the
codes and the limits.

`HttpServer` enforces the browser boundary at the resolved target.
An app proxy and the event socket cannot submit. The browser origins
allowed to post directly are this network's Supervisor and its operator
console, which can bootstrap the dock. Native clients with no browser
context can submit directly. The origin check is a browser policy.
Transact still checks authority and proofs for every client.

Run `python3 -I tools/check-browser-submissions.py` with optional standalone
Git checkout paths to flag literal routes and use of the old RPC helper.
Review any hits in native tools and test observers. For an isolated node
test, call `Home/ui/e2e/independent.mjs`'s `independent` in Chromium and WebKit
with a signed-in Home page, its foreground app frame, a test account and
one fresh signed `accounts.getAccount` transaction.

Home tracks the controlling service worker from before installation.
A first claim leaves the document intact. A dock flow that holds one-use
state can call `deferAutomaticReload(signal)` until it finishes or is
cancelled. While held, automatic updates wait for an explicit choice.
Independent submission holds this guard through review and the reply.

## Sessions and permissions

- **Nothing of a credential is kept at rest by the host.** The token is read from the legacy
  key store when a host starts and held in memory. What the host does keep is named in
  `host/storage-keys.ts` (the plugins' persistent tables, in IndexedDB, keyed by chain, user
  and app), with the two functions that remove it. `forgetHostSession()` removes the host's
  records of its own running and of who was here, when the browser is signed out and when
  the network's chain id is another one than the last time; what the apps saved stays (it
  is filed by chain id and is read on no other chain). `eraseHostKept()` removes what the
  apps saved, of every account and chain, only at the person's own word ("Erase what this
  browser kept"). Logging one app out removes nothing (the point on it, below, says what
  that leaves).
- `clientPlugin()` in common-lib: calls, events, state, sessions, `onPresent`.
- **Logging one app out does not clear what its plugin keeps on this device** (the user's
  kept choices survive signing back in). Some of what is kept are grants another app relies
  on: tokens' standing permissions and its read grant, profiles' Permission table. A grant
  is a row of the plugin that keeps it, filed by chain id and account, and a host opens the
  rows of the one account its plugins are told: it is never another account's rows. For a
  TRANSACTION under a kept grant, the grant is honoured only while the user is signed in to
  the app that keeps it, and that is enforced where it is signed (the check, STANDING:
  the granting app must be entered as the same user; the grant itself is the owning
  plugin's row and its word (`under`); the host keeps no record of it), with tests. For a
  READ under a kept grant (tokens' read grant, profiles' Permission) it is not so: the host
  starts the plugin of an app that another plugin addresses (the point on loading, below)
  and reads no session for it. Such a read is answered while the ASKING app's page is
  entered as the account, whether or not the granting app still is, from what the granting
  app's plugin keeps on this device and from the node, which the host asks with one token
  for every app: the token a frame of the account stated, which is the account's from the
  legacy key store while that frame's page's app is entered as it. An app's own "Log out"
  therefore stops what is SIGNED under its grants and not what is READ under them; the
  person's sign-out at the dock ends the account's session at every app and so ends both,
  and so does taking the grant back in the granting app. Not built
  (gofractally/psibase#3707 lists the ways): a check of the granting app's session before
  such a read; a one-app logout that removes that app's rows.

## Reads and receipts

- **Reads and receipts say their block in the browser host too** (host.ts, as
  `rust/psicl/src/driver.rs`): `host.read` answers the bytes with the node's `Psibase-Block`
  and `Psibase-Block-Id`; `query`, `read` and `host.read_at(query, block)` are asked for at the
  floor of the page views they are for (`Psibase-At-Least-Block`, gofractally/psibase#2425;
  `read_at` at its own block where that is higher), and an answer below it is judged by
  `host/floor.ts` as [block consistency](blocks.md) says: asked again at most 3
  times 350 ms apart (once, at once, after an answer the node parked), then given as it is
  with its stamp; more than 3 blocks short drops the floor. Tests: `host/host-floor.test.ts` (a
  played node that ignores the header and one that honours it), `host/deps.test.ts`,
  `host/host-read.test.ts`. _The floor of the user's own transaction holds for a write too:_ a receipt
  names the block its transaction is in while that block is still being produced, and the
  node tries the next transaction against its last head, so a transaction that depends on
  the one before would be refused for a state that does not have it yet; the host does not
  send one until it has seen the node's head at or above the floor (nothing is asked when a
  read or an event already showed it; otherwise the event socket's blocks say it, or one
  small stamped request of the supervisor's own origin, asked again 34 times 300 ms apart,
  and at that bound the transaction fails as the host's, not sent). Nothing refused is re-sent
  blind from the browser, and no transaction is pushed twice: so a receipt's block is always
  that of a first push (a node names a later block when a transaction already applied is
  pushed again, gofractally/psibase#2368; a host that re-sends must keep the first reply's). _A host transaction waits for its block, not
  for finality:_ its push is sent with `wait_for=block` (what counts for a plugin is that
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
  _The floor outlives the host:_ the host that holds the session's floor ends with its last
  tab, so the only tab loaded again right after a receipt would start a host that reads
  below the user's own write; the frame that had the transaction signed therefore writes
  the receipt's block and the time at the supervisor's origin (`localStorage`,
  `psibase-client-host-floor:<chain>:<user>` = `{ floor, at }`: a block number and a time,
  no credential, removed by `forgetHostSession()`), a frame that greets a host within ten
  seconds of it states that block in its hello, and a host started or joined with one takes
  the higher of it and its own (floor-record.ts; an older or malformed record is never
  stated: a stale block would hold every read until the bound). (On Safari that record is
  seen only under pages of the same app: [Safari isolation](signing.md#safari-and-session-isolation).)
  A host service this host does not have is refused
  as `no such method: <name>`, the one form a plugin recognises
  (`Error::is_unknown_method`), in the browser host and in the broker's own arm.

## Consent

- **Consent step one:** the [signing check](signing.md) in
  host.ts, frame.ts and `Supervisor.hostSubmit`; the broker's
  `under`. _What is signed for a client plugin through the browser host is
  what was checked._ The pushed transaction is compared
  with the checked list. What
  remains, by name: a transaction under a STANDING
  permission is refused on WebKit (the session of the app that keeps the permission cannot
  be established there); and CONFIRMED (the user is asked by the host) is not built: such a
  transaction is refused, not sent unasked. A plugin that no page has opened is started
  when another plugin addresses it (the point on loading, below); `e2e/client-host.mjs`
  walks a payment under a standing permission with a page of the app that keeps the
  permission open in the same browser.
  The plugins' side: a standing permission is a row of the plugin's own table and nothing
  else (tokens' `Standing` and `StandingTo`, Profiles' `Permission`, accounts' `Trusted`):
  written on a request the plugin's own view started, removed when it is taken back or
  given up, and read by the plugin each time it decides. No host is told of one (the host keeps no
  record of them, and has no `host::vouch` / `host::unvouch`).
- **Loading a plugin no page has opened: a plugin is started when another plugin addresses
  it.** When a request is addressed to an app for which no plugin was ever started in this
  host (one that stopped is not started again by being addressed), the broker PARKS that
  request (at most 64 at a time, each for a request's own time, then refused "timed out")
  and tells the host, once for an app, by the notification host call `load_plugin`, stamped
  with the app. The host takes that from the broker alone (a plugin's host call of that name
  loads nothing) and starts the app's plugin as for a page of the app: its
  `/client/client-plugin.wasm` from the app's own site, fetched with the host's token, in
  the SAME user's host; a name that is not an account's is not fetched. It answers
  `plugin_loaded(app, added)`; the broker then routes the parked request by the rules of any
  request, with its own stamp of who asks (`from`, `origin`), or refuses it: "no client
  plugin <app>" where the app has none, and a request made for one that ended meanwhile.
  A plugin started so has no channel: no page is given anything by it. Tests:
  `host/host-plugin-load.test.ts`. (In `e2e/client-host.mjs` the wallet's plugin is started
  for a page of the wallet, and the walk says so.) Not built with it: a check, before
  another app's request is delivered to a plugin loaded this way, that the legacy key store
  has that app entered as the same user ("a kept grant needs its app's session"; see the
  point on logging one app out, above).
- The shared worker (plan A): two tabs of one user are one host and one session; a
  transaction is signed by the frame of a tab that has a page of the app that started it.
- **Not built in the browser:** the elected tab (plan B); the host packing the transaction itself, without the legacy `transact` plugin (the vault keeps signing a hash: it is never shown a transaction); the question to the user for a transaction that crosses
  apps (such a transaction is refused, not sent unasked), and with it its NAMED CONDITION,
  "a kept grant needs its app's session": before any request of one app is delivered to
  another app's plugin, the host checks that the user is signed in to that other app in
  this browser, with a test (for a transaction under a kept grant the signing check holds it;
  for a read nothing does: see the point on logging one app out, above) and `host.ask`; bringing another
  app's page to the front for `present`; a query in a form
  other than GraphQL text for services without [compiled query support](transport.md).

`ConsentStores` has no independent grant store. `host/tables.ts` stores the rows
for the owning plugin. A `vouch` or `unvouch` name in the Tokens test stub
(`client-plugin/tests/callers.rs`) does not describe a host service.
`Broker::presentation_undecided` is exported by `rust/psibase_broker/src/wasm.rs`.

## Plugin tables

`host/tables.ts` keeps the plugins' tables in one IndexedDB store. A row's key is
`[chain id, user, app, table, key bytes]` and its value is the row's bytes. Keys order as
unsigned bytes, a key before every longer key that begins with it. The key of no bytes is a
key, and a row of no bytes is a row. A `table_apply` reads its checks and makes its writes
in one IndexedDB transaction, and is applied whole or not at all.

A page of this store holds at most 100 rows, and the values of its rows are together at
most 33,554,432 bytes (32 MiB; the keys are not counted). A page ends before the row that
would pass that figure and says that rows lie beyond it (after it for a page of `first`,
before it for a page of `last`). A page that has a row to give holds at least one, whatever
that row's size, so paging on always moves.

A plugin's `table_get`, `table_scan` and `table_apply` reach the host packed, and are
answered packed. The broker hands each call out as one packed record and takes one packed
record for its answer (`table_reply` in `rust/psibase_broker/src/wasm.rs`); `host/table-wire.ts`
reads the one and writes the other. A key, a row and a cursor are bytes in those records:
nothing of a table call is JSON, and nothing of it is hex text. The broker takes no JSON
answer for a table call, and the host does not start on a `supervisor.wasm` that has no
`table_reply`.

Each of the three is handed on as the plugin packed it
(`rust/psibase_broker/src/table_wire.rs`). A `table_scan` names its page with the plugin
library's `ScanPage`: a size, `first` or `last`, and two bounds, `after` and `before`, each
a key's bytes. A bound that is not there is no bound, and a bound of no bytes is the key of
no bytes. It is answered with the library's `ScanConnection`: the rows, whether rows lie
after the page and before it, and the page's two ends, which are the keys of its first and
its last row. A page of no rows has no ends, and an end of no bytes is the row at the key
of no bytes: a page that ends at that row is paged past like any other. A page with no
size, and one with both sizes, is refused by the store in the library's words. The records
are the library's, and two files hold both sides to the same bytes: the library's own
cases of a scan (`rust/psibase_client_plugin/tests/data/packed-scan.json`) and the broker's
cases of a get, a group of writes and their answers
(`rust/psibase_broker/tests/data/packed-tables.json`, which the broker's test writes);
`host/table-wire.test.ts` reads both. The terminal's host reads the same records and its
tables are the plugin library's store (`rust/psicl/src/driver.rs`).

Before any host is handed a table call, the broker reads it once and holds it to its mosts
(`rust/psibase_broker/src/table_bounds.rs`). The call's packed arguments are together at
most 33,554,432 bytes (32 MiB), which is held first, by their length alone. Then: a table's
name is at most 64 bytes, a key at most 1024 bytes and a row at most 8,388,608 bytes (the
plugin library's two figures; a row is the value a write puts, and the value it expects),
and at most 1024 writes are applied together. A call over one of them is refused whole to
the plugin, and no host is handed it; so is a call whose bytes are not the call's record as
the plugin library packs it (`host: <method>: unreadable arguments`). Which words a call
over a most is refused in follows from where the bounded thing is. A table's name and the
count of a group's writes are held by the broker's own figures, in words that name the most
and its figure (`host: table_apply: a table's name is at most 64 bytes`). A `table_get`'s
key is an argument by itself and is refused in the library's words
(`host: table_get: a table's key is at most 1024 bytes`). A bound of a `table_scan`, the key
of a write and the two values of a write (the row it puts, the row it expects) are members
of the library's records, which do not read with a longer one, so such a call is refused as
unreadable (`host: table_scan: unreadable arguments`,
`host: table_apply: unreadable arguments`). The
terminal's host is behind the same broker, so both hosts refuse the same call with the same
words. The mosts bound one call and one page: nothing bounds what one app has kept
altogether.

Only an app has tables. The host refuses a table call whose stamp from the broker is not
an app's name, before the store is called
(`host: <method>: only an app has tables, and the call's stamp is no app's name`). The
host's own rows are kept in the same store under a name that is no app's name, so no
plugin's call reaches them.

The database is at version 2. Version 1 kept keys and rows as hex text. A database of
version 1 is emptied when it is first opened, and is at version 2 after. A tab that still
runs the older host closes its connection when another tab takes that step, and each table
call after that asks for version 1 again, which the browser refuses (`VersionError`): the
table calls of that tab's plugins fail until the tab is loaded again.

The tab that takes the step: its open cannot run the step while another connection to the
database has not closed yet, and the browser tells it so (`blocked`) and goes on waiting.
That is all the browser says: the connection may be another tab's, and a frame or a
worker of the same tab that still runs the older host holds one too. Whether that
connection will close is not known then: one that closes is closed only when its own
transactions have ended, and one that does not listen stays. The host does not wait. The
table call that made the open fails at once, and so does each table call that comes while
the open is held up, in words a person can read: what the apps saved on this device could
not be opened, it is still open elsewhere in this browser, and the person can close the
other tabs of this network and load the page again, and then try again. The words do not
say where it is open: the browser does not say it. The steps are for a connection that does
not close by itself, another tab's or this tab's own, and neither answers a call: the call
is made again after them. So a call can be refused that a moment's wait would have
answered. Once the other connection has closed the step runs, and the tab's next table call
opens the database anew and is answered.

Reads of one app that are started in the same turn share one read-only IndexedDB
transaction, point reads and pages alike, up to 64 of them; the 65th starts another, and so
does a read of another app. A write is a transaction of its own. In the backend, a read
started before a write and a read started after it are not in one transaction. A caller of
the store does not start the write where it calls `apply`: the store hands the write to a
lock for the user and app, and a lock is granted in a later turn (by the browser where it
has Web Locks, else by the store's own chain: below). As the store is built, reads asked
of it in the same turn as an `apply`, before the call or after it, share
one transaction that is made before the write's, and are answered from the rows as they
were. That is how the store is built and not a rule, for a read asked before the call as
for one asked after it: between an `apply` and a read asked in the same turn no order is
promised, and such a read may be answered from the rows as they were or with the write in
them. What is promised: a read asked once the `apply` was answered sees the write. What the
lock is for: two `apply` calls of one user and app do not cross. The second begins when the
first is done. So the second is checked against the rows as the first left them, and is
refused where its check expects otherwise; the first sees nothing of the second; and no
write is lost. That holds also in a table that is bound to an adapter, where a check and
its write are two calls of the adapter and nothing else makes them one.

Where that holds across tabs. Where the browser has Web Locks the lock is the browser's,
and it orders the `apply` calls of one user and app of every tab's host. In a browser
without them the lock is one chain of this page: it orders the `apply` calls made through
this page's host, of every user and app alike, and no other tab's. Across tabs two `apply`
calls are then ordered only by what keeps the table. In the IndexedDB tables that is one
read-write transaction for the checks and the writes of a batch, and the browser runs the
read-write transactions of one object store one after another, so the two do not cross
there either. A table that is bound to an adapter has nothing of the kind.

If a shared transaction aborts, every read in it fails, and the next read opens a new one.

In such a transaction the pages of one table share one probe of the table's first key and
one of its last key, for the flag of the side a page does not read. Point reads and bounded
forward pages of one table that do not overlap are combined: one scan of their keys, then
the values of the rows asked for and of no row between them. Where the scan finds more keys
than were asked for, each read is made by itself. Each read keeps its own bounds, cursors
and bytes.
