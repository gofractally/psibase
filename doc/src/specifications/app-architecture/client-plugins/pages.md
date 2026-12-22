# Adopting the host in a web page

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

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
  A 404 is the ONLY answer that means "this app has no client plugin": a refused token (401, 403) asks the frames for the token again and the page is served again when it is renewed,
  and any other answer fails the load and says its status (`host/deps.ts`, `loadPlugin`).
- **A page that uses only `clientPlugin()` loads none of the legacy supervisor** until its
  first transaction (the [host-only frame](browser.md#frames-and-content-policy)). A page that uses both asks for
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
  still pays for the legacy startup at first render. See [Safari sessions](signing.md#safari-and-session-isolation). `onSessionChanged` says the list may have changed; a change of the USER moves the
  page to that user's host and is `onSession` (the frame hears of both by the `storage`
  event of the two records). `networkName()` is the host's own stamped query of the branding
  service. `account` (common-lib) holds the rounds of the sign-in pages and their addresses,
  spelled once, always for the page's own app: signing in, switching, connecting and logging
  out are visits there, never calls.
- **A request about this app's data that this app's own page started** (through another
  app's plugin and back) arrives as `onPresent`: only this app's page can explain it, so the
  page shows it from what its plugin recorded and tells the plugin the decision. A request
  ANOTHER app's page started never arrives so: that page is answered at once with the id and
  sends the user here (see [Asking the user](permissions.md)); an open page of this app hears only the hint,
  `plugin.on("host:request-waiting", ({ route, request, asker, origin }) => ...)`, which it
  may show and must not navigate on. (Bringing this app's page to the front from another
  app's page is a navigation and is not built.)

To prove a page against a node: `packages/user/Supervisor/ui/e2e/client-host.mjs` (Chromium,
a virtual passkey, harness pages at the apps' origins).

## A table kept by another store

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

## The terminal in a page: `cli.<network>`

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
  `packages/user/Supervisor/ui/src/host/shell.ts`; the [signing check](signing.md)
  holds for such a channel with the terminal page's own session, the named app's OWN actions
  only, no standing permission, no evidence, and never an account-control service.
- **No key hand-off.** Who the terminal acts as is who `cli` is entered as in this browser;
  signing in, out and switching are the browser's own rounds; a transaction is signed where
  every page's is. `clpsi`'s sign-in screen, hand-off and vault have no part in it.
- It asks no question of its own yet except the one before the file chooser: what would
  need the user's confirmation is declined by the browser's host, as for every page.
