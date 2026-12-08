# The dock: the existing apps in frames (an experiment)

`home.<network>` is one top-level page that carries the account, the apps
and the open apps, and runs each app's own page in a frame beside itself at
`/@<app>/<the app's part of the address>`. Issue: gofractally/psibase#2444.
Branch: `claude/home-dock-experiment`. The name `home` is provisional: it is
said once for pages (`DOCK_APP`, common-lib `src/dock.ts`), once for the
supervisor's frames (`DOCK_APP`, Supervisor `src/host/origin.ts`, held equal
to the first by a test), once in the http service (`dockApp`,
HttpServer.cpp), and in each app's content policy (`home.{{root}}`).

## Try it

- Address: **https://home.homedock.lvh.me:8815/** (the chain is running; see
  "The node" below). The network's front page is
  https://www.homedock.lvh.me:8815/.
- There is no account made beforehand: an account's key is a passkey of the
  browser that makes it. To sign up: open the front page, press **Sign in**,
  choose "New here?" → the development sign-in → a name → your passkey. You
  come back to the front page signed in; **Open your desktop** in its top
  bar leads to the dock, which opens as that account with nothing asked.
  (Or go to the dock's address first and press Sign in there.)
- Press a tile. The first time an app is opened as an account the dock says
  "<App> is not open as <you> in this browser yet": press **Open <App> as
  <you>**. The network's sign-in page asks once ("Continue as <you>"; the
  wallet is not asked about), and you are back in the dock with the app up.
- In the wallet: PSI → "Accept PSI's terms to claim" → "Accept token and
  claim": 100 PSI. The address bar follows the wallet (`/@tokens/token/1`);
  Back, Forward, reload and a pasted address go where they say.
- The gear: move the dock to the left, right, top or bottom. Make the window
  1400 px or wider: names beside the icons. 700 px or narrower: a bar along
  the bottom and a drawer ("More").
- A second account: https://x-signup.homedock.lvh.me:8815/?app=home&path=/
  (where "New here?" leads) makes one and opens the dock as it: its desktop
  has its own open apps. The avatar at the top of the dock lists the
  accounts the dock has been open as; pressing one switches (the network's
  switching window asks once). Each app then says it is still open as the
  other account, and is switched by one press each.
- The spike, one supervisor for every app: open
  https://home.homedock.lvh.me:8815/?one=1 once (`?one=0` turns it off).
  Profile, Exchange, Files and Contacts then run with no supervisor frame of
  their own.

## What is here

| Part | Where |
|---|---|
| the dock's page | `ui/` (`src/main.ts`, `src/desk.ts`: addresses and what is kept; `src/dock.css`) |
| the spike's relay | `ui/src/one.ts` |
| what an app's page does in the dock | common-lib `src/dock.ts`, used by `src/account.ts` and `src/client-plugin.ts` |
| the supervisor's allowance | Supervisor `src/host/origin.ts` (`underDock`), `host-entry.ts`, `main.ts`, `sign-in/device.ts`, `sign-in/probe.ts`; the spike: `host/shell.ts` |
| the node's allowance | `packages/system/HttpServer/src/HttpServer.cpp` (`dockFrame`) |
| each app's policy | `frame-ancestors 'self' home.{{root}}` in Tokens, Exchange (`site-settings/_csp`), Ipfs, Contacts, Profiles, Favor (`service/Cargo.toml`), Cli (`postinstall.json`) |
| the link from the front page | Www `ui/index.html`, `ui/src/home.ts` |

Kept in the dock's own local storage, per account (`home.desk.v1`): the open
apps in order, the last route in each, and where the dock is.

## The apps as they are today, in a frame

Two layers refuse before any app's code runs.

