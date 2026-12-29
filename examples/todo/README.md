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
| **Site** | One web page. | In the browser | [`site/index.html`](site/index.html), [`ui/src/todo.ts`](ui/src/todo.ts) |

The folder:

```
todo/
  psibase.json        the manifest: the app's account, which file is the code of which account
  profile.json        the app's name, one line about it, its links
  terms-of-service.md
  appstore/listing.md the store's description
  build.sh            builds everything; ./build.sh test runs every test
  Cargo.toml          the Rust workspace, and the package description
  service/            the service              -> server/todo.wasm
    src/lib.rs          the table, the three actions, the events
    src/tests.rs        tests on a simulated chain
  query/              the query service        -> server/todo-query.wasm
  client-plugin/      the client plugin        -> client/client-plugin.wasm.br
    api/src/lib.rs      its interface: what a view can ask of it
    src/lib.rs          the plugin
    tests/host.rs       tests with a played host
  cli/                the terminal view        -> cli/cli.wasm.br
    src/lib.rs
    tests/screen.rs     tests of the screen
  site/               the page, carried as it is  -> site/
    index.html  style.css
  ui/                 what the page's script is made from -> site/app.js
    src/todo.ts
  app.toml            the same parts, described for a build that reads it
  tools/              two small scripts build.sh uses
```

`./build.sh` makes `todo.app/`, the folder to deploy. It is laid out by
where each part runs:

```
todo.app/
  psibase.json              what the folder is
  profile.json
  terms-of-service.md
  appstore/listing.md
  server/                   runs on the chain
    todo.wasm               the service: the code of the account
    todo.schema.json        its schema: actions, events, tables
    todo-query.wasm         the query service: the code of the account +1
    todo-query.schema.json
  client/
    client-plugin.wasm.br   runs in the browser (and under psicl)
  cli/
    cli.wasm.br             the terminal view: runs under psicl
  site/                     the pages
    index.html  style.css   the project's site/
    app.js                  the page's script
    _csp                    the site's content policy
```

The whole folder becomes the account's site. A page's address is looked up
under `site/` (`/` is `site/index.html`); `/server/…`, `/client/…`,
`/cli/…`, `/appstore/…`, `/psibase.json`, `/profile.json` and
`/terms-of-service.md` are served from their own places, so a page can
never stand in for one of them. The plugin and the terminal view are
stored compressed (`.br`) and asked for without it
(`/client/client-plugin.wasm`).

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
   `cargo-psibase`, `psitest`. Build psibase as its own README says: with
   the default tester (`-DPSIBASE_TESTER=rust`) `ninja` also builds the
   node that step 1 starts, and no other step is needed.

   Tell the app where they are. Inside the psibase repository
   `PSIBASE_SRC` is found by itself:

   ```sh
   export PSIBASE_SRC=/path/to/psibase            # the checkout
   export PSIBASE_BUILD=/path/to/psibase-build    # its build tree
   ```

## 1. Start a chain on your computer

The psibase checkout has a script that starts one node and boots a
development chain with the network's own apps on it:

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

Open `https://home.mynet.localhost:8911/`. That is the network's front
page (the network's bare address, `https://mynet.localhost:8911/`, leads
there too). You will sign in there in step 5.

## 2. Choose the app's account

An app runs as an account. The name of the account is the name of the app's
host: the account `todo` is served at `todo.<your network>`.

Open [`psibase.json`](psibase.json) and change one line:

```json
"account": "todo",
```

That is the only place. `./build.sh` carries the name to the two lines
that are compiled with it (each is marked `ACCOUNT`). Everything else learns
the name when it runs: the client plugin and the views are told by their
host, and the page takes it from its own address.

Rules for a name: lower-case letters, digits and `-`; it starts with a
letter; at most 18 characters. Choose one nobody has taken on your chain.
On a network where you are not the operator, an account a person makes has
a name of 8 characters or more: `todo` is for the chain on your own
computer.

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

An app is deployed as a folder: you upload `todo.app/` to the files of the
app's account, and one transaction sets the account's code from it and
points the account's site at it. The folder keeps its name in the account's
files, so an earlier one can be deployed again.

THESE STEPS ARE FOR THE CHAIN OF STEP 1, on your own computer: they reach
the node through its socket, make an account that needs no key (`-i`), and
take fuel from that chain's treasury. On a network that asks everybody to
sign in, where you have an account and no access to the node, the route is
another: a key for the app's account, a token, fuel from your own tokens.
It is written out, command by command, in the psibase checkout:
`packages/user/Ipfs/APP.md`, "Publish and upgrade your own app on a
production chain".

