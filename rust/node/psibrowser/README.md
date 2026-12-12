# psibrowser: a psibase network in a window of its own

Two modes of one program:

* `--mode full` (the default): a full node with a window. Everything
  below, except where it says light mode.
* `--mode light`: no node. The network is followed by its producers'
  signatures, every file of an app is checked against what the chain
  published before the window is given it, and what an app asks is
  answered by a provider, on its word. Design, what is and is not checked,
  and the open questions: [`LIGHT.md`](LIGHT.md). The checks are a crate of
  their own with no node and no window in it: `light/`.

> **RENAMED 2026-12-12: `--light` is now `--skip-transaction-proofs`.**
> The old flag never meant a light client: it is a full node that does not
> verify the proofs of the transactions in the blocks it receives. There
> is no alias; `--light` is an unknown option. Nothing outside this
> directory used it. `NodeConfig::light` is `skip_transaction_proofs`.

## Full mode

One executable. It syncs a psibase network into a database of its own
(`rust/node/psinode`, linked as a library, on a thread of its own) and shows the
network's apps from that database in the operating system's web view
(WKWebView on macOS, through `wry`). A page never loads from another
machine: what leaves this one is the peer link.

```
one process
  main thread   window + web view ── http://<app>.psibase.localhost:<port>/ ──┐
  node thread   psinode::run: peers, blocks, state, services, HTTP on loopback ◄┘
```

## What exists

