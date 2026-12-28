# An app is a folder; deploying it is one transaction

(gofractally/psibase#2482, step 1: the chain side and the command line. The
store itself: FORMAT.md. How a site is served: SITES.md.)

A release of an app is a folder in the files of the app's account, laid out
by where each wasm runs. Deploying the folder sets the account's code from
it and makes the folder the account's site, in one transaction. The folder
stays in the account's files under its own name, so deploying an earlier
one again is the roll-back.

```
todo-1/
  psibase.json              the manifest (below)
  profile.json              the app's profile: name, one line, category, links
  terms-of-service.md       the app's terms of service
  appstore/
    listing.md              the store's description
    img/                    icon and screenshots
  server/                   RUNS ON THE CHAIN (or a node)
    todo.wasm               the account's service          todo.schema.json
    todo-query.wasm         its query service, +1          todo-query.schema.json
    todo-index1.wasm …      index services, +2 …           todo-index1.schema.json
    todo-validate.wasm      a validator, +255              todo-validate.schema.json
    nodelocal.wasm          runs on a node, outside consensus: never deployed
  client/
    client-plugin.wasm.br   RUNS IN THE BROWSER (and under clpsi)
  cli/
    cli.wasm.br             the terminal view: RUNS UNDER clpsi
  site/                     pages, and the site's settings (_spa, _csp)
    index.html
```

A code file is named for the PROJECT it is built from (here `todo`), then
its kind: `<project>.wasm`, `<project>-query.wasm`,
`<project>-index<N>.wasm`, `<project>-validate.wasm`. The project's name is
the account's, unless the project says another: a second implementation of
one account's service does, so that two folders never hold different code
under one name. The names are for people. Which file is the code of which
account is said by `psibase.json` alone (below), and nothing reads it from
a name. The plugin, the terminal view and the node-local service keep the
one name each has above: an app has one of each, they are nobody's code,
and every client asks for them at one address without reading a manifest.

A part an app does not have is absent. `profile.json`, `appstore/` and
`terms-of-service.md` are carried, uploaded and served; nothing here reads
them. `terms-of-service.md` is optional for now: a deploy of a folder
without one says so in a note and goes on.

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
  `/about/` is `site/about/index.html`. Single-page mode and the content
  policy are `site/_spa` and `site/_csp`, as for any site (SITES.md).
- **`/server/…`, `/client/…`, `/cli/…`, `/appstore/…`, `/psibase.json`,
  `/profile.json` and `/terms-of-service.md` are served from the folder's
  own top level**, as they are. Those first names are reserved (`ipfs_core::APP_RESERVED`): a file
  under `site/` with one of them (`site/client/client-plugin.wasm`) is
  never what answers. So a page cannot stand in for the plugin, the
  terminal view, the manifest, the listing, the terms or the code.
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
host (`packages/user/Supervisor/ui/src/host/deps.ts`) and `clpsi`
(`rust/clpsi/src/apps.rs`) ask those addresses and no other.

