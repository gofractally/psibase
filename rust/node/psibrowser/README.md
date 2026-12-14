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
| A dummy account creator | `dev/dummy-signup.sh <data-dir> <producer-url> <build-dir>`: over the node's socket, installs the sign-up service and opens sign-up on a running psibrowser's node with `x-signup`'s development provider and a sponsor account, on a dev chain |
| Menu bar | Node Settings… (⌘,) opens the node's own administration app (`x-admin`) from the node of this process. Since gofractally/psibase#2395 a node that listens on a port is administered with a passkey: the first time, the page asks for the one-time password this program made (`<data>/admin-enroll-password`) and enrols a passkey (this program's own: `passkeys.rs`); after that the passkey signs in. Tools use the node's socket (`<data>/socket`), which is the operator's way in with no sign-in. Edit (without it a macOS window has no Copy or Paste), View (Home, Back, Forward, Reload, Storage Monitor), and a Quit that stops the node first |
| The network's own name | `src/proxy.rs`, `--name <domain>`: WebKit counts every `*.localhost` name as a site of its own (gofractally/psibase#2376), so under local names the supervisor's frame in an app's page gets none of its cookies. With `--name` the window shows the network as `https://<app>.<domain>/`: its data store is given a proxy inside this program (a public setting, macOS 14+). A connection to the name or a subdomain of it is joined to this node and to nothing else: the name is never looked up, and what the network's pages are made of cannot come from another machine. Any other connection (an app calling a service of somebody else's: a Bitcoin API, a price feed) is passed on to where it was going, untouched, as from any browser. The pages are the ones any browser gets, unchanged |
| Who is signed in | `src/session.rs`: the window's title starts with the account the node gives for the session of the page in the window, then the page's host, then the head block; the page's own title is last, cut. The node is asked by this program (with the cookies the web view holds for that host, on the loopback port), on each page load and every few seconds: a page is not asked, and cannot write the part that is vouched for |
| Storage monitor | `src/monitor.rs`, View › Storage Monitor (⇧⌘M): a window drawn by this program, about 60 times a second, from the storage engine's passive health reader (`sal::HealthReader`, through the node's `SharedDatabase::health_reader`): one copy of the segments' meta a frame (16 bytes a segment), no lock a writer or the compactor takes, nothing asked of the node's thread, nothing serialized. What the store is made of by bytes, operations and bytes synced a second, how far the oldest read lock is behind the recycle queue's end (a reader that stays, a long query or a pause, holds emptied segments back and shows as a plateau), and every segment as a square with how much of it is freed, with a bright frame if it is pinned (where the store puts what is new and what the read cache found hot while it has a pinned cache; locked in RAM only in a store that is told to lock them, which the node's is not); what changed since the frame before is lit for a moment. From the engine's per-session counters (`sal::session_io`, gofractally/psitri#63), as rates: the bytes users read (`not counted` where the engine was built without that count) and wrote, the bytes the sessions allocated in the segments (the advance of the allocation positions; `Synced` is the other measure, the bytes that syncs closed), the write amplification (allocated less the syncs' padding, for a byte users wrote) with the background sessions' and the padding's parts, and the read cache's work: the hot share (the part of the reads of objects that found theirs in a pinned segment, as estimated from the reads the cache samples, which are of objects of at most 4 KiB, those it may move; the samples a second are beside it so that thin evidence is seen), the pinned part of the live bytes (live is size less freed; the unwritten tail of a segment being written counts as live), their quotient the lift (a rough figure: the reads count one an object whatever its size, the bytes are all the live ones), the bytes promoted, and how long the promotions into pinned segments take to write as much as is pinned (not how often the pinned set is rewritten: with a pinned cache all that is allocated goes into pinned segments), and beside it how long all that is allocated takes to fill as many segments as are pinned, which is the pinned set's turnover. Two strips have the segments in the file's order by reads a second and by bytes freed a second, pinned ones marked. Hot share, lift and the reads are estimates from the reads the cache samples: with the read cache off (as the node has it today) they are empty. A rate is of the last second, and a ratio of two rates (the write amplification, the parts of what is allocated, the hot share, the lift, the time for promotions to refill the pinned set) of the last ten, by the clock and not by frames: where nothing moved in that time the figure is `-`, and a ratio too large for its place is `>9999`. Every number is put up anew twice a second, at a place that does not depend on its value (digits of one width). The system's font, 3 by 5 letters where there is none |
| Segment recordings | `src/trace.rs`, `--record-segments <file>`: four times a second, what changed in the segments' meta (freed bytes, state, the engine's age of the segment), the reads of the segments that were read, and the store's counters (since version 2 of the format the engine's I/O counters and the sessions by kind too; this is version 3, and versions 1 and 2 are still read), in a binary file of fixed-size parts (a key frame a minute); a frame that cannot be one (more segments than a store can have, an entry for a segment it does not have, entries out of the segments' order) is refused. Beside it, `<file>.sessions`: text, a line for a session number at a frame when its row changed (what the number is in use for, and what it read, wrote and allocated since the store was opened) and a line when the store's count of syncs moved, since the frame has only the sessions' sums and the question is often which session wrote. `segment-sim <file> [policy ...]` (`src/bin/segment-sim.rs`) says what went through the store while it was recorded (the monitor's figures of what was read, written, allocated and promoted, and what the sessions' syncs closed; over the whole recording or a window of it, `--from-ms`, `--to-ms`) and replays compaction policies over it: bytes copied (and the part of them that was in the store before the recording began), write amplification, the compactor's share of all that is written, dead space held, and bloat (what is held over what is live). The rate rule's rate is of what a segment freed since it was sealed (`rate`; `rate-from-zero` is the rule as this program first had it, kept to show why), and every policy sits under the engine's gate, replayed as the engine makes it: a pass scans the segments in the order of their places, keeps the 8 youngest that the rule names by the engine's own age of a segment, and moves them only if the dead bytes of every segment its scan put on that list come to a whole segment (`--no-gate` lifts it). A window chooses what is counted; the replay always begins at the recording's first frame, so that the window opens on the segments as the simulated rule left them. Every recorded segment is judged by the engine's pass for segments that are not pinned, also one the recording has as pinned (the report says how many were). `segment-load <dir> <file>` (`src/bin/segment-load.rs`) writes a bare store of the engine, no node, at a pace of one's choosing with hot and cold keys (all the time, or in bursts with stillness between, `--cycle`), and records it with the same recorder: a node at one block a second fills too few segments in an hour to judge a rule by. Its store is opened as a node's is (nothing pinned, the read cache off). It takes nothing that is there: it makes the store's directory itself, which must not exist (its parent must: the engine would make every directory missing on the way, and a name with `..` in it could then lead to one that was there), and the directory the recording goes to must be there before that, so the recording is not inside the store; it removes the store it made at the end also when it failed (what it had recorded by then is left, and it says where), and fails if a writer or the recording did. Two options put an experiment's settings on the store while this program runs (the node's next open sets its own again): `--engine-compact-mb <n>`, the freed space (0 to 32 MiB) at which the compactor takes a segment (32, the segment size, leaves it the wholly freed ones only: what a recording that is to judge policies needs), and `--engine-read-cache-mb <n>`, the engine's read cache on with a pinned cache of that size (a multiple of 32 MiB, whole segments; the node runs with it off), so that the hot share, the lift and the reads by segment have data. Whoever started the node hears that it runs once they are on the store, so a recording begins under them (a pass the compactor had begun still ends under the thresholds it began with); if the store does not take one, the program says so, stops the node and fails. With the read cache on, what the cache moves is freed where it was and written where it goes, which the simulator reads as a death and a write: compare policies on a recording made with the cache off first |
| Light mode | `--light`: the proofs of the transactions in received blocks are not verified (`SystemContext::verify_transaction_proofs`, off). Blocks still need the producers' signatures and are still executed here |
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
received blocks (light mode) and hand what it would forward to the
producers to this program. A node run that way is an *embedded follower*:

