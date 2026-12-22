# Browser host

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

**Browser** (`packages/user/Supervisor/ui/src/host/`; the first part is built): one code
base, written against the things a host is given (`HostDeps`), so that where it runs is a
choice and not a rewrite. It instantiates `supervisor.wasm` (the broker, the same bytes of
policy `clpsi` links) and each app's `/client/client-plugin.wasm`, owns the one event socket and the
persistent tables, and answers the pages through the supervisor's frame. Two modes, chosen
by feature detection:

- **_Plan A, built:_ a shared worker per signed-in user** (`host/worker.ts`, named for the
  chain and the user): one set of plugins and ONE event socket for all of that user's tabs.
  A tab's frame connects to it and relays (`host/remote.ts`); an event a plugin emits
  reaches every tab's page of that app. A frame says who its page's app is entered as
  (the device's record) and the host says whether it needs that user's token: only the
  FIRST frame of a user reads the legacy key store; a second tab, or a later page, loads nothing
  to learn who it is. The worker ends when its last tab is gone, so
  nothing may assume the host survives a navigation. A frame's port has no "closed" event:
  each frame holds a Web Lock for as long as it lives and the worker is granted that lock
  exactly when the frame is gone.
- **_Plan B, not built:_ one elected tab** (Web Locks and BroadcastChannel) carrying the
  same messages; the others relay; when it closes another takes over and plugins rebuild.
  Until then a browser without `SharedWorker` gets a host in each tab's frame (the same
  code, `?host=frame` forces it): tabs agree because each follows the chain, and share the
  persistent tables, but not what is only in memory.
- Shared workers are recent on Chrome for Android (2026), and whether one worker is shared
  across a network's app subdomains must be tested per browser (it is in Chromium: the
  supervisor's frame is same-site with every app's page; it is NOT in Safari, where a
  worker of one name is another worker under another app's page: [Safari and session isolation](signing.md#safari-and-session-isolation)).

## Frames and content policy

- _What only a document of the supervisor's origin has stays with the frame_ in either
  plan, and the host asks the frame for it: who an app is entered as and their token, the
  connection to the vault, and [tables bound to another store](pages.md#a-table-kept-by-another-store). A
  worker has no `localStorage` and, on WebKit, no cookie. When no tab is open no page is
  asking either, so nothing is needed then.
- _Two frames of the supervisor's origin._ A page that uses only `clientPlugin()` gets the
  HOST-ONLY frame (`/host.html`, `src/host-entry.ts`): the relay to the worker and nothing
  of the legacy supervisor's startup (no plugin loader, no prefetch, no plugin lists; its
  one request besides its script is the chain id). A page that also uses the legacy
  supervisor shares that supervisor's frame (`/`, `main.ts`), which answers the same
  messages. The page side chooses (`common-lib/src/client-plugin.ts`): the host-only frame
  says `CLIENT_HOST_READY` with the version of the messages it speaks, and a page that
  hears another version or nothing removes it and uses the legacy frame. It never fails
  for it. The host-only frame has a content policy of its own (`default-src 'none'`,
  scripts and connections as the legacy frame's, `worker-src 'self'`, no styles, images,
  fonts or forms; frames: only the vault's (`vault.<network>`) and
  `supervisor.<network>/outside.html`): the legacy path may still be loaded INTO it, see
  the next two points. For that
  one reason its `script-src` and `connect-src` are as wide as the legacy frame's,
  `blob:` included (the legacy loader imports transpiled plugin modules from `blob:`
  URLs). Signing keys are in the vault now, yet the policy stays wide, because the legacy
  supervisor runtime is still loaded into the frame on the first transaction; every
  transaction is packed and submitted through the legacy path. When the policy narrows is
  not decided.
  Both frames take messages only from this network's origins IN THEIR OWN SCHEME AND PORT
  (`host/origin.ts`): on an https network an `http://<app>.<root>` page, the one origin
  somebody on the path can produce, is not the app.

