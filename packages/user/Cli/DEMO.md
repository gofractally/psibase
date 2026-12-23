# The web terminal: clpsi in a page

`cli.<network>` shows a terminal in the browser and gives what `clpsi` gives
in a real one: the same landing screen, the same navigation, the same app
screens. Issue: gofractally/psibase#2439. Branch: `claude/cli-web-terminal`.

## Try it

- Address: **https://cli.cliweb.lvh.me:8771/** (the chain is running; see "The node" below).
- Nobody signed in: you see the network's landing screen as clpsi shows it.
  Press **Enter** on "Sign in" (or `s`). The browser's own sign-in page
  opens: choose "New here?" → the development sign-in → a name → your
  passkey. You come back to the terminal as that account. If this browser is
  already signed in to the network, the terminal enters as that account by
  itself.
- A new account has 100 psi waiting. In the wallet (press `1`, or click
  its card): type `:accepttoken psi` Enter, then `2` (Waiting) and `a`
  (accept). Then `1` for the balances.
- A transfer: `:send prod 1.25 psi hello` Enter. The line at the foot says
  "Sent 1.2500 psi to @prod: applied in block N".
- **F1** (or Ctrl-G, or a click on `clpsi` in the bar): home; again: back to
  the app you came from. **Esc**: back one level; at an app's top, home.
- Resources (`4`): your fuel, what the network charges now for network, CPU
  and storage, your last charges. `t` Enter saves the refill setting.
- Profile (`2`): `e`, type a name, Enter.
- Files (`7`): `u` → the terminal asks, in its orange, "ipfs asks for files
  of yours" → Enter → your browser's file chooser (or drop a file onto the
  terminal while the question is open) → Enter uploads. `x` then `u`
  unpins. `d` keeps a file: the browser saves it as a download.
- The pointer works: cards, tabs, rows, and the bar's `clpsi` and account.
- `https://cli.cliweb.lvh.me:8771/?open=tokens` starts in an app.

## What was verified, and by what

| What | By |
|---|---|
| The landing screen signed out; sign-in from the terminal with a passkey; the wallet from its card; psi's terms accepted and the welcome claimed; `:send prod 1.25 psi …` applied in a block; F1 and Esc; Resources with prices and the transfer's charge, its setting saved; Profile's name saved; Files: question, chooser, upload, list, unpin; an app with no view said to have none; the tile on `www`; another app's origin refused | `ui/e2e/terminal.mjs`, Chromium with a virtual passkey, against the running chain on the Rust node: 12 steps pass |
| The page in a real browser without a chain: drawing (WebGL), keys, pointer, the browser's rounds of signing in and out (from the bar's account, and from the landing page's own `o` and Sign in), the window narrower and shorter then wide again, and the user's files (question, chooser inside the key press, read by number, refusal of a number nobody was given, a kept file saved) | `ui/e2e/page.mjs`, Chromium and Playwright's WebKit (which is not Safari): 6 steps pass |
| The view file the web terminal ran is the file of the app's package on its site (SHA-256), for tokens, vserver, profiles, ipfs | `ui/e2e/terminal.mjs` (the hash the page computed of the bytes it started) |
| The same five view files run in `clpsi`, from the sites of the same chain | `live/both-hosts.sh`: tokens, vserver, profiles, ipfs, www each "ok", with the same SHA-256 (tokens `59aabaa9728838e0…` in both) |
| The shell: routing, refusals in the broker's words, F1/Esc, hit regions, the bar, the file question; a view's live query (it leaves as its bytes, every answer comes back packed under the view's own number, a view of contract 1 is refused the first answer in clpsi's words, a query let go of or of a view that stopped is stopped); a view's one timer (it is told `tick` once for a wake it asked for, never sooner than 50 ms nor later than a minute; the next wake takes the place of the one before; 0 or a key to the view takes it back; a view that stopped waits for none) | `host/` `cargo test` (and clpsi's own screen tests, run inside this crate) |
| The page's pieces: keys and pointer, loader of modules (its refusals, and the contract a module says it was built for), files, the supervisor link (other origin and other window refused; a live query opened, answered and let go of), a view's timer on a clock the test moves (it comes once and is never set again by the page, one for a view, taken back), and the landing page's REAL view under the shell | `ui/` `yarn vitest run` |
| The allowance: only `cli` may name a view; the check for it; what the terminal page is given and nobody else; the user's files (invented handle, another app's handle, a chooser only for the app's own view) | `Supervisor/ui/src/host/shell.test.ts`: 23 |

