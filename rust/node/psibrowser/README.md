# psibrowser: a full node with a window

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
| A dummy account creator | `dev/dummy-signup.sh`: opens sign-up on a running psibrowser's node with `x-signup`'s development provider and a sponsor account, on a dev chain |
| Menu bar | Node Settings… (⌘,) opens the node's own administration app (`x-admin`) from the node of this process, with no sign-in: the node takes a loopback connection as its operator's. Edit (without it a macOS window has no Copy or Paste), View (Home, Back, Forward, Reload), and a Quit that stops the node first |
| The network's own name | `src/proxy.rs`, `--name <domain>`: WebKit counts every `*.localhost` name as a site of its own (gofractally/psibase#2376), so under local names the supervisor's frame in an app's page gets none of its cookies. With `--name` the window shows the network as `https://<app>.<domain>/`: its data store is given a proxy inside this program (a public setting, macOS 14+) that joins the name and its subdomains to this node and refuses every other connection. The name is never looked up; the window can reach the node and nothing else. The pages are the ones any browser gets, unchanged |
| Who is signed in | `src/session.rs`: the window's title starts with the account the node gives for the session of the page in the window, then the page's host, then the head block; the page's own title is last, cut. The node is asked by this program (with the cookies the web view holds for that host, on the loopback port), on each page load and every few seconds: a page is not asked, and cannot write the part that is vouched for |
| Storage monitor | `src/monitor.rs`, View › Storage Monitor (⇧⌘M): a window drawn by this program, about 60 times a second, from the storage engine's passive health reader (`sal::HealthReader`, through the node's `SharedDatabase::health_reader`): one copy of the segments' meta a frame (16 bytes a segment), no lock a writer or the compactor takes, nothing asked of the node's thread, nothing serialized. What the store is made of by bytes, operations and bytes written a second, how far the oldest read lock is behind the recycle queue's end (a reader that stays, a long query or a pause, holds emptied segments back and shows as a plateau), and every segment as a square with how much of it is freed; what changed since the frame before is lit for a moment. The numbers are averaged over about a second and put up anew twice a second, each at a place that does not depend on its value (digits of one width). The system's font, 3 by 5 letters where there is none |
| Light mode | `--light`: the proofs of the transactions in received blocks are not verified (`SystemContext::verify_transaction_proofs`, off). Blocks still need the producers' signatures and are still executed here |
| Headless | `--headless`: the node only, with progress on standard output |

## Where this is

On `bytemaster/head` (since 2026-12-04; it began on the `rust-node` branch,
which the node has since left: that line is kept as
`claude/full-node-browser-on-rust-node`). Of the node it changes two
things, both off unless a program that links the node turns them on:
`SystemContext::verify_transaction_proofs` (light mode) and a hook where a
node that is not a producer drops what its services send to the producers.
Neither is in the node's settings: `psinode::run::Embedding`, given to
`run_embedded`, is the only way to either, `psinode`'s own `run` has
neither, and a node with a producer's name or a signing key is refused
both (`psinode/tests/settings.rs`). The C++ node needs nothing for this:
it is not linked into anything.

## Build and run

`external/psio` must exist at the commit `cmake/PsibaseDependencies.cmake` pins (`psinode-difftest/NOTES.md`, "Once per checkout").

```sh
cd rust/node
PSIBROWSER_EMBED_PREFIX=<an installation or build tree with share/psibase/packages> \
  cargo build --release -p psibrowser
target/release/psibrowser --name <the network's domain> --peer http://psibase.localhost:8080   # a window: https://<app>.<domain>/ from this node
target/release/psibrowser --peer ... --headless --data /tmp/x --port 8091
PSIBROWSER_TRACE=1 target/release/psibrowser --peer ...                  # what the web view loads and what each page does, on stderr
PSIBROWSER_UNATTENDED_PASSKEYS=1 ...                                     # for driving it by script: passkeys in memory, made and used without a question
# With PSIBROWSER_TRACE pages also keep their timers when the window is out of sight (a display that
# sleeps would stop a script that drives them); without it the web view pauses them as any browser does.
```

Without `PSIBROWSER_EMBED_PREFIX` the executable needs `--prefix <installation>`.

## What was checked (2026-12-04, arm64 macOS)

Against a dev chain (`psibase boot` with the dev packages) produced by a
`psinode-rs` of this commit on `127.0.0.1:8090`:

* headless: synced from genesis to the head, served `www`, `supervisor`
  from its own state on IPv4 and IPv6 loopback, ended with status 0 on SIGINT;
* the window: loaded `http://www.psibase.localhost:<port>/` from the node of
  the same process; the trace's probe read the home page's title and text;
  ended with status 0 on SIGTERM;
* `--light`: same head block id as the producer;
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
3. **`PSIBROWSER_UNATTENDED_PASSKEYS`** makes and uses passkeys without a
   question. It must not exist in a shipped build.
4. **`PSIBROWSER_TRACE` / `PSIBROWSER_EVAL`** put hooks in every page and run
   a script from the environment in them. Not in a shipped build.
5. **Passkeys are exportable** (a keychain item anybody who can read it can
   copy). Decide whether that is the product or the Secure Enclave is.
6. **The TLS key of the loopback listener is a file** (`<data>/tls/key.der`,
   user-only). It protects nothing from the user's own programs, which can
   reach the plain port anyway; with a scheme of its own (below) both go.
7. **The loopback ports answer every local program**, the node's admin
   endpoints included (`dummy-signup.sh` uses exactly that).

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