1. **The node refuses the frame's document.** The http service answers a
   request made by a page of another host of the network with 403 (`a page
   may not ask another app's host; use /proxy/<service>/ on its own host`)
   unless it is a top-level navigation, comes from the supervisor's or the
   node's own hosts, or is one of two frames of the vault
   (HttpServer.cpp, the cross-subdomain rule of gofractally/psibase#2328).
   A frame's document is none of these: every app, 403, an empty box.
   That service is a chain service (not the node's native code), so it was
   changed here.
2. **Each app's content policy says `frame-ancestors 'self'`** (the default
   of `sites` and of a site kept in Files; the terminal page said `'none'`).

With both opened for `home` only, and nothing else changed:

| App | Loads in the frame | Finds its session | What then fails |
|---|---|---|---|
| any app, never opened as this account | no | no | The http service answers the page load of a host with no session by a redirect to the supervisor's sign-in page, inside the frame. That page is `frame-ancestors 'self'`: "supervisor… refused to connect". The same happens for `account.signIn()`, `switchTo()`, `manage()` and the quiet entry: each is a visit to that page. |
| Wallet (`tokens`) | yes | yes: its host's cookie is sent in the frame (same site), `/common/whoami` answers the account, no redirect | Blank. Its legacy supervisor frame logs `Supervisor rejected postMessage()`: the frame answers its parent only if the parent is the top window. No data, no approval, no signed action. |
| Favor | yes | yes | Its first screen draws; the legacy supervisor refuses as above, so it shows "Connect an account". |
| Files (`ipfs`), Contacts, Profile, Exchange | yes | yes | "Connecting…" / "Starting…" for good. The host-only frame logs `client host: a message from a window that is not this frame's page was refused` (same rule). |
| Terminal (`cli`) | yes (it is public) | yes once entered | The same refusal: an empty terminal. |
| Resources (`vserver`) | its page is not on this base | | |

Also seen: the dock itself was not entered for someone signed in to the
network (the supervisor's signed-in probe answers `www` only, and `home` was
asked "Continue as" like any app); and the landing page's list of installed
apps leaves out the wallet and the exchange, whose sites are kept in Files
(`www`'s `installed` asks `sites` only). The dock asks those two for their
front page itself (`/proxy/<app>/index.html`); the list wants one source.

## The apps in the dock now

All of it is covered by `ui/e2e/dock.mjs` (17 steps) unless said otherwise.

| App | Loads framed | Session without a redirect | Approvals | A real action | Layout | Route, title |
|---|---|---|---|---|---|---|
| Wallet | yes | yes; first time one press in the dock, then no question at the sign-in page | none asked: an app's own actions are signed unasked, as in a tab | PSI's terms accepted and the welcome claimed: 100.0000 PSI | its account menu hidden; on a phone its own tab bar sits above the dock's bar (two bars) | `/token/1`; "Wallet" |
| Files | yes | yes; first time one press in the dock and "Continue as" | none asked | a folder made | account menu hidden | `/@<account>/…`; "Files" |
| Profile | yes | yes; as Files | none asked | display name saved, there after a reload | "Network home" hidden | `/`; "Profile" |
| Contacts | yes | yes; as Files | none | a contact added (kept on the device by its plugin; it has no chain action) | account menu hidden | `/`; "Contacts" |
| Exchange | yes | yes; as Files | not reached | none: a new chain has no market, and a deposit crosses apps, which no page can have confirmed yet | account button and network badge hidden | always `/`: its views are not addresses |
| Favor | yes | yes; as Files | not reached | none: "Payments are not available yet. The network operator needs to finish setting up Favor" (the same in a tab) | account button and "Network home" hidden; its own side bar stands beside the dock's | `/`; "Favor · People make it possible" |
| Terminal | yes | yes; as Files | none | not typed into by the test | none of its own to hide | `/`; "Terminal" |
| Resources | no page on this base | | | | | |

What is true of every app here:

- **Approvals appear nowhere new.** The supervisor's frame still lives
  under each app's page; nothing is drawn by the dock. What crosses apps is
  declined as in a tab ("this client cannot ask yet").
- **One account at the top, a session per app underneath.** Each app's host
  keeps its own session. The dock's account is the one shown; an app that
  is open as another (or nobody) is covered by the dock's own words and one
  button. After a switch of the dock's account EVERY open app needs that
  press (a round of three page loads at the top). This is the cost of
  running the apps as they are; it goes away only when an app has no
  session of its own.
- **The frame is the size of the stage and the app scrolls inside it.** The
  mock made the frame as tall as the page (one scroll bar). With the real
  apps that puts dialogs and notices (`position: fixed`) in the middle of
  the page's whole height, off the screen, and unsticks headers. The height
  is still reported and kept (`window.__home.heights`): a small view of an
  app on the desktop would need it.
- **History.** A frame's own moves are the tab's history already. The dock
  only brings the address of the current entry in line (`replaceState`) and
  adds an entry when the person changes app.
- **A link to another app** is opened by the dock as that app; **a link
  that wants a tab of its own** is opened by the dock (the frame's sandbox
  opens no window). File downloads are allowed (`allow-downloads`); the
  file chooser and drag-and-drop were not tried.
- **A storage partition** (Chromium with the suites' Safari switch,
  `VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1`): see "Not verified" and the
  spike.

## Every change to shared code, and why it is safe

1. **HttpServer: `dockFrame`.** The rule: a page asks its own host; a
   request from another host's page is refused. It exists so that one app's
   page cannot read or change what the visitor has at another app's host
   with that host's session, and so that each request is charged to the app
   whose page made it. Let through now: a GET navigation whose destination
   is a frame, asked for by a page of `home` (the browser's `Sec-Fetch-*`
   and `Referer`, which a page cannot forge). The asking page cannot read
   the answer, a GET navigation changes nothing (a link from `www` to an
   app is the same request and always passed), and whether the document is
   drawn is the app's own policy. A fetch by the dock's page, a POST into a
   frame, a frame asked for by any other host, and a request with no
   Referer are all still 403 (checked by hand with curl and by the test).
2. **Apps' `frame-ancestors`.** `'self' home.{{root}}`, nothing else
   changed. The default policy of `sites` is untouched: an account's own
   website cannot be framed by the dock or anyone.
3. **common-lib `dock.ts`: when a page is "in the dock".** Never by a
   message's word. (1) The node said who may frame the page, and the
   browser draws it under nobody else. (2) Where the browser lists the
   page's ancestors (Chromium, Safari) the page is in the dock only if the
   list is exactly the dock's origin; where it does not (Firefox), only
   when an answer to its hello arrives from its parent's window with the
   dock's origin as the browser reports it. Everything the page tells the
   dock is posted to the dock's origin only. A message never changes the
   mode; it carries a route (the app's own path) and the dock's account (a
   name, compared with what the app's OWN host answers).
4. **common-lib `account.ts`.** In the dock, `signIn`, `switchTo`, `manage`
   and `signOut` ask the dock instead of leaving, and the quiet entry does
   nothing. A page of its own is unchanged, and still acts inside the
   press (nothing is awaited first). `returnToDock`: a top-level page whose
   address carries `dock-return` goes to `home.<network>/@<this app><this
   path>`. It leads nowhere else, and a framed page ignores it.
5. **Supervisor: `underDock`** (host-entry.ts, main.ts). The rule: a
   supervisor frame answers its parent only if the parent is the top
   window. It exists because the frame signs the parent's app's own actions
   unasked, which is safe only while the person is looking at that app's
   page under its own address; a page drawn inside another site's can be
   covered or shrunk. Admitted: the browser lists this frame's ancestors as
   exactly an app's page and, at the top, the dock's. The dock is the
   network's own page, shows the app's page whole and names it. The app is
   still read from the origin of the window that posted; the session is
   still that app's. A browser that lists no ancestors admits nothing.
6. **Supervisor: `home` is entered as whoever is signed in** (device.ts),
   and the signed-in probe answers it (probe.ts), as both do for `www`.
   The rule: an app learns of an account only at the visitor's word. The
   dock is not an app author's code. The probe posts its yes or no twice,
   each to one exact origin.
7. **shared-ui account menu, Profiles, Exchange, Favor:** `data-dock-hide`
   on the chrome the dock provides. An attribute; it does nothing in a tab.
8. **The spike only** (`host/shell.ts`, `supervisor.ts`,
   `client-plugin.ts`): below.

Not relaxed: the vault's checks (its frames still answer the supervisor
only, and passkey requests only where the supervisor's page is the top
window), the sign-in pages' `frame-ancestors`, the switching page, and the
rule that a page reaches its own app's plugin only. No page of an app holds
a token or sets a session.

## Load times

Chromium, this machine (under heavy load from other builds), the node on
the same machine, caches warm, median of 5. "Up" is the app's page showing
the account's data from its client plugin. The house target is 2 s.

| App | By itself | Dock page loaded at the app's address | From a tile in a dock that is already there | Shown again |
|---|---|---|---|---|
| Wallet | 508 ms | 550 ms | 585 ms | 65 ms |
| Files | 121 ms | 137 ms | 109 ms | 49 ms |
| Favor | 147 ms | 211 ms | 210 ms | 45 ms |
| Exchange | 103 ms | 142 ms | 113 ms | 68 ms |
| Contacts | 125 ms | 187 ms | 119 ms | 79 ms |
| Profile | 87 ms | 108 ms | 88 ms | 123 ms |
| Terminal | 116 ms | 144 ms | 138 ms | 106 ms |

The dock costs one more document when its page loads with the app (15 to
65 ms here); from a tile in a dock that is already there an app takes about
what it takes by itself (60 to 80 ms more for the two on the legacy
supervisor); and switching between loaded apps is a frame shown again. The first time an app is opened as an account adds the
round at the top: three page loads (by itself that first open took 1.6 to
2.7 s in the same browser).

## The spike: one supervisor for every app

Built behind `?one=1`. The dock holds one frame of the supervisor's host. An
app's page in the dock sends its plugin requests to its parent; the dock
carries them on a channel it opens as that app's view, naming the app by the
window it made for it, and carries back `state`, `reply`, `event`.

What changes in the supervisor's trust rules:

- `viewOf` / `isShell` (shell.ts): the pages that may name the app a
  channel belongs to become `cli` and `home`. Everything the terminal
  page's allowance says holds for the dock: the session is the dock's own
  (who `home` is entered as), signed unasked are the named app's own
  actions and the pinned fuel prefix, no standing permission, no evidence,
  never an account-control service's action.
- What is new and wants a decision: the terminal page runs an app's wasm
  view with three imports; the dock relays for the app's whole page. The
  dock carries only `open`, `call`, `close`, `network-name`, so the page
  can ask what it can ask its own frame today and no more. But the account
  an app acts as becomes THE DOCK'S, not the app's own choice: "an app
  learns of an account only at the visitor's word" turns into "opening an
  app in the dock is that word". That is the design's "one user for all
  apps"; it should be said to the person once.
- The dock answers `session` and `accounts` itself. Without that, pages
  with the shared account menu started the legacy supervisor to ask.

Result:

- Profile, Exchange, Files and Contacts run with no frame of their own and
  work: `ONE=1 APPS=ipfs,profiles,contacts,exchange node dock.mjs` passes
  its 12 steps, with a folder made in Files and the Profile's name saved,
  both signed through the dock's one frame. Wallet and Favor still load the
  legacy supervisor (they call it directly); the terminal page has its own
  copy of the link and was not changed.
- Saved per app opened: the host frame, which is 10 requests to the
  supervisor's host (8 files, 290 KB, 100 KB compressed, cached after the
  first) and their start-up. Requests from a tile: Files 21 → 11, Exchange
  17 → 7, Contacts 18 → 8, Profile 13 → 3. Time from a tile on this
  machine (median of 5): Exchange 113 → 81 ms, Contacts 119 → 67 ms,
  Profile 88 → 81 ms, Files 109 → 113 ms: tens of milliseconds at most.
  The host is a shared worker that the first app already started, and
  everything is on one machine; the saving to expect is on a real network
  and a phone, not measured here.
- **The real gain is the storage partition.** With every frame's storage
  kept apart per top-level page (the suites' Safari switch), an app in the
  dock with its own supervisor frame does not work: its host has the
  session but the supervisor under the dock is another store with no
  record of the app ("Log in to continue", "the network no longer takes
  this sign-in"). With the dock's one supervisor, Profile and Exchange come
  up as the account in that same mode. One store under one top-level page
  is what the issue claims; this is the first measurement of it.
- Still per app in the spike: the app's own host session (its cookie),
  which the app's page needs to be served at all. An app with no origin
  has none; that is the next step, not built.

What stops each app running in a frame with no origin (not built; from the
code): every one loads its scripts as modules from its own host and asks
`/common/whoami` there, which from a page with no origin are cross-origin
requests without the session; and the supervisor's frame reads the app
from the origin of the window that posted (`null` is no app), which the
spike's channel replaces. Beyond that: Wallet and Favor call the legacy
supervisor and keep page state in local storage; Favor and Exchange and the
terminal keep state in session storage; Files, Contacts and the terminal
save files through object URLs; Exchange and Wallet open tabs. Contacts'
"kept on this device" is its plugin's, in the supervisor, and is not lost.

## Not in this experiment

**Dashboard widgets.** A small frame of an app on the desktop. The height
message is there for it. It needs a route an app serves as its widget and a
frame that cannot be pressed through to an action.

**Settings: where they live, export, Files, x-ipfs.**

- Now: one key in the dock's local storage, a record per account. Next: a
  record per account and service (`home.settings.v1/<account>/<service>`:
  `{ v, updated, data }`), `home` being one service. An app in the dock
  reads and writes its own record through the dock (a message; the dock
  knows the app by its window). An app with no origin has no storage of
  its own, and in Safari a framed app's storage is per top-level page
  anyway, so the dock is the one place.
- Export: one file, `{ format: "psibase-settings", v: 1, chain, account,
  exported, services: { <service>: { v, updated, data } } }`; import shows
  which services it would replace. Encrypted: the same bytes sealed
  (AES-256-GCM), `{ format: "psibase-settings-sealed", v: 1, account,
  nonce, ciphertext }`.
- The key: the vault's, never the dock's. The vault derives a key for this
  purpose from the account's passkey (its PRF output, a fixed label and the
  account) and seals and opens behind two calls. The same passkey on
  another device opens the file. A passkey without PRF: a passphrase.
  Unencrypted export is offered with a plain warning.
- In Files: the account's own files, `settings/<service>/settings.json.enc`,
  a folder per service, so that one app's change rewrites one small file
  and a service can be restored alone. Written by the dock through the
  Files plugin, which crosses apps and so needs the consent step that no
  page has yet.
- The choice in the dock's settings: this device only; my files on the
  network (paid from the account's storage); my own node.
- "x-ipfs for free on your own node" needs: a write path into the node's
  local store for an account's private folder, allowed by the node's own
  admin session; a way for the dock to know the node it talks to is the
  person's own; the same sealed form (the node's operator is not always
  the reader); and no promise of copies: it is on that one node, and
  export stays the backup.

**Camera, microphone, WebRTC, outside hosts.** Not touched. The frames here
have their own origin and get only `clipboard-write`.

## Not verified

- **Safari, iOS, Firefox:** not run. The names are under `lvh.me` with the
  developer CA so that Safari can be tried by hand.
- **A storage partition as Safari's**, in Chromium with the suites' switch
  (`ui/e2e/safari-mode.mjs`): the dock is not entered by itself (a press on
  Sign in a minute later is); apps with their own supervisor frame do not
  work; with `?one=1` Profile and Exchange do. Real Safari may differ.
- Firefox lists no ancestors: an app's page knows the dock by its hello,
  but the supervisor's frame admits nothing there, so apps would sit at
  "Connecting" (the spike's channel would not need that check).
- The sign-in rounds under the dock for an account with a locked vault or a
  replaced key; file upload, download and drag-and-drop in Files; typing in
  the terminal; Exchange and Favor beyond their first screen.
- `ctest`, the node's Python suites and the other packages' browser suites
  were not run. Run: common-lib's tests (69), the dock's (9), the
  supervisor's (645, one skipped), `dock.mjs` (17), and `dock.mjs` with
  the spike on for the four apps that use it (12).

## The node

- Running: `https://homedock.lvh.me:8815`, PID **51205** (also in
  `/tmp/home-dock/chain/psinode.pid`). Certificates: `~/.psibase-dev-ca-lvh`.
- Node and packages are of one tree: this branch, built in
  `/Users/dlarimer/agents/app/home-dock-build` (the Rust node:
  `rust/rust-node-target/release/psinode-rs`).
- Data: `/tmp/home-dock/chain`; log: `node.log` there; the admin's one-time
  password: `admin-enroll-password.txt` there. `/tmp` does not outlive a
  restart of the machine: boot a new chain then.
- On the chain: the test's accounts (`da…`, `db…`, `ms…`).
- Stop: `kill $(cat /tmp/home-dock/chain/psinode.pid)`
- Start again (the same chain):

  ```sh
  cd /Users/dlarimer/agents/app/home-dock-build
  PSINODE_RS_PREFIX=$PWD PSIBASE_ADMIN_ENROLL_PASSWORD=$(cat /tmp/home-dock/chain/admin-enroll-password.txt) \
  nohup ./rust/rust-node-target/release/psinode-rs /tmp/home-dock/chain --producer prod --host homedock.lvh.me \
      --listen https://127.0.0.1:8815 --listen /tmp/home-dock/chain/socket \
      --tls-cert ~/.psibase-dev-ca-lvh/homedock.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/homedock.lvh.me.key \
      >> /tmp/home-dock/chain/node.log 2>&1 &
  echo $! > /tmp/home-dock/chain/psinode.pid
  ```
- A new chain (a new host name each time):

  ```sh
  B=/Users/dlarimer/agents/app/home-dock-build
  PSIBASE_HOST=<name>.lvh.me PSIBASE_CA=$HOME/.psibase-dev-ca-lvh PSINODE_BIN=$B/rust/rust-node-target/release/psinode-rs \
  packages/user/Cli/live/demo-chain.sh $B <port> <new chain dir>
  ```

## Run the tests

```sh
cd packages/user/CommonApi/common/packages/common-lib && yarn test
cd packages/user/Home/ui && yarn vitest run
cd packages/user/Supervisor/ui && yarn vitest run
# a browser against the chain: from a directory that holds lib.mjs, the script and node_modules/playwright-core
PSIBASE_HOST=homedock.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem node dock.mjs 8815
# load times by itself and in the dock (ONE=1: with the dock's one supervisor)
PSIBASE_HOST=homedock.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem APPS=ipfs node measure.mjs 8815
# as Safari keeps a framed origin's storage (needs Vault/e2e/partitioned.mjs beside it)
VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 ONE=1 APPS=profiles,exchange \
PSIBASE_HOST=homedock.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem node --import ./partitioned.mjs safari-mode.mjs 8815
```

`measure.mjs` is run one app at a time: with several apps in one run the
entering of the second app by itself sometimes did not finish (not
looked into; the machine was heavily loaded).