| | |
|---|---|
| The node in the process | `src/node.rs`: `psinode::run` on its own thread, reached through the `NodeHandle` a `Subsystem` is given, stopped with SIGTERM as an operator stops `psinode` |
| The window | `src/shell.rs`: this program's own page while the head block is not recent, then the network's home page; the window's title has the page's title and the head block |
| Staying inside | The web view goes only to `http://<host>:<port>` and `http://<app>.<host>:<port>`. Any other link, and any new window on another site, opens in the user's own browser |
| One file | `PSIBROWSER_EMBED_PREFIX=<installation>` at build time embeds the node-local services (the `X*.psi` packages, their index, `config.in`: about 5 MB); they are written beside the database on first run |
| Passkeys | `src/passkeys.rs`, `src/webauthn.js`: WKWebView refuses WebAuthn to this program (`NotAllowedError`), so the program is the authenticator. A top-level page's `navigator.credentials.create` / `.get` come to it; it answers with an ES256 credential, real authenticator data and signature, the PRF secret (as hmac-secret derives it) and the large blob. Kept in the login keychain (service `psibrowser passkeys`, one item per relying party); every creation and use is confirmed with the system's authentication (Touch ID or the password). The origin is the web view's word for the asking frame, which must be the page in the window; the relying party is the page's host or a parent inside the network |
| HTTPS on loopback | `src/tls.rs`: WebKit keeps a `Secure` cookie only from a page loaded over HTTPS, and the supervisor keeps the client key and sessions in such cookies there. The window is served over TLS (the node's own `https://` listener, given `tls-cert` and `tls-key`) with a certificate made on first use for the network's local name, kept in the data directory. The window accepts exactly that certificate from exactly that server; the system's trust settings are not touched. Plain HTTP stays on `--port` for tools |
| WebCrypto master key | `src/webcrypto.rs`: given to WebKit by this program (a private interface of WebKit's navigation delegate), so the login keychain is not asked at every rebuilt binary's start. See "Before this is shipped" |
| Transactions | `src/forward.rs`: a node that is not a producer never forwards a transaction (C++ and Rust alike), so the node of a browser gives what it would drop to its peers' `/push_transaction` (`run::Embedding::forward_to_producers`). Plain-HTTP peers only |
| Page storage | In a web view data store derived from the data directory (macOS 14+): another `--data` starts clean |
| A dummy account creator | `dev/dummy-signup.sh <data-dir> <producer-url> <build-dir>`: over the node's socket, installs the sign-up service and opens sign-up on a running psibrowser's node with `x-signup`'s development provider and a sponsor account, on a dev chain |
| Menu bar | Node Settings… (⌘,) opens the node's own administration app (`x-admin`) from the node of this process. Since gofractally/psibase#2395 a node that listens on a port is administered with a passkey: the first time, the page asks for the one-time password this program made (`<data>/admin-enroll-password`) and enrols a passkey (this program's own: `passkeys.rs`); after that the passkey signs in. Tools use the node's socket (`<data>/socket`), which is the operator's way in with no sign-in. Edit (without it a macOS window has no Copy or Paste), View (Home, Back, Forward, Reload, Storage Monitor), and a Quit that stops the node first |
| The network's own name | `src/proxy.rs`, `--name <domain>`: WebKit counts every `*.localhost` name as a site of its own (gofractally/psibase#2376), so under local names the supervisor's frame in an app's page gets none of its cookies. With `--name` the window shows the network as `https://<app>.<domain>/`: its data store is given a proxy inside this program (a public setting, macOS 14+). A connection to the name or a subdomain of it is joined to this node and to nothing else: the name is never looked up, and what the network's pages are made of cannot come from another machine. Any other connection (an app calling a service of somebody else's: a Bitcoin API, a price feed) is passed on to where it was going, untouched, as from any browser. The pages are the ones any browser gets, unchanged |
| Who is signed in | `src/session.rs`: the window's title starts with the account the node gives for the session of the page in the window, then the page's host, then the head block; the page's own title is last, cut. The node is asked by this program (with the cookies the web view holds for that host, on the loopback port), on each page load and every few seconds: a page is not asked, and cannot write the part that is vouched for |
| Storage monitor | `src/monitor.rs`, View › Storage Monitor (⇧⌘M): a window drawn by this program, about 60 times a second, from the storage engine's passive health reader (`sal::HealthReader`, through the node's `SharedDatabase::health_reader`): one copy of the segments' meta a frame (16 bytes a segment), no lock a writer or the compactor takes, nothing asked of the node's thread, nothing serialized. What the store is made of by bytes, operations and bytes written a second, how far the oldest read lock is behind the recycle queue's end (a reader that stays, a long query or a pause, holds emptied segments back and shows as a plateau), and every segment as a square with how much of it is freed; what changed since the frame before is lit for a moment. The numbers are averaged over about a second and put up anew twice a second, each at a place that does not depend on its value (digits of one width). The system's font, 3 by 5 letters where there is none |
| Skipping transaction proofs | `--skip-transaction-proofs` (was `--light`): the proofs of the transactions in received blocks are not verified (`SystemContext::verify_transaction_proofs`, off). Blocks still need the producers' signatures and are still executed here. Full mode only |
| Light mode | `--mode light --chain <id> --peer http://<node>`: `src/light.rs` starts `light/` where the node would have been started: the same loopback ports, the same certificate, the same proxy for `--name`, the same passkeys. See "Light mode" below |
| What it says it is | The web view's user agent ends with one token of this program's: `psibrowser/<version> (<mode>)`, mode `full` or `light`, e.g. `… AppleWebKit/605.1.15 (KHTML, like Gecko) psibrowser/0.29.0 (light)` (`shell.rs`, `agent_token`). Pattern: `/ psibrowser\/(\d+\.\d+\.\d+) \((full|light)\)$/`. For display only (Home's "Ways to use" page): any browser can say the same, so nothing may be granted on it. macOS only (it is set on the WKWebView) |
| Headless | `--headless`: the node only, with progress on standard output |

## Where this is

On `bytemaster/head`, beside the node and not in it: `rust/node/psibrowser`
is a workspace of its own with its own `Cargo.lock` (excluded from the
node's: a window and a web view are no part of the node's supply chain,
and the node's `--workspace` builds do not build this).

It links the node with the feature `embedding`, which no crate of the node
workspace turns on. Behind that feature, and so not in `psinode` at all:
`psinode::run::run_embedded` with a `run::Embedding`, which can ask that
the node take the producers' word for the proofs of the transactions in
received blocks (`--skip-transaction-proofs`) and hand what it would forward to the
producers to this program. A node run that way is an *embedded follower*:

- refused, before anything is opened, if it has a producer's name or a key;
- with no endpoint that adds a key or boots a chain (404);
- refusing a producer's name later, signing nothing, and stopped if it is
  ever found in a producer's state;
- its database marked `TRANSACTION-PROOFS-NOT-VERIFIED` when it runs
  that way, and a node that may sign does not open a database with that mark.

Also in the node, for every node: the null account (the name of a node
that has none) is not a producer to the node itself whatever a producer
set says. The C++ node needs nothing for any of this.

## Build and run

`external/psio` must exist at the commit `cmake/PsibaseDependencies.cmake` pins (`psinode-difftest/NOTES.md`, "Once per checkout").

```sh
cd rust/node/psibrowser
PSIBROWSER_EMBED_PREFIX=<an installation or build tree with share/psibase/packages> \
  cargo build --release
target/release/psibrowser --name <the network's domain> --peer http://psibase.localhost:8080   # a window: https://<app>.<domain>/ from this node
target/release/psibrowser --peer ... --headless --data /tmp/x --port 8091
PSIBROWSER_TRACE=1 target/release/psibrowser --peer ...                  # what the web view loads and what each page does, on stderr
PSIBROWSER_UNATTENDED_PASSKEYS=1 ...                                     # for driving it by script: passkeys in memory, made and used without a question
# With PSIBROWSER_TRACE pages also keep their timers when the window is out of sight (a display that
# sleeps would stop a script that drives them); without it the web view pauses them as any browser does.
```

Without `PSIBROWSER_EMBED_PREFIX` the executable needs `--prefix <installation>`.

## Light mode

```sh
cd rust/node/psibrowser
cargo build --release                      # no PSIBROWSER_EMBED_PREFIX needed for light mode: there is no node to install services for
# The first run names the network: its chain id, from a source you trust. (Run without --chain and the
# program prints the id the provider claims, to compare; it does not take it.)
target/release/psibrowser --mode light --chain <64 hex digits> --name <the network's domain> --peer http://<a node>
target/release/psibrowser --mode light --headless --data /tmp/l --host psibase.localhost --port 8092 --peer http://127.0.0.1:8080 --chain <id>
target/release/psibrowser --mode light ... --show-unverified   # also shows apps the chain gives nothing to check (title: UNVERIFIED)
cargo test -p psibrowser-light             # every check, each with what it must refuse (light/tests/light.rs)
```

What it needs of the network: producers with keys (`verify-k1` or
`verify-r1`), the `Merkle` and `Ipfs` packages, and a provider that
serves their query services over plain HTTP. On a BFT chain a block is
final by more than two thirds of the producers' commits. On a
crash-tolerant chain it is final by ONE producer's signature (the chain's
own rule; `LIGHT.md`, "A crash-tolerant chain"), and the status line and
the title say so. On a chain whose producers have no keys it does not
start: nothing is signed, so there is nothing to verify by.

How a request is answered (`light/src/serve.rs`):

| Request | Answer | Marked |
|---|---|---|
| `GET`/`HEAD` of a path that names a file (or a folder's `index.html`) in the app's proven `site` folder | from that folder, every block hashed to its content id, headers made here by the node's own site rule | `Psibase-Light: verified` |
| `GET` of a path the folder has nothing at | the provider (the app's server) is asked. Data is passed back. If it offers a page or code, or a 404, the folder's own answer for such a path is sent instead (its `index.html` where it has `_spa`, else its not-found). Code where the folder has only its not-found means the node serves that app from somewhere besides its folder (the old store answers before the files): it is unverified code like any other, shown on the provider's word and named in the title when unverified pages are shown, else not shown and named | `unverified`, or `verified` for the folder's answer |
| anything else (`POST`, queries, `/common/…`, an app with no proven folder) | the provider's answer, as it came, never a page, script, stylesheet or wasm (those are refused unless unverified pages are shown: `--show-unverified`, or the button of the refusal page). A redirect is passed on as a redirect only, with no body | `Psibase-Light: unverified` |
| a refusal of code the chain gives nothing to check against | this program's page: whose pages they are, the option, the apps checked so far and, when it is the window's own page (`Sec-Fetch-Dest: document`), a button that shows unverified pages on the provider's word until the program is quit. The button posts a token of this run that no page of the network can read (a refusal a page fetched or framed has none), so the press is the person's | `Psibase-Light: refused` |
| `POST /push_transaction` | passed to the first provider that answers, and a copy to every other | `unverified` |
| `GET /.well-known/psibrowser-light/go` on any host of the network (View → Open App…, ⌘L; the form is on every refusal page too) | this program's page to open an app by its name (the window has no address bar), with the apps checked so far in this run; `?app=<name>` sends the window to that app's address | `Psibase-Light: own` |
| anything that fails a check | a page of this program's that says what failed; 502 | `Psibase-Light: refused` |

The window's title says `light: files verified` (on a crash-tolerant
chain `light: files verified, on one producer's signature`) or `light:
UNVERIFIED, on the provider's word` for the page's host, then whose pages
or code were let through on the provider's word in this run, and whose
were not shown (`NOT SHOWN, nothing to check against: …`). It does not say
who is signed in: in light mode only a provider could be asked, and the
title holds what this program vouches for.

**The network's address is this program's.** The window starts at the
Home app (`https://home.<network>/`). What a page asks is passed to the
provider for the network AS THE WINDOW HAS IT: the `Host` the window sent
(name and port) and `X-Forwarded-Proto` with the window's scheme. A node
builds every address it gives out from those (the redirect of the
network's own address, the hosts in a policy, a sign-up or sign-in link, a
sibling app's URL), so replies name this program's address and never the
provider's own, and nothing in a reply is rewritten: not a header, not a
body. A verified file is sent byte for byte, so an address written into
one could not be made this program's; `dev/light-walk.py --embeds-not
<text>` checks that none holds one. It follows that the provider and the
window have ONE name for the network: a provider named otherwise than
`--name`/`--host` is refused at start (a node answers only to its own
names); named by a number, it is taken to answer to `--name` (or `--host`).
This program's own questions (proofs, blocks) go under the provider's name.

**What points outside the network** is never opened on a page's say-so (a
redirect, a script, a frame and a link all arrive the same way). The
person is asked by this program, one address at a time; with nobody at
the program (`PSIBROWSER_UNATTENDED_PASSKEYS=1`) nothing is opened.

**Signing in needs a name that is not a `*.localhost` one**, as in full
mode ("The network's own name" above): under a local name a sign-up in the
window stops at the vault ("started in another browser"). With a node that
also answers to such a name (`psinode --host <name>` beside its local
one): `NAME=<name> dev/light-peer.sh http://psibase.localhost:<port>`.

### What was checked (2026-12-12, arm64 macOS)

The address, the start and sign-up (after the faults of the first use):

* a keyed demo chain (one crash-tolerant producer; Home, Vault and the
  supervisor still in `sites`), read only, headless and in the window:
  the window starts at Home's address and shows this program's refusal
  page; its button, or `--show-unverified`, shows Home; the network's own
  address leads to `www.<network>` at this program's port; no request of
  a Chromium walk went to the provider's port; 13 apps walked file by
  file, each file verified, bytes equal to the node's, none holding the
  provider's port; one byte of Forum's page changed by
  `dev/tamper-proxy.py`: that file refused, the other 5 verified.
* a scratch chain of the same packages whose node also answers to
  `psilight.example`, in the window with the unattended authenticator
  (`NAME=psilight.example dev/light-peer.sh http://psilight.localhost:8391`):
  a new account signs up INSIDE light mode (refusal page, button, Sign in,
  Create an account, the sign-up service, the vault's passkey page) and
  ends at `https://home.psilight.example/` signed in; the network menu's
  first row reads "Light app: pages checked on this device". The same in
  Chromium against the headless listener under the local name. Under the
  local name in the window the sign-up stops at the vault, as said above.

Against a scratch chain (`psinode-rs` of `bytemaster/head`, one BFT
producer with a secp256k1 block key, the dev packages, `Merkle`, `Forum`):

* `cargo test -p psibrowser-light`: 35 tests. The proofs in
  `light/tests/data` are that chain's; a changed byte of a signature, a
  proof, a claim, an event, a folder's listing, a chunk, a copy on disk,
  and an older version of a site are each refused;
* headless, `dev/light-walk.py <light port> <provider port> <network>
  <app>`: every file of Forum's published folder (6 files) and of Tokens'
  (13) came back `verified` with the bytes the node itself serves; a query
  came back `unverified`;
* `dev/tamper-proxy.py` between the two, changing one byte of Forum's main
  script: that script refused (502, the reason on the page), the other 5
  files verified, nothing of the changed script kept;
* (on the head as it is, before the packaging commits below) Home,
  Supervisor, Vault and the shared library (`/common/…`) are NOT
  verified: they are in the old `sites` store, which emits
  nothing to prove them by (`LIGHT.md`, M1). Without `--show-unverified`
  Home's page is refused with a page that says so; an app's page that
  needs the supervisor does not get far.

With Vault and Home packaged for Files (this branch's two packaging
commits; the packages repacked from the head's by the same rule, no CMake
build), on a scratch chain with one keyed producer, 2026-12-12, WITHOUT
`--show-unverified`:

* every file of vault (27), home (15), forum (6), tokens (13), favor (8),
  invite (9) and exchange (11) came back `verified`, each page with the
  policy the node itself sends (vault's five per-page policies included);
  a provider changing one byte of vault's `/frame.html`: that page
  refused, the other 26 verified;
* in a headless Chromium through light mode: **Vault's page runs, from
  verified code only.** Home's and Forum's own files are verified, and
  neither page runs: each asks for code under `/common/` (Home:
  `preferences.js`, `account.js`; Forum and Tokens: `preferences.js`,
  `common-lib.js`), which is CommonApi's in the old store and is refused,
  as is every file of `supervisor`. So no app that signs in runs fully
  verified yet; what is missing is those two packages, nothing else;
* with `--show-unverified` Home, Forum and Tokens load and reach the
  supervisor; what was let through as code was exactly `/common/*.js` and
  supervisor's files (`/host.html`, `/signed-in.html`, its `/assets/*`),
  and the title names them: "UNVERIFIED, on the provider's word:
  common-api, supervisor". (The title was checked by its unit test; no
  window was opened in that run.)

On a crash-tolerant chain (2026-12-12; `dev/light-demo.sh start <platform>
<work>` boots one and starts light mode, `dev/light-peer.sh <http://node>`
opens a window on a network that is running):

* one producer with a block key: Forum's 6 files verified, each new
  irreversible block proven by one signature, the tamper proxy's changed
  script refused, the node restarted (term 1 to 2) and followed;
* three keyed producers: the change of producers followed, a block final
  by a header two blocks on, the leader's node stopped and the next
  leader's blocks (term 2) taken from another node; `cargo test -p
  psibrowser-light --test leader -- --ignored` with
  `PSIBROWSER_LIGHT_LIVE=http://<network>:<port>` against two of the nodes;
* NOT followed: a change of producers that ended in a block of a producer
  of the new set only. The node writes no record of such a change
  (`LIGHT.md`, open question 2);
* the window, traced: the user agent ends `psibrowser/0.29.0 (light)`.

NOT checked: the window in light mode with a person at it (the code path
is `shell.rs`'s, built; see the report in `LIGHT.md`), a network with more
than one producer, `verify-r1` producers on a chain (the signature check
has its own tests), a websocket through the pass-through, Linux.

## What was checked in full mode (2026-12-04, arm64 macOS)

Against a dev chain (`psibase boot` with the dev packages) produced by a
`psinode-rs` of this commit on `127.0.0.1:8090`:

* headless: synced from genesis to the head, served `www`, `supervisor`
  from its own state on IPv4 and IPv6 loopback, ended with status 0 on SIGINT;
* the window: loaded `http://www.psibase.localhost:<port>/` from the node of
  the same process; the trace's probe read the home page's title and text;
  ended with status 0 on SIGTERM;
* `--light` (now `--skip-transaction-proofs`): same head block id as the producer;
  `psinode-native`'s `a_node_that_trusts_the_producers_does_not_verify_transaction_proofs`.

What the probe says WKWebView gives a page at `http://www.psibase.localhost:<port>`:
a secure context, `localStorage`, IndexedDB, `crypto.subtle`, cookies,
`SharedWorker`, service workers, Web Locks, `BroadcastChannel`, and
`PublicKeyCredential` is defined. Whether a passkey ceremony completes
there was not tried.

Passkeys (against a second chain booted from the packages of `bytemaster/head`
as built 2026-12-03, since the frozen reference build answers a preflight
with 500: it has 28f310fd9 without 05e1be6ef):

* the sign-in page, driven by script with `PSIBROWSER_UNATTENDED_PASSKEYS=1`
  (passkeys in memory, no question): `credentials.create` is answered, the
  page derives its keys, opens its guest session and goes on to its account
  step. There it says "Accounts aren't open yet": `x-signup/status` is
  `open: false` on this node AND on the producer (nobody set up a sponsor);
* `cargo test -- --ignored the_keychain`: a passkey made, used and removed
  in the login keychain;
* NOT checked: the system's authentication dialog (it needs a person), a
  sign-up through to an account, signing in again after a restart.

Sign-up through to an account (2026-12-04, same chain, a new data
directory, `PSIBROWSER_UNATTENDED_PASSKEYS=1`, `dev/dummy-signup.sh`): the
sign-in page driven by script makes its passkey, creates the account with
the development provider (the transaction is forwarded and applied), and
ends at "You're in"; the window returns to the home page. The trace shows
the web view asking this program for its WebCrypto master key and taking
this node's certificate. Still NOT checked: the system's authentication
dialog and the keychain store with a person at it, signing in again after a
restart, any app as a signed-in user.

The administration app (2026-12-04): loaded in the window by script, its
dashboard renders and its own requests are answered (11 of 11) with no
sign-in. The menu items themselves were not clicked by anything.

**Under a local name the supervisor does not start inside an app's page**
("Failed to set HOSTDB-KEY cookie": the cookie is `SameSite=Strict` and
WebKit counts `supervisor.<x>.localhost` inside `<app>.<x>.localhost` as
another site; #2376 says the same of Safari). With `--name psinet.example`
(2026-12-04, a new data directory): the window loaded
`https://www.psinet.example/`, `x-admin` under it had no such error and 78
of its requests answered, and the scripted sign-up went from a new name to
"You're in". The home page it returned to then said "Not signed in", with
no error in the page: NOT explained. It may be what #2376 records of
Safari (a frame under one app's page does not see what the supervisor's
own page stored; the packages tested were built 2026-12-03 04:22), or
something of this program's; there is no Safari run on this chain to
compare with.

The title (2026-12-04): on the profile signed up above the trace shows
`alice52082 · www.psinet.example · block N — Home`, and
`not signed in · x-admin.psinet.example · …` after going to the
administration app. It is the NODE's session that is shown. A page of
head's packages may show "Not signed in" in its own interface at the same
moment (#2376: the supervisor's frame under an app's page does not see
what was stored when the user signed in); the title is then the truer of
the two about whose session the page's requests carry, and says nothing
about which keys the supervisor would sign with.

Node-local services with a page: of the 18 `x-*` names on a node of the
default set, only `x-admin` answers `/` (all were asked). `XProxy` has a
page and is not in the default set. Nothing links to any of them but the
menu's Node Settings.

The storage monitor (2026-12-04): opened by script on a node syncing the
test chain and a frame of it saved and looked at (`PSIBROWSER_MENU=storage`,
`PSIBROWSER_MONITOR_DUMP=<file>`, trace only): 9 segments with their freed
parts, about 490,000 operations and 145 MiB written a second while syncing,
the compactor running. Not measured: what a frame costs on a store of
thousands of segments.

For a page (and so for any browser) the same figures would go out packed
(pssz), not as JSON: not built; `x-admin` says "Storage pressure
information is unavailable for this database engine" today.

**With the packages of `bytemaster/head` as built 2026-12-04 17:33**
(`~/psibase-ea-build/head`; a C++ `psinode` of that build as the producer,
`dev/dummy-signup.sh` for a sponsor), by script in the window on a new data
directory: head's sign-up (the sign-in page's "Create an account", the
sign-up service's own page with the development sign-in and the username,
the vault's page where the passkey is made) ends on the home page SIGNED
IN: "Home · A · Live block N · YOUR APPS Tokens … PSI 100.0000", and the
title says `alice80066 · www.psinet.example`. So what the README says
above of the packages of 2026-12-03 ("Not signed in" after sign-up) is not
so with head's. Not tried there: any app beyond the home page; the admin
page's enrolment.

Two things head's packages needed of this program (both in): the node does
not start without a one-time password to enrol an admin passkey with, and
it sends a plain HTTP request for the network's name on to HTTPS, so who
is signed in is asked over the node's socket.

Known wrong: "the head is recent" is judged by the head block's time alone,
so on a chain a minute old the window opened the home page while the boot
transactions were still being applied (and got a 404).

Not checked: any app beyond the home page and sign-in, Linux, Windows.

## Before this is shipped

Things that are right for a program rebuilt every hour and wrong for one
that is handed to users:

1. **The WebCrypto master key is a file in the clear** (`webcrypto.rs`,
   `<data>/webcrypto-master-key`). A signed program is known to the
   keychain by its signature: then either WebKit's own keychain item works
   without a question and the hook goes, or the key the hook hands out comes
   from the keychain or the Secure Enclave. Not the file.
2. **The hook is a private interface of WebKit** (`_webCryptoMasterKeyForWebView:`).
   If it stays, it needs a check at start that WebKit still asks.
8. **Transactions are forwarded over plain HTTP only** (`forward.rs`): a
   peer named with `https://` gets none.
3. **`PSIBROWSER_UNATTENDED_PASSKEYS`** makes and uses passkeys without a
   question. It must not exist in a shipped build.
4. **`PSIBROWSER_TRACE` / `PSIBROWSER_EVAL`** put hooks in every page and run
   a script from the environment in them. Not in a shipped build.
5. **Passkeys are exportable** (a keychain item anybody who can read it can
   copy). Decide whether that is the product or the Secure Enclave is.
6. **The TLS key of the loopback listener is a file** (`<data>/tls/key.der`,
   user-only). It protects nothing from the user's own programs, which can
   reach the plain port anyway; with a scheme of its own (below) both go.
7. **The one-time admin password is a file** (`<data>/admin-enroll-password`), good until a passkey is enrolled. The node's socket in the data directory is the operator's way in with no sign-in: anything that runs as the user can use it.

## Not built yet (in the order intended)

0. **Who sponsors a new account.** `x-signup` is node-local: the node a
   page talks to creates and pays for the account, and that is the user's
   own node here. `dev/dummy-signup.sh` makes it a sponsor on a dev chain;
   on a real network sign-up has to reach a node that sponsors. Not decided
   how. (Transactions do reach the chain: see "Transactions" above; whether
   that is HTTP to a peer or the peer link is the owner's to decide.)
1. **Start from a snapshot.** A new node syncs from genesis today. The node
   can receive a snapshot from a peer (`psinode/src/snapshot.rs`), but a
   peer only sends one to a node below the start of its own block log.
2. **Snapshot + recent blocks only.** Keep the snapshot the node started
   from and the blocks since; when the producers certify a newer one, pin
   that and drop the older snapshot and the blocks between. Drop history
   events the user of this machine cannot read. All of it configurable.
3. **Warn when what protects the user changes on chain.** Record the hashes
   of `supervisor.wasm`, `vault.wasm`, the host service's pages and the
   auth services; on a change, say so before anything is signed.
4. **The chain's `supervisor.wasm` and `vault.wasm`, driven natively.** The
   page talks to this process instead of to a hidden frame; the modules are
   the chain's bytes, compiled once per hash. Apps without a client plugin
   keep the supervisor in the page.
5. **Keys in hardware**, below `vault.wasm`: the Secure Enclave, a YubiKey.
6. **A scheme of its own instead of a loopback port** (`psi://<app>.<network>/`),
   answered by `psinode-http`'s `handle_request` in the process. Until then
   any program on this machine can reach the port.
7. **One web view store per network.** Every network is served under the
   same local name today, so two networks would share page storage.