Two short names for the commands below (step 1's host and directory):

```sh
alias psibase="$PSIBASE_BUILD/rust/release/psibase"
NODE="-a http://mynet.localhost/ --proxy unix:/tmp/mynet/socket"
```

1. **Make the app's account.** `-i` makes an account that needs no key:
   for a chain on your own computer only.

   ```sh
   psibase create -i todo $NODE
   ```

2. **Give it fuel.** Storing files and setting code is paid for by the
   account, and a new account has nothing. On the chain of step 1 the
   treasury gives it some:

   ```sh
   PSIBASE_HOST=mynet.localhost $PSIBASE_SRC/tools/apps-demo/fuel.sh $PSIBASE_BUILD /tmp/mynet todo
   ```

   Without this step the upload stops with
   `todo has insufficient resource balance`.

3. **Keep the build as a release.** Each release gets a directory of its
   own, so that you can go back to it:

   ```sh
   cp -R todo.app todo-1
   ```

4. **Upload it.** It becomes the folder `/todo-1` of the account's files.
   Only what the chain does not have yet is sent.

   ```sh
   psibase files upload ./todo-1 -S todo $NODE
   ```

   ```
   ./todo-1: 14 files, 1422464 bytes, folder id bafybeicqxl…
   psibase.json: an app folder of todo; code files, stored where a transaction can read them: server/todo.wasm, server/todo-query.wasm
   to upload (nothing is sent yet): 15 of 15 chunks (1422464 of 1422464 bytes), 1 file trees, 6 folders
   Uploaded. todo/todo-1 is now folder bafybeicqxl…
   ```

   If it fails, its last lines say `UPLOAD FAILED` and what was stored.

5. **Deploy it.** One transaction:

   ```sh
   psibase files deploy ./todo-1 -S todo $NODE
   ```

   ```
   todo deployed from todo/todo-1 (folder bafybeicqxl…), in one transaction
     code   todo: set from server/todo.wasm (f9b16126…)
     code   todo+1: set from server/todo-query.wasm (184bccd6…)
     site   todo/site is now this folder: its pages are under site/, the rest is served from its own place
     at     http://todo.mynet.localhost/
            (a node that asks who is asking answers 401 to a fetch with no session: open it in a browser and sign in)
     note   5 dependencies are listed in psibase.json; nothing checks them yet
   ```

   The first deploy also makes the account `todo+1` and names it as the
   one that answers requests to the app's host.

6. **List it in the app store** (on a chain that has the store, the
   package `AppStore`). Once: a later deploy of a listed app carries its
   listing by itself, and says so in a line that begins `store`.

   ```sh
   psibase files list ./todo-1 -S todo $NODE
   ```

   ```
   To do: todo is listed in the app store from todo/site (productivity)
   ```

   The listing is part of the folder: [`profile.json`](profile.json) (the
   name, a summary, the category, a link to the source),
   [`appstore/`](appstore) (the description in markdown, the icon, a
   banner, the screenshots) and [`terms-of-service.md`](terms-of-service.md).
   The format is in the psibase checkout: `packages/user/AppStore/STORE.md`
   and, for the pictures, `ICONS.md` beside it.

The app is live at `https://todo.mynet.localhost:8911/`.

What to know:

- **Code and pages change together or not at all.** If anything in the
  transaction is refused, nothing changed.
- **`deploy` deploys what is on your disk.** It refuses unless the folder in
  the account's files is exactly the directory you name. (`deploy --stored
  /todo-1` deploys a folder that is already in the account's files, with no
  directory: step 8.)
- **Each code file has its schema beside it** (`server/todo.schema.json`).
  The build takes it from what `cargo psibase` made with the service; a
  deploy refuses a code file without one.
- **Only the app's own account can deploy it.** The account is in
  `psibase.json`, and the code only runs as that account.
- **Code under `server/` is plain `.wasm` for now.** A `.wasm.br` there is
  refused. The plugin and the terminal view are `.br` already. Compressed code is coming
  ([gofractally/psibase#2480](https://github.com/gofractally/psibase/issues/2480)).
- **Anyone can check what they are served.** Every change of an account's
  code and of its site is recorded as an event with a proof: the hash of the
  code, the id of the site's folder. Code and pages are named by their
  content, so a client that holds that proof can check each wasm and each
  page it is given, from any node, against the chain. A second event is there
  so that an open page can be told that a new version is live.
- **`psibase push` with JSON arguments does not know this app's actions.**
  It says `no schema is registered for todo`: a deploy carries the schema
  in the folder and registers none yet. The page, the client plugin and the terminal do not need one;
  they pack an action's arguments themselves. (Interim: until the deploy
  carries a schema, use the app's own clients to send its actions.)

## 5. Use it in a browser

1. Make an account to sign in as. On the chain of step 1 the command line
   makes it, with a key that you keep (`psibase` and `$NODE` are step 4's;
   the last command gives the account fuel, as step 4 gave the app's):

   ```sh
   psibase key generate -o /tmp/mynet/alice.key
   psibase create -k /tmp/mynet/alice.key alice $NODE
   PSIBASE_HOST=mynet.localhost $PSIBASE_SRC/tools/apps-demo/fuel.sh $PSIBASE_BUILD /tmp/mynet alice
   ```

2. Open `https://home.mynet.localhost:8911/` and press **Sign in**. Type the
   account's name and press **Log in**. Your device has no passkey for this
   account; when that is known, the page asks "Is it yours?": press **Sign
   in with a key file**. The page asks your device for a passkey for this
   browser (and has one made if there is none), then for the key: give it
   the one line of `/tmp/mynet/alice.key`. The key is checked against the
   network and kept in this browser. (**This step and the one before it
   were written from the code of the command and of the sign-in page; they
   were not run for this README.**)
3. Open `https://todo.mynet.localhost:8911/`. The first time, the network
   asks which account to open the app as: press **Continue as** your name.
4. Type something into **What needs doing?** and press **Add**.
5. Tick an item to mark it done. Press **Remove** to remove it.

Each change shows "Working…" and then a sentence, once it is in a block.
Load the page again: the list is still there. It is the chain's, not the
page's.

**Privacy, seen from outside.** Make a second account the same way, sign in
as it in another browser profile and open the app: the list is empty. The chain itself refuses the
first account's list to the second, whatever page asks
(`this list is private: only its owner may read it`).

**In the network's home page (the dock).** `https://home.mynet.localhost:8911/`
shows the network's apps in frames beside a list. The page is written to run
there: its content policy allows the frame, it reaches its plugin through
the page library, and it hides its own account line (`data-dock-hide`).
Which apps are in a person's dock is the app store's to say: the apps the
network adds for everybody, and the apps the person added from the store.
So list the app in the store (part 4, step 6) and add it there.
For an app that is not one of theirs the home page says so in a line (it
ends `is not one of your apps.`), and the app still runs on its own host.
(`rust/psibase_client_plugin/apps.txt` in the psibase checkout puts nothing
in a dock: it only gives some of the network's own apps the name a person
reads.)

## 6. Use it in a terminal

The terminal client is `psicl`. It loads the same client plugin as the
browser, and the app's terminal view. Build it once from the checkout:

```sh
cd $PSIBASE_SRC/rust
CARGO_TARGET_DIR=$PSIBASE_BUILD/rust cargo build --release -p psicl
CARGO_TARGET_DIR=$PSIBASE_BUILD/rust cargo build --release -p psibase_vault --target wasm32-unknown-unknown
cp $PSIBASE_BUILD/rust/wasm32-unknown-unknown/release/psibase_vault.wasm $PSIBASE_BUILD/rust/release/vault.wasm
```

A terminal signs with a key it holds. This makes an account `walt` with such
a key, gives it fuel, and signs in (`psibase` and `$NODE` are step 4's). (An account that is signed in
in a browser can also be handed to the terminal, by `psicl` and "Sign in"
there; that way was **not run** for this README.)

```sh
export PSICL_HOME=/tmp/mynet-walt PSICL_PASSPHRASE=demo PSICL_PASSPHRASE_STORE=file
mkdir -p $PSICL_HOME
alias psicl="$PSIBASE_BUILD/rust/release/psicl -a https://mynet.localhost:8911 --ca $HOME/.psibase-dev-ca"

psicl key generate walt > $PSICL_HOME/walt.pub
psibase create -k $PSICL_HOME/walt.pub walt $NODE
# (fuel for the account, from the treasury the first producer holds: `vserver` holds it for walt under its kind 31)
echo '[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":1,"from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},"to":{"trustee":"vserver","beneficiary":"walt","kind":31,"tag":"0"},"amount":{"value":1000000},"memo":"fuel","data":"","flags":0,"terms":0}}]' | psibase push - $NODE
psicl login walt
```

Now use the app:

```
$ psicl todo list
Nothing to do. Add something: psicl <app> add "Buy milk"

$ psicl todo add "Buy milk"
Added "Buy milk" to your to-do list
psicl: applied in block 103

$ psicl todo add "Call mum"
Added "Call mum" to your to-do list

$ psicl todo done 1
Marked item 1 as done

$ psicl todo list
  1  [x] Buy milk
  2  [ ] Call mum

$ psicl todo remove 2
Removed item 2 from your to-do list
```

`psicl todo` alone opens the full-screen view:

```
 psicl  todo │ walt @ mynet.localhost                 ● live #109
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
psicl describe todo                      # the plugin's methods and events, from its schema
psicl --dev todo=site/dist todo list     # run the plugin and view from your build, before deploying
```

## 7. Change something and deploy again

A new release is a new directory, uploaded under a new name.

**A change of a page only.** For example, in
[`site/index.html`](site/index.html), change the placeholder
`What needs doing?`.

```sh
./build.sh
cp -R todo.app todo-2
psibase files upload ./todo-2 -S todo $NODE
psibase files deploy ./todo-2 -S todo $NODE
```

```
to upload (nothing is sent yet): 1 of 15 chunks (2142 of 1422460 bytes), 0 file trees, 2 folders
…
todo deployed from todo/todo-2 (folder bafybeign6c…), in one transaction
  code   todo: unchanged, skipped (server/todo.wasm)
  code   todo+1: unchanged, skipped (server/todo-query.wasm)
  site   todo/site is now this folder: its pages are under site/, the rest is served from its own place
```

No code was set: the account already runs exactly those two files, so they
were not read, copied or paid for. Load the page again.

**A change of the service.** For example, in
[`service/src/lib.rs`](service/src/lib.rs), let an item be longer:
`pub const MAX_TEXT: usize = 200;`.

```sh
./build.sh
cp -R todo.app todo-3
psibase files upload ./todo-3 -S todo $NODE
psibase files deploy ./todo-3 -S todo $NODE
```

```
  code   todo: set from server/todo.wasm (8ab9e8a1…)
  code   todo+1: unchanged, skipped (server/todo-query.wasm)
  site   todo/site is now this folder: its pages are under site/, the rest is served from its own place
```

The service was set, and the site with it (the client plugin has the same
limit, so it changed too). An item of 133 bytes, refused before, is now
added.

The tables are not touched by a deploy: everybody's list is as it was. That
is also why a table's number and key must never change once the app is in
use.

## 8. Roll back

Every release is still in the account's files. List them, and deploy the
earlier one by its path there:

```sh
psibase files ls -S todo $NODE
psibase files deploy --stored /todo-2 -S todo $NODE
```

```
todo/: 4 entries, folder id bafybeib5n7…
  folder      1423658  bafybeicqxl…  todo-1/  (app folder)
  folder      1423654  bafybeign6c…  todo-2/  (app folder)
  folder      1423700  bafybeieqwl…  todo-3/  (app folder; kept at /site)
  …
todo deployed from todo/todo-2 (folder bafybeign6c…), in one transaction
  code   todo: set from server/todo.wasm (f9b16126…)
  code   todo+1: unchanged, skipped (server/todo-query.wasm)
  site   todo/site is now this folder: its pages are under site/, the rest is served from its own place
```

Nothing is uploaded, and no old build is needed: `psibase.json` and the code
are read from the folder in the account's files. The code and the pages are
again those of release 2, and the 133-byte item is refused again.

A roll-back changes code, not data. The long item that release 3 stored is
still in the list. If a release changes what a row means, the older code
must still be able to read it: think about that before you release.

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
- **It also serves the pages.** A request it has no answer for is passed to
  `serve_site(&request, "site")`, which answers from the folder `site` of the
  account's files. Without that line an app with a query service has no
  pages at all.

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
`<app>+2`, `<app>+3`, and so on, deployed from `index-2.wasm` and so on.
An index service would follow the service's events and keep tables of its
own for questions the service has no need to answer: for this app, the
items you finished and removed.

The chain this example was written against has no index service that an
ordinary app can write, so there is no code for it here and `psibase.json`
names none. (The deploy already takes the file: `"index-2.wasm": "+2"` in
`code`.) When index services exist, this section becomes their how-to, with
an `index/` crate and `index-2.wasm` in `todo.app/`.

### The client plugin

[`client-plugin/api/src/lib.rs`](client-plugin/api/src/lib.rs) (its interface),
[`client-plugin/src/lib.rs`](client-plugin/src/lib.rs)

- One wasm file, loaded by the browser and by the terminal client alike.
- **For the app's own views:** `items(page)`, `add(text)`, `done(id)`,
  `remove(id)`. Each command sends one transaction and answers with a plain
  sentence: `Added "Buy milk" to your to-do list`.
- **For another app:** `add_to(text)` adds the action to the transaction
  the other app has open, and returns what it means in words: `Add "Collect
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

[`site/index.html`](site/index.html), [`site/style.css`](site/style.css),
[`ui/src/todo.ts`](ui/src/todo.ts)

- Plain HTML, CSS and TypeScript. No framework and no bundler.
- `site/` holds what is carried into the folder as it is: the page and its
  style. `ui/` holds what the page's script is made from. In the folder the
  script is `site/app.js`, as it is in every app's folder.
- The page names its script by the file it is made from
  (`<script type="module" src="/ui/src/todo.ts">`), which is the `entry` of
  [`app.toml`](app.toml). Whatever builds the folder writes `./app.js` in
  that place; here that is [`tools/app-folder.mjs`](tools/app-folder.mjs).
- The page library is not part of the project: every network serves it at
  `/common/common-lib.js`.
- The page calls `clientPlugin()` and nothing else. It has no `fetch`.
- It shows a change only after the transaction is in a block.

### `psibase.json`

| Field | Meaning |
|---|---|
| `account` | The account the app runs as. **The one place to change it.** |
| `code` | Which file is the code of which account, and the one place that says it: `server/todo.wasm` is `""` (the account itself), `server/todo-query.wasm` is `"+1"` (its query service). A code file is named for the project (`todo`), then its kind; the names stay as they are when `account` changes. `./build.sh` gives the built files these names by reading them here. |
| `site.content-policy`, `site.single-page` | The site's settings. The settings that count are files of the pages folder: `site/_csp` holds the policy (one line), and a file `site/_spa` would turn single-page mode on. `./build.sh` writes `_csp` from this field; a deploy is refused when the two disagree. The policy here lets the network's home page show the app in a frame. |
| `dependencies` | The accounts this app needs on the chain, and why. Nothing checks them yet. |

The app's name and the line about it are in [`profile.json`](profile.json)
(its members are an interim choice: the store that reads them is not built
here), its terms in [`terms-of-service.md`](terms-of-service.md), and the
store's description in [`appstore/listing.md`](appstore/listing.md). Where
the client plugin and the terminal view are is fixed by the layout
(`client/`, `cli/`), so nothing names them.

A field that is not in this table is refused, so a mistyped one is not
passed over. The format is described in the psibase checkout,
`packages/user/Ipfs/APP.md`.

### Asking another app

Another app may want to put something on your list ("remind me to collect
this parcel"). It never builds this app's action itself. Its plugin opens a
transaction and asks this app's plugin: `add_to(text)`. No handle is passed:
the client knows which transaction this plugin was asked into by who asked
(`host::join_callers_transaction()`), and neither plugin sees what the other put
in it. This plugin adds its own action and says in words what it added. The
other app sends the transaction, and the person is asked before it is signed.

Only `add` is offered. `done` and `remove` need an item's number, and the
numbers are part of the private list.

This example stops there. A full app would keep a record of the request and
ask the person on a page of its own; the psibase repository describes that
flow in `.agents/skills/psibase-app/references/asking-another-app.md`, "Asking another app for
something".

## Common mistakes

- **Deploying code built for one account to another.** A service opens its
  tables under the name compiled into it. `psibase files deploy` refuses
  when the sender is not `psibase.json`'s account (`psibase.json says this app was
  built for the account todo, not walt`). The chain itself cannot check it:
  set such code some other way and its first read of a table fails
  ("cannot read from another service's prefix"). To move the app to another
  account, change `psibase.json` and build again.
- **Leaving `serve_site` out of the query service.** Every page answers
  "not found".
- **Deploying before uploading, or after changing the directory.** `deploy`
  answers `there is no folder /todo-1 in the files of todo: upload it first`.
- **An account with no fuel.** The upload stops with `insufficient resource
  balance` (step 4.2).
- **Writing a service's name where an account is meant.** In `psibase.json`'s
  `dependencies` the HTTP service is the account `http`; a name that is not
  an account is refused.
- **Changing the account name in the source.** Change `psibase.json` only; the
  two lines marked `ACCOUNT` are rewritten by `./build.sh`.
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
| The page library | imported by the page from `/common/common-lib.js` | Nothing to install: every network serves it. The few types the page uses are declared in [`ui/src/common-lib.d.ts`](ui/src/common-lib.d.ts). |
| The plugin toolchain | plain `cargo build --target wasm32-wasip1` | Nothing more. A client plugin is a plain wasm module: no component tooling. |
| The terminal client `psicl` | used only to run the app | Built from `rust/psicl` of the checkout. |

So `Cargo.toml` names each crate the way an outside project will, by name and
version, and `./build.sh` writes `.cargo/config.toml` with a `[patch.crates-io]`
line for each, pointing into `$PSIBASE_SRC`. When the crates are released,
delete that step from [`tools/configure.mjs`](tools/configure.mjs) and nothing
else changes.

The account name has one more limit worth knowing. `#[psibase::service(name = "...")]`
accepts only a text written in place. So two lines carry the name at compile
time (the service's and the query service's), and `./build.sh` rewrites them
from `psibase.json`. Nothing else in the source names the account.

`cargo psibase package` is still used, for two things: it compiles the two
services, and the tests install its package on their simulated chain. The
app is not installed as a package.

## What was run

Everything in this README was run on macOS (Apple silicon), with the node
`psinode-rs`, against the psibase branch `bytemaster/head` at `3f0d6e7e65`
with the deploy branch `claude/deploy-flow` merged, except what is marked
"not run". THE FOLDER'S LAYOUT CHANGED AFTER MOST OF THIS WAS RUN (the
settled layout: `psibase.json`, `server/`, `client/`, `cli/`, `site/`). Run
again in that layout: `./build.sh`, `./build.sh test`, and on one chain the
first deploy, a release that changes only a page, `files ls` and the
roll-back with `--stored`, with every part fetched from the app's address
(the pages, `/psibase.json`, `/profile.json`, `/terms-of-service.md`,
`/appstore/listing.md`, `/client/client-plugin.wasm`, `/cli/cli.wasm`,
`/server/service.wasm` and its schema, as the code files were named then;
they are `/server/todo.wasm` and `/server/todo-query.wasm` now, and were not
fetched again under those names). NOT run again in that layout: the
browser (step 5), the terminal (step 6), the copy outside the repository,
and the change of the service (step 7's second part). The outputs of steps
4, 7 (first part) and 8 are of the new run, with ids shortened; step 7's
second part and step 8's listing are edited from them. In detail, as first
run:

- `./build.sh` and `./build.sh test`, in the repository and in a copy of this
  directory outside it with `"account": "mytasks"`.
- Step 1, with the names `tdc.localhost` and `tdd.localhost` on port 8911.
- Step 4, every command, for the account `todo` on one chain and, from the
  copy outside the repository, for `mytasks` on another. The outputs shown
  are those of the `todo` run, with ids shortened.
- Step 5 from its third line on, by a script that drives a real browser
  ([`test/browser.mjs`](test/browser.mjs)): the app on its own host, a
  second account, and the home page's answer for an app that is not one of
  the account's. The two accounts of that run were made another way, which
  this tree does not have.
- Step 6, as written, for two accounts.
- Steps 7 and 8, as written. The change of the page was checked through the
  terminal view (a file of the same site), not by looking at the page again.

Not run: the commands that make a certificate authority (step 1); the
account and the sign-in with a key file of step 5, as they are written
here; the hand-over of a browser account to the terminal; the app inside the home
page's frame on this tree (it is not on the list); anything on Linux, or in
Safari or Firefox.

`test/browser.mjs` is the page's test. It needs a running chain with the app
deployed, Chromium, and the psibase checkout's `packages/user/Home/ui/e2e/lib.mjs`
beside it. Its step for the home page's frame fails for an app that is not
on the home page's list, and says so:

```sh
mkdir /tmp/todo-e2e && cd /tmp/todo-e2e && npm init -y && npm install playwright-core
cp $PSIBASE_SRC/packages/user/Home/ui/e2e/lib.mjs .
cp /path/to/todo/test/browser.mjs .
PSIBASE_HOST=mynet.localhost NODE_EXTRA_CA_CERTS=$HOME/.psibase-dev-ca/ca.pem \
    SHOTS=/tmp/todo-e2e/shots APP=todo node browser.mjs 8911
```
