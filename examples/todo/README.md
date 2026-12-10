# To do: a first psibase app

A to-do list. Each person has their own list. They can add an item, mark it
done, and remove it. Nobody can read or change another person's list.

It is small on purpose. It has one example of each kind of code an app can
have, and every source file explains what it is, why it exists, and what
would go wrong without it. Read it, run it, change it, and make it yours.

You can copy this directory out of the psibase repository. It refers to
nothing beside itself.

- [The parts](#the-parts)
- [Before you start](#before-you-start)
- [1. Start a chain on your computer](#1-start-a-chain-on-your-computer)
- [2. Choose the app's account](#2-choose-the-apps-account)
- [3. Build](#3-build)
- [4. Deploy](#4-deploy)
- [5. Use it in a browser](#5-use-it-in-a-browser)
- [6. Use it in a terminal](#6-use-it-in-a-terminal)
- [7. Change something and deploy again](#7-change-something-and-deploy-again)
- [8. Roll back](#8-roll-back)
- [How it works](#how-it-works)
- [Common mistakes](#common-mistakes)
- [What a project outside the repository needs](#what-a-project-outside-the-repository-needs)
- [What was run](#what-was-run)

## The parts

An app is an **account** on the chain. The account holds code and files:

| Part | What it is | Where it runs | Source |
|---|---|---|---|
| **Service** | The rules and the data. Its actions are the only way the list changes. | On the chain, in every node | [`service/src/lib.rs`](service/src/lib.rs) |
| **Query service** | Answers "what is on my list?". Refuses anyone but the owner. | On the node that is asked. Its account is the app's with `+1`. | [`query/src/lib.rs`](query/src/lib.rs) |
| **Index service** | Not on the chain yet for ordinary apps. See [below](#the-index-service-not-built-yet). | Its account would be the app's with `+2`. | none |
| **Client plugin** | The app's logic on your own device: turns "add this" into an action. | In the browser and in the terminal: the same file | [`client-plugin/src/lib.rs`](client-plugin/src/lib.rs) |
| **Terminal view** | The list as a text screen. | In the terminal client | [`cli/src/lib.rs`](cli/src/lib.rs) |
| **Site** | One web page. | In the browser | [`site/index.html`](site/index.html), [`site/src/todo.ts`](site/src/todo.ts) |

The folder:

```
todo/
  app.json            the app's account name, and what the folder to deploy holds
  build.sh            builds everything; ./build.sh test runs every test
  Cargo.toml          the Rust workspace, and the package description
  service/            the service              -> service.wasm
    src/lib.rs          the table, the three actions, the events
    src/tests.rs        tests on a simulated chain
  query/              the query service        -> query.wasm
  client-plugin/      the client plugin        -> client-plugin.wasm
    api/src/lib.rs      its interface: what a view can ask of it
    src/lib.rs          the plugin
    tests/host.rs       tests with a played host
  cli/                the terminal view        -> cli.wasm
    src/lib.rs
    tests/screen.rs     tests of the screen
  site/               the page
    index.html  style.css  src/todo.ts
  tools/              two small scripts build.sh uses
```

`./build.sh` makes `todo.app/`, the folder to deploy:

```
todo.app/
  app.json
  service.wasm.br       the service, compressed
  query.wasm.br         the query service
  client-plugin.wasm
  cli.wasm
  site/index.html  site/style.css  site/todo.js
```

How a press of **Add** travels:

```
page  ->  client plugin  ->  host (signs)  ->  node  ->  service  ->  table
```

How the list comes back:

```
page  ->  client plugin  ->  host (adds your session)  ->  node  ->  query service  ->  table
```

The page never talks to the chain. It only talks to the client plugin.

## Before you start

You need:

1. **Rust**, with two targets:

   ```sh
   rustup target add wasm32-wasip1 wasm32-unknown-unknown
   ```

2. **Node.js 22** and npm.

3. **A psibase checkout that has been built.** Today the app is built
   against the psibase source, not against released packages
   ([why](#what-a-project-outside-the-repository-needs)). The build of
   psibase also gives you the tools used below: the node, `psibase`,
   `cargo-psibase`, `psitest`. Build psibase as its own README says. Then
   build the node that step 1 starts, in the build tree:

   ```sh
   ctest -R 'rust-node-build-node$'
   ```

   Tell the app where they are. Inside the psibase repository
   `PSIBASE_SRC` is found by itself:

   ```sh
   export PSIBASE_SRC=/path/to/psibase            # the checkout
   export PSIBASE_BUILD=/path/to/psibase-build    # its build tree
   ```

## 1. Start a chain on your computer

The psibase checkout has a script that starts one node, boots a development
chain with the network's own apps on it, and turns on sign-up:

```sh
PSIBASE_HOST=mynet.localhost PSIBASE_CA=$HOME/.psibase-dev-ca \
    $PSIBASE_SRC/tools/apps-demo/demo-chain.sh $PSIBASE_BUILD 8911 /tmp/mynet
```

- `mynet.localhost` is the name of your network. Any name under `.localhost`
  reaches your own computer. Give every chain you start a new name: a browser
  keeps passkeys by name.
- `8911` is the port. `/tmp/mynet` is where the chain is kept; it must not
  exist yet.
- The script prints the addresses, and how to stop the node:
  `kill $(cat /tmp/mynet/psinode.pid)`.

A browser signs in with a passkey, and passkeys need `https`. The script
makes the certificate from a certificate authority in `~/.psibase-dev-ca`
(`ca.pem`, `ca.key`) that your system must trust. If you have none yet
(**these three commands were not run for this README**; the computer it was
written on already had one):

```sh
mkdir -p ~/.psibase-dev-ca && cd ~/.psibase-dev-ca
openssl ecparam -name prime256v1 -genkey -noout -out ca.key
openssl req -x509 -new -key ca.key -days 825 -subj "/CN=psibase dev CA" -out ca.pem
# then tell your system to trust ca.pem (macOS: Keychain Access; Linux: update-ca-certificates)
```

Open `https://www.mynet.localhost:8911/`. That is the network's landing
page. You will make your own account there in step 5.

## 2. Choose the app's account

An app runs as an account. The name of the account is the name of the app's
host: the account `todo` is served at `todo.<your network>`.

Open [`app.json`](app.json) and change one line:

```json
"account": "todo",
```

That is the only place. `./build.sh` carries the name to the three lines
that are compiled with it (each is marked `ACCOUNT`). Everything else learns
the name when it runs: the client plugin and the views are told by their
host, and the page takes it from its own address.

Rules for a name: lower-case letters, digits and `-`; it starts with a
letter; at most 18 characters. Choose one nobody has taken on your chain.

## 3. Build

```sh
./build.sh
```

It prints the files of `todo.app/` when it is done. The first build takes
several minutes: it compiles the psibase crates.

Run the tests (no node is needed):

```sh
./build.sh test
```

## 4. Deploy

There are two ways. The first works today. The second is the one this folder
is made for, and its commands are not final.

### Today: install the package

`./build.sh` also made a package, `Todo.psi`: one file with the two services,
the site and the site's settings. Install it over the node's own socket:

```sh
$PSIBASE_BUILD/rust/release/psibase install \
    -a http://mynet.localhost/ --proxy unix:/tmp/mynet/socket \
    --package-source $PSIBASE_BUILD/share/psibase/packages \
    -y target/wasm32-wasip1/release/packages/Todo.psi
```

It answers `Install Todo-0.1.0`. This one step:

1. creates the app's account (`todo`) and its query service's (`todo+1`);
2. sets the code of both;
3. stores the site's files under the account;
4. sets the site's content policy.

You do not make the app's account yourself here: the install makes it, owned
by whoever installs (on a development chain: `root`, which needs no key
there). A development chain is not a public chain. Never expose it.

### With the Files app: deploy the folder (to be completed)

**Placeholder.** The design
([gofractally/psibase#2482](https://github.com/gofractally/psibase/issues/2482))
is that you make the app's account yourself, upload `todo.app/` to that
account's files, and press **Deploy as site**: one transaction that sets the
code of the account and of `+1` from the folder's files, and points the
account's site at the folder. That flow is being built. When it exists, its
exact commands go here:

```sh
# 1. make the app's account and sign in as it      (to be filled in)
# 2. upload todo.app/ to the account's files       (to be filled in)
# 3. deploy                                        (to be filled in)
```

Nothing in this section was run.

## 5. Use it in a browser

1. Open `https://www.mynet.localhost:8911/` and press **Sign in**. Choose
   the development sign-in, choose a name, and make the passkey. You come back
   signed in.
2. Open `https://todo.mynet.localhost:8911/`. The first time, the network
   asks which account to open the app as: press **Continue as** your name.
3. Type something into **What needs doing?** and press **Add**.
4. Tick an item to mark it done. Press **Remove** to remove it.

Each change shows "Working…" and then a sentence, once it is in a block.
Load the page again: the list is still there. It is the chain's, not the
page's.

**Privacy, seen from outside.** Make a second account in another browser
profile and open the app: the list is empty. The chain itself refuses the
first account's list to the second, whatever page asks
(`this list is private: only its owner may read it`).

**In the network's home page (the dock).** `https://home.mynet.localhost:8911/`
shows the network's apps in frames beside a list. The page needs nothing more
to run there: its content policy allows the frame, it reaches its plugin
through the page library, and it hides its own account line (`data-dock-hide`).
But the home page shows only the apps of its own list
(`rust/psibase_client_plugin/apps.txt` in the psibase checkout). An app on an
account that is not on that list is named with a link to its own tab. To see
this app in the dock, add a line for your account to that file and build
psibase again:

```
todo | To do | A list of things to do, private to you.
```

## 6. Use it in a terminal

The terminal client is `clpsi`. It loads the same client plugin as the
browser, and the app's terminal view. Build it once from the checkout:

```sh
cd $PSIBASE_SRC/rust
CARGO_TARGET_DIR=$PSIBASE_BUILD/rust cargo build --release -p clpsi
CARGO_TARGET_DIR=$PSIBASE_BUILD/rust cargo build --release -p psibase_vault --target wasm32-unknown-unknown
cp $PSIBASE_BUILD/rust/wasm32-unknown-unknown/release/psibase_vault.wasm $PSIBASE_BUILD/rust/release/vault.wasm
```

A terminal signs with a key it holds. This makes an account `walt` with such
a key, gives it fuel, and signs in. (An account made in the browser can also
be handed to the terminal, by `clpsi` and "Sign in" there; that way was
**not run** for this README.)

```sh
export CLPSI_HOME=/tmp/mynet-walt CLPSI_PASSPHRASE=demo CLPSI_PASSPHRASE_STORE=file
mkdir -p $CLPSI_HOME
alias clpsi="$PSIBASE_BUILD/rust/release/clpsi -a https://mynet.localhost:8911 --cacert $HOME/.psibase-dev-ca/ca.pem"
alias psibase="$PSIBASE_BUILD/rust/release/psibase"
API="-a http://mynet.localhost/ --proxy unix:/tmp/mynet/socket"

clpsi key generate walt > $CLPSI_HOME/walt.pub
psibase create -k $CLPSI_HOME/walt.pub walt $API
echo '[{"sender":"prod","service":"genesis","method":"set_sponsor","data":{"account":"prod","enabled":true}}]' | psibase push - $API
echo '[{"sender":"prod","service":"genesis","method":"welcome","data":{"account":"walt"}}]' | psibase push - $API
clpsi login walt
```

Now use the app:

```
$ clpsi todo list
Nothing to do. Add something: clpsi <app> add "Buy milk"

$ clpsi todo add "Buy milk"
Added "Buy milk" to your to-do list
clpsi: applied in block 103

$ clpsi todo add "Call mum"
Added "Call mum" to your to-do list

$ clpsi todo done 1
Marked item 1 as done

$ clpsi todo list
  1  [x] Buy milk
  2  [ ] Call mum

$ clpsi todo remove 2
Removed item 2 from your to-do list
```

`clpsi todo` alone opens the full-screen view:

```
 clpsi  todo │ walt @ mynet.localhost                 ● live #109
To do

▸ [x] Buy milk
  [ ] Water the plants

  Added "Water the plants" to your to-do list

 a add   Space done   x remove   ↑↓ move   Esc … Ctrl-C leaves
```

A second account made the same way (`wendy`) starts with an empty list and
never sees `walt`'s.

Two more commands worth knowing:

```sh
clpsi describe todo                      # the plugin's methods and events, from its schema
clpsi --dev todo=site/dist todo list     # run the plugin and view from your build, before installing
```

## 7. Change something and deploy again

1. Change something. For example, in [`site/index.html`](site/index.html),
   change the placeholder `What needs doing?`; or in
   [`client-plugin/src/lib.rs`](client-plugin/src/lib.rs), change a sentence.
2. Build again:

   ```sh
   ./build.sh
   ```

3. Install again. The version did not change, so say `--reinstall`:

   ```sh
   $PSIBASE_BUILD/rust/release/psibase install \
       -a http://mynet.localhost/ --proxy unix:/tmp/mynet/socket \
       --package-source $PSIBASE_BUILD/share/psibase/packages \
       -y --reinstall target/wasm32-wasip1/release/packages/Todo.psi
   ```

   It answers `Reinstall Todo 0.1.0`.
4. Load the page again.

The tables are not touched: everybody's list is as it was. That is also why
a table's number and key must never change once the app is in use.

For a real release, raise `version` in [`Cargo.toml`](Cargo.toml)
(`[workspace.package]`) instead of using `--reinstall` (not run here).

## 8. Roll back

**With a package** there is no "undo". You roll back by installing the
earlier build again:

```sh
git checkout <the earlier commit>
./build.sh
# the same install command as in step 7, with --reinstall
```

(These were not run as a roll-back; they are step 7's commands.)

**With the folder deploy** (to be completed with step 4): the account's site
is a name that points at a folder. Rolling back is pointing it at the
earlier folder again, which also sets the earlier code. Keep the folders of
your releases.

Either way a roll-back changes code, not data. Rows written by the newer
code stay. If a release changed what a row means, the older code must still
be able to read it: plan that before you release.

## How it works

### The service

[`service/src/lib.rs`](service/src/lib.rs)

- **One table**, `Item { owner, id, text, done }`. Its key is
  `(owner, id)`, so one person's items lie together.
- **Three actions**: `add(text)`, `done(id)`, `remove(id)`.
- **Who is acting** is `get_sender()`: the account that signed the
  transaction. No action takes an "owner" argument. That is the whole of
  "nobody can touch my item": there is no way to name somebody else's.
- **`remove` deletes the row.** The chain keeps only what an action will
  read again. What is left of a removed item is an event that says so.
- **Events** (`added`, `finished`, `removed`) go to the owner only, and
  carry no text.
- **Every input has a limit.** An item's text is at most 120 bytes.

### The query service

[`query/src/lib.rs`](query/src/lib.rs)

- It runs on the account `<app>+1` and answers requests to
  `https://<app>.<network>/graphql`.
- It has one query: `items(owner, first, after, last, before)`.
- **Privacy is one comparison.** The node tells the query who is asking
  (`user`: the account of the request's session, or nobody). The query
  answers only when `user` is `owner`. A page cannot set `user`; the node
  does, after checking the session.
- A list is always returned in pages, at most 100 items at a time.

Try it. Signed in as nobody, this is refused:

```sh
curl --cacert ~/.psibase-dev-ca/ca.pem --resolve todo.mynet.localhost:8911:127.0.0.1 \
    https://todo.mynet.localhost:8911/graphql \
    -H 'Content-Type: application/graphql' \
    -d '{ items(owner: "walt") { edges { node { id text done } } } }'
```

```
{"error":"sign-in required"}
```

That answer is the node's: a chain started as in step 1 turns away every
visitor who is not signed in, before the query runs. Signed in as somebody
else, the query itself answers:

```
{"data":null,"errors":[{"message":"this list is private: only its owner may read it", ...}]}
```

### The index service (not built yet)

**Placeholder.** The deploy design
([gofractally/psibase#2482](https://github.com/gofractally/psibase/issues/2482))
gives an app a third kind of chain code: index services on the accounts
`<app>+2`, `<app>+3`, and so on, deployed from `index-2.wasm.br` and so on.
An index service would follow the service's events and keep tables of its
own for questions the service has no need to answer: for this app, the
items you finished and removed.

The chain this example was written against has no index service that an
ordinary app can deploy, so there is no code for it here and `app.json`
names none. When it exists, this section becomes its how-to, with an
`index/` crate and `index-2.wasm.br` in `todo.app/`.

### The client plugin

[`client-plugin/api/src/lib.rs`](client-plugin/api/src/lib.rs) (its interface),
[`client-plugin/src/lib.rs`](client-plugin/src/lib.rs)

- One wasm file, loaded by the browser and by the terminal client alike.
- **For the app's own views:** `items(page)`, `add(text)`, `done(id)`,
  `remove(id)`. Each command sends one transaction and answers with a plain
  sentence: `Added "Buy milk" to your to-do list`.
- **For another app:** `add_to(tx, text)` adds the action to a transaction
  the other app opened, and returns what it means in words: `Add "Collect
  the parcel" to your to-do list`. See
  [Asking another app](#asking-another-app).
- **For a command line:** `cmd_list`, `cmd_add`, `cmd_done`, `cmd_remove`.
- It checks **who is asking** before every answer: the host stamps each
  message with its sender, and the plugin refuses the list to anything but
  this app's own view.
- It holds no key and no session. The host signs.

### The terminal view

[`cli/src/lib.rs`](cli/src/lib.rs)

- Draws the list as text and turns keys into calls of the client plugin.
- It can reach nothing else. It is the page, with other drawing.

### The site

[`site/index.html`](site/index.html), [`site/src/todo.ts`](site/src/todo.ts),
[`site/style.css`](site/style.css)

- Plain HTML, CSS and TypeScript. No framework and no bundler.
- The page library is not part of the project: every network serves it at
  `/common/common-lib.js`.
- The page calls `clientPlugin()` and nothing else. It has no `fetch`.
- It shows a change only after the transaction is in a block.

### `app.json`

| Field | Meaning |
|---|---|
| `account` | The account the app runs as. **The one place to change it.** |
| `name`, `description` | What people are shown. |
| `code` | Which file is the code of which account: `""` is the account itself, `"+1"` its query service. |
| `client-plugin`, `cli` | The client plugin and the terminal view. |
| `site` | The folder of pages, and the site's settings. `content-policy` lets the network's home page show the app in a frame. |
| `dependencies` | The accounts this app needs on the chain, and why. |

The format follows the deploy design
([gofractally/psibase#2482](https://github.com/gofractally/psibase/issues/2482))
and will change with it.

### Asking another app

Another app may want to put something on your list ("remind me to collect
this parcel"). It never builds this app's action itself. Its plugin opens a
transaction and asks this app's plugin: `add_to(tx, text)`. This plugin adds
its own action and says in words what it added. The other app sends the
transaction, and the person is asked before it is signed.

Only `add` is offered. `done` and `remove` need an item's number, and the
numbers are part of the private list.

This example stops there. A full app would keep a record of the request and
ask the person on a page of its own; the psibase repository describes that
flow in `.claude/skills/psibase-app/SKILL.md`, "Asking another app for
something".

## Common mistakes

- **Installing a second copy on one chain.** The package is called `Todo`
  whatever the account. A chain that already has a `Todo` answers
  `Nothing to install.` Give your copy its own `package-name` in
  [`Cargo.toml`](Cargo.toml) (and in the tests' `packages("Todo")`), or use
  another chain.
- **Changing the account name in the source.** Change `app.json` only; the
  lines marked `ACCOUNT` are rewritten by `./build.sh`.
- **Trusting an argument for "who".** `get_sender()` in the service and
  `user` in the query service are the only things that say who is acting.
  An `owner` argument that an action believes is a hole.
- **Returning a whole table.** Every list is a page with a size. A query or
  an action whose work grows with the data will one day be too slow, and
  somebody else can make that day come.
- **Keeping rows nobody reads.** A "removed" flag keeps the row for good.
  Delete the row and emit an event.
- **Changing a table after it is in use.** Never change a table's `index`
  number or its key. Rows stored under the old key are not found again.
- **Putting private data in an event.** An event is stored outside the
  tables. The query service guards the tables only.
- **Calling the chain from the page.** A page that uses `fetch` for the
  app's data has stepped around the client plugin, and it will not work in
  the terminal or in the dock.
- **Building text into HTML.** An item's text is whatever somebody typed.
  The page uses `textContent`.
- **Showing a change before it happened.** A command resolves when its
  transaction is in a block. Until then the page says "Working…".

## What a project outside the repository needs

This directory builds anywhere on your disk, but **not yet with released
tools alone**. What stands in the way, and how the build gets past it today:

| The app needs | How it is named here | Today |
|---|---|---|
| The service crates `psibase`, `psibase_macros`, `psibase_service` | `Cargo.toml`: `psibase = "0.29.0"` and so on | crates.io has a 0.29.0 of each, but that one packs records with `fracpack`; this app (and the tree it was written against) uses `psio`. The version this app needs is in the psibase repository only. |
| `psio` (how a record becomes bytes) | `psio = "0.1.0"` | Not on crates.io. The psibase build fetches it into `external/psio` of the checkout. |
| `psibase_client_plugin` (the client plugin and the terminal view) | `psibase_client_plugin = "0.29.0"` | Not on crates.io. It is `rust/psibase_client_plugin` of the checkout. |
| `cargo-psibase`, `psitest` (build a package, run service tests) | found on `PATH` | Built by the psibase build. The released `cargo-psibase` goes with the released crates. |
| The page library | imported by the page from `/common/common-lib.js` | Nothing to install: every network serves it. The few types the page uses are declared in [`site/src/common-lib.d.ts`](site/src/common-lib.d.ts). |
| The plugin toolchain | plain `cargo build --target wasm32-wasip1` | Nothing more. A client plugin is a plain wasm module: no component tooling. |
| The terminal client `clpsi` | used only to run the app | Built from `rust/clpsi` of the checkout. |

So `Cargo.toml` names each crate the way an outside project will, by name and
version, and `./build.sh` writes `.cargo/config.toml` with a `[patch.crates-io]`
line for each, pointing into `$PSIBASE_SRC`. When the crates are released,
delete that step from [`tools/configure.mjs`](tools/configure.mjs) and nothing
else changes.

The account name has one more limit worth knowing. `#[psibase::service(name = "...")]`
accepts only a text written in place, and a package's `postinstall` is plain
TOML. So three lines carry the name at compile time, and `./build.sh` rewrites
them from `app.json`. Nothing else in the source names the account.

## What was run

Everything in this README was run on macOS (Apple silicon) against the psibase
branch `bytemaster/head` at commit `3f0d6e7e65`, with the node `psinode-rs`,
except what is marked "not run". In detail:

- `./build.sh` and `./build.sh test`, in the repository and in a copy of this
  directory outside it with `"account": "mytasks"`.
- Step 1, with the names `tda.localhost` and `tdb.localhost` on port 8911.
- Step 4, "Today": the install, for the account `todo` on one chain and for
  `mytasks` on another.
- Step 5, by a script that drives a real browser as a new person would
  ([`test/browser.mjs`](test/browser.mjs)): sign-up at the landing page, the
  app on its own host, a second account, and the dock. The dock step was run
  with the line for `todo` added to the dock's list in the checkout (see
  step 5); without it the dock answers `"todo" is not one of the apps here`.
- Step 6, as written, for two accounts.
- Step 7's reinstall. Both accounts' lists were unchanged after it.

Not run: the commands that make a certificate authority (step 1); the folder
deploy (step 4, second part) and the roll-back by it (step 8); a roll-back by
installing an earlier build (the same command as step 7); raising the
package's version; the hand-over of a browser account to the terminal;
anything on Linux, or in Safari or Firefox.

`test/browser.mjs` is the page's test. It needs a running chain with the app
installed, Chromium, and the psibase checkout's `packages/user/Home/ui/e2e/lib.mjs`
beside it:

```sh
mkdir /tmp/todo-e2e && cd /tmp/todo-e2e && npm init -y && npm install playwright-core
cp $PSIBASE_SRC/packages/user/Home/ui/e2e/lib.mjs .
cp /path/to/todo/test/browser.mjs .
PSIBASE_HOST=mynet.localhost NODE_EXTRA_CA_CERTS=$HOME/.psibase-dev-ca/ca.pem \
    SHOTS=/tmp/todo-e2e/shots APP=todo node browser.mjs 8911
```
