# Terminal implementation

[Client plugins](../client-plugins.md) / [What is built](status.md)

The terminal is `rust/psicl`. Its `Command` enum in `src/main.rs` includes `open`,
`login`, `logout`, `whoami`, `send`, `sign-in`, `key`, `call`, `session`, `describe`,
`apps`, `vault` and `broker`. The shared process has its own
[implementation and test record](process.md).

## Shell and sign-in

- `psicl` as a shell: a home screen of the apps that have a terminal view, apps live in the
  background, a notice on the frame, `psicl apps`, switching account (a new session).
- The vault as its own domain: `rust/psibase_vault` is `vault.wasm` (no imports), run by a
  separate process (`psicl vault serve`) behind a unix socket; no module can address it; a
  plugin's transaction reaches it as a digest the broker released (`Broker::sign`).

- The landing page as an app: `packages/user/Www/client-plugin` and `cli-view`; `card()` in
  the tokens and profiles client plugins; `psicl` with no app opens `www`, F1 comes
  back to it, Enter on a card opens the app; the head block ticks with nobody signed in. The
  host's sign-in screen (`rust/psicl/src/signin.rs`): an account whose key is in the vault
  (the passphrase asked by the host), or an account name and a key file; a key that is not
  the account's, or an account that does not exist, is said in words. Signing in through the browser, the terminal's
  half (the first entry of that screen; [the hand-off](handoff.md) is its specification): the one-time key, the link and the checksum code,
  the listener on 127.0.0.1 for the page's form POST, the paste as a fallback only, the
  checks, the key into the vault, "this account's key was replaced; sign in again" when the
  node no longer takes the terminal's key; with a stand-in for the page
  (`rust/psicl/tests/cli_login_page.py`) and a test mode of the real listener for the page's
  own tests (`psicl sign-in --test-key`). The vault serves `/cli-login.html`;
  `packages/user/Vault/ui/src/cli-login/page.ts` handles approval. The supervisor's
  address redirects there. The [conformance tests](conformance.md) cover the hand-off.
  Accounts can only be created in the browser with a passkey. Where a chain's `www` has no client plugin
  and terminal view yet, psicl shows its own list of apps as before.
- A caller's wait while a presentation is open: held, as described in [Asking the user](permissions.md).

- The vault takes both curves the chain's signature service accepts: P-256 (PEM) and secp256k1
  (PEM or WIF), keeping a secp256k1 public key's point in the form the key says; `psicl key