The policy is in `packages/user/Supervisor/site-settings/_csp-paths` under `/host.html`.
The vault frame handles `ks/*`; `outside.html` handles external HTTPS requests.
See [when the policy can narrow](work.md#signing-and-frame-policy).

## Sessions and query tokens

- _The token is read from the legacy key store's own records, directly_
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
  items point back. The session records still live outside the vault.

- _The token is the user's on every app's host._ The node accepts a login token whose
  audience is the network's ROOT host (`RTransact.cpp`, `decoded.aud == rootHost`), not an
  app's; which account an app is entered as is the device's record, not something the node
  binds a token to. So one host uses one token for every app of its user, and takes the
  newest token any of that user's frames states. If the node ever binds a token to an app
  host, `host/deps.ts` is the one place that sends it (`sibling(app, ...)` with the
  `Authorization` header) and would send each app its own.
- _When the node no longer takes the token_ (it was retired: the user signed out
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
- _The terminal's host (`clpsi`) has the same rule, in a terminal's terms._ At a
  terminal's opening, where somebody is signed in, it asks the node whose the kept token
  is (the same small request, `/common/whoami`), and a `401` or `403` to a plugin's read
  fails that call as `not-signed-in` ("the network no longer takes this sign-in"). It asks
  the same once when the node closes the event socket, before it knocks again: a node
  closes the socket of a token it no longer takes, and on a network that refuses nobody a
  read nothing else would say so. That answer is waited for five seconds at most; past
  them it is not known, and the socket is knocked at as after any close. A refused read,
  or a token the node says is not the account's, puts the sign-in in doubt. The refused
  token is never used again: the socket is closed and none is made until somebody signs
  in, and every subscription fails as `not-signed-in`. Then the home's session file is
  read again. Where it says the same sign-in, the session is OVER there: each terminal
  says "<user>: the network no longer takes this sign-in; sign in again" and brings up
  the sign-in screen. Where another process signed in again, or out, that is the session
  changed in another terminal, said on the whole screen as it always is, and the terminal
  goes on with the home's sign-in when its person says so: a token is not changed inside
  a running session (a broker process is one sign-in's). Nothing is signed for a renewal,
  and nothing renews by itself, in either host.

## Signing and the legacy bridge

**Today, the vault signs a digest, not a transaction it has inspected.** The browser
host can start without the legacy [Supervisor](../supervisor.md)
or [plugin runtime](../plugins.md). Even if the app uses only client plugins, the
host-only frame loads the legacy Supervisor on the first transaction if it hasn't
already done so (`src/legacy-start.ts`).

1. The broker coordinates the actions and enforces permissions. It does not sign.
2. `Supervisor.hostSubmit` uses the legacy `transact` plugin to pack the transaction
   and compute its digest.
3. The Supervisor sends the digest to the vault on `vault.<network>` (`ks/sign`).
   The vault signs it and returns the signature, never the private key.
4. The frame checks the packed actions against the approved list before the
   `transact` plugin submits the signed transaction to the node.

**Planned, not built:** [Replace the signing bridge](work.md#engineering-tasks)
so the broker sends the full transaction to the vault (`ks/sign-tx`). The vault
would check the transaction, hash it and sign the digest. The host would submit
the signed transaction to the node without the legacy `transact` **plugin**.
The on-chain `transact` **service** stays in place. Removing this bridge would
not by itself remove the Supervisor's other uses, such as running legacy plugins
and handling [session fallbacks](#sessions-and-query-tokens).

`packages/user/Vault/ui/src/keystore.ts` keeps active and imported keys in IndexedDB
under non-exportable wrapping keys. `sign()` in `Supervisor/ui/src/supervisor.ts`
requests a signature from the vault frame; it receives no private key.
`host/session-reader.ts` and `host/token-reader.ts` read sessions, not signing keys.

- _What stands between a page and the key_ (`host/frame.ts`, then `Supervisor.hostSubmit`):
  the page's app is read from the origin of the window that posted, never from a message;
  the broker writes each action's service as the plugin's own that added it, and marks a
  transaction that crosses apps as needing confirmation; the frame applies the
  [signing checks](signing.md) and refuses transactions needing confirmation
  (there is no surface to ask on yet); `hostSubmit` requires
  that the legacy key store has the app entered as the same account the host was started for,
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
  the app is open (the [BACKGROUND signing check](signing.md);
  `packages/user/Supervisor/BACKGROUND-SEND.md`). Nobody is asked at that moment, and
  every other such transaction is refused as before, in words that say which condition
  failed.
  What this cannot see: if A's plugin serves its page's request by calling B, and the
  broker mislabels B's action as A's, the host cannot tell. That is the wasm's own
  correctness, and it is as far as a guard in JS can go.
- _A module is started only under an account's name_ (`valid_app` in the broker, the same
  rule in each host before anything is fetched for a name): a letter first, then lowercase
  letters, digits and single hyphens, ten characters at most, no `/`. It is at least as
  strict as the chain's rule for an account's name (the chain also takes a digit first and
  sub-accounts, `name+N`; neither is an app here). An address is an app's name, or that with `/view`; a plugin under a name
  of a view's form would be taken for a view and its requests for a page's. A name beginning
  `x-` is a node-local service (one operator's node, not the chain): no client plugin is
  loaded from one. Default deny; revisit only if someone needs it. A transaction an add fails in
  is not sent: nothing is finished, and the next call starts by emptying what is open.
