# Terminal implementation

[Client plugins](../client-plugins.md) / [What is built](status.md)

The terminal is `rust/clpsi`. Its `Command` enum in `src/main.rs` includes `open`,
`login`, `logout`, `whoami`, `send`, `sign-in`, `key`, `call`, `session`, `describe`,
`apps`, `vault` and `broker`. The shared process has its own
[implementation and test record](process.md).

## Shell and sign-in

- `clpsi` as a shell: a home screen of the apps that have a terminal view, apps live in the
  background, a notice on the frame, `clpsi apps`, switching account (a new session).
- The vault as its own domain: `rust/psibase_vault` is `vault.wasm` (no imports), run by a
  separate process (`clpsi vault serve`) behind a unix socket; no module can address it; a
  plugin's transaction reaches it as a digest the broker released (`Broker::sign`).

- The landing page as an app: `packages/user/Www/client-plugin` and `cli-view`; `card()` in
  the tokens and profiles client plugins; `clpsi` with no app opens `www`, F1 comes
  back to it, Enter on a card opens the app; the head block ticks with nobody signed in. The
  host's sign-in screen (`rust/clpsi/src/signin.rs`): an account whose key is in the vault
  (the passphrase asked by the host), or an account name and a key file; a key that is not
  the account's, or an account that does not exist, is said in words. Signing in through the browser, the terminal's
  half (the first entry of that screen; [the hand-off](handoff.md) is its specification): the one-time key, the link and the checksum code,
  the listener on 127.0.0.1 for the page's form POST, the paste as a fallback only, the
  checks, the key into the vault, "this account's key was replaced; sign in again" when the
  node no longer takes the terminal's key; with a stand-in for the page
  (`rust/clpsi/tests/cli_login_page.py`) and a test mode of the real listener for the page's
  own tests (`clpsi sign-in --test-key`). The vault serves `/cli-login.html`;
  `packages/user/Vault/ui/src/cli-login/page.ts` handles approval. The supervisor's
  address redirects there. The [conformance tests](conformance.md) cover the hand-off.
  Accounts can only be created in the browser with a passkey. Where a chain's `www` has no client plugin
  and terminal view yet, clpsi shows its own list of apps as before.
- A caller's wait while a presentation is open: held, as described in [Asking the user](permissions.md).

- The vault takes both curves the chain's signature service accepts: P-256 (PEM) and secp256k1
  (PEM or WIF), keeping a secp256k1 public key's point in the form the key says; `clpsi key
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
  publish, unpin, and the view with keys); it was written but not yet run. On an attached
  terminal the broker process draws the chooser from the terminal's starting directory.
  Gaps: browser support outside the [terminal page](files.md), saving a whole folder
  and a clipboard.

## Subscriptions, upgrades and block tracking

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

- A running client plugin learns that its app's file changed (issue 2717; a candidate on
  `claude/clpsi-site-changed`, not on head when this was written; see
  [When an app's client plugin changes on the network](modules.md#when-an-apps-client-plugin-changes-on-the-network)).
  The terminal's own listeners on its event socket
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
  A plugin's change is told by the chain (the two site events) and asked for when a view is
  opened or entered. What that leaves: a view that stays in front is told nothing while its
  app's site changes (the browser's pages get `app-updated`; the terminal has no such notice
  yet); a view's own file is not compared by itself, a view is started again with its
  plugin; a `clpsi session` keeps the plugin it started; and a terminal with no event
  connection (no plugin of it subscribed, or a guest) asks at every entry, a request with no
  body when nothing changed.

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

## Fuel and assembly

- Fuel: `packages/system/VirtualServer/client-plugin` (`fuel()`, `top_up(tx)`), tokens'
  `refuel`, the broker's question to the fuel app before a transaction is signed
  (`Broker::set_fuel_app`), and the failure kind `out-of-fuel`. On a chain with billing an
  account whose fuel is below its threshold has it refilled in the same transaction, whatever
  app the transaction is of.

- Resources (`vserver`'s client plugin: `fuel`, `card`, `fill`, `set_auto_fill`; its terminal
  view; a card on the landing page). It is NOT live: `vserver` emits no event when fuel is
  used, so the page reads when opened, after a command, and on `r`. That is a gap in the
  service against "a service whose state a client shows emits a UI event when it changes".

- `clpsi` assembles and pushes transactions itself (the design gives that to client plugins
  for `transact` and `auth-sig`).
- A refill takes up to what is missing from the user's balance of the billing token, as the
  legacy path does: the transaction it travels with can then find less than it meant to spend.
  The `VirtualServer` package serves `vserver`'s `/client/client-plugin.wasm`.

## Network transfers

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