## What matches clpsi, and what does not yet

Matches: the frame (title bar, status bar, the reserved orange), the
landing page and its cards, opening by number, Enter or click, F1/Ctrl-G,
Esc and Esc-twice, hit regions and mouse messages, notices of apps in the
background on the bar, `● live #block`, every app's own screen and keys,
the views that keep live queries open (a module of contract 2:
Profiles, Contacts, psi, Accounts), and a view's one timer (`term.wake`:
psi's countdowns move with no key pressed).

Does not, yet:

- **What needs the user's confirmation is declined.** A transaction that
  crosses apps (Resources' "f Fill it now" is the wallet's transfer in the
  resource app's transaction) is asked
  about in clpsi; the browser's host cannot ask yet (for any page), so the
  view shows its "not approved" sentence though nobody was asked. The
  automatic refill of fuel is not affected.
- **No sign-in screen of clpsi's, no `u` (next account of the vault).**
  Signing in, out and switching are the browser's rounds. `s`/`o` on the
  landing page lead to them.
- **Signed out, the landing page says "connecting to the network…"** and
  lists no apps: the supervisor's host follows nothing for a visitor who
  has no session, and other apps' files are given to someone signed in.
- **One app asking another for the user's data** is not brought to the
  front (as on every page: the request waits in the asked app).
- **`clpsi <app> <command>`** (an app's `cmd_` methods) has no place here:
  clpsi's landing page has no prompt; they are commands of the shell.
- **`term.file(path)` is still in the view interface** (the wallet's icon
  form, the contacts' import). In the page no path is read: the same
  request brings up the terminal's question and the browser's chooser.
  Moving those two forms to the plugin's `pick_files` and dropping
  `term.file` changes the wallet plugin's form (its field "File" is a
  path, and the page's tests are held to the same cases); not done here.
- Of what a plugin answers more than once, a view is carried its LIVE
  QUERIES (`psibase_client_plugin::live`), which is what the supervisor's
  frame opens for a page. A stream of another method is refused by that
  frame in its own words ("a page opens it as a live query"), and `held`
  is not carried to any page; no view here uses either.
- Not tried: real Safari, a phone, Firefox.

Found on the way, not fixed: on the Rust node a `clpsi` that starts within
about ten seconds of another sign-in of the same key has its own check of
the key refused and says "<account>'s key was replaced: sign in again"
(`live/both-hosts.sh` keeps its starts apart and says so).

## Shipped size of the page

| File | Bytes | gzip -9 |
|---|---|---|
| `index.html` | 563 | 330 |
| `assets/index-*.js` (the page and xterm.js with its WebGL renderer) | 405,965 | 102,676 |
| `assets/style-*.css` | 4,378 | 1,772 |
| `cli-host.wasm` (the shell) | 517,085 | 188,555 |
| **all** | **927,991** | **293,333** |

Each app's `/cli/cli.wasm` is its own app's file and is fetched when the
app is first opened (the wallet's: 832,386 bytes; the others 280 to 410 KB).

## The node

- Running: `https://cliweb.lvh.me:8771` (the terminal: `https://cli.cliweb.lvh.me:8771/`),
  PID **56516** (also in `/tmp/cli-web/chain2/psinode.pid`). Certificates are
  the lvh.me developer CA's (`~/.psibase-dev-ca-lvh`).
- Node: the Rust node, `/Users/dlarimer/agents/app/cli-web-build/rust-node-target-2/release/psinode-rs`;
  node and packages are of one tree (this branch, which has
  `bytemaster/head` 59c7205d1 merged through `claude/apps-on-www-2438`).
- Data: `/tmp/cli-web/chain2`; log: `/tmp/cli-web/chain2/node.log`; the
  admin's one-time password: `/tmp/cli-web/chain2/admin-enroll-password.txt`.
- There is no account made beforehand: an account's key is a passkey of
  the browser that makes it, so the demo account is the one you make at
  the first sign-in (the development sign-in asks for a name and nothing
  else). The test's own accounts (`term…`, `bh…`) are on the chain.
- Stop: `kill $(cat /tmp/cli-web/chain2/psinode.pid)`
- Start again (the same chain):

  ```sh
  cd /Users/dlarimer/agents/app/cli-web-build
  PSINODE_RS_PREFIX=$PWD PSIBASE_ADMIN_ENROLL_PASSWORD=$(cat /tmp/cli-web/chain2/admin-enroll-password.txt) \
  nohup ./rust-node-target-2/release/psinode-rs /tmp/cli-web/chain2 --producer prod --host cliweb.lvh.me \
      --listen https://127.0.0.1:8771 --listen /tmp/cli-web/chain2/socket \
      --tls-cert ~/.psibase-dev-ca-lvh/cliweb.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/cliweb.lvh.me.key \
      >> /tmp/cli-web/chain2/node.log 2>&1 &
  echo $! > /tmp/cli-web/chain2/psinode.pid
  ```
- A new chain: `PSIBASE_HOST=<name>.lvh.me PSIBASE_CA=$HOME/.psibase-dev-ca-lvh
  packages/user/Cli/live/demo-chain.sh <build-dir> <port> <new chain dir>`.

## Run the tests

```sh
# the shell, and clpsi's screen tests inside it
cd packages/user && cargo test -p cli-host --target "$(rustc -vV | sed -n 's/host: //p')"
# the page's pieces (needs the modules: ninja ClientPlugins)
cd packages/user/Cli/ui && yarn vitest run
# the allowance
cd packages/user/Supervisor/ui && yarn vitest run src/host/shell.test.ts
# a browser, no chain (needs the page's build, `yarn build` in Cli/ui, and the modules;
# <dir> holds node_modules/playwright-core; WALK_BROWSER=webkit for Playwright's WebKit)
PLAYWRIGHT_CORE=<dir> node packages/user/Cli/ui/e2e/page.mjs
# a browser against the chain (from a directory with node_modules/playwright-core
# and Supervisor/ui/e2e/signin-lib.mjs beside the script)
PSIBASE_HOST=cliweb.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem \
PACKAGES=<build>/share/psibase/packages node terminal.mjs 8771
# the same view files in clpsi, on the same chain
PSIBASE_HOST=cliweb.lvh.me PSIBASE_CA=~/.psibase-dev-ca-lvh \
packages/user/Cli/live/both-hosts.sh <build> 8771 /tmp/cli-web/chain2 <clpsi>
```

## What it is made of

| Part | Where | What it does |
|---|---|---|
| the page | `ui/` | xterm.js with its WebGL renderer; keys, pointer, paste; the browser's file chooser; the supervisor's frame |
| the shell | `host/` → `/cli-host.wasm` | clpsi's own `screen.rs` (included by path: the frame, the bars, the reserved colour cannot drift), and a port of clpsi's navigation (`tui.rs`) and view routing (`views.rs`) |
| each app's screen | the app's own `/cli/cli.wasm` | THE SAME FILE clpsi loads from the app's site, byte for byte; run as a wasm module in the page with three imports (`psi.send`, `psi.log`, `psi.now_ms`) and nothing else |
| each app's logic | the app's `/client/client-plugin.wasm` | runs in the supervisor's host, as for every page; the broker (`supervisor.wasm`) is the one every host shares |

A view's request goes: view → shell (refused there unless it is for the
view's own app's plugin) → the supervisor's frame, on a channel the page
opened as that app's view → the broker → the plugin. Signing is where every
page's is: the supervisor's frame and the vault. No key and no token is in
the `cli` page.

A view's live query goes the same way, as its bytes: the shell asks the
page to open it on the channel of that app's view, each answer comes back
to the view under the view's own number for as long as it keeps the query,
and the frame is told when the view lets go of it. Nothing asks again by
itself: the plugin answers anew when what the query reads changes.

A view's timer (`term.wake`) is the one thing here that runs on a clock.
The shell keeps clpsi's rules for it (which wake a view waits for, the
limits, what takes it back); the page sets one timer for the view, once
for each asking, and tells the shell when it comes. Neither sets one
again by itself: a view that wants another tick asks for it.

### Why a port and not clpsi's own session code

`screen.rs` is pure and is shared as it is. `tui.rs`'s `App` (what is in
front, F1, Esc, the pointer) is written against clpsi's native `Driver`
(tokio, wasmtime, the event socket, the vault's process), and it holds the
broker itself; in a browser the broker is the supervisor's, behind
messages, and nothing may block. Making `App` generic over both would have
been a rewrite of clpsi's session under its tests. So `host/src/shell.rs`
is a port of `App` and `Views`, with the same sentences, checked by its own
tests (16) and by running the landing page's real view under it. What can
drift is that file; what cannot is everything drawn around a view.

## The one trust allowance

`packages/user/Supervisor/ui/src/host/shell.ts` says it in full. In short:

- THE RULE: a page reaches its own app's client plugin and no other, and
  the app is read from the page's origin, never from a message; a
  transaction is signed unasked for a page only if its actions are that
  app's own. It exists because the origin is the only thing about a page
  the browser vouches for: a page that could name the app it speaks for
  could read any app's data of the user's and have any app's actions
  signed.
- WHY `cli` IS ADMITTED: it is the network's own client, as the supervisor
  is: a system package installed at boot, at an account no app can take.
  It runs each app's own view in a wasm sandbox and carries what that view
  sends to that app's plugin only.
- WHAT IT IS: a channel opened by a page of the account `cli` with
  `view: <app>` is that app's view. From any other origin such a request
  is refused whole. The session is still `cli`'s own (who `cli` is entered
  as in this browser). Signed unasked for such a channel: the named app's
  own actions and the pinned fuel refill; never a standing permission,
  never evidence, never an account-control service's action (`accounts`,
  `auth-*`, `setcode`, `staged-tx`, `packages`, `transact`). The same mark
  is checked in three places a transaction passes: the host, the frame
  that signs, the key store's side.
