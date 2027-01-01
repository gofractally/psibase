# Browser host

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

**Browser** (`packages/user/Supervisor/ui/src/host/`; the first part is built): one code
base, written against the things a host is given (`HostDeps`), so that where it runs is a
choice and not a rewrite. It instantiates `supervisor.wasm` (the broker, the same bytes of
policy `psicl` links) and each app's `/client/client-plugin.wasm`, owns the one event socket and the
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
  (`host/token-reader.ts`), by both frames, when the host asks for it (one rule for the
  two, `host/identity-frame.ts`): `host:db`'s sealed records of who the app is entered as
  and of that user's query token, opened with WebCrypto under the device's client key.
  They are read by the page's own app, the app of the origin of the window that asked,
  and for the account the host was started for. The reader is a second READER and no
  more: it writes nothing (no item, no database, no re-sealing), takes the writer's Web
  Lock in shared mode, keeps nothing between calls, derives its keys non-extractable, and
  answers that account's token for that app or nothing (a missing record, another version
  or layout of the store, a record that does not open, another user than the device's
  record says, a token that is not that user's, WebKit, where the client key is in a
  cookie). Where it answers nothing the frame asks the legacy key store, which the
  host-only frame loads for it. The legacy key store answers for the app its plugins take
  the caller to be: under the supervisor's own page with a prompt that is the app the
  prompt is for, so there the two can differ, and the page is served as the account its
  own app is entered as. The legacy frame takes a sign-in up before the records are read;
  the host asks the host-only frame's take-up itself. A token is handed on only if it is
  of the account the host was started for. The format is stated once, as named constants
  beside the names of the Rust items they mirror, and those items point back. The session
  records still live outside the vault.

- _The token is the user's on every app's host._ The node accepts a login token whose
  audience is the network's ROOT host (`RTransact.cpp`, `decoded.aud == rootHost`), not an
  app's; which account an app is entered as is the device's record, not something the node
  binds a token to. So one host uses one token for every app of its user, and takes the
  newest token any of that user's frames states. If the node ever binds a token to an app
  host, `host/deps.ts` is the one place that sends it (`sibling(app, ...)` with the
  `Authorization` header) and would send each app its own.
- _When the node no longer takes the token_ (it was retired: the user signed out
  elsewhere; or it ended because the account's authority changed, as a replaced key or a
  freeze: [What ends a sign-in](../../../default-apps/transact.md#what-ends-a-sign-in)),
  the host asks its frames for it again, at most once in five seconds. A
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

## Signing and the legacy bridge

**The vault signs a hash. It never receives a transaction.** It is the secure
enclave of this design: it holds keys and signs 32 bytes for a caller that is
allowed to ask, and knows nothing of any application or of what a transaction
holds. What is signed is checked by the host, before it asks. The browser
host can start without the legacy [Supervisor](../supervisor.md)
or [plugin runtime](../plugins.md). Even if the app uses only client plugins, the
host-only frame loads the legacy Supervisor on the first transaction if it hasn't
already done so (`src/legacy-start.ts`).

**The host makes the transaction itself** (`host/host-makes.ts`) for an account that
signs with one key its record holds (`auth-sig`) or with none (`auth-any`). How the
account signs is read from the chain, with nothing a plugin said (`host/how-signed.ts`).

1. The broker coordinates the actions and enforces permissions. It does not sign. It
   hands the host the transaction as one packed record (`SubmitCall`,
   `rust/psibase_broker/src/broker.rs`), and as nothing else: the actions, the evidence,
   and every word of the broker's that a host decides by. Each account and each method in
   it is a number. The host reads the record strictly, once (`host/transaction.ts`,
   `callOf`); bytes that are not exactly that record are refused, in the host's words.
2. `Supervisor.hostSubmit` applies the [signing checks](signing.md), which answer the
   exact list of actions that may be signed. The checks compare the record's numbers
   (`host/consent.ts`): a name is made of a number only for a sentence, and to ask a
   store that is kept by name.
3. The host reads the chain's head, once, and has the `psibase` library's maker make
   the transaction of that list for it: the header with the account's next sequence,
   the budget its claims state, the id, and the 32 bytes a key signs. The maker is
   `transaction-maker.wasm` (`packages/user/Supervisor/transaction-maker`), the same
   library code `psicl` links, served by Supervisor's own site. Where the library makes
   no transaction (the chain's limit for proofs does not cover the claims), nothing is
   signed.
4. Before the vault is asked, the host reads those bytes back with its own reader:
   their actions are the checked list, and the 32 bytes are the hash of this
   transaction for the head's block. Anything else is handed to no key.
5. The Supervisor sends the 32 bytes to the vault on `vault.<network>` (`ks/sign`).
   The vault signs them and returns the signature, never the private key.
6. The maker packs the record that is pushed. The host holds it to what was checked,
   claim for claim and proof for proof, and pushes it, under the token the legacy
   plugin's push went out under (the user's for the app, or the guest's); the maker
   reads the node's answer (the library's reader of a refusal). What became of the
   transaction goes back to the broker as one packed record (`Applied`, by the module's
   `host_applied`), each member there or not: the transaction's id, the number of the
   block it was applied in, and what the submitting plugin's own actions answered.

No function of the legacy `transact` plugin is called for such a transaction, and no
plugin stands between the check and the signature. What the frame still asks the
legacy runtime for it: who the app is entered as, and the query token
([session fallbacks](#sessions-and-query-tokens)). The account's last sequence by
this path is kept in the supervisor's origin (`host/sequence-kept.ts`), as the
`transact` plugin keeps its own: what was signed is what is kept, and what the chain
says after a refusal only raises it. The two memories are apart: where both sign for
one account within a second the node refuses the second for its sequence, and it is
signed again, once, above the chain's.

**Still through the legacy bridge:** an account that signs any other way, whose claim
its auth service's plugin answers, and every call of a page that has only a legacy
plugin. For those `hostSubmit` has the legacy `transact` plugin pack the transaction
and compute its digest, the vault signs the digest, and the frame checks the packed
actions against the approved list before the plugin's push leaves.
[Removing that](work.md#engineering-tasks) is later work.
The on-chain `transact` **service** stays in place.

`packages/user/Vault/ui/src/keystore.ts` keeps active and imported keys in IndexedDB
under non-exportable wrapping keys. `sign()` in `Supervisor/ui/src/supervisor.ts`
requests a signature from the vault frame; it receives no private key.
`host/session-reader.ts` and `host/token-reader.ts` read sessions, not signing keys.

- _What stands between a page and the key_ (`host/frame.ts`, then `Supervisor.hostSubmit`):
  the page's app is read from the origin of the window that posted, never from a message,
  and is numbered where it is read (`host/origin.ts`, `appOf`: the name with its account's
  number, which is what the record's numbers are compared with);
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
  (`root` in the transaction's record, compared whole), and the host knows which page made
  that call, so two tabs of one app in the middle of a command each get their own. A
  transaction with no page's call at its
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
