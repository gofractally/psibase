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

## Sessions and permissions

- **Nothing of a credential is kept at rest by the host.** The token is read from the legacy
  key store when a host starts and held in memory. What the host does keep is named in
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
  the granting app must be entered as the same user; the grant itself is the owning
  plugin's row and its word (`under`); the host keeps no record of it), with tests. For a READ under a kept grant (profiles' Permission) it is not
  yet enforced by the host: a plugin no page opened is not loaded in the browser host, so
  nothing can exercise one; it MUST be enforced (a check of the granting app's session
  before any cross-app delivery, with a test) in the same change that builds loading such a
  plugin. If that check is ever not possible, the one-app logout must call
  `clearHostState(app)` instead.

## Reads and receipts

- **Reads and receipts say their block in the browser host too** (host.ts, as
  `rust/clpsi/src/driver.rs`): `host.read` answers the bytes with the node's `Psibase-Block`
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
  no credential, removed by `clearHostState()`), a frame that greets a host within ten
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
  `under`, `fuel`; in the browser the broker asks the fuel app's plugin,
  having the host load `vserver`'s and `tokens`'s plugins when a transaction first needs
  them. _What is signed for a client plugin through the browser host is
  what was checked, on a network that bills too._ The refill is in the checked list, the legacy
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
  given up, and read by the plugin each time it decides. No host is told of one (the host keeps no
  record of them, and has no `host::vouch` / `host::unvouch`).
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
  app's request is delivered to a plugin loaded this way, the host checks that the legacy key
  store has that app entered as the same user ("a kept grant needs its app's session"),
  and loads nothing otherwise.
- The shared worker (plan A): two tabs of one user are one host and one session; a
  transaction is signed by the frame of a tab that has a page of the app that started it.
- **Not built in the browser:** the elected tab (plan B); the vault signing the transaction it is shown (`ks/sign-tx`); the question to the user for a transaction that crosses
  apps (such a transaction is refused, not sent unasked), and with it its NAMED CONDITION,
  "a kept grant needs its app's session": before any request of one app is delivered to
  another app's plugin, the host checks that the user is signed in to that other app in
  this browser, with a test (see the point on logging one app out, above) and `host.ask`; bringing another
  app's page to the front for `present`; loading a plugin that another plugin addresses and no
  page has opened; a query in a form
  other than GraphQL text for services without [compiled query support](transport.md).

`ConsentStores` has no independent grant store. `host/tables.ts` stores the rows
for the owning plugin. A `vouch` or `unvouch` name in the Tokens test stub
(`client-plugin/tests/callers.rs`) does not describe a host service.
`Broker::presentation_undecided` is exported by `rust/psibase_broker/src/wasm.rs`.

## Read buffers

Prefer a retained, checked reply for reads. The buffer owns the received frame. Its fields borrow that allocation until it is dropped. Store the buffer across an await, or copy just a field that must live longer. A tiny borrowed field can otherwise keep a whole page alive.

* Derive `psio::PsszView` on stored row types and their record fields. Use `Table::<R>::new().read(&key).await?` for a point lookup. An existing row gives a `RowBuffer<R>`. Use `row.view()` and the generated field accessors, then `.get()` on integers or `.bytes()` on byte vectors.
* Use `scan(page)` for an SDK page and `scan_bytes(page)` for binary `ScanPage` bounds. A `PageBuffer<R>` checks every nested row before exposing any. Its rows and cursor slices borrow one reply. A missing bound and an empty binary key are different. Preserve pagination and recheck any permissions or versions that could have changed while awaiting reads.
* Use `Remote::call_view`, `Streaming::call_view`, `host::query_view`, `live::open_view` or `live::watch_view` to borrow typed replies. For a live item, `answer::<T>()` checks the selected payload before returning a view. Use `message::view_envelope` when routing a message. Existing calls that return editable Rust values, including `get` and `range`, still materialize those values.
* In Supervisor, a JS `.view(bytes)` reads lazily. Read every required field before committing a side effect. Check nested payloads separately and retain complete validation for canonical encodings, especially omitted trailing optionals. A `Uint8Array` view exposes its backing buffer. Give untrusted consumers only the bytes they are allowed to see.

Frames are local to their Wasm instance or JS owner. The browser still transfers data between different linear memories and serializes responses. The host snapshots pointers before re-entry or an await. IndexedDB, mutable write batches, signing checks and outputs that outlive or cross an authority boundary can require copies. The native driver still opens a per-app store snapshot for a request. A borrowed result does not change storage isolation or the cost of loading that snapshot.

## Binary table transport

Build `supervisor.wasm` and the browser host together. The Wasm broker returns a PSSZ outcome. For `table_get`, `table_apply`, `table_scan` and `table_range` it identifies packed arguments in broker memory. Supervisor takes a snapshot before re-entering Wasm or awaiting storage. The broker supplies the authenticated app separately. A table reply can finish only its pending table call. Errors are PSSZ strings. Shared-table notifications carry lists of byte keys and run with read-only view authority.

