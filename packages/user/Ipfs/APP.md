# An app is a folder; deploying it is one transaction

(gofractally/psibase#2482, step 1: the chain side and the command line. The
store itself: FORMAT.md. How a site is served: SITES.md.)

A release of an app is a folder in the files of the app's account, laid out
by where each wasm runs. Deploying the folder sets the account's code from
it and makes the folder the account's site, in one transaction. The folder
stays in the account's files under its own name, so deploying an earlier
one again is the roll-back.

**The folder's format is written once, in the next section**
(gofractally/psibase#3524). Other documents, and the comments of the code,
point here. The section says what the code does; where two parts of the
code do not agree, it says what each does.

## The format of an app folder

### What makes a folder an app folder

A file named `psibase.json` at its top (`ipfs_core::APP_MANIFEST`).

- The tool deploys no folder without one. Of a directory: "./notes has no
  psibase.json: it is not an app folder". Of a folder that is in the
  account's files: "the folder /notes-1 of rdnotes's files has no
  psibase.json: it is not an app folder". Such a folder can be uploaded,
  as any folder can.
- The Files query service answers a published folder as an app's where
  the folder holds the file ("The whole folder is the site", below).
- The action `ipfs.deploy` does NOT look for the file: it reads the code
  files its arguments name, and no JSON.

### The layout

```
todo-1/
  psibase.json              the manifest: account, code, site, dependencies, install
  server/                   RUNS ON THE CHAIN (or a node)
    todo.wasm               the account's service          todo.schema.json
    todo-query.wasm         its query service, +1          todo-query.schema.json
    todo-index1.wasm …      index services, +2 …           todo-index1.schema.json
    todo-validate.wasm      a validator, +255              todo-validate.schema.json
    nodelocal.wasm          runs on a node, outside consensus: never deployed
  client/
    client-plugin.wasm.br   the client plugin: RUNS IN THE BROWSER (and under psicl)
  cli/
    cli.wasm.br             the terminal view: RUNS UNDER psicl
  site/                     the pages, and the site's settings
    index.html
    _spa  _csp  _csp-paths  _routes  _immutable.txt
  profile.json              THE APP'S OWN DESCRIPTION: name, one line, category, links
  terms-of-service.md       its terms of service
  appstore/
    listing.md              its description in full (the readme)
    img/icon.svg            its icon
    img/banner.svg          a wide picture
    img/screenshot-1.webp … screenshots
```

Only `psibase.json` must be there: a part an app does not have is absent.
The folder is a folder of the file store like any other, so the store's
own rules hold for every name and file in it (FORMAT.md). One of them is
used here: a file named `<name>.br` is stored as the Brotli form of
`<name>`, and is asked for without the `.br`.

### Who reads which part

- **The tool**: `psibase files upload`, `deploy` and `list`, through the
  library in `rust/psibase/src` (`app_folder.rs`, `app_deploy.rs`,
  `app_profile.rs`). It reads `psibase.json` whole and holds the folder
  to it. Of each code file it asks that it is there, is a module and has
  its schema beside it, and it forms the file's hash. It reads
  `profile.json` (`list`; and `deploy`, to keep a listed app listed), and
  asks only whether `terms-of-service.md` and `server/nodelocal.wasm` are
  there. No other reader of a deployed folder reads `account`, `code` or
  `site`, so **every rule of `psibase.json`, and every rule of the names
  under `server/`, is the tool's**: a transaction made by hand is held to
  none of them.
- **The chain, when an action is sent.** `ipfs.deploy` reads the code
  files its arguments name, and `setcode` takes each as code. Neither
  reads `psibase.json` or any other file of the folder.
- **The chain, when a request is answered.** The Files query service
  (`ipfs+1`) asks whether `psibase.json` is there, answers pages from
  `site/` under the site's settings, and answers `server/`, `client/`,
  `cli/`, `appstore/`, `psibase.json`, `profile.json` and
  `terms-of-service.md` from the folder's top ("The whole folder is the
  site", below). It refuses no folder: the folder is stored as it is,
  and a settings file the service cannot use is passed over or, for the
  site's policy, closes the site (SITES.md).
- **A store.** The App Store's query service
  (`packages/user/AppStore/query-service/src/listing.rs`) is today the
  one reader of the app's own description: `links.source` of
  `profile.json`, `dependencies` of `psibase.json`,
  `terms-of-service.md`, and the files of `appstore/`. The store's action
  `list` reads no file: the name, the line and the category are its
  arguments.
- **A dock.** Home reads no file of the folder itself. It asks the store
  for a listed app's name and icon, and takes an icon the app's page
  tells it ("Where an app's name and icon come from", below).
- **The hosts of a client plugin**: the browser host (Supervisor) and
  `psicl` ask for the plugin at `/client/client-plugin.wasm` and for the
  terminal view at `/cli/cli.wasm` ("Where the plugin and the terminal
  view are", below).

### `psibase.json`

```json
{
  "account": "todo",
  "code": {
    "server/todo.wasm": "",
    "server/todo-query.wasm": "+1",
    "server/todo-index1.wasm": "+2",
    "server/todo-validate.wasm": "+255"
  },
  "site": {
    "single-page": false,
    "content-policy": "default-src 'self';frame-ancestors 'self' home.{{root}};"
  },
  "dependencies": {
    "tokens": { "reason": "it moves tokens", "schema": "5b1f…" }
  },
  "install": [
    { "service": "todo", "method": "init" },
    { "service": "todo", "method": "setTitle", "arguments": { "title": "To do" } }
  ]
}
```

Every member may be left out (`{}` is an app of pages). A member that is
not named here is refused, in the file, in `site`, in a dependency and in
an install step, so a mistyped one is not passed over. The app's name is
not in this file (`{"name": …}` is refused): it is in `profile.json`. The
plugin's and the terminal view's places are fixed by the layout, so the
manifest names neither.

- **`account`**: the account the app was built for, a primary account.
  Needed with `code`: a service reads and writes its tables under the
  name compiled into it, so its code runs only as that account ("Code
  runs only as the account it was compiled for", below). Left out (an
  app of pages only), any account may deploy the folder.
- **`code`**: the code files, by their path in the folder, and the
  account each is the code of ("`server/`: the code files", next).
- **`site`**: what two of the site's settings are: `single-page` (yes or
  no; no where it is left out) and `content-policy` (text). The settings
  themselves are files of `site/`; what is said here must be what the
  files say ("`site/`: the pages and the site's settings", below).
- **`dependencies`**: the services the app was built against, by account:
  `reason` for people, and `schema`, the sha-256 (64 hex digits) of the
  bytes of that service's schema file. **Nothing writes `schema`, and
  nothing checks a dependency**: a deploy prints how many are listed and
  that nothing checks them yet. A store may show them: the App Store's
  "Works with" is the accounts and their reasons.
- **`install`**: the install steps, a list in the order they are done.
  A step is an action that the app's account sends each time the app is
  installed, after its code is set: `service`, the account it is sent
  to; `method`, the action's name; and `arguments`, the action's
  arguments by name, left out where it has none. An argument is a text,
  a whole number, yes or no, or a list or a table of those. A build
  writes a whole number only under 2^53 either side of nought, so that a
  script reads the number that is written, and has a larger one said as
  a text; that is the rule of the reader of `app.toml`, and the tool
  holds a file written by hand to it as well: where `psibase.json` is
  read, a whole number of 2^53 or more is refused, and so are a number
  written with a fraction or an exponent, and null. No step
  names a sender: it is the app's account in every step, so the member
  needs `account`.
  **The rule for whoever writes a step: it is done again at every
  install, so it is written so that doing it again changes nothing**
  (an `init` that makes what is missing and leaves what is there).
  **A deploy does not run the steps yet**: it prints how many are listed
  and that it does not run them.

**What the tool refuses, in its words.** A refusal of the file's own
reading (`AppManifest::parse`) begins with `psibase.json: ` and the
member; the examples are filled in.

- The file is not text: "psibase.json is not text".
- The file is longer than 16,384 bytes, as it is at hand: "psibase.json:
  it is 16385 bytes, and a psibase.json is at most 16384".
- It is not JSON, has an unknown member, or has a value of the wrong
  kind: `psibase.json: ` and the JSON reader's own words. (A member
  written twice and a list where members are read by name are told in
  the tool's words, next.)
- A member is written twice: at the top, in `code`, `site` or
  `dependencies`, in one dependency, in a step, or among a step's
  arguments however deep. "psibase.json: "account" is written twice";
  "psibase.json: code: "server/a.wasm" is written twice";
  "psibase.json: install: step 1: arguments: "rows": entry 2: "name" is
  written twice" (the second entry of the list `rows`).
- A list stands where members are read by name: the file itself,
  `site`, a dependency, a step, a step's `arguments`. "psibase.json:
  install: step 1: arguments is written as a list ([...]), not as
  members by name ({...})".
- `account` is no account's name: "psibase.json: account: "My App" is not
  an account name". It is a sub-account: "psibase.json: account: the
  app's account is a primary account, not todo+1".
- There is `code` and no `account`: "psibase.json: an app with code says
  which account it was built for ("account")".
- A path of `code` ends in `.wasm.br`: "psibase.json: code:
  server/todo.wasm.br is compressed code, which cannot be deployed yet
  (gofractally/psibase#2480): the folder must hold the module as
  compiled, server/todo.wasm".
- A path of `code` is `server/nodelocal.wasm`: "psibase.json: code:
  server/nodelocal.wasm runs on a node, not on the chain: a node's
  operator installs it, and a deploy never does. Take it out of "code"".
- A path of `code` is not a `.wasm` file directly in `server/`:
  "psibase.json: code: "todo.wasm" is not a code file's place: a code
  file is a .wasm file directly in server/, named for its project (…)",
  where the brackets hold the four names of a code file ("`server/`: the
  code files", next).
- A path of `code` is named for its kind alone (`server/service.wasm`,
  `server/query.wasm`, `server/validate.wasm`, `server/index7.wasm`):
  "psibase.json: code: server/service.wasm is named for its kind alone. A
  code file is named for its project, then its kind: …. Which account
  each is the code of is said by its value here ("", "+1", ...), not by
  its name", with the same four names.
- A value of `code` is no account of the app: "psibase.json: code:
  server/todo.wasm is said to be the code of "+01", which is no account
  of the app: "" is the app's own account, "+N" its sub-account N (1 to
  255, written plainly: "+1")".
- Two paths of `code` have one value: "psibase.json: code:
  server/a.wasm and server/b.wasm are both said to be the code of "+1":
  an account runs one".
- A name under `dependencies` is no account's: "psibase.json:
  dependencies: "My App" is not an account name". A `schema` is not 64
  hex digits: "psibase.json: dependencies: the schema of tokens is a
  sha-256 in hex".
- There is `install` and no `account`: "psibase.json: an app with install
  steps says which account sends them ("account")".
- A step's `service` is no account's name (it may be a sub-account,
  `chat+1`, which `account` may not): "psibase.json: install: step 2 is
  sent to "My App", which is not an account name". Its `method` is
  empty, is the `#` spelling of a method's number, or is no method's
  name by the rule an action's name is read by everywhere
  (`MethodNumber`'s reading of a text, which takes the `#` spelling; a
  step does not): "psibase.json: install: step 1 sends "bad name", which
  is not a method's name". The steps are counted from 1.
- A step has a member other than `service`, `method` and `arguments`
  (`sender` among them), or lacks one of the first two: `psibase.json: `
  and the JSON reader's own words.
- There are more than 16 steps: "psibase.json: install: step 17 is one
  more than an app has: at most 16 install steps".
- A step is more than 4,096 bytes as a build writes it, from its opening
  brace to its closing one, however the file at hand spells it:
  "psibase.json: install: step 1 comes to 4097 bytes as a build writes
  it, and a step is at most 4096".
- Lists and tables among a step's arguments are more than 8 deep:
  "psibase.json: install: step 1: arguments: "deep" holds lists and
  tables more than 8 deep". The argument named is the outermost one.
- An argument holds what a step does not say. The place is the
  argument's name, then `: "NAME"` or `: entry K` for each level down.
  A number written with a fraction, with an exponent or as `-0`:
  "psibase.json: install: step 1: arguments: "rate" holds a number
  written with a fraction, with an exponent or as -0, which a step does
  not say as such: write a whole number in digits alone, and any other
  number as a text in quotes". A whole number of 2^53 or more either
  side of nought (and a number written with an exponent that comes to
  as much): "psibase.json: install: step 1: arguments: "rows": entry 3
  holds a whole number of 2^53 or more either side of nought, which a
  script that reads psibase.json cannot hold: write it as a text in
  quotes". Null: "psibase.json: install: step 1: arguments: "to":
  "room" holds null, which a step does not say: an argument is a text,
  a whole number, true or false, or a list or a table of those".
- A step is sent to the app's own account, or to a sub-account of it,
  and `code` names no file as that account's code: "psibase.json:
  install: step 1 is sent to chat+2, an account of this app, and "code"
  names no file as that account's code".

And of the file held to the folder and to the account that deploys
(`AppManifest::check_folder`):

- Another account deploys: "psibase.json says this app was built for the
  account todo, not mytasks: a service's code runs only as the account
  whose name is compiled into it".
- A code file that `code` names is not there: "psibase.json names the
  code file server/todo.wasm, and the folder has none".
- It does not begin with the four bytes `\0asm`: "the code file
  server/todo.wasm is not a WebAssembly module as compiled (it does not
  begin with \0asm)".
- It has no schema beside it: "the code file server/todo-query.wasm has
  no schema beside it: the folder must hold
  server/todo-query.schema.json, extracted from that wasm when it was
  built".
- A file anywhere under `server/` ends in `.wasm.br`:
  "server/todo.wasm.br is compressed code, which cannot be deployed yet
  (gofractally/psibase#2480): the folder must hold the module as
  compiled, server/todo.wasm".
- A file anywhere under `server/` ends in `.wasm`, is not
  `server/nodelocal.wasm`, and `code` does not name it: "the folder holds
  the code file server/other.wasm, and psibase.json does not name it in
  "code"".
- `single-page` is not whether there is a file `site/_spa`:
  "psibase.json says single-page is true, and the folder has no file
  site/_spa: the file is the setting (SITES.md)".
- `content-policy` is not the text of `site/_csp` (each without the
  space around it), or one of the two is not there: "psibase.json's
  content-policy is not the text of the folder's file site/_csp (they
  differ): the file is the setting (SITES.md)"; "(there is no such
  file)" where there is none.

**A folder of a directory and a folder that is in the account's files
already (`deploy --stored`) are held to all of this by the same code**:
`app_deploy::checked_manifest`, which both roads pass through
(`read_folder` for a directory, `AppFolder::of_stored` for a stored
folder; the test
`a_stored_folder_is_refused_for_what_a_folder_of_a_directory_is_refused_for`).

The chain never reads `psibase.json`. The tool reads it and passes what
it says as the arguments of `deploy`; it is in the folder so that the
folder says what it is to whoever looks at it later, and it is what
makes a site folder an app folder for the serving rule.

**The store's reader of this file is a second, looser one.** It takes
any JSON and passes unknown members over, reads `dependencies` only (the
first 16; a name that is no account's is passed over; each `reason`
without control characters and cut to 160 characters), and reads the
file only where it is one chunk of at most 16 KiB (a build writes no
longer one: "must match", item 2). Where it finds no
`psibase.json` that it can read, it still looks for a file `app.json`,
an earlier name that nothing writes.

### `server/`: the code files

**The names.** A code file is a `.wasm` file directly in `server/`, named
for the PROJECT it is built from (here `todo`), then its kind:
`<project>.wasm`, `<project>-query.wasm`, `<project>-index<N>.wasm`,
`<project>-validate.wasm`. The project's name is the account's, unless
the project says another: a second implementation of one account's
service does, so that two folders never hold different code under one
name. The names are for people. **Which file is the code of which account
is said by `psibase.json`'s `code` alone, and nothing reads it from a
name.**

**Which account each file is for.**

| Value in `code` | The file is the code of | The app build writes it for |
|---|---|---|
| `""` | the app's account | `[service]` |
| `"+1"` | `<account>+1`: the query service | `[query]` |
| `"+2"` to `"+253"` | `<account>+2` and up: the index services | `[index.1]` to `[index.252]` |
| `"+254"` | `<account>+254` | nothing |
| `"+255"` | `<account>+255`: a validator | `[validate]` |

Index service N is the code of `+<N+1>`. The validator has the last
sub-account, so that the index services never reach it. On chain the
account is the sender of `deploy` (`sub` 0) or the sender's sub-account
of that number, and the action refuses a second file for one account
("an account is given one code file") and a sender that is itself a
sub-account and names another ("a sub-account has no sub-accounts"). On a
first deploy the tool's transaction also makes each sub-account that gets
code, and registers `+1` as the account's server.

**How many.** Three parts of the code each have a number of their own,
and nothing holds one to another: `psibase.json` can name 256 code files
(the account and its 255 sub-accounts); the app build can make 255 (a
service, a query service, 252 index services, a validator); and a
release that the producers decide (`psibase::services::producers`) holds
at most 4 code files for one account, each with a path of at most 64
bytes.

**What each reader asks of a code file.** The file is the module as
compiled, not compressed, until compressed code is built
(gofractally/psibase#2480).

- The tool, for a directory and for a stored folder alike: that the file
  is there, begins with `\0asm`, and has its schema beside it (the words
  above). It asks nothing of its size.
- The action `ipfs.deploy`, each in its words:
  - "there is no file server/todo.wasm in the folder /todo-1";
  - "server/todo.wasm is a folder, not a code file";
  - "the code file server/todo.wasm is stored compressed: code is stored
    as it is";
  - "the code file server/todo.wasm is larger than one node of chunks"
    (a file is one chunk or one node of at most 1,024 chunks);
  - "the code file server/todo.wasm is stored where no transaction can
    read it: put its chunks again in the objective tier (putChunks with
    tier 0), then deploy" ("A code file must be where a transaction can
    read it", below), and "is not stored whole" where a chunk is missing;
  - "the code file server/todo.wasm is empty";
  - "the code file server/todo.wasm is too large to be code" (its length
    does not fit 32 bits).
- The node, where the code's record is written: the module is at most 15
  MiB (`psibase::MAX_INFLATED_CODE`).
- **The chain does not ask that the file is a module** (`\0asm` is the
  tool's check), and asks nothing of its name.

**The schema beside each code file.** `<name>.schema.json` beside
`<name>.wasm`: `server/todo.schema.json`,
`server/todo-query.schema.json`. The tool asks only that the file is
there; nothing reads what is in it, and a deploy registers it nowhere
("A schema beside each code file", below). The rule of the name is
written three times, in `app_folder::schema_file` (the tool), in
`plan::schema_file` of `rust/app-reader`, and in the tutorial's script;
the three give the same name for every code file a build writes.

**`server/nodelocal.wasm`** has that one name in every app. It is refused
in `code`, has no schema, is carried, uploaded and served, and is never
installed by a deploy ("A validator, and a node-local service", below).

**Any other file under `server/`** that does not end in `.wasm` is
carried, and served at its own path.

### How a code file becomes the hash that is authorised

A primary account consents to its code, and to that of its sub-accounts,
by hash: `setcode.authCode(account, hash, 0, 0)`. **The hash is not the
sha-256 of the file.** One function forms it,
`psibase::app_deploy::deployed_code_hash`:

1. the file's bytes: the module as compiled;
2. one Brotli stream that holds those bytes NOT compressed
   (`psibase::code_not_compressed`): the code as `setCode` is given it;
3. the sha-256 of that stream.

The Files service forms the same from the stored file
(`store::changed_code`) and calls `setCode` with the stream, and
`setcode` takes it only under a consent to exactly that hash, VM type
and version: "sender must match service account, or the account must
have authorised this code, with this vmType and vmVersion, (authCode) in
this transaction"; for the code of a sub-account the words are "the code
of a sub-account is set by its primary account: it sends, or it has
authorised exactly this code, with this vmType and vmVersion, (authCode)
in this transaction". What an account runs is compared by the same hash: a
code file the account runs already gets no consent and no `setCode`.

In the tool the function is called in one place, `AppFolder::of_files`,
and both roads end in it: a folder of a directory, and a folder read from
the account's files (`AppFolder::of_stored`, for `deploy --stored`). So a
deploy consents to the same hash whichever way the folder reached the
tool (the test
`a_deploy_of_a_stored_folder_consents_to_the_hash_the_chain_sets_its_code_under`).

### `client/` and `cli/`

One name each, in every app: the client plugin is
`client/client-plugin.wasm.br`, the terminal view `cli/cli.wasm.br`. They
are nobody's code, so the manifest does not name them, and every client
asks for them at one address without reading a manifest:
`/client/client-plugin.wasm` and `/cli/cli.wasm`, without the `.br`
("Where the plugin and the terminal view are", below).

- The app build writes both compressed (Brotli, quality 11, window 22),
  after asking that each begins with `\0asm`. A file stored not
  compressed (`client/client-plugin.wasm`) is answered at the same
  address.
- The tool checks neither file, and no schema file is written for
  either.
- They are answered from the folder's top, never from a page.

### `site/`: the pages and the site's settings

Everything under `site/` is a page of the site, but five names directly
in `site/`, which are the site's settings and are never answered as
pages: `_spa`, `_csp`, `_csp-paths`, `_routes`, `_immutable.txt`. What
each sets, its limits, and what one that cannot be used does: SITES.md,
"Settings: files in the folder". A folder with no `site/` is an app of
code alone: nothing is answered as a page.

**The manifest speaks of two of the five.** `site.single-page` is
whether there is a file `site/_spa`, and `site.content-policy` is the
text of `site/_csp`; the tool holds each pair equal (the words above).
`_csp-paths`, `_routes` and `_immutable.txt` are files only: nothing in
`psibase.json` speaks of them, and the tool does not read them.

**What the app build writes.** `site/_csp` always, and an empty
`site/_spa` in single-page mode, both from the project's description; it
refuses a `_csp` or a `_spa` among the pages it copies. The other three
settings come along with the pages as they are.

**There are two default policies.** A site with no `_csp` gets the Files
query service's default (`DEFAULT_CSP`, `query-service/src/site.rs`).
The app build has a default of its own (`app_build::DEFAULT_POLICY`) and
always writes a `site/_csp`, so an app from the build never gets the
first. They differ in four parts:

| Part | The app build's | The Files query service's |
|---|---|---|
| `img-src` | `'self' data:` | `'self' data: profiles.{{root}}/avatar/ branding.{{root}}` |
| `connect-src` | `'self'` | `'self' profiles.{{root}} tokens.{{root}}` |
| `frame-src` | `supervisor.{{root}} vault.{{root}}` | `supervisor.{{root}}` |
| `frame-ancestors` | `'self' home.{{root}}` | `'self'` |

**A policy that the build and the tool take can close the site.** The
Files query service uses a `_csp` only where it is one line of printable
ASCII of at most 4,096 bytes, and a `_csp` that is there and is not that
closes the site: every reply gets `default-src 'none';…`. The app build
asks of a part of the policy only that it has no `;` and no line break,
and the tool only that the manifest and the file say the same. Neither
holds the policy to the query service's rule.

### The app's own description

`profile.json`, `terms-of-service.md` and `appstore/` are the app's own
description of itself: its name, one line about it, its category and
links; its terms; its readme, its icon and its pictures. **They are part
of the folder's format, not of one store's: any store or dock may read
them.** The App Store of this tree is one such reader, and the only one
today; what it shows of each file, and how an app is listed, is in
`../AppStore/STORE.md`. On a chain with no store nothing reads these
files: they are carried, stored, and served at the app's address
(`/profile.json`, `/terms-of-service.md`, `/appstore/…`).

Open with the project owner: whether the file names `profile.json` and
`appstore/` stay.

**`profile.json`**

```json
{
    "name": "To do",
    "summary": "A list of things to do, private to each account.",
    "category": "productivity",
    "links": {
        "source": "https://github.com/gofractally/psibase/tree/main/examples/todo"
    }
}
```

- **`name`** (needed): the app's name, as people are shown it. 1 to 40
  bytes on one line: no control character, no space at either end.
- **`summary`**: one line about it, at most 100 bytes. Empty where it is
  left out.
- **`category`** (needed): one of `games`, `productivity`, `money`,
  `social`, `tools`, `media`, `developer`, `network`.
- **`links.source`**: where the source code is. It begins with
  `https://` and is at most 200 bytes.

A member that is not known is passed over, so the file may say more than
a reader takes. The tool's words (`AppProfile::parse`): "profile.json is
not text"; "profile.json: "name" is 1 to 40 bytes of text on one line";
"profile.json: "summary" is at most 100 bytes of text on one line";
"profile.json: "category" is one of: games, productivity, money, social,
tools, media, developer, network"; "profile.json: the link "source" is an
https address of at most 200 characters".

Who holds a folder to that, and when:

- The app build copies the file as it is and checks nothing. An upload
  does not read it.
- `psibase files list` refuses a folder with none ("./todo-1 has no
  profile.json: the app's name, summary and category, as the store lists
  it") and one the rules above refuse.
- `psibase files deploy` reads it, and a folder with none, or with one
  that is refused, is deployed all the same. It matters only to an app
  that a store lists from its site: with a good file the listing is sent
  again in the deploy's own transaction, and without one the app leaves
  the store ("A new release", below).
- The App Store's action `list` takes the name, the line and the
  category AS ARGUMENTS and holds them to the same three limits, which
  are written again in the store's service ("an app's name is 1 to 40
  bytes of text", "the line about an app is at most 100 bytes of text",
  "not a category of the store"). It reads no file: the words listed are
  the file's only because the tool sends the file's.
- The App Store's query service reads `links.source` and nothing else of
  the file, by a stricter rule than the tool's: `https` to a host name
  that has a dot and no `@`, only letters, digits, `.`, `-` and `:` in
  the host, every character printable, at most 200 bytes; and it reads
  the file only where it is one chunk of at most 16 KiB. A link or a
  file that the tool takes and the store does not is shown as nothing.
- Home, for the cards it shows, has the eight categories and the limits
  40 and 100 written a third time.

So the limits of this one file are written in three places (the tool's
library, the store's service, Home), the link has two rules, and nothing
holds one copy to another.

**`terms-of-service.md`**: the app's terms, in markdown. Optional for
now: a deploy of a folder without one says so in a note ("the folder has
no terms-of-service.md: an app is to carry its terms of service there
(not required yet)") and goes on.

**`appstore/`**: the description in full, and the pictures. The table
says what each file is and, with the terms, the bound within which its
one reader today takes it.

| File | What it is | Read where it is |
|---|---|---|
| `terms-of-service.md` | The terms, in markdown | at most 32 KiB |
| `appstore/listing.md` | The description in full (the readme), in markdown | at most 32 KiB |
| `appstore/img/icon.svg` | The icon | at most 3,072 bytes, and drawing only |
| `appstore/img/banner.svg` | A wide picture | at most 6,144 bytes, and drawing only |
| `appstore/img/screenshot-<n>.webp` | Screenshots 1 to 6 | at most 262,144 bytes each |

That reader is the App Store's query service. It reads a file only where
it is ONE chunk within its bound; a file that is not is treated as
absent, and nothing refuses the folder. A screenshot may end in `.png`
or `.jpg` in place of `.webp`, is read only where it is stored as it is
(not compressed), and the first number that is missing ends the
screenshots. What "drawing only" allows in an SVG, and the shapes of the
pictures: `../AppStore/ICONS.md`. Which markdown is shown:
`../AppStore/STORE.md`. The app build copies `appstore/` whole and
checks nothing in it, and the tool does not read it.

### Where an app's name and icon come from

Today a name has four sources and an icon two.

**The name:**

1. `name` of `profile.json`, which the tool hands to the store's `list`:
   it is then in the store's own record of the listing, and on every
   card.
2. For an app installed as a package: the words its package's install
   scripts hand to `appstore.listIfReady`. The same record.
3. For the apps of this tree: `rust/psibase_client_plugin/apps.txt`
   (`<account> | <name> | <one line>`), read by the store's client
   plugin and by `psicl`, and by Home where an app has no listing.
4. The account's own name, where there is none of these.

Home takes a listing's name first, then the line of `apps.txt`.

**The icon:**

1. `appstore/img/icon.svg`, through the store, only while the app is
   listed: an SVG of at most 3,072 bytes, drawing only.
2. The icon the app's PAGE tells the dock (`<link rel="icon"
   href="data:image/…">`): an SVG or a PNG in a `data:` address of at
   most 8,192 characters, with no rule on what the SVG holds (it is
   shown as an image). It comes from the pages, not from a file the
   format names, and is kept in the browser.

Home shows the listing's icon where there is one, else the one the page
told, else a letter.

Open with the project owner: whether the icon that a page tells the dock
stays.

### Who makes a folder

Two programs of this tree make an app folder, by rules of their own:

- **The app build** (`rust/app-build`) reads the project's `app.toml`,
  by the one reader of that file (`rust/app-reader`, whose own text
  describes the file's form). The reader looks into no folder: it is
  given the file's bytes and the names of the project's files, so the
  toolkit, which builds in a browser, runs the same reader.
  The pages it lays out are a folder of the project taken as it is
  (`[pages] source`); pages bundled from a file (`[pages] entry`) and
  a script of the site (`[pages.scripts]`) are the toolkit's to bundle,
  and this build, which runs no bundler, refuses to make a folder of an
  app that has either. It makes no wasm for the page (`[module.NAME]`)
  yet, and refuses an app that has one the same way.
  The build writes `psibase.json` itself, in one fixed layout (the bytes are
  part of the folder's id), and each schema in a fixed layout; it
  compresses the plugin and the terminal view with the file store's own
  function; it carries `profile.json`, `terms-of-service.md` and
  `appstore/` where the project has them; and it adds three dependencies
  itself: `http` where there is a query service, `ipfs`, and `setcode`
  where there is code.
- **The tutorial's script** (`examples/todo/tools/app-folder.mjs`, run
  by its `build.sh`) copies a `psibase.json` kept with the source and
  reads the code files' names from it. It writes each schema in another
  layout (two spaces a level), compresses with another program (Node's
  zlib, at the same quality and window), writes `site/_csp` from the
  manifest and never a `site/_spa`, and copies `profile.json`, the terms
  and `appstore/` without asking whether they are there. Its pages are
  the example's `site/` as it is and, beside it, the page's script,
  which `tsc` compiles and nothing bundles: the script puts it into the
  folder as `site/app.js` and writes that name into the shell.

Nothing holds the two to the same bytes, so nothing says they give one
app the same folder id.

**The app build does not hold what it writes to the tool's rules.** It
does not use the tool's library. Of a project's name it asks only small
letters, digits and hyphens, and that it is not `nodelocal`: a project
named `service`, `query`, `validate` or `index7` is built into
`server/service.wasm` and so on, which the tool then refuses by name
("named for its kind alone").

### What every build of an `app.toml` must match

More than one program builds from an `app.toml`: the app build of this
tree, and the toolkit, which builds in a browser. Each reads the file by
the ONE reader (`rust/app-reader`): the app build links it, and the
toolkit runs it as a WebAssembly module with no imports
(`rust/app-reader/module.sh` builds it, and the reader's own text says
what the module is asked and what it answers). So what the file says is
never read two ways. What a build then WRITES is held to this list:

1. **The names of the files.** A part's file is the one the reader
   names (`App::file`): `server/<project>.wasm`,
   `server/<project>-query.wasm`, `server/<project>-index<N>.wasm`,
   `server/<project>-validate.wasm`, `server/nodelocal.wasm`,
   `client/client-plugin.wasm.br`, `cli/cli.wasm.br`. A wasm for the
   page is `site/NAME.wasm` (`Module::file`). The script bundled from
   the pages' entry is `site/app.js` (`ENTRY_SCRIPT`), and a script of
   `[pages.scripts]` is `site/<the name its line gives it>`.
2. **`psibase.json`, byte for byte.** It is the text the reader gives
   (`app_reader::manifest`: four spaces a level; `account`, `code`,
   `site`, `dependencies`, `install` in that order, each only where the
   app has what it says; one line break at the end). In a text a quote
   and a backslash have a backslash before them; a line break, a
   carriage return and a tab are `\n`, `\r` and `\t`; every other
   control character (U+0000 to U+001F, so U+0008 and U+000C too, and
   U+007F to U+009F), the separators U+2028 and U+2029, and a character
   that turns the reading order (U+061C, U+200E, U+200F, U+202A to
   U+202E, U+2066 to U+2069) are `\u` and four hex digits in lower
   case; every other character is written as it is, one beyond U+FFFF
   too. A build writes that text and makes none of its own. The text is
   at most 16,384 bytes (`MOST_MANIFEST_BYTES`), which is what the App
   Store reads of the file: the reader refuses a description that comes
   to more, and one test holds its number to the store's
   (`rust/app-reader/tests/store.rs`). The tool refuses a longer
   `psibase.json` too, of the file at hand.
   The description itself is at most 65,536 bytes
   (`MOST_DESCRIPTION_BYTES`).
3. **Each schema in the one fixed layout** (`schema_layout`,
   `rust/app-build/src/layout.rs`), beside its code file.
4. **The plugin and the terminal view compressed by the file store's
   own function** ("`client/` and `cli/`", above), and **the code under
   `server/` as it was compiled**.
5. **`site/_csp` always, and an empty `site/_spa` in single-page
   mode**, both from the description. A `_csp` or a `_spa` among the
   pages is refused, not written over.
6. **Carried as they are**: `profile.json`, `terms-of-service.md` and
   `appstore/`, where the project has them (`app_reader::CARRIED`).
7. **The dependencies the build adds**: `http` where there is a query
   service, `ipfs`, and `setcode` where there is code. Each has the
   build's sentence unless the app's `[dependencies]` says its own,
   which then stands in its place. The reader gives them as they are
   written (`App::dependencies`).
8. **The shell of an entry.** The page a bundle is put into is
   `index.html` of the pages' `source`, or `index.html` of the app's
   own folder where there is no `source` (`Pages::shell`). Two
   descriptions of this tree name an entry and have no shell there:
   `packages/system/AuthDelegate` and `packages/user/Permissions`
   (`NO_SHELL_YET` in `rust/app-build/tests/app_toml.rs` names them,
   and that test fails for any other). Their pages are built by the
   tree's own page build, which needs its page at `ui/index.html` and
   has it name its scripts from `ui/` (`/src/main.tsx`), so they write
   no `source`, and their own folder holds no `index.html`. The reader
   takes both, and its plan says "the bundle's shell: index.html"; a
   build that bundles has no page to put the bundle into and refuses
   them for the missing `index.html`, until their pages are laid out as
   those of `examples/todo` are.
9. **A handle is held to its shape where it is read.** The handle of a
   library's archive, and of a wasm for the page that is not built
   here, is the text of a content id of the file store (FORMAT.md). The
   reader refuses any other text; a build then holds the bytes it has
   to the handle.
10. **C++**: the compiler's words are the constants of
    `rust/app-build/src/cpp.rs`, and a module is what the optimiser
    leaves, not what the link leaves.
11. **The install steps as the description says them.** A step is one
    `[[install]]` table of `app.toml`: `method`, `service` where it is
    not the app's own account, and `arguments`. The reader gives them in
    the order written (`App::install`) and writes them into
    `psibase.json`; a build adds none and leaves none out. The reader
    refuses, where it reads the description: `install` written in any
    way but `[[install]]`; a step in an app with no account; a step with
    no `method`; a `method` or a `service` that is not a text, or is
    empty; a `method` that begins with `#`, which is how a method's
    number is written (a step names its method by name, and the tool
    refuses the same step); `arguments` that is not a table; the key
    `sender`, and any
    key it does not know; a step sent to the app's own account or a
    sub-account of it where no part of the app is that account's code
    (`[service]`, `[query]`, `[index.N]`, `[validate]`); more than 16
    steps (`MOST_STEPS`); a step of more than 4,096 bytes as
    `psibase.json` says it, from its opening brace to its closing one
    (`MOST_STEP_BYTES`); lists and tables more than 8 deep among the
    arguments (`MOST_NESTING`); and an argument that is a number not
    written as a whole number (`0.5`, and `2.0` and `1e3` too), a whole
    number of 2^53 or more, a date or a time, each of which is said as a
    text. The three mosts of a step are each its own and are not reached
    together: the whole file as a build writes it is at most 16,384
    bytes, so three steps of 4,096 bytes fit and four do not. (The tool
    measures a step as a build writes it and the file as it is at hand,
    so a file packed by hand is taken with steps that no build writes
    together.) One step at the most, and the
    `psibase.json` the reader writes of it, are two files that any
    other reader of a step may hold itself to
    (`rust/app-reader/tests/step-at-the-most/`); the step's first text
    holds every character that the reader writes as its number beyond
    the control characters, and a test of the reader holds the file to
    the reader's list of them. The reader links
    nothing of the chain, so of `service` it asks only a text that is
    not empty, and of `method` that and no `#` at its start: that one
    is an account's name and the other a method's is the tool's
    refusal, where `psibase.json` is read ("What the tool refuses",
    above).

What a compiler makes of the source is not on the list: the bytes of a
wasm are the compiler's.

**A part that a build cannot build is refused before anything is run,
by its table's name.** It is never left out of the folder, and no build
reads the file by a smaller format than another does. The app build
refuses so the pages it does not bundle and the modules it does not
make ("Who makes a folder", above).

**What is a build's to refuse.** The reader is given the names of the
project's files and not their bytes, so three refusals are a build's,
before the folder is made; the reader's plan says them for each app:

- a code file's schema that names another account than the one the file
  is the code of (`App::set_as` names that account: the app's own for
  `[service]`, `+1` for `[query]`, `+<N+1>` for `[index.N]`, `+255` for
  `[validate]`);
- a compiled file (`.wasm`) among the source of the pages: "build it as
  [module.NAME], or name it by its handle";
- a file among the pages of the name a module or a script becomes.

### What is not part of the format

- **Whose code a file is, from its name.** `code` alone says it.
- **The app's name, and the places of the plugin and the terminal
  view**, in `psibase.json`: the first is in `profile.json`, the others
  are fixed by the layout.
- **A version.** Neither JSON file has a member for one. `psibase.json`
  refuses a member it does not know; `profile.json` passes it over.
- **What is in a schema file.** It must be there, and nothing reads it.
- **A check of `dependencies`.** Nothing makes one.
- **Running the install steps.** No deploy does yet. The tool reads
  them, holds them to their form, and says how many there are.
- **The words a store lists an app under.** They are the arguments of
  the store's `list` and are kept in the store's record: a `list` sent
  by hand can say other words than the folder's `profile.json`.
- **Where a file's chunks are kept.** That a code file's chunks are in
  the objective tier is the upload's doing and the chain's refusal; the
  folder and its id are the same in either tier.
- **Compressed code** under `server/` (gofractally/psibase#2480).
- **Taking code away.** A deploy sets the code of the files that `code`
  names and touches no other account: the code of a sub-account that a
  later folder no longer names keeps running, and `+1` stays registered
  as the account's server.
- **Setting a flag, and the install of `server/nodelocal.wasm`.** No
  deploy does either: a validator needs no flag (`isVerify` is for the
  chain's own verify services), and a node's operator installs the
  node-local service ("A validator, and a node-local service", below).
- **A file the format does not name.** It is carried, stored, and part
  of the folder's id, and nothing refuses it (but a `.wasm` under
  `server/` that `code` does not name). At the folder's top it is not
  answered at the app's address (`/notes.txt`); under `site/` it is a
  page; under `server/`, `client/`, `cli/` or `appstore/` it is answered
  at its own path. `appstore/CREDITS.md` is such a file: nobody reads
  it.
- **`signer.wasm`** at the folder's top: the App Store's own, for the
  listing of a key type (STORE.md). It is not answered at the app's
  address.
- **What an upload leaves out.** `psibase files upload` leaves out
  hidden names (`.git`) and links, and uploads no empty directory. That
  is the uploader's rule, not the format's: such a file never reaches
  the chain.
- **The project's sources and its `app.toml`.** They are what a build
  reads, and are not in the folder.

## The whole folder is the site

`deploy` makes the folder itself the account's `/site` (the same id under
one more name), and the tool that sends it publishes that folder in the
same transaction: the account's own `setcode.setEntry` names it and
`ipfs.followEntry` makes the file store hold it (SITES.md, "What is
published"; `psibase::app_deploy::deploy`). The action `deploy` itself does
neither. How a request to the app's address is answered
(`query-service/src/site.rs`), for a published folder that holds a
`psibase.json`:

- **A page path resolves under `site/`**: `/` is `site/index.html`,
  `/about/` is `site/about/index.html`. The site's settings are the
  settings files of `site/` (`site/_spa`, `site/_csp` and the other
  three), as for any site (SITES.md).
- **`/server/…`, `/client/…`, `/cli/…`, `/appstore/…`, `/psibase.json`,
  `/profile.json` and `/terms-of-service.md` are served from the folder's
  own top level**, as they are. Those first names are reserved (`ipfs_core::APP_RESERVED`): a file
  under `site/` with one of them (`site/client/client-plugin.wasm`) is
  never what answers. So a page cannot stand in for the plugin, the
  terminal view, the manifest, the app's own description or the code.
- Anything else at the folder's top (`/notes.txt`) is not served.
- The site's policy (`site/_csp`) and the version header hold for every
  reply. `Psibase-Site-Version`, and the site's merkle event, are the id of
  the WHOLE folder: code, plugin and pages together.
- A file stored compressed (`client/client-plugin.wasm.br`) is asked for
  without the `.br` (`/client/client-plugin.wasm`) and sent with
  `Content-Encoding: br`.

A site folder with no `psibase.json` is served as before: what is in it is
the site.

**An app with a query service serves its own site**: an account whose
query service is registered as its server gets no site folder behind its
back (SITES.md, "Who answers"). The query service ends its `serveSys` with
`serve_site(&request, "site")` (Rust) or `serveSite(request, "site")`
(C++): `"site"` there is the account's published folder (SITES.md, "What
is published"), which is the whole app folder, and the rule above
applies. An app of pages only needs nothing.

### Where the plugin and the terminal view are

One address each, for every app, however it reached the chain: the client
plugin at `/client/client-plugin.wasm`, the terminal view at
`/cli/cli.wasm`. An app folder serves them from its `client/` and `cli/`;
a package's site holds them as the files `client/client-plugin.wasm` and
`cli/cli.wasm`. Stored compressed they are `client/client-plugin.wasm.br`
and `cli/cli.wasm.br`, and are asked for without the `.br`. The browser
host (`packages/user/Supervisor/ui/src/host/deps.ts`) and `psicl`
(`rust/psicl/src/apps.rs`) ask those addresses and no other.

## More about the code files

What an app folder's code files are, how they are named and what is
refused of them is in "The format of an app folder", above. This section
says why three of those rules are as they are.

### A schema beside each code file

The file beside each code file (`server/todo.schema.json` beside
`server/todo.wasm`) is the service's schema: its actions, events and
tables, as `cargo psibase` writes it into a package's
`service/<name>.json`, member `schema`, extracted from that wasm's build.

- `files upload` carries them like any file.
- **Deploy does not register a schema with `packages`.** `packages.setSchema`
  refuses a schema whose tables are incompatible with the registered one,
  which would fail a roll-back whole; whether a deploy should register is
  not decided.
- They are served with the rest of `server/`:
  `https://<account>.<network>/server/<project>.schema.json`. No address
  of a code file or a schema is the same for every app: `/psibase.json`
  says which file is the account's service (the path whose value is `""`),
  and its schema is beside it. (A path under `/server/` that names no
  file of the folder, as `/server/service.wasm` now does, is answered 404
  like any file that is not there.)
- For `client/client-plugin.wasm` and `cli/cli.wasm` no schema file exists
  today: a client plugin's interface is the messages its crate declares
  (psio types in its `api` module) and a terminal view has none of its
  own (it speaks its plugin's). Nothing extracts either to a file. When
  something does, the name is `client/client-plugin.schema.json`.

**What a client needs to compare a dependency's schema**: the schema file
of the dependency AS DEPLOYED (the one beside its service's code: its
`/psibase.json` names that file, with the value `""`; an app folder serves
both), its sha-256, and the `schema` hash this
app's `dependencies` recorded at build. Equal: the app was built against
what runs. Different: fetch both schema files and compare what the app
uses (a warning, not a failure). Two things are missing for that today:
the app's build does not write the hash, and a dependency that is a
package, not an app folder, serves no schema file (its schema is in
`packages`: `/schema?service=<account>`), so there is nothing byte-equal to
hash.

**Where the schema comes from, and whether it is deterministic.** It is not
read out of the wasm. `cargo psibase` builds a second module from the same
service crate (a schema printer), runs it under `psitest`, and keeps what
it prints (`rust/cargo-psibase/src/main.rs`, `build_service`); the
tutorial's build copies that out of the package and writes it with a fixed
layout. So the schema is a function of the service's SOURCE and toolchain,
as the wasm is, not of the wasm's bytes: nothing ties the two files
together but having come from one build. Seen: a forced rebuild of the
tutorial's two services gave byte-identical wasm and byte-identical schema
files. Not established: that this holds across machines and toolchain
versions.

### Code runs only as the account it was compiled for

`#[psibase::service(name = "todo")]` compiles the name into the module:
its tables are opened under `todo`. Deployed to `mytasks`, its first read
or write of a table fails (`mytasks cannot read from another service's
prefix: todo:0`: the database gives a service only its own rows). Nothing
on chain can check the name in a module, so it is not checked there:
`psibase.json`'s `account` is what the command holds the deploying account
to. A query service compiled as `todo+1` may read `todo`'s rows: the
sub-accounts of one primary share read access.

### A validator, and a node-local service

The validator is the code of the account's sub-account `+255` (the last,
so the index services never reach it): code that a claim of a transaction
can name as the code that checks it (doc/consensus/claims.md). In the
folder it is the file `code` gives `"+255"` (`server/todo-validate.wasm`),
and a deploy sets it as it sets any other code.

- **A claim names it by the hash of its code.** A claim holds the 32 bytes
  of that hash as its `verifier`, and names no account (claims.md, sections
  2 and 5). The hash is the one the deploy consents to: of the code as
  `setCode` is given it, not of the file ("How a code file becomes the hash
  that is authorised", above). The deploy prints it in one line:
  "server/todo-validate.wasm is now the code of mytodoapp+255. A claim
  names it by the hash of its code (the claim's verifier): " and the hash,
  its 32 bytes as 64 hex digits in lower case. (`psibase code-hash`
  compresses the module as `psibase deploy` does, and so prints another
  hash for a module that compresses.)
- **From the block after the one that stored it, for as long as the code
  stays stored**: while some account runs it, has staged it or holds it
  (claims.md, "Uploading verify code"). A claim names code, not an account.
  When a later deploy gives `+255` other code, the account lets go of the
  code it ran, and a claim that still names the earlier hash is refused
  once no other holder keeps that code stored ("the claim names code this
  chain does not hold"). A claim that the new code is to check names the
  new hash.
- **No flag is needed, and a deploy sets none.** Any stored code may be
  named, with nobody's approval. The flag `isVerify` of an account's code
  row is for the chain's own verify services: the code a PRODUCER's claim
  names has to be held by one of them, an account that the chain's
  consensus lists and whose code row carries the flag (claims.md, "Code
  under a producer's claim stays"). It is set by `setcode.setFlags`, which
  takes only `setcode` itself as its sender, and it is no part of an app's
  deploy.
- **What that code is given, what it may do and what a proof costs** is in
  claims.md, sections 6 and 7, and is not repeated here.
- **Which code an app's plugin may hand in evidence for** (a claim and its
  proof, sent with a transaction) is the page host's rule
  (`packages/user/Supervisor/ui/src/host/verifiers.ts`): the code of the
  app's own account, of a service its package installs with it, and of its
  own `+255`, with no flag asked.

`server/nodelocal.wasm` is carried and uploaded with the folder, and never
installed by a deploy: a node's operator installs it. The deploy says so
in one line. It is served at `/server/nodelocal.wasm`, so an operator can
fetch and check it.

## The two actions

```
setcode.authCode(service: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8)
ipfs.deploy(folder: String, code: [CodeFile { sub: u8, name: String }], site: bool) -> [u8]
```

**`setcode.authCode(service, codeHash, vmType, vmVersion)`** is an account's
consent, for the rest of the transaction it is in, to ONE `setCode` of
`service` by any sender, with code whose sha-256 is `codeHash` (the code as
`setCode` is given it: one Brotli stream, doc/consensus/claims.md section
5), under exactly that VM type and execution version (the version as it is recorded:
0 is the chain's default, here as in `setCode`). The sender is a primary
account, and `service` is the sender or one of its numbered sub-accounts
(`app` for `app+1`): a sub-account consents to no code, not even its own.
The `setCode` that uses the consent removes it. Nothing is stored: it is
held in the service's memory, which lives for one transaction (below).
`setCode` sent by the primary account, for itself or for one of its
sub-accounts, needs no consent; sent by any other account, the
sub-account itself included, it needs the primary's consent to exactly
that code.

**`ipfs.deploy(folder, code, site)`**, sent by the app's account:

1. `folder` is a path in the sender's own files (`/todo-1`).
2. For each of `code`: `name` is the path of a file in that folder
   (`server/todo.wasm`), and the code of the sender (`sub` 0) or of its
   sub-account `sub` (`1`: `+1`, …). The file is a module as it was
   compiled. Its bytes are read, and the code is one Brotli stream that
   holds them NOT compressed (`psibase::code_not_compressed`: no
   compressor runs in a transaction), with the file's length as the size
   stated. If the account already runs that code, the file is skipped:
   nothing is set or billed, and no consent is needed. Otherwise
   `setcode.setCode(account, 0, 0, size, code)` is called, which uses the
   consent the sender's primary account gave with `authCode` for exactly
   that code (for a primary sender that is the sender itself;
   `psibase::app_deploy::deployed_code_hash` of the file), VM type 0 and
   version 0.
3. With `site`: the folder itself becomes `/site` of the sender's files,
   as `setPath("/site", id)` does (nothing is copied: the same id under
   one more name). If it is the site already, nothing is written. That
   KEEPS the folder and publishes nothing: the sender's own
   `setcode.setEntry` and `ipfs.followEntry`, which a tool sends after
   this action in the same transaction, do (SITES.md, "What is
   published").
4. The answer is the `sub`s whose code was set.

If anything is refused, the whole transaction is: code and pages change
together or not at all.

**Why these arguments.** A path, not a content id: the action then works
only on what the sender's own files name, which the store guarantees is
stored whole, and a release keeps a name to roll back to. `sub` as a
number: the action cannot be told to set the code of an account that is
not the sender or one of its numbered sub-accounts. Explicit code files:
the chain parses no JSON. `site` is a yes or no, because the layout fixes
what the site is (the folder). The code hashes are not arguments:
`authCode` is where the account names them, and `setCode` checks them.

**What "already runs it" compares.** The sha-256 of the stream that holds
the file's bytes not compressed, against the code hash `setCode` recorded
for the account. The file is read and hashed to compare, whatever its
size (and `setCode` is not called when it is what runs). The execution
version is not compared: code that is skipped keeps the version it was
deployed under. Two places form that hash: `store::changed_code` (the
service) and `app_deploy::deployed_code_hash` (the tool, for a folder of
a directory and for a stored folder alike: "How a code file becomes the
hash that is authorised", above).

**Not built: a folder that holds its code compressed.** That is the app
half of #2480: the code file is then the Brotli stream itself, its entry
states what it inflates to, the file's id is what `setCode` records, and
a code file that did not change is skipped without a read. Until then
the code of an app that is deployed from a folder is stored not
compressed, and is counted by its own length; and every deploy READS AND
HASHES each code file of the folder, changed or not, to find whether the
account already runs it (the folder knows the file by the hash of its
module, the chain knows the code by the hash of the stream). Before code
was stored as a stream, a code file that had not changed was compared
without a read.

### A code file must be where a transaction can read it

A chunk's bytes are kept in one of two tiers (FORMAT.md): objective (0), a
row a transaction can read; replicated (1), a row every node has and
serves and no transaction reads. Pages belong in the second. `setCode` is
called inside a transaction, so a code file's chunks must be in the first:
`putChunks(chunks, 0)`. `deploy` refuses a code file that is not:

    the code file server/todo.wasm is stored where no transaction can read it:
    put its chunks again in the objective tier (putChunks with tier 0), then deploy

Putting the same chunks again with tier 0 moves them; the file's id and the
folder's do not change. `psibase files upload` stores the code files that
`psibase.json` names in the objective tier, and puts again as objective any of
them the chain has only as replicated. A code file is one chunk or one node
of chunks (1,024 chunks); it is not empty and not stored compressed.

### The memory `authCode` is held in

- A service's instance, and so its memory, is made at its first call in a
  transaction and kept until the transaction's context is dropped: one
  instance per service per transaction, in both nodes (Rust:
  `psinode-native/src/transaction_context.rs`, `execution_contexts`,
  cleared in `Drop`; C++: `TransactionContextImpl::executionContexts`).
  A second transaction gets a new instance and cannot see a consent given
  in the first (`service/src/tests/deploy.rs` shows it, two transactions
  in one block). `accounts.preapproveAcc` keeps its list the same way.
- A failed nested call does not leave a consent behind to be used by a
  transaction that goes on: a transaction in which any call fails, fails
  whole. Where a service's abort is handed to its caller
  (`SystemContext::returnAborts`), the caller can only read or replace the
  error: `aborting` is set, every later call and write fails
  (`fail_if_aborting`), and the transaction fails at its root.
- A call that changes the run mode (subjective or callback mode) runs in
  other instances (`alt_exec_contexts`), which cannot write the chain's
  state: a consent given there is not in the instance that `setCode` runs
  in.
- A consent no `setCode` used is gone with the transaction.

## Every change of code and of a site is proven, and told

Code and pages are content-addressed. So a client that holds a proof of
what an account's code and site ARE can check every wasm and page it is
served, from any provider; only the state transitions are left to the
producers' attestation. Two merkle events (through the `merkle` service,
`packages/user/Merkle`) say what they are:

| | emitter | key | value: the account (u64 little-endian), the hash (32 bytes), and for code the VM type and version (a byte each): 42 and 40 bytes | when |
|---|---|---|---|---|
| code | `setcode` | the account, 8 bytes little-endian | `CodeSet { account: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8 }` | every time the code an account runs changes: `setCode` (direct, or with `authCode` as `deploy` calls it) and `setCodeStaged`. `codeHash` all zeros: the code was removed |
| site | `ipfs` | the account, 8 bytes little-endian | `SiteSet { account: AccountNumber, folder: Checksum256 }` | every time the folder the store holds as the account's published one becomes another folder, which is in `followEntry` and nowhere else: a publish, a roll-back to an earlier folder, a take-down (SITES.md, "What is published"). `folder` all zeros: nothing is published for the account |

Both are kept 30 days (the most `merkle` keeps a proof). What does not
change emits nothing: code that is skipped, a `followEntry` that finds
the store holding the folder the entry names already. The latest event
under (emitter, key) and its proof: `merkle+1`'s `proof(emitter, key)`
(key in hex).

**A change of an account's files is no change of its site**
(gofractally/psibase#3435). `deploy`, `setPath`, `mkdir`, `mv`, `cp` and
`unpin` change what is KEPT at a path, also at `/site` and under it, and
what is served is the folder the account's code entry names, where the
store holds it as published. So none of them emits `SiteSet` or tells
anybody of a site: an upload under `/site` is told to the account alone,
as a change of its files. A tool that deploys sends the entry and
`followEntry` in the same transaction, and the one SITE event of that
transaction comes from the follow. The entry's own change is proven and
told by `setcode` where it is written (`EntrySet`, `EntryChanged`); the
site's, here, where the store takes the entry up: only from there on are
the pages of the new folder answered.

A host that runs an app's client plugin listens for both: `ipfs`' site
event, and `setcode`'s `EntryChanged` of the pages' kind
(gofractally/psibase#3446). An entry that changed and was not followed
changes what the address answers ("not there", SITES.md's rule) with no
site event at all, and `EntryChanged` is the only word of it. A publish
that is followed tells such a host twice in one block; it notes one
change.

`setcode` emits where nothing that sets code can go round it: in the
service itself, after the code row and the code are written. It is a
system service and `merkle` a user package installed after it, so there is
no package dependency: `setcode` emits when `merkle` and `events` have
code and `events` has opened the tree of the block's merkle events (its
new action `merkleOpen`: true from its `init` or its first block on).
`ipfs` depends on `Merkle` and asks `merkleOpen` too. **Not covered: the
code a boot sets** before that (the chain's first services and the
packages of the boot: an emit there fails, so none is made), and code on
a chain without `merkle`. What a chain starts with has to be attested
some other way. **Nor the code of `merkle` and `events` themselves**: the
emit runs through both, so it would run the code being set, and a faulty
one could never be replaced (`Merkle/service/src/tests.rs` sets a `merkle`
that fails every call). A `merkle` that fails stops every other change of
code and of a site until it is set right.

The SITES of a boot are covered. A boot stores and publishes every site
after every package's postinstall (`create_boot_transactions` in
`rust/psibase/src/boot.rs`), and the `init` of `events` is one of those:
each site is proven as any other publish
(`service/src/tests/site_changed.rs`, the test of a boot).

A UI event for each, so that a page and the dock can show that a new
version is live:

| | service | event | audience | data |
|---|---|---|---|---|
| code | `setcode` | `CodeChanged` (bit 1; it was there before) | public | PSSZ `{ service, codeHash, vmType, vmVersion }` |
| site | `ipfs` | `UI_SITE_CHANGED` (index 1), sent beside `SiteSet`: once for each change of what is published, from `followEntry` | public, for every account, so that a host that runs the app's plugin hears that it is stale (#2705; and, for the entry's own change, `setcode`'s `EntryChanged` of kind 1: #3446): it says what Files answers about any account's site to whoever asks, and `sites`' `SiteFileChanged` is public too. (Files' other event, index 0, "this account's files changed", stays the account's alone, and is the only one a write under `/site` sends) | the account (u64 little-endian), then the 32 bytes of `folder` |
| entry | `setcode` | `EntryChanged` (bit 2, index 1): one for each `setEntry` that changes the account's row | public | PSSZ `{ account, kind, hash }`, a record that may gain members: today 42 bytes, a one-byte header (41), the account (u64 little-endian), the kind, the 32 bytes of `hash` (all zeros: no entry of that kind) |

### Checking what is served against a proven event

Not built; this is what the two hashes are of.

- **A wasm.** `CodeSet.codeHash` is the sha-256 of the code as `setCode`
  was given it: the Brotli stream, not the module it inflates to. For a
  folder's code file that is `app_deploy::deployed_code_hash` of the bytes
  served: form the stream that holds them not compressed, hash it, and
  compare.
- **A page.** `SiteSet.folder` is the sha-256 of the site folder's one
  directory node, in the IPFS form (dag-pb, UnixFS directory; FORMAT.md):
  the digest of the folder's content id, which is also the
  `Psibase-Site-Version` header of every reply from the site. To check the
  file at `a/b.html`: get the directory node of the site folder and check
  its sha-256 is `folder`; find the link `a` in it (a link is a name and a
  content id), get that node, check its sha-256 is the link's digest; find
  `b.html`. If its id is a raw one (a file of one chunk), the sha-256 of
  the bytes served is its digest. If it is a dag-pb one (a larger file),
  get the file's tree node, check it, and check each chunk's sha-256
  against its link, in order. A file stored compressed is linked as
  `b.html.br`, and the bytes hashed are the stored (compressed) ones, as
  sent with `Content-Encoding: br`. The store keeps a folder as its list of entries, not as
  those bytes: the node is made again from the list
  (`ipfs_core::folder_node`), which gives the same bytes. Which query hands
  a client the entries (or the node) for this is not settled.

## From the command line

`psibase` (the tool that installs packages: its uploader is the one used
here, `psibase::SitePlan`).

```sh
# Once: the app's account (any way an account is made), e.g. on a test chain
psibase create -i todo -a <node>

# Upload the directory as the folder /todo-1 of the account's files.
# Only what the chain does not have is sent; the code files that psibase.json
# names go to the objective tier, everything else to the replicated one.
psibase files upload ./todo-1 -S todo -a <node> [-s <key>]

# Deploy it: ONE transaction (authCode for each code file that changed,
# then ipfs.deploy, then what publishes the folder: setcode.setEntry and
# ipfs.followEntry). Prints what was set and what was skipped.
psibase files deploy ./todo-1 -S todo -a <node> [-s <key>]


# The releases in the account's files. The one whose id is the id of the
# folder kept at /site is marked "kept at /site": the note reads the path,
# not what is published.
psibase files ls -S todo -a <node>

# Roll back: deploy a folder that is ALREADY in the account's files, by its
# path. Its files are read from the chain and held to what a directory is
# held to: no directory, and no old build, is needed.
psibase files deploy --stored /todo-1 -S todo -a <node> [-s <key>]
```

- `--to /name` says where the folder is in the account's files; left out,
  it is the directory's own name (`./todo-1` is `/todo-1`). A new release
  is uploaded under another name (`--to /todo-2`) and deployed.
- **The account needs fuel** before it can store files or set code: an
  account that was just made has none, and both commands then say so in
  one sentence. Giving an account its first fuel is gofractally/psibase#2483.
- An upload prints its plan first and "Uploaded." last. If it fails it
  says so last, with what was stored; the folder is put in the account's
  files only by the upload's last step, so a `deploy` after a failed
  upload finds no folder and says that.
- After a deploy the app's address on the node is printed. A node that
  asks who is asking answers `401` to a fetch with no session.
- `files deploy` reads `psibase.json` of the directory and refuses unless the
  account's folder at that path has the same id as the directory: what is
  deployed is what is on disk.
- `files deploy --stored` reads EVERY file of the stored folder from the
  node, by the folder's id and then each file's own, and passes them
  through the checks and the hash of a directory's files ("`psibase.json`"
  and "How a code file becomes the hash that is authorised", above). So
  it costs a read of the whole folder.
- On a first deploy the transaction also makes the sub-accounts that get
  code (`auth-delegate.newAccount`, owned by the account) and registers
  `+1` as the account's server (`http-server.registerServer`).
- `files upload` works for any directory (no `psibase.json`): `--objective
  <file>` stores a file where a transaction can read it. Hidden names
  (`.git`) are left out, links are not followed, empty directories are not
  uploaded, and a file named `<name>.br` is stored as the Brotli form of
  `<name>` (FORMAT.md, "Compressed files").

## Publish and upgrade your own app on a production chain

This is the whole route for a person with an account on a network that
asks everybody to sign in, and no access to the node: from a signed-up
account to an app that other people add from the store, and then to a new
release of it. Every command below was run as written on such a chain
(2026-12-14, this tree, with `examples/todo` built as the account
`mytodoapp`); the outputs are from that run.

**The folder you deploy.** `./todo-1` below is a build of `examples/todo`
under the app's account name. In `examples/todo`: set `"account"` in
`psibase.json` to `<app>` (examples/todo/README.md, step 2), build
(step 3), and keep the build as a release under a name of its own
(step 4.3):

```sh
./build.sh
cp -R todo.app todo-1
```

Run the commands of steps 5 to 7 from that directory. An app of your own
is the same: a folder with a `psibase.json` ("`psibase.json`" above).

**What this route puts in files, and what each key can do.** Two private
keys end up in files on your computer:

- `dev.pem`: your own account's SIGNING key, written out of the terminal
  client's vault. Anyone who has it can act as you (send your tokens, sign
  in as you) until you replace it ("Sign out other devices" at the keys
  screen). It cannot change your owner key or your recovery partner.
- `app.key`: the app account's ONE key, owner and signing key both.
  Anyone who has it can replace the app's code and pages and spend the
  app's fuel.

There is no route yet that deploys an app with no key in a file. Keep both
where only you can read them, and delete `dev.pem` when you are done: the
app is deployed and upgraded with `app.key` alone.

Short names used below:

```sh
NODE="-a https://<network>/ --ca <DIRECTORY that holds the network's ca.pem>"
CLNODE="-a https://<network> --ca <the same DIRECTORY>"
```

`--ca` is only for a network whose certificate is signed by an authority
of its own; a network with a public certificate does not need it. Both
tools take it in one form, the DIRECTORY that holds the authority's
`ca.pem`, and both read it from `PSIBASE_CA` when the option is not
given. Without it `psicl` says, of such a network:

```
psicl: asking the node which network it is: error sending request … invalid peer certificate: UnknownIssuer
```

### 1. Your account, and its signing key in a file

1. **Sign up** in a browser, with a passkey, as the network's front page
   offers. Your account's name is `<you>` below.
2. **Hand your account to the terminal client.** `psicl` needs
   `vault.wasm` beside its own binary (or named by `PSICL_VAULT_WASM`).
   Its vault must have a password before it takes a key in:

   ```sh
   psicl vault unlock   # the first time: asks you to choose the vault's password
   psicl $CLNODE        # opens the home screen
   ```

   On the home screen press Enter on "Sign in", Enter on "Sign in with
   your browser", type your account's name and press Enter: the screen
   then shows a link and a code. Open the link in the browser where your
   passkey is (the page is the Vault's), TYPE your account's name and the
   code into it, and approve with the passkey. The page then says "Look
   at your terminal". Press `q` to leave `psicl` before the next command.

   **The browser must reach the terminal's own computer.** The page hands
   the key to a port on 127.0.0.1 of the BROWSER's machine, where `psicl`
   listens. With `psicl` on another machine, either set
   `PSICL_SIGNIN_PORT=<port>` for `psicl` and forward that port from the
   browser's machine to the terminal's, or use the other path the sign-in
   screen offers (`p`: the page shows a text to paste into the terminal;
   it exists, and was not run for this page).
3. **Write the signing key to a file:**

   ```sh
   psicl key list                         # the key is named as your account
   psicl key export <you> --pem > dev.pem # asks for the vault's password
   chmod 600 dev.pem
   ```

   (The keys screen of the sign-in page, "Export signing key", gives the
   same key as a file `<you>.active.pem`, with one touch of the passkey
   and no terminal client.)

### 2. A token, so that the node answers the command line

A node that asks who is asking answers a command with no token like this:

```
401 Unauthorized: sign-in required
This node answers only someone it knows. Sign in with `psibase login <ACCOUNT> --sign <KEY>` and give what it prints as --token, or in PSIBASE_TOKEN.
```

```sh
export PSIBASE_TOKEN="$(psibase login <you> -s dev.pem $NODE)"
```

`psibase login` prints `bearer <token>`; `--token` and `PSIBASE_TOKEN`
take it as printed. Every command below is asked with it.

### 3. The app's account, with a key of its own

```sh
psibase key generate -o app.key
psibase create -k app.key <app> -S <you> -s dev.pem $NODE
```

- `<app>` is the `"account"` of the folder's `psibase.json`, and the code
  is compiled for that name (see "Code runs only as the account it was
  compiled for").
- **An account a person makes has a name of 8 characters or more.** A
  shorter one is refused: `account name must be at least 8 characters:
  todo`. (Shorter names are the network's own to give.)
- You are the account's maker; it answers to `app.key` only.

### 4. Fuel for the app's account

Storing files and setting code is paid for by the app's account, and a new
account has none. Without it the upload says:

```
UPLOAD FAILED. Nothing was uploaded, and there is no folder /todo-1 in the files of mytodoapp.
Error: mytodoapp has no fuel: an account needs fuel before it can store files or set code, and this one has none (or not enough). Give mytodoapp fuel, then run this command again. (The network said: "mytodoapp has insufficient resource balance".)
```

Fuel is the network's token held for an account by the resource service.
You give the app's account some of your own tokens as fuel with one
transfer: from your balance, to what `vserver` holds for `<app>` under its
fuel kind (31). `<token>` is the number of the network's token (your
Wallet shows it; 1 on a network made with the default sets), and the
amount is in the token's smallest units (10,000,000 is 1,000.0000):

```sh
cat > fuel.json <<JSON
[{"sender":"<you>","service":"tokens","method":"transfer","data":{"token_id":<token>,
  "from":{"trustee":"<you>","beneficiary":"<you>","kind":0,"tag":"0"},
  "to":{"trustee":"vserver","beneficiary":"<app>","kind":31,"tag":"0"},
  "amount":{"value":10000000},"memo":"fuel","data":"","flags":0,"terms":0}}]
JSON
psibase push -s dev.pem $NODE - < fuel.json
```

There is no shorter command for another account's fuel today; the
Wallet's "Add fuel" is for your own account.

WHAT IT COST, once, without promising prices: a 1.4 MB app's two uploads,
two deploys and two listings took about 483 of the network's token in fuel
at a new chain's default prices (figures from one rehearsal at default
prices, on Linux, 2026-12-14): the first upload 298.30, the first deploy
154.14 (a third of the total: setting code is paid for too), the listing
0.08; then a second upload of 4 of 17 chunks 30.31, and a deploy that
changes no code 0.04. A later release pays for what changed.

### 5. Upload, deploy, list

```sh
psibase files upload ./todo-1 -S <app> -s app.key $NODE
psibase files deploy ./todo-1 -S <app> -s app.key $NODE
psibase files list   ./todo-1 -S <app> -s app.key $NODE
```

```
./todo-1: 16 files, 1430739 bytes, folder id bafybeib2f3…
psibase.json: an app folder of mytodoapp; code files, stored where a transaction can read them: server/todo.wasm, server/todo-query.wasm
to upload (nothing is sent yet): 16 of 17 chunks (1430478 of 1430739 bytes), 1 file trees, 7 folders
Uploaded. mytodoapp/todo-1 is now folder bafybeib2f3…

mytodoapp deployed from mytodoapp/todo-1 (folder bafybeib2f3…), in one transaction
  code   mytodoapp: set from server/todo.wasm (5059032c…)
  code   mytodoapp+1: set from server/todo-query.wasm (8f5f840b…)
  site   mytodoapp/site is now this folder: its pages are under site/, the rest is served from its own place
  store  mytodoapp is not in the app store. To list this release: psibase files list ./todo-1
  at     https://mytodoapp.<network>/
         (a node that asks who is asking answers 401 to a fetch with no session: open it in a browser and sign in)
  note   5 dependencies are listed in psibase.json; nothing checks them yet

To do: mytodoapp is listed in the app store from mytodoapp/site (productivity)
```

- The deploy is ONE transaction: the code of the account and of its query
  service, and the site.
- Signed with a key that is not the app's, it is refused and nothing
  changes: `Authorization for mytodoapp -> setcode::authcode failed`.
- A deploy lists nothing by itself: for an app that is not in the store
  it ends with the `store … is not in the app store` line, which names
  the command that lists it.
- `files list` reads the folder's `profile.json`. It is sent ONCE: from
  then on every deploy carries the listing (step 6). Another person then
  finds the app in Home, under the store's list, presses Add, and opens it
  from their apps.

### 6. A new release

Change the app, build it again, keep the build under a new name
(`./build.sh`, then `cp -R todo.app todo-2`: examples/todo/README.md,
step 7), upload it and deploy it. That is all: an app that is listed
STAYS LISTED.

```sh
psibase files upload ./todo-2 -S <app> -s app.key $NODE
psibase files deploy ./todo-2 -S <app> -s app.key $NODE
```

```
mytodoapp deployed from mytodoapp/todo-2 (folder bafybei…), in one transaction
  code   mytodoapp: set from server/todo.wasm (d57ef309…)
  code   mytodoapp+1: unchanged, skipped (server/todo-query.wasm)
  site   mytodoapp/site is now this folder: …
  store  To do 2: mytodoapp is listed in the app store from mytodoapp/site (productivity), with this release
  at     https://mytodoapp.<network>/
  …
```

- Only what changed is uploaded (a release that changes one page sends 1
  chunk of 17), and code that did not change is not set again.
- **The listing goes with the deploy.** For an app that is listed from its
  site, `files deploy` reads the new folder's `profile.json` and sends the
  listing in the deploy's own transaction: the `store` line says so. The
  app is in the store before the deploy and after it, with the new
  release's name, summary and category, and the people who added it keep
  it. `files list` is only the FIRST act of listing (step 5).
- **A release with no `profile.json` the store takes leaves the store**,
  and the command says so, in capitals:

  ```
  STORE  mytodoapp HAS LEFT THE APP STORE with this release: it was listed from the site it had, and the folder has no profile.json. Add one and list it again (psibase files list)
  ```

  **Once the app has left the store, a deploy does not bring it back.**
  The next release that has a `profile.json` is deployed and NOT listed
  (to the tool, an app that left the store and one that was never listed
  look the same), and the deploy ends with:

  ```
  store  mytodoapp is not in the app store. To list this release: psibase files list ./todo-4
  ```

  Send that `files list` yourself, once; the deploys after it carry the
  listing again. (The other way back is step 7: a roll-back to the release
  the store last listed.)

- **A page that is open is not told.** It keeps showing the old release,
  with no notice, until the person loads it again.

### 7. Back to an earlier release

Every release is still in the account's files:

```sh
psibase files ls -S <app> $NODE
psibase files deploy --stored /todo-1 -S <app> -s app.key $NODE
```

```
mytodoapp/: 3 entries, folder id bafybeieoh2…
  folder      1432097  bafybeih7qz…  site/  (app folder)
  folder      1432093  bafybeib2f3…  todo-1/  (app folder)
  folder      1432097  bafybeih7qz…  todo-2/  (app folder; kept at /site)

mytodoapp deployed from mytodoapp/todo-1 (folder bafybeib2f3…), in one transaction
  …
  store  To do: mytodoapp is listed in the app store from mytodoapp/site (productivity), with this release
```

`deploy --stored` needs no directory of your computer: the folder, and its
`profile.json`, are read from the account's files, and the app stays
listed, under that release's words. A roll-back changes code and pages,
not data.

A roll-back also brings back an app that has LEFT the store, with no
`files list`, when it is to the release the store last listed: the store
kept its row, which names that folder, and the row is true again. (The
deploy prints no `store` line then; look at the store.)

## Not built (later steps of #2482)

The Deploy button in Files; compressed code (#2480); the dependency check;
the removal of `stageCode`/`setCodeStaged` (the package installer still
uses them); what Packages becomes; deploying without signing in as the
app's account (#2481).

## The app's listing in the store

The files a store shows an app from (`profile.json`,
`terms-of-service.md`, `appstore/`) are the app's own description, and
their format is in "The app's own description", above. How an app gets
listed in the App Store (`psibase files list`, once), and what the store
shows of each file, are in `../AppStore/STORE.md`. The action
`ipfs.deploy` does nothing with these files; the command `psibase files
deploy` reads `profile.json` to keep a listed app listed ("A new
release", above).