import` / `export [--pem|--wif]`. Signing in is signed through the broker like everything
  else (`Broker::sign_in`: for the broker's user, once).

- The way home and pointing (see [navigation](terminal.md)): the client's home key with a way back,
  Esc as the view's "back" with the client leaving a view that ignores it, the bar's own
  regions, and hit regions in a frame (the wallet's tabs, the landing page's cards).

- An app whose plugin holds no subscription is not said to be "connecting": the title bar
  says nothing of a connection until one is opened. The landing page lists a candidate app
  only where its modules exist (a candidate without modules is not listed).

## Files and commands

- **The user's own files, in the terminal** (gofractally/psibase#2430; see [files and commands](files.md)): the six host services (`pick_files`, `file_info`,
  `read_file`, `save_file`, `write_file`, `finish_file`) in the runtime
  (`psibase_client_plugin/src/host.rs`) and in psicl (`driver.rs`; the rule and the chooser
  in `files.rs`), the chooser as a question of the terminal whose view asked (`tui.rs`,
  `screen.rs`), and `psicl <app> <command> <file>…` (`reflect.rs`, `command.rs`). The first
  app on them is `ipfs`: its plugin's `api::local` (`choose`, `send_chosen`, `keep`, `work`,
  the commands `ls`, `upload`, `publish`, `download`) and its terminal view
  (`packages/user/Ipfs/cli-view`, installed as `/cli/cli.wasm`). Tests: `files::tests` (the
  chooser's keys, completion, marking; the rule) and three in `driver::tests` (a number that
  was not given, another app's, a request another app's view started, nobody at a screen,
  files named on the command line), `tui::tests` (the chooser on a terminal: psicl's bar,
  every key its own), `reflect::tests` (a command line), the plugin with a
  played host (`Ipfs/client-plugin/tests/files.rs`: a file of 5 MiB read in pieces, stored
  and kept again byte for byte) and the view (`Ipfs/cli-view/tests/screen.rs`). `packages/user/Ipfs/live/terminal.py` is
  the same against a node (a real psicl: sign in, upload, list, download and compare,
  publish, unpin, and the view with keys); it was written but not yet run. On an attached
  terminal the broker process draws the chooser from the terminal's starting directory.
  Gaps: [browser support](files.md), saving a whole folder and a clipboard.

## Subscriptions, upgrades and block tracking

- A subscription the node refuses, or whose answer the plugin cannot read, is no longer waited
  on forever: the plugin's sync state says `failed` with the node's word, reads that waited
  for the first answer fail with the kind `refused`, the plugin asks again at once and the
  HOST holds an app's next subscription back after one came to nothing. The terminal host
  (`psicl`) passes it on by a schedule (3 s, doubling, at most a minute). The browser host
  sets no timer for it: a subscription that failed is not asked for again because time
  passed. Its call stays open until a person's moment in that app (a page of the app
  connects, calls its plugin, opens a live query on it, or comes to the front) that comes
  not sooner than the wait (2 s, doubling, at most a minute); a moment of another app's page
  passes nothing on, except for an app that has no page and no dock channel of its own in
  that host (its plugin runs because another app's plugin addressed it): a moment of any
  page there is taken for it. WHICH of the app's next subscriptions the browser host holds:
  after one the node refused, one whose query could not be made ready, and a guest's, every
  one, whatever it asks. After one its plugin let go of within a second of its FIRST answer, only
  THE SAME QUERY asked again (the request as the plugin made it, content type and body,
  compared exactly): that answer was of no use to the plugin, and the same question would
  get the same. A DIFFERENT query is passed on at once and is no failure: a plugin that
  keeps one subscription for all it follows opens it anew, wider, each time a view asks for
  one more part, and lets go of the one before, answered a moment ago and of use. So that a
  plugin which changes its query in every turn does not ask the node in every turn, the
  eighth short-lived one in a row (`SHORT_ROW`) holds the app's next ones whatever they
  ask. WHAT ENDS the row, and with it the count of those that came to nothing (the two end
  together): the end of the plugin's instance, and otherwise only a subscription of the
  app's that was ANSWERED AFTER the last of them (its first answer, strictly later by the
  host's clock) and kept for a second since that answer, and only while no subscription
  call of the app's is held. The browser host looks at each head (at each one that is
  still followed when its turn comes), when such a one is let go of, and when one ends at
  the socket (the app's newer subscription took its place, or the socket ended it). It
  does NOT look where it ends a subscription for a reason of its own, of which there are
  four, also not where that one was answered after the row and kept: the row and the count
  are not ended there. Two of the four are always counted on top of them, each as one more
  that came to nothing, after which every next one of the app's is held: the node refuses
  one (also one it had answered before), and the account names of an answer cannot be
  loaded (or more of its answers wait for those names than the host lets wait, which ends
  it in the same words). An answer that the query the host compiled cannot read (the
  service has other field definitions than the query was compiled for, or the read of
  the answer fails) goes free ONCE: the schema is forgotten and asked for anew for the
  plugin's next subscription, which is how a service that changed its fields is read
  again. The SECOND such answer of the app's in a row, whatever the query, with no answer
  of the app's read by a query the host compiled in between, is counted like a refusal: a
  new schema did not help.
  The fourth counts nothing: the drop of every subscription at once where what
  the host held of the chain is no longer true (the node's chain is another, or a read is
  answered from far below the block the pages were shown). That drop is made at most once
  in the time the host leaves between two such readings again (`REREAD_EVERY_MS`): within
  that time of the last one the subscriptions stand. Where nothing was counted (the first
  answer that cannot be read, and the drop) the row and the count are as they were:
  whatever they held before is still held, also what the plugin subscribes to again where
  it is among that; where they held nothing (a moment had passed it on already, or there
  was no row and no count) it is asked of the node at once, while the app is under the
  most of its own (below). After all four the person's next moment after the wait passes
  on what is held. One
  that stood before says nothing of what came to nothing after it, neither by an update
  nor by an answer the node gives it again. So the wait is a least time, the count grows
  where the next one comes to nothing too, and a plugin that pauses and subscribes anew is
  held: UNLESS a subscription of its own was answered after them and kept in between, and
  the host looked at it in one of those three ways once it was kept, while no call of the
  app's was held. Then the row and the count ended, and whatever the plugin subscribes to
  next is passed on at once, until one of the app's comes to nothing again or the app is
  at the most of its own (below); a query that cannot be made ready, or that the node
  refuses, does so in a later
  turn of the host, so every one asked for in the turn before was passed on. So a query
  that keeps coming to nothing beside others that are answered and kept is let through,
  without a person's moment, in at most one such stretch in a kept time (a second): what
  is bounded there is how often the row and the count end; how often the plugin asks in
  between is bounded by the most of its own. One that was kept (a second since its first
  answer, however lately the node
  answered it again) and does not end them changes nothing when it is let go of: it is not
  counted as short-lived either. One that ends at the socket is never counted as
  short-lived, however soon after its answer.
  A MOST OF ITS OWN bounds what an app's plugin has asked of the node with nobody acting,
  whatever becomes of each subscription. The browser host counts, for each app, the
  subscribe queries it hands to its socket since the person's last moment for that app.
  Each handing counts one when it is made: whether the socket sends it at once, sends it
  when a connection opens, or never sends it because it was replaced or let go of before
  one opened; and whether one that was sent is then kept, refused, let go of, replaced or
  lost with its connection. ONE THING TAKES ONE OFF AGAIN: a subscription whose query was
  sent on no connection is taken off its app's count, by one, where the socket ends its
  subscriptions together: with a connection, with an attempt at one, or at the node's
  notice that the chain switched forks where that comes on a connection that holds the
  queries back (the bare connection the socket makes to a node that said it has no
  place; no connection and no attempt ends there). The count does not go below nought.
  The node was asked nothing for it. So a node that cannot be reached holds no plugin
  that subscribes again once at each attempt that fails, however long it stays so (the
  socket makes its next attempt after a pause of at most 10 s). One is taken off at
  such an end, the one found unsent there: a plugin that hands on more than one at each
  failed attempt, each in the place of the one before, keeps one in its count for each
  replacement, and comes to the figure. Connections that open, are sent the query and
  are lost count, and reach the figure. Nothing is taken off at a replacement or a
  let-go, sent or not, nor for one that was sent on any connection.
  One that is held counts nothing, and a subscription to the head counts nothing. With
  this count of handings at 256 (`MOST_UNATTENDED`; the figure is written once, in
  `rust/psicl/tests/data/hold-figures.json`, for every host that keeps such a count: the
  browser host keeps it and holds its constant to the file by a test; the terminal host
  keeps none) one more is not handed on: the app is held as after a refusal (it is
  counted as one more that came to nothing: the same wait, the same moment), whatever
  its next subscriptions ask. Every moment of the app
  sets the count of handings to nought, inside a wait or not, and nothing else does;
  nothing lowers it but that and the taking off above: not a clock, not a head, not an
  answer, not the end of the plugin's instance. For an app with no page and no dock
  channel of its own in that host, a moment of any page there does so. The host cannot
  tell a person's press from a call that a page makes by itself: each is a moment. So
  the figure bounds a plugin whose page stays silent; an app whose page calls its plugin
  by itself is not bounded by it. What a moment passes on goes through the same gate and
  counts from nought: of more held calls than the figure that many are handed on and the
  rest stay held. The event socket follows ONE query of an app: a newer one is listed,
  and sent where a connection is open, BEFORE the older one's plugin is told that it was
  replaced, so what that plugin asks on hearing it takes the newer one's place in its
  turn, and no two of an app are followed. A plugin that keeps two subscriptions of one
  service up, and asks each again when it is replaced, is held at the most of its own.
  A replacement by a query not yet let go
  of in the row does not lengthen the wait: the same query asked again, and the first hold
  at the bound, wait 2 s. WHILE one is held the browser host SAYS SO, for the plugin is told
  nothing new and its page would go on saying it is live: it tells that app's pages the
  state "not live", with the reason in words (a hold made at the most of its own has words
  of its own: nothing came to nothing there), from the hold until the subscription is passed
  on AND answered, then "live" again; each change once. Not the dock's own channel to the
  app's plugin (there "not live" is a host that lost the network), and not a guest's page;
  and while the socket's own word is not "live", that word is what a page is told.
  The terminal host does not tell a replacement from a failure yet:
  there every subscription let go of before its answer, or within 2 s of it, delays the
  app's next one by its schedule, whatever that asks.
  A stream a plugin lets go of is cancelled at the node (`cancel`).

- A running instance learns that its module changed: psicl compares what it started with what
  the app has now (the site's ETag makes that a request without a body when nothing changed;
  the SHA-256 of the bytes decides), every minute; a changed client plugin is started again
  as a new instance that rebuilds from the node, its view is started again, and the frame
  says so. The chain does not yet announce changes to a site's files.

- A transaction is pushed at the level `block` and its outcome told at once (a failure within
  seconds, not when it expires). The node trial-runs a transaction against its last head,
  which can be older than the block whose events the client already has; so psicl pushes
  ONCE, with `after=N` (gofractally/psibase#2368), N the higher of the session's floor (its
  own last applied transaction, `--at-least-block`) and the highest block the event socket
  has told this client of, and the node holds the transaction until its head is at N. N
  never comes from anything a page, a view or a plugin supplies: its only sources are the
  node's own reply to this session's last transaction, the node's event socket, and the
  command line of whoever started psicl. The block a plugin names for a read
  (`host.read_at`) is used for that read and for nothing else. A
  refusal is reported once; the node's "Not tried: …" (401, 409, 413, 429, 503) is reported
  in its words as the host's failure "the node did not try the transaction, so nothing was
  applied"; nothing is sent again. Without an account's session a push names no block.

- Block tags (`stamp`, `host.read`, `Applied.block`), used by Profiles and Resources so that
  neither reads again to learn of its own write; `psicl call` prints the applied block and
  takes `--at-least-block`; `card_changed` from the runtime through the broker, and the
  landing page without its timer. NOT the end state: reads still travel by HTTP (stamped);
  they move onto the event socket with the protocol revision that adds the pql body
  (gofractally/psibase#2311). No refused transaction is re-sent: a push names the block it is
  to be tried at or after, and the node holds it until then (#2368). `host.read_at(query, block)`
  is a read of that block or later (the client asks again while the node answers below
  it); a session never reads below the block of its own last applied transaction. No timed
  re-read remains in the wallet: its owned tokens follow the service's `OwnedSet` event (a
  token new to the list is read with `read_at` for the event's block), its list pages past
  the tables and its history take their block from `host.read`'s stamp, and a receipt says
  the block its transaction is in. `www` still keeps the head by a subscription that asks
  no service, and waits 2 s before asking again when that ends.

## Fuel and assembly

- Fuel: `packages/system/VirtualServer/client-plugin` (`fuel()`, `top_up()`), tokens'
  `refuel`, the broker's question to the fuel app before a transaction is signed
  (`Broker::set_fuel_app`), and the failure kind `out-of-fuel`. On a chain with billing an
  account whose fuel is below its threshold has it refilled in the same transaction, whatever
  app the transaction is of. What is put first holds no account-control service's action:
  where the fuel app's plugins added one, none of what they added is put first, the log
  names the service, and the transaction goes on as it was.

- Resources (`vserver`'s client plugin: `fuel`, `card`, `fill`, `set_auto_fill`; its terminal
  view; a card on the landing page). It is NOT live: `vserver` emits no event when fuel is
  used, so the page reads when opened, after a command, and on `r`. That is a gap in the
  service against "a service whose state a client shows emits a UI event when it changes".

- `psicl` assembles and pushes transactions itself (the design gives that to client plugins
  for `transact` and `auth-sig`).
- A refill takes up to what is missing from the user's balance of the billing token, as the
  legacy path does: the transaction it travels with can then find less than it meant to spend.
  The `VirtualServer` package serves `vserver`'s `/client/client-plugin.wasm`.

## Network transfers

- **The terminal client on more than one network** (gofractally/psibase#2449; `rust/psicl/src/networks.rs`,
  `rust/psicl/src/across.rs`; the README's "More than one network"). A home keeps its own session
  and others beside it, by the network's address (`psicl login <account> --network <address>`;
  `whoami` lists all; `logout --network`). `psicl send <amount> <token> to <name@network>
[--from account@network]` sends on one network and receives on the other as the person's own
  account there, in one run; the bridge's terminal view asks the client for the same after its own
  send (the screen request `carry(network, seq, body) -> Carried { arrived, text }` in
  `psibase_client_plugin::term`). No plugin and no view gains a call on another network: psicl
  itself, on the other network, calls only that network's own `bridge` plugin and only its
  `follows` and `receive_given`, after the person said yes once for that network on psicl's own
  question. Nobody signed in there: nothing is tried there, and the person is told, with the link.
  Run live on a pair of networks with no carrier program (`rust/psicl/tests/two_networks_test.py`).
  NOT built: signing in on a second network through the browser (the key comes from
  `psicl key import`); a carry in a browser host (the web page finishes a transfer in the other
  network's own window).