- refused, before anything is opened, if it has a producer's name or a key;
- with no endpoint that adds a key or boots a chain (404);
- refusing a producer's name later, signing nothing, and stopped if it is
  ever found in a producer's state;
- its database marked `TRANSACTION-PROOFS-NOT-VERIFIED` when it runs
  light, and a node that may sign does not open a database with that mark.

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

A recording and its replay (2026-12-04): a headless node syncing 75,791
blocks in about 150 s wrote a 66 KB recording (672 frames); `segment-sim`
read and replayed it under seven policies in 0.3 s. The numbers of that run
decide nothing: 226 of its 235 segment lives were ended by the compactor
that was running (threshold 16 MiB), so what the data would have done had
it been left is not in it, and the report says so. Recordings that can
judge a policy need the compactor to take only wholly freed segments:
`--engine-compact-mb 32` (2026-12-13). The store wrote 7.4 GiB
in that sync for a store of 288 MiB.

Pinned segments: the node opens its store with the read cache off and no
pinned cache (`psinode-storage`), so on this node no segment is framed and
nothing is sampled: the hot share, the lift and the strip of reads are
empty (2026-12-13). They are drawn from what a store that pins and samples
says; none of the new figures has been looked at on a window yet, only in
the tests' pictures. Not done in the monitor: `Monitor::step` (what reads a
store into the view) has no test; a window too narrow for its rows of
figures clips the rightmost ones (the read cache's row is the longest since
"Pinned turns over in" was added, and is the first to be clipped); the first
half second says `0 B/s` where there is no step to make a rate of yet. Not
done in the simulator: the engine's pass over the pinned segments and its
pass for a store that cannot grow are not replayed; the place in the file
of a segment the simulated compactor makes is not known, and the scan comes
to it last; the age of such a segment is the mean of its sources' ages,
which is near the engine's and not the same (the engine's is of the
survivors' own times; and a segment its compactor wrote and then moves
again is younger there: most of it has the time of the first move), and
the engine copies pass by
pass where the simulator packs a frame's survivors in the scan's order.
Under the gate these decide which of the named segments a pass takes and
whether its sum comes to a segment; with the gate lifted they decide
nothing. Tests that are not there: that
the age of a made segment is weighted by the bytes each source gave (the
sources of the one test have one age), and a `--to-ms` that cuts a
recording's counters.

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
