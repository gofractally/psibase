# psicl

The interactive terminal client for psibase: the second host of an app's
client side (the first is a browser). It loads an app's **client plugin**
(`/client/client-plugin.wasm`) and its **terminal view** (`/cli/cli.wasm`), both
plain wasm modules, and is the broker between them: it carries every
message, enforces who may talk to whom, owns the one event socket, the
network, the user's keys and the terminal.

```sh
psicl -a https://psibase.example key import alice.pem --name alice   # into the vault, under a passphrase
psicl -a https://psibase.example login alice                         # the node gives a token; remembered
psicl                                                                # psicl's own home screen: sign in, your apps that have a terminal view; Enter opens one, F1 comes back (the landing page's app, home, has no terminal view in this tree)
psicl apps                                                           # which apps have a client plugin, a terminal view
psicl tokens                                                        # the wallet, full screen
psicl describe tokens                                               # methods, events, tables (from the module's schema)
psicl call tokens balances '{"page":{"first":10}}'                  # JSON in, JSON out
psicl call tokens send '{"token":1,"to":"bob","amount":"5","memo":"","require_ack":false}' --yes
psicl ipfs upload notes.txt shots/ --to @me/docs                     # an app's own command; the files named are chosen by you
psicl session tokens --yes          # lines on stdin: `call <method> [json]`, `wait <event> [s]`, `events`
psicl open tokens --headless --size 100x30 --keys 'until:psi 3 dump'
psicl key generate|import|export [--pem|--wif]|public|list ;  psicl whoami ;  psicl logout
psicl background ;  psicl background on|off exchange1               # "Background transactions": the apps that asked, and your switch for each
psicl -a https://psibase.example checkers                            # the code each of the network's key checkers holds now
psicl -a https://psibase.example checkers verify-r1                  # the hash of one checker account's code alone, 64 hex digits
```

The first network a home is used with is remembered (`psicl -a https://<node>` once, then `psicl`
alone); a node whose certificate the system's trust store accepts needs no `--ca`.

No request to the node follows a redirect. A node address that only redirects, or an app's name
whose host only redirects to another app's (the network's own name does), is refused with
`<host> redirected: a redirect is not followed`. Where it leads is not shown: that is text the
answering server chose.

`psicl checkers` touches nothing under the home: it names its node with `-a` every time (the
remembered network is not looked for), needs no sign-in and no vault, and sends no token. It prints the node's list of key checkers (`GET /common/checkers`),
a line `<account> <64 hex digits>` for each entry: the hash of the code the account holds, its 32
bytes in their order; with an account, that account's hash alone, and a failed run (exit 1, one
line on the error stream) where the list holds no entry for it. The list is read as a signing
reads it: one that is no whole number of entries, lists an account twice, or gives a hash of 32
zero bytes is refused whole, with or without an account, and nothing of it is printed. Where the
node gives no list, the line is one of the three sentences a client plugin is told by the host.