## `psibase.json`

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
  }
}
```

Every member may be left out (`{}` is an app of pages).

| Member | Meaning |
|---|---|
| `account` | The account the app was built for. Required with `code`: a service reads and writes its tables under the name compiled into it, so its code runs only as that account (below). A deploy by another account is refused by the command |
| `code` | The code files, by their path in the folder, and the account each is the code of: `""` is the app's account, `"+1"` its query service, `"+2"` and up its index services, `"+255"` a validator (any `"+N"`, N from 1 to 255, written plainly). **This map alone says whose code a file is; the file's name does not.** A code file is a `.wasm` file directly in `server/`. Refused: a file named for its kind alone (`server/service.wasm`, `server/query.wasm`, `server/index<N>.wasm`, `server/validate.wasm`; the refusal says the names above), two files for one account, a `.wasm` under `server/` that the map does not name, and `server/nodelocal.wasm` in the map |
| `site` | What the site's settings are: `single-page`, `content-policy`. The settings themselves are the files `site/_spa` and `site/_csp`; what is said here must be what the files say, or the command refuses |
| `dependencies` | The services the app was built against, by account: `reason` for people, and `schema`, the sha-256 (hex) of the bytes of that service's schema file (below). For clients to check before a deploy; a mismatch is a warning, not a failure. **Nothing writes or checks `schema` yet** |

The plugin's and the terminal view's places are fixed by the layout, so the
manifest does not name them. The app's name and description are in
`profile.json`. A member that is not in this table is refused, so a
mistyped one is not passed over.

**Code under `server/` is the module as compiled, not compressed**, until
compressed code is built (gofractally/psibase#2480). A `.wasm.br` there is
refused: "server/todo.wasm.br is compressed code, which cannot be
deployed yet (gofractally/psibase#2480): the folder must hold the module as
compiled, server/todo.wasm". So is a `.wasm` whose bytes are not a
module. `client/` and `cli/` may hold `.wasm.br` now: they are served, not
set as code.

The chain never reads `psibase.json`. The client reads it and passes what
it says as the arguments of `deploy`; it is in the folder so that the
folder says what it is to whoever looks at it later, and it is what makes
a site folder an app folder for the serving rule.

### A schema beside each wasm

`<name>.schema.json` beside `<name>.wasm` (`.br` left out):
`server/todo.schema.json`, `server/todo-query.schema.json`,
`server/todo-index1.schema.json`, `server/todo-validate.schema.json`. It is the
service's schema (its actions, events and tables, as `cargo psibase`
writes it into a package's `service/<name>.json`, member `schema`),
extracted from that wasm's build.

- `files upload` carries them like any file. `files deploy` refuses a code
  file that has no schema beside it: "the code file server/todo-query.wasm has
  no schema beside it: the folder must hold server/todo-query.schema.json, …".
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

The validator (the file `code` gives `"+255"`: `server/todo-validate.wasm`)
is deployed like other code: its code is set on the
account's sub-account `+255` (the last, so the index services never reach
it). **That does not make it a validator.** What does, today:

- A claim of a transaction is checked by calling the service it names in
  verify mode, and a service is run in verify mode only if its code row
  has the flag `isVerify` ("service account … cannot be used in verify
  mode" otherwise: `ExecutionContext`, both nodes). So an ordinary
  transaction cannot name a service without the flag.
- The flag is set by `setcode.setFlags`, which takes only `setcode` itself
  as its sender: the network's own authority (a package install sets it
  for the `verify-*` services), not the account.
- A block signing key's service must have the flag (`producers`). The code
  of every flagged service is part of what a block header says of the
  chain's auth services, and a change of a flagged service's code or flags
  is refused while a change of consensus is pending (`verifySeq`).
- A service in verify mode cannot read the database, and runs under the
  chain's proof limits (`PROOF_WASM_CONFIG_TABLE`). Whether the flag exists
  only because verification is not metered is not established here.

So a deploy prints one line saying that the code is set and what is still
needed (the flag, set by the network's authority). Deploying a usable
validator from a folder would need the flag to be settable for a
sub-account by its primary, which is a decision about who may add work to
every node's verification of every transaction that names it.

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
0 is the chain's default, here as in `setCode`). The sender is `service`
itself or, for a numbered sub-account, its primary (`app` for `app+1`).
The `setCode` that uses the consent removes it. Nothing is stored: it is
held in the service's memory, which lives for one transaction (below).
`setCode` sent by the account itself needs no consent, as before.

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
   consent the sender gave with `authCode` for exactly that code
   (`psibase::app_deploy::deployed_code_hash` of the file), VM type 0 and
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
deployed under. `store::changed_code` (the service) and
`app_deploy::deployed_code_hash` (the command line and the hosts) are the
two places that form that hash.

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
# path. psibase.json and the code files' hashes are read from the chain: no
# directory, and no old build, is needed.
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
given. Without it `clpsi` says, of such a network:

```
clpsi: asking the node which network it is: error sending request … invalid peer certificate: UnknownIssuer
```

### 1. Your account, and its signing key in a file

1. **Sign up** in a browser, with a passkey, as the network's front page
   offers. Your account's name is `<you>` below.
2. **Hand your account to the terminal client.** `clpsi` needs
   `vault.wasm` beside its own binary (or named by `CLPSI_VAULT_WASM`).
   Its vault must have a password before it takes a key in:

   ```sh
   clpsi vault unlock   # the first time: asks you to choose the vault's password
   clpsi $CLNODE        # opens the home screen
   ```

   On the home screen press Enter on "Sign in", Enter on "Sign in with
   your browser", type your account's name and press Enter: the screen
   then shows a link and a code. Open the link in the browser where your
   passkey is (the page is the Vault's), TYPE your account's name and the
   code into it, and approve with the passkey. The page then says "Look
   at your terminal". Press `q` to leave `clpsi` before the next command.

   **The browser must reach the terminal's own computer.** The page hands
   the key to a port on 127.0.0.1 of the BROWSER's machine, where `clpsi`
   listens. With `clpsi` on another machine, either set
   `CLPSI_SIGNIN_PORT=<port>` for `clpsi` and forward that port from the
   browser's machine to the terminal's, or use the other path the sign-in
   screen offers (`p`: the page shows a text to paste into the terminal;
   it exists, and was not run for this page).
3. **Write the signing key to a file:**

   ```sh
   clpsi key list                         # the key is named as your account
   clpsi key export <you> --pem > dev.pem # asks for the vault's password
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

A folder may also hold what the app store shows of the app: `profile.json`
(name, one line, category, links) and `appstore/` (`listing.md`,
`img/icon.svg`, `img/screenshot-1.png` …). The format, and how an app gets
listed (`psibase files list`, once), are in `../AppStore/STORE.md`. The
action `ipfs.deploy` does nothing with these files; the command `psibase
files deploy` reads `profile.json` to keep a listed app listed ("A new
release", above).