The binary `table_scan` request carries raw bounds. The broker validates and forwards the original request and page allocations. The SDK converts a `Page` bound once on entry to `scan`. Existing `table_range` callers still use opaque string cursors. The broker translates those at the plugin boundary, including the convention that an empty string means no bound. Inside Supervisor the cursor is a key. A zero-length byte key is distinct from a missing bound. Keys sort by unsigned byte order, with shorter prefixes first. The database key is `[chain, user, app, table, binary key]`. The value is the exact row bytes. Shared stamps are packed separately. Empty rows exist and a missing value deletes the row. Conditional batches check and write in one IndexedDB transaction.

A plugin can start independent table reads together before awaiting the first reply. Within one browser backend, up to 64 consecutive point and range reads for the same app in one synchronous turn share a read-only IndexedDB transaction. The backend already fixes the chain and user. The host copies keys and bounds before yielding, issues the reads together and waits for completion before delivering any result. An abort rejects the whole group. A write starts a separate transaction. Await a write before starting any read that depends on its result. Separate groups can see different versions. Plugins must still check permissions and versions across awaits. The grouping is internal to the browser backend.

Within a single read transaction, the browser uses at most one first-key probe and one last-key probe per table to answer the opposite-side pagination flags. Point lookups and bounded forward pages are eligible for bulk reads. The host sorts a private list of disjoint windows by binary key. It keeps each caller’s original result order and each page’s own bounds, lookahead and cursors.

Groups of at least four windows with at most 1,024 requested rows including lookahead can share one key scan. The scan allows one extra key per window and one overflow key. If it reaches that limit the host issues the original independent reads. Otherwise, each uninterrupted run of requested rows gets one value read, split wherever a key is outside the requested windows. The key scan and every value read use the same snapshot. Tiny groups, unbounded pages and reverse pages use direct reads. Overlap starts a new group. These are browser implementation choices. The public page limit, wire format, grants, plugin API and table layout stay the same.

This reduces request dispatch for dense reads. The tradeoffs are a second step to fetch values and temporary space for the list of keys. Sparse reads can cost one extra key scan per group. The row limit bounds the number of keys. Row sizes can still vary. Keep application payload limits and streaming for large values. Check latency, individual requests, key counts and value bytes separately when tuning these limits.

This development format leaves string-keyed rows out of binary reads and scans. Existing erasure controls still cover the database. There is no old-record reader. This transport adds no encryption. The independent Vault and page protocols keep their existing contracts.

### Reproduce the measurements

Build the broker and the contract 2 fixture in a checkout with the Supervisor development dependencies installed. Run these commands from the repository root.

```sh
(cd rust && cargo build --locked --release -p psibase_broker --target wasm32-unknown-unknown)
(cd rust/psibase_broker/tests/live-plugin && cargo build --locked --release --target wasm32-unknown-unknown)
export LIVE_WASM_SUPERVISOR="$PWD/rust/target/wasm32-unknown-unknown/release/psibase_broker.wasm"
export LIVE_WASM_PLUGIN="$PWD/rust/psibase_broker/tests/live-plugin/target/wasm32-unknown-unknown/release/live_plugin.wasm"
node packages/user/Supervisor/ui/test/table-benchmark.mjs
```

Set `PLAYWRIGHT_CORE` to the installed driver path if needed. To compare two builds, set `BEFORE_UI` to the previous Supervisor UI directory and `BEFORE_WASM` to its matched broker. Both hosts use the same plugin. The benchmark alternates order, warms each size three times and reports fifteen samples per engine. Each operation includes generating a changing non-UTF-8 row, writing it, reading it back through the broker and checking it inside Wasm. Body sizes exclude envelope metadata, IndexedDB overhead and network traffic. The fixture also checks conditional rollback and both directions of pagination.

## Background apps in Home

Home asks once when a foreground app requests a feature. A request includes a short
explanation of the benefit. After denial the app can offer a link to **Home → Settings →
Apps → Background apps**. Home also suppresses the old closed-page wake mechanism for
an app that has asked for this permission. Privileges belong to the installed app on
this device, network and signed-in account. Permission records are stored as PSSZ in
Home's IndexedDB. Apps do not inherit approval on a second device.

Home identifies the sender from its frame. The page sends a structured clone with
`dock: 1`, `type: "background-access"`, a numeric `id` and one of these operations.

| Operation | What it does |
|---|---|
| `request` | Ask from the foreground with a short `reason` explaining the feature. |
| `settings` | Open the controls so the person can change a previous decision. |
| `status` | Read access. With an `account`, also check whether a read receipt is permitted. |
| `flush` | Ask Supervisor to look at this app's committed outbox. |

The `background-access-reply` echoes the ID and returns the status and receipt decision.
Never open a page, request a key, or send a read receipt just because a letter arrived.
A read receipt is an application assertion about an explicit open. A transport
acknowledgement only means the recipient's plugin accepted the transfer.

By default, contacts can send requests, see status and trigger in-Home notices.
Read receipts start off. Each category has Everyone, My contacts and Nobody audiences,
with per-account overrides. Blocking wins. Do Not Disturb and per-app notification
switches silence notices while delivery continues. Away is manual. A status query
is explicit and a hidden peer gives no status reply. A peer authorized to exchange
data can still infer reachability from a connection. A block here governs the local
peer features, not any publication a chain accepts.