- ALSO GIVEN TO THAT PAGE ONLY: the app's `/cli/cli.wasm` and its plugin's
  schema (fetched by the host as the user; both are what the app
  publishes), and the user's own files for a plugin that asks
  (`pick_files` and the calls that go with it).

Tests that another origin is still refused: `host/shell.test.ts` (23), and
the last step of the browser test (a page of `www` that names a view is
answered nothing).

## The user's own files

The interface is the one clpsi already has
(`rust/psibase_client_plugin/src/host.rs`: `pick_files`, `file_info`,
`read_file`, `save_file`, `write_file`, `finish_file`): a plugin asks, the
client shows a chooser of its own, the plugin gets numbers. No interface
was changed for the web. In the page:

- the terminal first shows its own question, in the client's colour, naming
  the app ("ipfs asks for files of yours"); Enter opens THE BROWSER'S file
  chooser inside that key press; Esc chooses nothing;
- a handle is the supervisor host's own number, good for the app it was
  given to while the page that holds the file is open; another number, and
  another app's, are refused in the same words;
- a chooser is shown only for a request the app's own view started;
- a file to keep (`save_file`) is saved by the browser as a download when
  it is whole.

## Choices made (for review)

1. **xterm.js + its WebGL addon**, MIT, bundled in the page (no CDN).
2. **`cli` is in all three default sets** (DevDefault, ProdDefault,
   PrivDefault), like Supervisor: it is "installed at boot".
3. **`cli` is a public app** (`setPublic`): a visitor sees the landing
   screen and signs in from it, as clpsi starts. Someone signed in to the
   network is entered quietly (`account.enterQuietly`).
4. **Account-control services cannot be driven from the terminal** (see
   above). clpsi itself has no such limit; this is the narrower choice.
5. **Signing in, out and switching account are the browser's own rounds**
   (the shared account module). clpsi's sign-in screen, key hand-off and
   vault are not in the page at all.
6. **`q` on the landing page and Ctrl-C leave for the network's home
   page** (there is no shell to return to). Ctrl-C with text selected
   copies it instead.
7. **The head block on the bar comes from the landing page's plugin**
   (`www`'s `head_changed`): a page has no event socket of its own.
8. **A plugin's schema is given to the page by the supervisor's host**, so
   that the page converts a view's packed messages with the same code the
   broker uses (`reflect.rs`, included by path) and the supervisor's
   message path stays JSON, as for every page.
9. vserver's plugin gained `prices()` (the service's existing queries;
   the service is unchanged) and its view shows prices and the last
   charges. The same view file runs in clpsi.