Options, before or after the command: `-a <node>`, `--proxy unix:<socket>`,
`--ca <directory>` (the directory that holds the authority's `ca.pem`; or `PSIBASE_CA`), `--dev <service>=<dir>` (load `client/client-plugin.wasm` and
`cli/cli.wasm` from a directory instead of the app's site), `--local`.
State is under `~/.psicl` (`$PSICL_HOME`): `session.json`, `keys/` (each key
encrypted under the passphrase, 0600), `cache/`, and a plugin's persistent
tables under `<chain id>/<user>/<service>/`. `$PSICL_PASSPHRASE` answers the
vault's question where nobody can be asked; `$PSICL_LOG` names a file for
what modules log. A key is P-256 (a PEM file) or secp256k1 (a PEM file, or a
file holding WIF): the two curves the chain's signature service accepts.
`$PSICL_MODULE_CHECK_MS` is how often a running module is compared with what
its app has now (a minute; a changed one is started again).
Which app's client plugin is asked, before a transaction is signed, to keep
the payer's fuel up is the chain's answer and no variable's: psicl asks
`transact` which account bills (`billingService`) when a session's first
transaction needs it (names none: nobody is asked). For tests,
`$PSICL_BREAK_QUERY=<service>:<n>` sends that service's next `n`
subscriptions with a query it does not answer.
psicl does not start while a variable that begins `CLPSI_` is set: it says of
each, in the order of the names, `psicl: CLPSI_NODE is set, and its name is
PSICL_NODE now. Rename it, or unset it.` and ends with code 2.

## Signing in

`psicl` with nobody signed in shows the network's landing page; "Sign in" there is psicl's own
screen (`signin.rs`), with three ways in:

1. **With your browser** (accounts made with a passkey): psicl asks which account, then shows
   a link and a 12-letter code made of ITS one-time key and that account, and listens on
   `127.0.0.1`. The sign-in page asks for that code before the passkey and seals only to a
   key whose code it is, so a link that is not this terminal's gets nothing; it delivers the
   account's signing key and its vault secret (what the passkey gives for the account; psicl's
   vault keeps it in memory only and never gives it out) sealed to the one-time key (`handoff.rs`; the
   contract with the page is in the design page, "Signing in to the terminal client through
   the browser"). psicl takes no record for another account than the one it asked for. Nobody
   is asked for a passphrase to keep the key under (psicl makes one and keeps it: "The passphrase psicl
   keeps", below). `--no-browser` shows the link without opening it. Where the browser cannot reach this machine, the page shows a text to paste into the
   terminal (offered after a while; on a remote shell a key file is the way meanwhile).
2. An account whose key is already in this terminal's vault.
3. A key file (`psicl key import`, then `psicl login <account>`, do the same from the shell).

`$PSICL_SIGNIN_TIMEOUT_S` (300) is how long the browser is waited for,
`$PSICL_SIGNIN_PASTE_AFTER_S` (20) when the paste is offered, `$PSICL_SIGNIN_PORT` a port to
listen on instead of one the system picks. For tests: `$PSICL_SIGNIN_LINK_FILE` (the link and
the code are also written there), and, only with `PSICL_TEST_SIGN_IN=1`,
`$PSICL_SIGNIN_TEST_KEY` / `$PSICL_SIGNIN_TEST_NONCE` (a given one-time key and nonce, each its
bytes in base64url) and the
command `psicl sign-in --test-key <a PKCS #8 PEM file> --port <n> --account <name> [--machine <name>] --json`
(with `$PSICL_SIGNIN_TEST_MACHINE` for the screen's own sign-in; the real listener and unsealing
for the sign-in page's own tests: it prints what arrived and signs nothing in).
(A value a program made may begin with "-": a nonce is base64url, so one in 64 does. `--nonce`,
`--chain`, `--key`, `--name` and `--keys` take such a value in either form, `--nonce -Nc…` or
`--nonce=-Nc…`; a script does well to write the second, and it is the form psicl writes when
it shows a command. A value given WITHOUT an option's name, such as a key's name in
`psicl key export <name>` or the JSON of `psicl call`, still needs `--` before it when it begins
with "-", as with any command.)
`tests/cli_login_page.py` plays the page with Python's standard library only;
`tests/cli-login-vector.txt` is the test vector. The sealing is HPKE (RFC 9180) base mode,
DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-128-GCM, written out in `src/handoff.rs` and held
to the RFC's own vectors (Appendix A.3.1) by the unit test `hpke_is_rfc_9180s_by_its_appendix_a_3_1`;
`tests/cli_login_page.py --rfc` checks the stand-in against the same appendix.

## More than one network

A home has one network of its own (`session.json`: what `psicl` alone
opens) and may be signed in on others beside it. A network is named by its
address, as it stands after the `@` of `bob@closed.localhost:8843`: the
host, and the port where it is not 443.

```text
psicl key import alice-closed.pem --name alice-closed
psicl login alice --network closed.localhost:8843 --key alice-closed
psicl whoami                                    every network, the home's own first
psicl logout --network closed.localhost:8843

psicl send 10 psi to bob@closed.localhost:8843
psicl send 10 psi to bob@open.localhost:8841 --from alice@closed.localhost:8843
```

`psicl send` sends on the network it leaves from and then receives the
transfer on the other network as the person's own account there, in the
same run, and ends "Arrived on closed.localhost:8843." Its first line is
always where from, where to and what ("From alice on open.localhost:8841
to bob on closed.localhost:8843: 10 psi"), before anything is signed; then
it asks once (`--yes`: it does not). Nobody signed in on the other
network: it is sent, psicl says so plainly, and prints the link somebody
with an account there opens. `--details` adds the transaction, the
transfer's number and a refusal as it was given. The bridge's full-screen
view does the same after its own send: it asks the client to `carry`
(`psibase_client_plugin::term`), and psicl asks the person once for a
network, on its own question.

How it is built, what authorises the calls on the other network, and what
is never done silently: `src/across.rs` (the top of the file) and
`src/networks.rs`. In short: no plugin and no view has a call that reaches
another network; psicl itself calls, there, only that network's own
`bridge` plugin, and only its `follows` and `receive_given`.

## The parts

| File | What it is |
|---|---|
| `../psibase_broker` | **its own crate, shared by every host**: the policy, with no I/O (`broker.rs`): one user per broker; `login` first; `from` stamped; a view talks only to its own app's plugin; instance and request ids; stale replies dropped; origin; timeouts; one transaction across plugins; when the user is asked. And the schema-driven JSON conversion (`reflect.rs`). psicl links it; built for `wasm32-unknown-unknown` it is `supervisor.wasm` (`wasm.rs` there says the interface) |
| `wasm.rs` | a module under wasmtime (no component model, no WASI): the `psi` imports, the three exports. A module importing anything else does not load, except the few imports of Rust's standard library a `wasm32-wasip1` build has, which get inert stand-ins |
| `driver.rs` | the host's services behind the broker: GraphQL of the plugin's own service, subscriptions on the event socket, transactions, questions, persistent tables, the screen |
| `events.rs` | the one event socket (`x-events`): queries answered at a block and followed by events; reset, gap, 1013, 1008, 1012 and reconnecting; the node's close for the rule between two apps' hosts, after which the socket rests; the chain's head for tapos |
| `node.rs` | HTTP (sign-in, queries, push, an app's files) and the WebSocket, over TLS or a unix socket |
| `vaultd.rs` | the vault as its own security domain: `psicl vault serve`, a process that runs `vault.wasm` (`../psibase_vault`: no imports at all) and keeps the key files; and psicl's side of the unix socket to it |
| `sealed_modules.rs` | a plugin's `sealed_run` and `sealed_run_shared`: the module's file from its app's site, or from another package's by the hash of its bytes; the vault process asked; and the browser host's words for what it said |
| `sealed_run.rs` | in the vault process: a sealed module run under wasmtime on the records `vault.wasm` opened, and what it answers sealed |
| `screen.rs` | what is on the terminal: psicl's frame around the view's region, questions, the reserved colour |
| `tui.rs` | the terminal itself (crossterm), and the headless mode |
| `reflect.rs` | `call`, `describe` (`--typescript`: the types a web view is checked with), `session`: a plugin with no view, by its schema |
| `apps.rs` | where modules come from: the app's site, or `--dev` |
| `files.rs` | the user's own files for an app: psicl's chooser of files (a plugin's `host.pick_files` / `save_file`; no view draws it), and what an app may then read or write by the handles it was given: only what the user chose, for that app, in this session. Files named on `psicl <app> <command> <file>…` are chosen the same way |
| `signin.rs` | signing in: psicl's own screen, reached from a view's `sign_in` (the landing page's "Sign in"). An account whose key is in the vault, or an account name and a key file; the node says whether the key is the account's. Its first entry, signing in through the browser, is one function still to be written |

## Build

```sh
rust/psicl/dev-build.sh            # psicl and vault.wasm beside it, in cargo's target; the modules it is tried with -> $TMPDIR/psicl-dev (/tmp/psicl-dev where TMPDIR is not set)
```

(`TARGET` chooses where cargo builds, by default `build/psicl-dev-target` in
the tree; the tree needs `external/psio`.)

`dev-build.sh` builds only crates this tree has, and this tree has no crates
of `www` or `contacts`: no module of either is in what it lays out. Its head
lists what it lays out, and names the scripts under `tests/` that this does
not serve.

## Test

```sh
# Every native test of the client side, in two workspaces:
cd rust && cargo test -p psicl -p psibase_client_plugin -p psibase_broker -p psibase_vault    # the screen, the vault's process, the runtime, the broker, the vault
# Three of psicl's tests load the vault's module as the build makes it (one of them over the vault process's socket), and say "NOT RUN" without it:
#   PSICL_VAULT_WASM=<target>/wasm32-unknown-unknown/<profile>/psibase_vault.wasm   (cargo build -p psibase_vault --target wasm32-unknown-unknown)
# Under packages/ a native test NEEDS the host as its target: packages/.cargo/config.toml
# builds for wasm by default, and without --target the tests are built as wasm and do not run.
cd packages/user && cargo test -p tokens-client-plugin -p tokens-cli-view --target "$(rustc -vV | sed -n 's/host: //p')"   # the plugin and the view against a scripted host
rust/psicl/tests/wallet_test.py [--tcp]                    # against a real node; see its header
rust/psicl/tests/pty_test.py                               # the interactive terminal in a real pseudo-terminal, against a real node; see its header
```

On this line (the base) the scripts are head's and cannot run:
`wallet_test.py` and `tests/sign_in_phase.py` (which it runs), `pty_test.py`
and `landing_many_apps.py`. They need what this tree does not carry: the
modules of `www` (the home screen they wait for is its view), an account
`genesis` that funds the accounts they make, and, for the count of
`landing_many_apps.py`, the view of `contacts`. The head of each says which;
none was turned by reading. What follows describes them as they are on head.

A terminal's vault and a browser's on each other's sealed records
(`sealed_run`): `packages/user/Vault/e2e/sealed-run.mjs` with
`SEALED_RUN_TERMINAL`, run by hand. `packages/user/Vault/README.md`, "What
is tested", says what it runs and what it leaves out.

`wallet_test.py` boots a chain from `$PSICL_NODE` (psinode, the `psibase`
tool, the packages), makes and funds two accounts, and checks the runtime
(echo plugin), the wallet's reads live, its commands, and the terminal
wallet through the headless mode. It is not wired into ctest.

`landing_many_apps.py` is a landing page's view (that of an app `www`, given
with `--dev www=`: no package of this tree makes that app, and the landing
page's app here, `home`, has no terminal view) with more than nine
apps, through the headless mode, against a node that is already running and
a scratch `$PSICL_HOME` with a signed-in user: the apps' order (the same in
every run, the one list's), every app opened by its number, a press on a row
past the ninth, and at 80x24 the list scrolling with the selection while
"o signs out" stays on the screen; and psicl's own home screen (no view of
the landing page's app) by the same rules. See its header. Not wired into ctest.

`pty_test.py` is the only test of what a person uses: `psicl open` on a tty. It
runs each psicl in a pseudo-terminal of its own (Python's `os.openpty`, `termios`,
`fcntl`: nothing to install), writes the bytes a keyboard and a mouse send (arrows,
Enter, Esc, F1, Ctrl-G, Ctrl-C, presses of the pointer), changes the window's size,
closes the window, and reads the screen back through a small terminal of its own. It
waits for what the screen shows, never for time. It takes the same variables as
`wallet_test.py` (its own port, 8778, and chain) and is not wired into ctest either.

Its last phase, P11, is the only run of "Background transactions" on a chain
(packages/user/Supervisor/BACKGROUND-SEND.md, "In the terminal host"). A test app
(`tests/echo-plugin` with `tests/background-view`, given with `--dev` as the app `nft`)
has its plugin send a transaction of its own accord when its view opens, and ask. The
phase reads the screen for psicl's question (the app's reason set apart under `nft
says:`), answers "Not now", switches it on and off with `psicl background on|off nft`,
and signs a second person of the same home in, who is asked afresh. Whether a
transaction was applied is asked of the chain (the NFT it minted, and whose it is), two
blocks later where none should be; what the person is told is read from both bars. It
prints the keys pressed in each step. It has a home and two people of its own, so it
also runs alone: `pty_test.py --only p11` on a chain it boots, `--from p11` on the
chain a run with `--keep` left.

Known, found with it and NOT fixed: a key typed in the same instant as the window's size
changes is held back until the next key. crossterm's reader (0.28, its default event
source) returns at the SIGWINCH and does not read the tty it was told of by the same
wake, and it is not told again until more is typed. Nothing is lost; it is seen only
when signals and keys are sent together by a program (400 SIGWINCH and then a key: the
key waited in 6 runs of 10). crossterm's other event source (`use-dev-tty`) asks the
tty each time and would not have this; it brings a dependency (`filedescriptor`).

## Finding the way

F1 (or Ctrl-G) is the way home: from any app to the landing page, and from
the landing page back to the app you came from. It is psicl's own key: no
view is sent it. psicl's bar names the app in front, and the corner at the
foot the app F1 goes back to, as the home screen's list names it: by the
name a person reads, not by its account's. So do psicl's own notices about
an app (that it could not be opened, that it has no view for a terminal,
that it was updated on the network). Esc is the view's: back one
level, and at an app's top
level out to the landing page (a view that does nothing with Esc twice is
left by psicl). The pointer works too: on psicl's bar, `psicl` is the home
key and the account opens the sign-in screen; in a view, what the view
declared as a hit region (the wallet's tabs, the landing page's cards) is
the key it stands for, and anything else reaches the view as a mouse
message (rows of the wallet's lists).

A view may ask psicl to bring another app to the front
(`term::client().open(app)`: the landing page's cards, the wallet's way to
the bridge) and for psicl's own sign-in screen (`sign_in(then)`). psicl
acts on either only for the view you are in, and only as what follows a
key you gave that view (a press on a hit region is that key; the number the
landing page waits a moment on still counts, until you do anything else).
A view that is not in front, a view under psicl's own sign-in screen or
under a question, a view that was brought up for another app's decision,
and a view that asks of itself (at its start, on its timer, in a loop) are
not heard: what they ask is dropped, not kept, and they are told nothing
either way. The sign-in screen is one screen however often it is asked for
(what you typed there stays), and F1, Ctrl-G or a press on the bar's
`psicl` leave it. An `open` that follows no key of yours is dropped: the
browser's dock asks you on its own bar before an app is opened by code,
psicl has no such question yet, and that is left.

## The headless mode

`--keys` is keys and waits, separated by spaces: a key (`a`, `:`, `Enter`,
`Esc`, `Tab`, `Up`, `Down`, `Space`, ...), `text:alice` (the characters;
`_` is a space), `exact:TEXT` (each character as written: a `_` is a `_`), `wait:500` (ms), `Ctrl-G`, `click:X,Y` (a press of the pointer at a cell), `clickon:TEXT` (a press where the screen first shows it), `until:TEXT` / `gone:TEXT` (wait, at most
30 s, until the screen shows / no longer shows it), `dump` (write the screen
now, then a line `----`), `colours` (write where the reserved colour is).
The final screen is always written.

## Every message crosses the broker

Views, client plugins, the host's services and the vault are all
addressees of the broker (`psibase_broker`); psicl only instantiates
modules, carries bytes, and does the I/O the broker hands it:

| From | To | How it crosses the broker |
|---|---|---|
| a view | its own app's plugin | an envelope the view sent; routed, stamped, refused for any other app |
| a plugin | another plugin, its views | the same |
| a plugin or view | a host service | comes out of `Broker::pump` as a `HostCall`; psicl answers with `host_reply`. Transactions (`submit`, `tx_*`), `present` and `dismiss` are decided in the broker before psicl sees them |
| the terminal | a view (keys, mouse, size, `present`) | `Broker::notify` |
| `psicl call` | a plugin | `Broker::request_as`, as the app's own view |
| a plugin's events | psicl (JSON for `session`, a notice for the frame) | `Broker::take_outside` |
| psicl | the vault | only a digest `Broker::sign` released: for a transaction the broker handed out, once |

There is no path that carries a message to a module or between modules
outside it. What psicl does WITHOUT the broker is its own, with no module
involved: signing in (`psicl login`: one signature of a `loginSys` that is
never broadcast, asked of the vault directly), the `key` commands, fetching
modules, and drawing its frame, its home screen and its own questions.

## The vault

`rust/psibase_vault` is `vault.wasm`: generate, import, export, public
key, unlock, sign a digest. It has NO imports; what it needs of the world
(a key file's bytes, randomness) its host hands it in each request. psicl
runs it in a separate process (`psicl vault serve`, started when a key is
first needed, found beside the binary or by `$PSICL_VAULT_WASM`) that owns
the key files and listens on `~/.psicl/vault.sock` (0600; the peer's user
is checked, and that its program is this psicl, which stops only a casual
script). The process stays, like an agent, until `psicl vault stop`,
which waits for the process's answer as long as every request does
(30 s): where none has come by then it ends with status 1 and says that
whether the process ended is not known. A home has one: the process
holds a lock on `~/.psicl/vault.process.lock` (0600) from its start as
long as it serves, and one that is started while something else holds
the lock says so in one line and ends. What holds it may be a vault
process of the home that runs, is starting or is ending, or a psicl
looking at the lock at that moment: a vault process that is started
while a psicl looks at the lock ends too, and the command that needed
it is run again. The line itself says to run the command again and,
if it ends the same way, that `psicl vault status` says what answers
at the home's socket. Where nothing answers at the socket and the lock
is held, `psicl vault stop`, `vault lock` and `vault status` say so:
what may hold the lock (a vault process that is starting or ending,
one that runs without its socket, another program), that no new vault
process of this psicl can serve the home while it is held, to do it
again in a moment, and where it says the same, to end the process
that holds the file. `stop` and `lock` end with status 1 there, and
`lock` does not say that the vault is locked; `status` prints the line
and ends with status 0; `reset` stops first, so it fails the same way
and drops nothing. `vault stop` says that the process ended once that
process has let the lock go; after the stop of a vault process of an
older psicl, a command that follows can say once that the lock is
held. Where nothing answers and the lock could not be looked at (its
file cannot be opened, for another reason than that there is none, or
the lock is refused for another reason than that it is held), the four
say that in one sentence, with the failure in the system's words, and
that whether a vault process holds a key open is not known: `stop`,
`lock` and `reset` end with status 1 and `status` prints it; nothing is
said to be locked and nothing is dropped. With the lock free, or no
lock's file, `stop` and `status` say that no vault process runs, `lock`
that the vault is locked, and `reset` drops the vault's password; a
vault process that holds no lock (one of a psicl made before there was
a lock, or one whose start was given none) and whose socket's file is
gone is not seen by them.

The process runs the module only if it is this psicl's. The module answers
which vault it is (its export `form`: `psibase_vault::FORM`, written in that
crate and nowhere else), psicl is built with the same constant, and it is
the number the process gives for itself in every answer. A module that
answers another number, or has no `form`, is refused as it is loaded, before
the socket is bound: the words name both numbers (or "none") and say to
build the module from the sources psicl is built from, or to name the right
file in `$PSICL_VAULT_WASM`. A psicl that started the process says the same
words.

**The vault is locked** (`src/lock.rs`; `packages/user/KeyRoots/APP-KEYS-DESIGN.md`,
section 3A). The process starts LOCKED and locks again when nothing was
asked of it for the idle time (900 s; `psicl vault idle <seconds>`). Locked,
it answers nothing of a key, names no account, and holds an account's vault
secret and key roots only as a box sealed to a key made of the VAULT'S PASSWORD. That
password is yours, at least 8 characters, typed at a terminal: `psicl vault
unlock` (the first time: choose it), or any psicl command that needs a key,
or `psicl` itself before it takes the screen. psicl keeps it nowhere: no
file, no Keychain, no variable (`~/.psicl/vault.lock` holds a salt, scrypt's
cost and a public key). A program with no terminal cannot unlock: it is
told to run `psicl vault unlock` in a terminal. The one thing a locked vault
takes is a sign-in through the browser, and then only where it replaces
nothing; the terminal does not act as that account until the vault is
unlocked, and the unlock says which accounts were taken in meanwhile.
While unlocked, other programs you run can ask this vault to open sealed
data. `psicl vault lock`, `status`, `password` (another one), `reset` (for a
password nobody has: the lock and what the process held are dropped, the
keys' files stay). `psicl key export` asks for the vault's password EVERY
time, unlocked or not: a key leaves in clear only with it. For tests:
`psicl vault unlock --password-stdin`, `psicl key export <name> --password-stdin`.

**psicl is the cli supervisor** (`src/appkeys.rs`, `supervised`). A view or
a plugin never talks to the vault and is never given a key. It makes a host
call (`app_decap`, `app_sign`, `app_pub`, `app_xpub`; `app_seal(name,
bytes)` and `app_open(name, sealed)` for its app's own data of the user,
the same bytes the browser's vault makes); the broker stamps WHICH APP's
module asked (no argument names an app); psicl asks its vault process; and
what goes back is a box's secret, a signature, a public key, or the sealed
or opened bytes. psicl's own shell (Settings) is the terminal's dock: it
may have data sealed as `home`, and as no other app.

**Sealed runs** (`src/sealed_modules.rs`, `src/sealed_run.rs`;
`packages/user/Vault/README.md`, "Sealed runs"). A plugin's `sealed_run`
names a wasm module of its own app's site, and `sealed_run_shared` one of
another package's by the SHA-256 of its bytes. psicl fetches the file, names
the app (the broker's stamp) and the hash of the bytes it fetched to the
vault process, and sends the bytes when the vault process asks. The vault
process holds the bytes to the hash, has `vault.wasm` open the records under
the key of that account, that app and that hash, runs the module on them
under wasmtime, and has `vault.wasm` seal what the module answers. The
plugin gets sealed records and the module's result, never the key or the
opened bytes. The key is made of the account's vault secret, so it needs a
sign-in through the browser, and a record is the browser's byte for byte:
what either vault sealed the other opens. A locked vault runs nothing. A
run takes at most 10 seconds, and the vault process answers nothing else
meanwhile.

While it is unlocked a key is unlocked once and signs for every psicl of
the user after that. A key's passphrase is typed into psicl's own question
(or given in `$PSICL_PASSPHRASE`) and goes over that socket; no plugin and
no view is on its way. If the process ends the keys are locked: the next
one starts locked and the passphrase is asked for again. A key's file is as before (PBKDF2-HMAC-SHA256,
AES-256-GCM, JSON), so keys stay exportable and old files open. Keys are
P-256 PEM; a secp256k1 WIF key is not taken by `vault.wasm` yet.

No module can address the vault (`to: "vault"` is refused by the broker,
for a plugin and for a view). A plugin's transaction reaches it as a
digest, by `Broker::sign`.

## The passphrase psicl keeps

A key in the vault is a file encrypted under a passphrase. For a key that arrives from the
browser nobody is asked to think of one: psicl makes it (`src/keep.rs`: 32 bytes of the
system's randomness, base64url), never shows or logs it, never puts it in an argument or in
the environment of a process it starts, and keeps it so that the next `psicl` opens the key
without asking. Where it rests, and what that protects:

- **macOS: the user's Keychain** (the login keychain; a generic password, service
  `psicl vault`, account `<the home's path>#<the key's name>`; through the
  `security-framework` crate, which this workspace already had for TLS). The key's file is
  then of no use to somebody who can only READ the user's files (a backup, a synced folder,
  another account with read access, a program confined to files): the passphrase is not in
  them. The Keychain gives an item to the program that made it without asking, and asks the
  user ("psicl wants to use your confidential information stored in "psicl vault" in your
  keychain", with the login password) before giving it to any other. psicl's binaries are not
  signed with a developer's identity (the linker signs them ad hoc: their designated
  requirement is the build's own hash), so "the program that made it" is that exact build:
  after psicl is REBUILT OR UPDATED it is another program to the Keychain, the system asks
  once more, and "Always Allow" lasts until the next build. (Tried on macOS 26 with a
  throwaway item: the build that made it reads and removes it unasked; the same binary
  signed again as another build, with the system's questions switched off, is refused the
  read, code -25293, and the removal, code -25244. The question itself was not put on a
  screen for the trial.) Another program of the same user can ask for the item too; the same
  question is then put to the user, naming that program. The Keychain is used only when the
  default keychain is there, unlocked and writable when the passphrase is made (it usually
  is not on a remote shell); WRITING never puts a question of the system's on the screen (a
  Keychain that would have to ask refuses, and the file below is the place); reading and
  removing may. A developer who rebuilds psicl often sets `PSICL_PASSPHRASE_STORE=file`.
- **Linux, and wherever the Keychain is not usable or refuses: a file**,
  `<home>/passphrases/<the key's name>`, 0600, in a directory that is 0700, the user's own
  and itself a directory (a link there is refused: nothing is written, read or removed
  through it); written beside under a name that did not exist (`O_EXCL`) and put in place
  whole. Here THE PASSPHRASE ADDS NOTHING beyond the files' permissions: whoever can read the
  user's files reads the key's file and the passphrase beside it, and can use the account.
  The sign-in screen says so in one line when it shows the link, and psicl says it again
  when the sign-in is done. (Linux has a Secret Service and a kernel keyring. The first needs
  D-Bus, which would be new crates in `rust/Cargo.lock`; the second does not outlast a
  restart, and a passphrase nobody knows must. So, for now, the file.)
  `$PSICL_PASSPHRASE_STORE=file` chooses the file on any system: every test sets it (a test
  never writes into, or reads, the Keychain of whoever runs it).

In both cases a program that runs as the user can use the account WITHOUT the passphrase
while the key is unlocked: the vault process signs for any process of its user (as an
ssh-agent does), and so does the broker process ("WHO CAN ATTACH", below). The passphrase
protects the key at rest, not a session that is open.

- `$PSICL_PASSPHRASE` given beforehand wins, as before: the key is kept under it, nothing is
  made, nothing is kept, and nothing kept is read.
- Unlocking: wherever psicl asked for a key's passphrase (the sign-in screen's "The
  passphrase of the key `<account>` in this terminal's vault:", the question "Passphrase of
  your key" before a transaction, `psicl login`, `psicl key export`, a switch of account),
  it first tries what it keeps for that key, silently, and asks only where it keeps nothing
  or that does not open the key. A key that was put under a passphrase somebody TYPED (a key
  file; a sign-in before psicl made passphrases; `psicl key generate | import`) is asked for
  as before, and what is typed is never kept.
- `psicl key passphrase <name>` puts a key under a passphrase of the user's own (asked for
  twice on the terminal; or one line of the input where that is no terminal; never an
  argument) and removes what psicl kept: from then on it is asked for.
- Signing out (`o`, `psicl logout`, a view's sign-out) removes what is kept for the session's
  key (`keep::sign_out`). Nobody ever knew that passphrase, so once it is gone the key's file
  can never be opened again: the key is taken out of the vault (its file renamed, as a
  replaced key's is) and, when every store has CONFIRMED that it keeps nothing for the key
  any more, that one file is DELETED. Nothing of the key or its passphrase is then left on
  the machine, and psicl says nothing; the next sign-in is through the browser again.
  WHAT MAY REMAIN, and is then said on the terminal in words (not only in the developer's
  log):
  - the store did not let go of the passphrase (the Keychain may refuse for an item another
    build of psicl made): "the passphrase psicl kept for the key `<name>` could not be removed
    from the Keychain (…): remove 'psicl vault' there by hand (Keychain Access, the login
    keychain: the item named 'psicl vault' whose account is '<home>#<name>')", and, because
    that passphrase still opens it, the key's file is KEPT, put aside, and its path is said:
    `<home>/keys/<name>.aside-<digits>`. Remove the item, then delete that file. (For the
    file store: the path of the file to delete.)
  - the store gave nothing out when it was read but let something be removed (the Keychain,
    the user having refused the read): whether that opened the key was not checked, so the
    key is put aside and NOT deleted, and its path is said.
  - the file could not be deleted: its path is said.

  A key under a passphrase somebody typed (nothing is kept for it, or what is kept does not
  open it) stays in the vault at sign-out, as before. Files put aside for other reasons (a
  key replaced by a new hand-off, a hand-off of the wrong key: `<home>/keys/<name>.aside-*`)
  are not this sign-out's and are never deleted by psicl: they are files under passphrases
  that may be the user's own, and are the user's to delete. The vault process still holds a
  key it had unlocked until it ends (`psicl vault stop`, or idle), as it did before this.
  Switching to ANOTHER account of the vault (`u`) removes nothing: the account left is still
  in the vault, and what is kept for its key is what opens it when the user switches back.
- SIGNING OUT OF THIS TERMINAL DOES NOT RETIRE THE KEY ON CHAIN (unchanged: `psicl logout`
  never sent a transaction, and does not now). The key that came from the browser is the
  account's active (signing) key itself, handed over by the sign-in page: the browser still
  holds it, and so does any other terminal it was handed to. Signing out removes this terminal's copy and nothing else. To make every
  copy useless (a terminal that is lost, a machine given away), replace the account's active
  key where the account is managed, in the browser (with its owner key); a terminal that is still signed in then
  shows "<account>'s key was replaced: sign in again".
- A key that the node does not take for the account (a hand-off of the wrong key) is put
  aside, and what was kept for it is removed. A new hand-off for an account replaces the key.
  Where psicl already keeps a passphrase for that account's key, the new key goes under that
  one and the store is not written again; a key the hand-off puts aside stays openable under
  it until the sign-out. Only where nothing is kept is a new passphrase made and kept.
- The broker process and the vault process never read or write what is kept. The terminal's
  process reads it and LENDS ONE: in its hello, what it keeps for the key the session signs
  with, and for no other key of the vault (a broker process acts for one account), with one
  new passphrase for a key that may arrive from the browser during the connection; exactly
  as `$PSICL_PASSPHRASE` goes there: only over a channel that is the user's alone, held in
  the broker process's memory for that connection AS THAT TERMINAL'S OWN (several terminals
  attach to one process: what one lent is tried for its own transactions and on its own
  sign-in screen only), gone with it (`Driver::detach`). Every terminal of the user lends
  from the same store, so a passphrase psicl keeps is available to each of them. Another
  key's passphrase leaves the terminal's process only when the user chooses that account on
  the sign-in screen and its key is locked: the broker process then asks its terminal for
  that key by name (a `want` record), the terminal answers with what it keeps for that one
  key (`lend`; nothing where the channel is not the user's alone, where a passphrase was
  given beforehand, or for a name that is no key of this home's vault), and the answer is
  tried on the key and dropped. (`u`, and a view's `switch_to`, never needed it: they end
  the session, and the terminal's own process opens the next account's key.) No type that
  holds a passphrase is `Debug` (`keep::never_debug` makes a `derive(Debug)` on one a
  compile error), and none is written to the developer's log. When the broker
  process has put a key under the lent new passphrase and the key stays there, it tells
  its terminal, and the terminal's process keeps the passphrase then, for that key and in
  place of what it kept for it. Where the node took the sign-in, it says so as the session
  ends. (Between those two moments, a fraction of a second, the key is under a passphrase
  that only the two processes' memory holds: a terminal killed exactly then leaves a key
  that is asked for and cannot be opened once the vault locks; signing in with the browser
  again replaces it.) Where the vault was LOCKED and took the key in, no node is asked and
  no session ends for the key: the broker process says so at once, with a `keep` record
  that carries the key's name and no passphrase, and waits for no answer. (A terminal that
  has gone before the record reached it leaves the key under a passphrase nobody keeps, as
  above; a terminal of a psicl from before this record passes over it, and its key is
  asked for after the unlock, as it was.) A store that could not be written then is said
  when the terminal's session ends. Where one process does both, a guest signing in or
  `--private`, the passphrase is kept BEFORE the key is put under it.
- NOT changed: the sign-in screen's "I have a key file" still takes a passphrase the user
  types, and so do `psicl key generate` and `psicl key import`.

## One app asks another for the user's data

Shown by the OTHER app's own view, not by psicl: see `host::present` in
`psibase_client_plugin` and "Asking the user about another app's data" in
the design. psicl's part: on the broker's `present` it brings that app's
view to the front (starting it if need be), tells it which request, and
turns its title bar to its reserved colour: "tokens is asking profiles for
something of yours. You are now in profiles: it explains, you decide
there." Keys go to that view. On `dismiss` it goes back to what was in
front; `F1` leaves undecided. Where no terminal is open (`call`, `session`)
nothing can be presented: the caller is told `needs-user` at once and the
request waits in the other app.

## A shell for all of a user's apps

`psicl` with no app opens its home screen: the apps that have a terminal
view (asked of each candidate's site: those named with `--dev`, and
tokens, ipfs, accounts, auth-sig; the chain keeps no list of such apps
yet, and no name is fixed here for the account that bills), and the
accounts whose keys the vault holds. Any other app is
opened by naming it (`psicl <app>`), or listed where it is named with
`--dev`: that is the road meanwhile. A row reads the name a person knows
the app by, where the one list of names has one
(`rust/psibase_client_plugin/apps.txt`), and its account's name where it
has none. An app is opened by its row or its number; `F1` comes back to the
home screen. Every app that was opened
stays live behind the one in front: its plugin keeps its tables current,
its view keeps its place. When a plugin in the background emits the event
`notice(text)` (the convention for "the user would want to know": the
wallet says "bob sent you 5.0000 psi"), psicl shows it on its title bar
until that app is in front again.

`u` on the home screen signs in as the next account of the vault, `o` signs
out, `s` brings up the client's sign-in screen (signing in where nobody is
signed in; as another account where somebody is). The bar at the foot names
the keys that act, in as many words as it has room for. One session is one
user: the session ends, and another begins with a
new broker and new instances of every plugin and view. A view asks for the
same with the client's services (`term::ask_client()`): `identity()` (who,
where, who else could be), `switch_to(account)`, `sign_out()`; and
`file(path)`, the bytes of a file the user named (a view has no file
system; at most 512 KiB, plain files only).

A view has no clock and may not wait in a call. Its one timer is the
client's: `term::client().wake(ms)`, and the client says `tick` to it once,
about `ms` later (`term::TICK`). A view has one pending wake (the next
replaces it, 0 takes it back), the user's next key to the view takes it
back, and it is never sooner than 50 ms nor later than 60 s: a view that
asks again at every tick is told at most twenty times a second and holds
one sleeping timer, so it cannot spin the terminal. The landing page uses it
for a typed number that a longer one begins with ("1" of eleven apps waits
0.9 s for a second digit; `term::numbered` has the rule, and psicl's own
home screen follows the same one).

## What a failure is

A failure crosses every boundary as one text; where it has a kind the text
begins with it (`psibase_client_plugin::kind`, `Error::kind()`,
`Error::text()`): `declined` (the user said no), `chain` (the chain refused
the transaction: the service's sentence), `unknown-outcome` (no word came
back: it may still happen; the Request and the next reads say),
`instance-ended`, `not-signed-in`, `host`, `needs-user` (the user has to decide
first: in an app's own view, which the text names; or, as `needs-user:
no-terminal: …`, nobody is at a terminal to be asked: not a "no", and the
same call is asked when a terminal is there). A subscription's end has one too:
`no-place` (the node answered and sends no events: it is at its limit),
`lost`, `too-slow`, `reset`. After `no-place` the wait before the node is
asked again (30 to 60 s, spread) is psicl's, for every plugin; a plugin
subscribes again at once and is answered when the node can be asked.

## How a command's run ends

A command (`psicl call`, `psicl <app> <command>`) that waits for its
plugin while a subscription of its own is on hold, with nothing on its way
that could bring the answer, ends at once in a failure of the kind
`not-live` (`not-live: updates of <app> are on hold …`).

The run's exit status says what is known of the transactions that were
sent while the command ran:

- `0`: the command was answered.
- `1`: the command failed; no transaction sent while it ran is known to
  be applied, and none has an outcome that is not known.
- `3`: the command failed, and a transaction sent while it ran (by the
  command, or by a plugin of its own accord) was applied. Its block is
  said (`psicl: applied in block N`; of one a plugin sent of its own
  accord the line names the app) and written down for the next command,
  as after a success.
- `4`: the command failed, and the outcome of a transaction sent while it
  ran is not known; none is known to be applied. Look before sending it
  again.

Where one was applied and the outcome of another is not known the status
is `3` and both are said. A transaction that another view's request sent
never counts. Whatever the failure was (the end at the hold, the plugin's
own failure, the request's time), the status is by this rule. `2` is no
command's: a line psicl does not take as its own, or a sign-in that no
browser reached in time.

What a run says of an applied transaction is a line of the error stream
that begins `psicl: applied in block N`. A command says it whether it was
answered or failed, in three forms:

- `psicl: applied in block N`, the bare line: a transaction of the
  command's own was applied, and N is the block it is in.
- `psicl: applied in block N: of the 3 transactions this command sent, 1
  was applied (the newest in this block)`: the same line where the command
  sent several. After the colon it counts them; N is the block of the
  newest that was applied.
- `psicl: applied in block N: a transaction <app> sent of its own accord
  while this command ran`: a line more, one for each app whose plugin
  sent one of its own accord. Where several of that app's were applied it
  reads `…: the newest of 2 applied transactions <app> sent of its own
  accord while this command ran`. It is not the command's line, and it is
  said also where no transaction of the command's own was applied.

The command's own line comes before any app's. Whoever reads the block
of the command's own transaction takes the line that is bare or goes on
with `: of the`, and the number before any colon.

In `psicl session` the `error` line of a `call` says the same of the
transactions sent while that call ran, beside `error`:
`"transaction":"applied","block":N` where one was applied, and
`"transaction":"unknown-outcome"` where none is known to be applied and
the outcome of one is not known. An `ok` line says neither.

`psicl send` ends by this rule too, by the transactions that were sent
while it ran on the network it leaves from. A send that fails ends `1`,
`3` or `4` and its run says the same lines. That is so whether it fails
in words of its own or after "Sent …", where the transfer was not
delivered on the other network although an account is signed in there,
or its number could not be read, or nobody is signed in there and no
link could be made for it: that one ends `3`, since the send was
applied. Where the delivery's call was refused on the other network, the
send's line says "It was not received on …" only where no transaction
that was sent there while it ran is known to be applied and none has an
outcome that is not known (where that call ended at the hold: "No answer
came on …, so it waits there."). Where one was applied there, or the
outcome of one is not known, the line says that it is not known whether
the transfer was received there. Each of these ends `3`. Where a call
the delivery makes before that one ended at the hold, the line says that
no answer came ("No answer came on this network, so it waits on …." of
the network the send leaves from; "No answer came on …, so it waits
there." of the other) and none of the hold's words: `--details` shows
them. A refusal of the send itself is said after "Nothing was sent: "
only where the status is `1`, and in its own words alone otherwise. Where
that refusal is the end at the hold and the status is `3` or `4`, the
hold's words are not said (`--details` shows them): the send says "No
answer came on this network, so the send was not finished from here:
`psicl bridge` shows under Sent what was sent.", and its run says an
unknown outcome as after any other failure. A
send that comes to its end (it arrived; or nobody is signed in on the
other network, psicl said so before it asked, and the link is printed)
ends `0` and says none of those lines, and no send writes a block down
for the next command.

## JSON (`call`, `session`, `describe --typescript`)

psio's interoperable form: bytes are one string of hex digits, a 64-bit
integer is a number while it fits 2^53 - 1 and a string of its digits
beyond (either is read, a number only while it fits), an absent optional
is `null`. A file goes in as hex (an icon: at most 32 KiB,
the method's own limit); in the terminal view the user names a path and
psicl reads it.

## Two psicl at once, modules that change

Two psicl processes of one user on one machine are two brokers: two
sockets, two instances of each plugin. What they share is the plugins'
persistent tables: one file per chain, user and service, read again at
each use and written whole, atomically, under a file lock, so a
conditional write in one sees the other's. (The design's answer is one
broker per user that other psicl attach to; not built.)

A module is fetched when an app is first opened in a run; what arrived
must be a wasm module (a site that is a single-page app answers a missing
`/client/client-plugin.wasm` with its index page: "this app's site has no ..."),
and is kept by its hash. A running instance does not learn that its file
changed on the chain: the next start of psicl has the new one. (Asking the
node for the hash at a notice, and starting the instance again, which
rebuilds from the node, is what is needed.)

## When the user is asked

Being signed in is the approval for what the user's own view asks its own
app's plugin to do on that app's own service: no question per transaction.
The vault is unlocked once per run (its passphrase, when the key needs it).
psicl asks, in its reserved colour and naming the app, for what crosses
apps (the plugin did not submit it for a request its own app's view sent
it: it served another app's plugin; or another app's plugin
added to it; unattended that needs `--yes`) and for what a plugin itself
asks (`host.ask`). The rule is the broker's (`must_confirm`), not psicl's.

One kind of what crosses apps is not asked about: a transaction that holds
an action of an account-control service (`accounts` and the service it
fronts, the `auth-` services, `staged-tx`, `packages`, `transact`,
`key-roots`). Such an action is approved in its owning app's own view, and
psicl's question, which is about the whole transaction, is not that
approval. The broker refuses the transaction where it leaves and psicl is
not handed it: the plugin is answered `an action of <service> is never
signed on a confirmation: it is approved in a page of <app>`, with a person
at the terminal, with nobody, or under `--yes`.

What no view asked for (a plugin acting on an event, a timer or a wake) is
not signed, with one way through: SENDING IN THE BACKGROUND
(`packages/user/Supervisor/BACKGROUND-SEND.md` is the rule, the same in the
browser). An app's own plugin has its OWN service's actions signed with no
press when it sends them with `submit_under` and words that say what it is,
a view of the app is open at a terminal of this run, and YOUR SWITCH for the
app is on. The switch is called "Background transactions" and is off until
you turn it on: the app asks once, from its own open view
(`host::background_ask`; Allow / Not now). THE QUESTION IS PSICL'S OWN: it
says in fixed sentences that the app would like to submit transactions in
the background, that these may use your fuel, that you will be notified
each time it acts, and that `psicl background` changes it; the app's reason
is shown apart, as what the app says. `psicl background` shows the apps
that asked and turns one on or off. It is yours on this network
(`<chain id>/<user>/background.json` under the home, 0600); no plugin
writes it. `--yes` does not stand for it, and a script is never asked: a
script's run sends in the background only with the switch on. Such a
transaction buys no fuel, and nobody is asked for a passphrase for it.
`host::wake_at` wakes a plugin once at a time, while a view of its app is
open.

YOU ARE TOLD OF EACH ONE, once, when the network's answer is known:
`<app> sent a background transaction. It was applied. <app> says: <its
words>` (or "It was not applied.", "No answer: it may still be applied.").
A command's run prints that line on its error stream, and says so when it
ends before the answer. A screen shows it on both bars in psicl's colour
(psicl's sentence on the title bar, the app's words on the status bar)
until you let it go with F1, Ctrl-G or a press on the title bar; no app can
cover it or let it go. What is refused before it is signed is not told,
and neither is a transaction you asked for.

## One transaction across plugins

`host::open_transaction()` gives a plugin a transaction it adds its own
service's actions to; it asks another app's plugin, which takes
`host::callers_transaction()` and adds actions of ITS own service. Which
transaction that is, the broker decides by the chain of requests (the
nearest one open above the request the plugin is serving): no handle
passes between plugins. The broker writes each action's service (a plugin
cannot name one), lets another plugin add only while it serves a request
the opener made, lets only the opener submit, and ends the transaction with
the request the opener was serving.

## Prototype shortcuts

- **Transactions are assembled, signed and pushed by psicl** (`driver.rs`,
  with the `psibase` library). In the design that is the `transact` and
  `auth-sig` client plugins' work; a plugin can only name actions of its own
  service, so the rule "a plugin adds actions of its own service only" holds.
- **`host.ask` still carries two decisions about an app's data**: tokens'
  `request_permission` and `balances_of_user`. They are to become the same
  redirect to the wallet's own view that profiles uses.
- **Fuel is refilled only where the account that bills has a client
  plugin.** Before a transaction is signed the broker asks the fuel app's
  plugin (see `Fuel` in the design page). WHICH APP THAT IS, IS THE
  CHAIN'S ANSWER: psicl names none, and asks `transact`'s query service
  (`billingService`) when a transaction first needs it. The answer is
  kept for the life of the process that runs the broker (a terminal's
  own, or the user's broker process): while it lives, a change of the
  chain's answer is not read. Where the chain names nobody, nobody is
  asked and nothing is said. WHERE THE READ FAILS (the node refuses, or
  does not answer within the 8 s the broker waits; the answer has errors,
  lacks the field, or holds no account's name) A PERSON SEES NOTHING: no
  line on the screen and none on the terminal. The transaction goes on
  with nobody asked for fuel, and the next transaction asks the chain
  again. The one line is the broker's, once a process, in the file
  `$PSICL_LOG` names (nowhere where that is not set): "fuel is not kept
  up while the host cannot say who bills: it is asked again at each
  transaction". The plugin is fetched from the site of the account the
  chain names (`/client/client-plugin.wasm`); `--dev <account>=<dir>`
  names a directory in its place. Where the site's answer is about the
  file and gives no module (404, or any status but 401, 403 and 5xx; a
  file that is no module), psicl logs once that fuel is not kept up and
  asks nobody again in that run. Where the fetch got no answer about the
  file (the sign-in not taken, 401 or 403, 5xx, the node not reached)
  psicl logs that once and asks again at each transaction. What the
  plugins add leads the transaction; where it holds an account-control
  service's action, none of it does and the log names the service.
  Where a network bills and fuel is not kept up, an account that only
  ever uses psicl runs dry in the end (its transactions then fail with
  the kind `out-of-fuel`).
- **No hash to ask the node for**: a module is fetched each start; `cache/`
  only keeps what ran.
- Sign-in is by a key in the vault; the hand-off from a browser is not built.

## Where this has been run

**The terminal client's live drivers (`wallet_test.py`, `pty_test.py`,
`landing_many_apps.py`) have so far been run on macOS only** (arm64). What is written for
macOS alone has its other beside it: who a peer's program is (`vaultd.rs`: `LOCAL_PEERPID`
there, `SO_PEERCRED` and `/proc/<pid>/exe` on Linux), where a key's passphrase is kept
(`keep.rs`: the Keychain there, a file elsewhere) and what opens a browser (`signin.rs`:
`open` there, `xdg-open` elsewhere). Of the rest: the peer's uid is asked through tokio's
`UnixStream::peer_cred` (`SO_PEERCRED` on Linux, `getpeereid` on macOS:
`tokio/src/net/unix/ucred.rs`), the file modes and `symlink_metadata` are std's, `getuid` /
`setsid` / `dup2` are POSIX, and `pty_test.py` waits for a process with a pidfd where
there is no kqueue. psicl is in the CMake build: the `rust` step of the top CMakeLists.txt
builds it with `psibase` (one cargo command) and puts `vault.wasm` beside them, and ctest's
`rs-test-terminal` runs its tests with those of the crates the keys and names come from.
That unit entry runs in the Linux build; the live drivers have not run there. (Remove this
paragraph when they have.) On an x86 Linux server, from the repository's root,
with `external/psio` present (the CMake configure fetches it) and the rust targets
`wasm32-unknown-unknown` and `wasm32-wasip1` installed:

```
cargo build --release --manifest-path rust/Cargo.toml -p psicl          # no features
cargo test  --release --manifest-path rust/Cargo.toml -p psicl -p psibase_client_plugin -p psibase_broker -p psibase_vault
TARGET=$PWD/build-psicl rust/psicl/dev-build.sh /tmp/psicl-dev          # psicl, vault.wasm beside it, and the modules it lays out (none of `www`)
# Against a node. $NODE holds ./psinode, ./rust/release/psibase and ./share/psibase/packages
# (a build directory of this repository has them); --tcp needs PSIBASE_CA, the directory of
# the certificate authority tools/page-load/boot-chain.sh is given. No display is needed: the pty
# test makes its own pseudo-terminals. Each boots a chain of its own and ends it.
export PSICL=$PWD/build-psicl/rust/release/psicl PSICL_NODE=$NODE \
       PSICL_DEV=/tmp/psicl-dev/tokens PSICL_ECHO=/tmp/psicl-dev/echo PSICL_APPS=/tmp/psicl-dev
PSICL_PORT=8778 PSICL_CHAIN=/tmp/psicl-pty-chain  python3 rust/psicl/tests/pty_test.py
PSICL_PORT=8777 PSICL_CHAIN=/tmp/psicl-test-chain python3 rust/psicl/tests/wallet_test.py --tcp
PSICL_PORT=8777 PSICL_CHAIN=/tmp/psicl-test-chain PSICL_PRIVATE=1 python3 rust/psicl/tests/wallet_test.py --tcp
```

(`pty_test.py` uses `ps -o tty=`, `ps -o stat=` and `pgrep -P`, which procps has; Python 3.9
or later for `os.pidfd_open`.)

(On this line, the base, the two scripts of that block cannot run: see "Test". Both refuse
to start without the two modules of `www`, and `dev-build.sh` makes none here.)

## The broker process (stage 1 of "the terminal's host is a process of its own")

A signed-in user's `psicl open` (also `--headless`) is a TERMINAL of that user's broker
process, `psicl broker serve`, which it starts if none runs. The process holds the user's
lock, `<home>/<chain>/<user>/broker.lock`, listens on `<home>/broker/<digest>.sock` (the
digest is of the chain and the user: a socket's path is bounded at about 100 bytes, and
a home, a chain id and a name do not fit; the directory 0700, the socket 0600; the
peer's uid is checked before anything is read), and
runs the broker, the plugins and the views. The terminal sends keys, pointer presses and
its size and is sent composed screens; it runs no wasm. When its terminal has gone the
process stays for a grace (`$PSICL_BROKER_GRACE_MS`, 3000) and the next terminal finds it
warm: the same plugin instances, the same subscription at the node.
`psicl broker status | stop`.

- A terminal says, in its hello, what it would start a broker process with (the node,
  `--dev`, the `PSICL_*` variables, who is signed in). If the process that runs was started
  with something else: with no terminal attached it ends and a new one starts; with one
  attached the newcomer is refused in words that name the setting.
- `$PSICL_PASSPHRASE` of the terminal's process (or, where none is given, what that process
  keeps of passphrases psicl made: "The passphrase psicl keeps") goes in its hello, is held in the broker
  process's memory for that connection's questions only, and is gone with the connection.
  It is sent only where the directory and the socket are the user's alone; otherwise it is
  not sent and the key counts as locked for that terminal (it is asked).
- `--private` (or `$PSICL_PRIVATE` for every psicl of a script): a broker of the process's own, as before. A guest's session (nobody signed
  in) is always private. `psicl call` and `psicl session` are private too (until stage 3).
- If the broker process ends under a terminal, the terminal says so on the whole screen and
  starts another on Enter; `--headless` ends with the sentence.
- The broker process is no terminal's. The terminal that starts it is only the first to
  need it: the process is started in a session of its own (`setsid`), with no controlling
  terminal, its input nothing and its error stream its log, `<home>/broker/<digest>.log`
  (0600; what the process itself says when it fails, never a passphrase or a token). A
  hang-up of the terminal that started it (its window closed), or that terminal's Ctrl-C,
  is not the process's to hear: another terminal attached to it goes on.
- An app that does not open (`psicl <app>` of an app with no client plugin, say) is said
  to the terminal that asked, in the words a `--private` psicl says, and that terminal
  ends; the process and its plugins stay for the next.
- What a plugin keeps only in memory lasts as long as the broker process, so longer than
  a terminal: a test that needs new plugin instances ends the process first
  (`psicl broker stop`; `User.new_session()` in `wallet_test.py`, used twice, each saying why).
- WHO CAN ATTACH (the trust boundary, plainly). Another USER of the machine cannot: the
  socket's directory is 0700 and the socket 0600, the process takes a connection only
  from its own uid, and a terminal attaches only to a process of its own uid. Another
  PROCESS OF THE SAME USER can: it can attach as a terminal and use the session (see what
  the user's apps show, and act where no question is asked), as a process of the same
  user can use an ssh-agent. The uid check is no more than that. The socket's directory
  (the user's, 0700) and the comparison of uids are the WHOLE of the boundary on who may
  attach: there is no other check, no secret a terminal must show, and nothing that tells
  one process of the user from another. While a terminal is
  attached, the broker process holds in memory the passphrase that terminal's process was
  given (`$PSICL_PASSPHRASE`, if any) for that connection, and the digest of the session's
  token it was started with (and, as every psicl of the session, the token itself, read
  from the home). The passphrase is sent only where the socket's directory is a directory
  (itself, never a link to one), the user's, 0700, and the socket the user's, 0600; the
  process looks at its directory the same way before it makes its socket there, and does
  not serve from a link or from somebody else's directory.
- EVERY TERMINAL OF THE USER is a terminal of the one process (stage 2b): a second, third
  `psicl open` attaches to it, and there is one instance of each plugin for all of them.
  What is ONE terminal's own, and never another's: its screen, its questions (a question
  is put before the terminal whose view's request led to it, and answered only there), and
  what it gave with its hello: `--yes`, `--at-least-block`, whether a browser may be opened
  for its sign-in (`--no-browser`, `--headless`; it is carried with the terminal to its
  sign-in screen, never in a variable of the process), the passphrase given beforehand
  (`$PSICL_PASSPHRASE`), and what it LENT of the passphrases psicl keeps. A terminal's
  passphrase, given or lent, is tried only for that terminal's own transaction and on its
  own sign-in screen, and is dropped when the terminal detaches.
- WHAT IS THE USER'S, NOT A TERMINAL'S: the vault's unlocked key. Once any terminal's
  passphrase has opened the key, it is open for the user (as with one terminal), and a
  transaction of another terminal that needs no question is signed. And A PASSPHRASE PSICL
  MADE AND KEEPS IS AVAILABLE TO EVERY TERMINAL OF THIS USER on this home: every terminal
  reads the same store and lends from it, so each opens the key unasked for its own
  transaction. "The key is locked: the OTHER terminal is asked, and this one's passphrase
  signs nothing for it" therefore holds only for passphrases that are TYPED or given
  (`$PSICL_PASSPHRASE`); for a key under a passphrase psicl keeps, no terminal of this user
  is asked.
- A TRANSACTION NO VIEW ASKED FOR IS NOT SIGNED (`driver.rs` `view_that_asked`; the
  browser host's `pageThatAsked`). A transaction is signed for the terminal whose view's
  own request, still open, is at the root of the chain of requests it belongs to (the
  broker's `root`). With none (a plugin acting on an event, a timer or its login; or the
  view's request has ended, its view or its terminal gone) it is refused before anything
  is packed, whatever it was sent with: asked about or not, with other plugins' word,
  with `--yes`; ONE kind is let through, by the next rule. The plugin gets
  `host: no view asked for this transaction: ` and then which condition of sending in
  the background failed (below); where the process's own record of the
  views' requests says the request is over, `host: the request of a view that this
  transaction answers is no longer open`. Nothing is packed, approved, kept or signed.
- THE ONE WAY THROUGH FOR IT IS SENDING IN THE BACKGROUND (`driver.rs` `in_background`,
  "When the user is asked" above). In a broker process the view that must be open is one
  that an ATTACHED terminal runs, and the transaction is THAT terminal's (the first that
  has the app's view): what its person gave or lent opens a locked key, as for its own
  transaction, and no other terminal's does. Nobody is asked anything for it, at any
  terminal: a key that stays locked refuses it. When its answer is known the person is
  TOLD at that terminal (`driver.rs` `acted`); if it has left since, at every terminal
  that is attached. The app's question
  (`host::background_ask`) is put at the terminal whose view's request the plugin serves
  when it asks, and at no other; it is over when that request ends or that terminal
  leaves, and then nothing is kept. A wake (`host::wake_at`) ends when the last terminal
  that has the app's view leaves.
- NOBODY TO ASK is not "no". A question no terminal's view asked for (a plugin acting on
  an event or a timer), or one asked for by a terminal that has left, is never put
  before another terminal. The plugin gets the host's OWN refusal, `needs-user:
  no-terminal: <sentence>` (kind `needs-user`; `Error::needed()` is none for it, which
  tells it from a decision that waits in an app's view), never `declined`: nobody was
  asked, so nobody said no. It consumes nothing (no question was shown, nothing was
  approved or signed), and the same
  call made again for a terminal that is there is asked there. A terminal that leaves
  with a question open is answered the same way (also the question of a transaction
  that waits to be confirmed, and the passphrase of its key). The word is ONE constant, the library's
  `psibase_client_plugin::NO_TERMINAL`: psicl builds the refusal with
  `psibase_client_plugin::no_terminal(..)` and a plugin reads it with
  `Error::is_no_terminal()`; neither spells it. It is a prefix of the text today and
  becomes a kind of its own when the contract next changes (gofractally/psibase#2382).
  (A script's `psicl call` without `--yes`
  is as before: `declined: … run with --yes to give it`.)
- WAITS AND EXPIRIES. While a question is open on ANY terminal, the time a module has to
  answer another (120 s) and the fuel app's (8 s) do not run, for every terminal: a
  person's time is not a module's. What EXPIRES is never paused by a question, on any
  terminal: a request that waits for a decision in an app's presented view (30 minutes),
  an app's own request lifetimes (the plugin's clock), a sign-in link's countdown, a
  transaction's expiration. Each ends on real time whatever any terminal shows.

## Two psicl of one user on one home

The user's lock, `<home>/<chain>/<user>/broker.lock`, is held by the user's broker process
(or by a `--private` psicl that found it free). A second attended `psicl` while a terminal
is attached runs with a broker and plugin instances of its own, and says so on its title
bar: `bob (second view: separate from the first)`. `psicl call` and `psicl session` take
no lock.

A home has one session. When another process signs it out, or in (as anybody, or the
same user again), an attended `psicl` shows, on the whole screen and in its own colour,
`psicl: this home is now signed in as <user> (changed in another terminal).` and waits
for Enter. Until then no key or press reaches a view, a question or a command; an Enter
that was already on its way (within 0.7 s) does not count. On Enter the old session ends
with everything that was open in it (a transaction waiting for approval or for its key,
a half-typed command) and the terminal goes on as what the home says; `--headless` ends
there and prints the sentence. Tested by `wallet_test.py` C18 with two processes.

No psicl reads the session file on a clock to notice this. Whoever writes it (`psicl login`,
`psicl logout`, a terminal's own process after a sign-in or a sign-out) tells the home's
broker processes over their sockets, with a first record `session` that carries nothing;
each reads the file itself, and its terminals show the notice at once, with no key pressed.
A psicl with a broker of its own (`--private`, nobody signed in, a second view) has no socket
to be told on: it reads the file when its person next presses a key or the pointer, and shows
the notice then, before that key goes anywhere. A broker process does the same at a
terminal's key, for a word that did not reach it. And either reads the file where a
transaction reaches the key: nothing is signed for a session that is over.