### Transport and application boundary

The signed-in top-level Home channel supplies policy. Supervisor uses the Vault unlock
check and the account's XIntro ticket to discover a peer. It owns the connection,
bounds outstanding work and routes binary frames by app, authenticated account and
device instance. It rechecks permissions, discards outstanding grants on a policy
change and stops on sign-out, lock or disconnect. The elected Home tab runs the
background service. An approved app can work with its page closed. No OS background
daemon is installed. The default configuration uses direct ICE candidates. This
path is separate from existing device replication and foreground media calls.

Supervisor shares up to 12 WebRTC data links across apps on this device.
The limit includes connections being negotiated and allows up to four devices
per remote account. At most eight links can go to people outside Contacts.
The remaining four stay available to contacts and the user's own devices.
Home supplies contact membership privately with the access decision. Apps
and peers cannot set it. Selecting **Everyone** under **Messages and calls**
also allows people outside Contacts to connect, subject to blocking and
individual overrides. It keeps the separate presence and read receipt settings.

A new request reuses an existing authorized link when possible. When an app
needs a new outgoing link or a contact calls, Supervisor can reclaim the
least recently used non-contact link after two minutes idle with no transfers
or handlers in progress. Incoming requests from strangers cannot displace
a link. Changes to the contact list reapply the limit. Blocked routes lose
access even when there is free capacity. An app should limit concurrent
connection attempts and handle unavailable peers without inferring why.

The broker reserves the following optional client plugin callbacks. Only a trusted
peer call may enter through the page boundary. The plugin must also check that
the sender is `<app>/peer/view` and the origin is its own app. Arguments and results
are schema-checked PSSZ. A background call has no right to sign transactions.

| Callback | Contract |
|---|---|
| `peer_pending()` | Return queued account names. Omit this hook for a read-only provider. |
| `peer_next(to, receipts)` | Return the next allowed post or none. A post carries a 32-byte SHA-256 digest, receipt flag and up to 1 MiB of data. |
| `peer_receive(from, id, receipt, data)` | Validate and commit locally before returning true. Return false for a committed duplicate. Reject invalid input. |
| `peer_delivered(to, id, receipt)` | Retire only the acknowledged item. |
| `peer_chunk(from, cid)` | Return an authorized block or none. Check the current file grant even for known contacts. |

The sender offers a digest before transferring the body. Supervisor checks the body
against that digest and acknowledges both new commits and committed duplicates. Only
new commits produce notices. A page requesting a shared block uses `peer-fetch` with
an account and a binary CIDv1 raw SHA-256 CID. Supervisor verifies the block locally.
The app still owns file grants, encryption, content retention and the meaning of a
read. Mail sends a sealed letter and attachment together. Files serves individually
authorized blocks. Neither exposes a remote directory listing.

## Live peer channels

Use `supervisorPeer()` from CommonApi once per app frame. Register `onMessage`
and `onClose` before awaiting `present()`. That order matters when a call is
already ringing. Call `absent()` on teardown. Home identifies the source frame,
app and signed-in account. Supervisor obtains the remote account and device from
the authenticated introduction. Apps cannot select another app as the sender.
A foreground subscription grants no permission to run an outbox in the background.

* `connect(account, instance?)` returns the remote instance and both 32-byte
  SHA-256 DTLS fingerprints. Bind any app-level handshake to that connection.
  Reauthenticate after a disconnect. Use `instance()` for the current local device.
* `send(account, bytes, instance?, kind?, call?)` uses a typed PSSZ envelope.
  Choose `data` for foreground bytes, `message` for a message eligible for a
  notification, and `signal` for direct media negotiation. Payloads are bounded
  to 1 MiB. Use the plugin outbox for durable delivery when a recipient is away.
* Use `status(account)` for online or away. Treat hidden, blocked and unanswered
  probes alike. Check `receipts(account)` on an actual read and send a dedicated
  `receipt` frame. Supervisor checks permission again at send time. Applications
  must keep read state out of opaque data, delivery acknowledgements and signals.
* Use a unique call identifier of 1 to 96 ASCII letters, digits, underscores or
  hyphens for `invite`, `accept`, `decline` and `cancel`. These carry up to
  64 KiB. Match the authenticated sender, device and call identifier on replies.
  Home can decline with an empty payload. Stop media on hangup or loss of the route.

Offer `background("request", reason)` from a user gesture and provide a route
back to `background("settings")`. With permission, Home can ring while the app
is closed and the signed-in session is unlocked. A muted or blocked invitation
does not ring. Supervisor holds up to 16 live invitations in memory for up to
40 seconds. Opening the app delivers a pending invitation once. The app still
checks conversation permissions and asks the recipient to accept. Media and
device permission prompts belong in the foreground. Home never captures audio
or video on an incoming invitation.

An app that has successfully subscribed appears in Home’s **May use the
camera and microphone** settings for this account. A subscription never
enables that switch. The user must enable it separately and reopen the
app so the new frame has the updated permissions policy. The browser’s
own media permission still applies.
