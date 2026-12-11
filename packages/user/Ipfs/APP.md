# An app is a folder; deploying it is one transaction

(gofractally/psibase#2482, step 1: the chain side and the command line. The
store itself: FORMAT.md. How a site is served: SITES.md.)

A release of an app is a folder in the files of the app's account: its
service code, its pages, and `app.json`, which says what is what. Deploying
the folder sets the account's code from it and points the account's `site`
at it, in one transaction. The folder stays in the account's files under
its own name, so deploying an earlier one again is the roll-back.

```
todo-1/
  app.json              what this folder is
  service.wasm          the service: the code of the account
  query.wasm            its query service: the code of <account>+1
  index-2.wasm          an index service: the code of <account>+2 (and so on)
  site/                 the pages; becomes the account's /site
    index.html
    client-plugin.wasm  the client plugin, fetched as /client-plugin.wasm
    cli.view.wasm       the terminal view, fetched by clpsi as /cli.view.wasm
    _spa  _csp          the site's settings (below)
```

## `app.json`

```json
{
  "account": "todo",
  "name": "To do",
  "description": "A list of things to do",
  "code": { "service.wasm": "", "query.wasm": "+1", "index-2.wasm": "+2" },
  "client-plugin": "site/client-plugin.wasm",
  "cli": "site/cli.view.wasm",
  "site": {
    "folder": "site",
    "single-page": false,
    "content-policy": "default-src 'self';frame-ancestors 'self' home.{{root}};"
  },
  "dependencies": {
    "tokens": { "reason": "it moves tokens", "schema": "5b1f…" }
  }
}
```

| Member | Meaning |
|---|---|
| `name` | The app's name, as people are shown it. Required; everything else may be left out |
| `description` | A sentence about it |
| `account` | The account the app was built for. Required with `code`: a service reads and writes its tables under the name compiled into it, so its code runs only as that account (below). A deploy by another account is refused by the command |
| `code` | Each code file, and the account it is the code of: `""` the app's account, `"+1"` its query service, `"+2"` to `"+255"` its index services |
| `client-plugin`, `cli` | The client plugin and the terminal view, by their path in the folder. They are fetched from the app's site by fixed names, so they are `<site folder>/client-plugin.wasm` and `<site folder>/cli.view.wasm`; anything else is refused. Deploy does nothing with them: they are files of the site |
| `site.folder` | The sub-folder that becomes the account's `/site`. No `site`: the account's site is left as it is |
| `site.single-page`, `site.content-policy` | What the site's settings are. The settings themselves are files of the site folder (below); what is said here must be what the files say, or the command refuses |
| `dependencies` | The services the app was built against, by account: `reason` for people, and `schema`, the sha-256 (hex) of that service's schema as the build extracted it. For clients to check before a deploy; a mismatch is a warning, not a failure. **Nothing writes or checks `schema` yet**, and how a client gets the schema to compare is not settled |

A code file is a file of the folder itself (a name, not a path), ends in
`.wasm`, and is the module as compiled: **not compressed**. A `.wasm.br`
named as code is refused with a sentence that says so (compressed code is
gofractally/psibase#2480), and so is a `.wasm` whose bytes are not a
module. A member that is not in this table is refused, so a mistyped one
is not passed over.

The chain never reads `app.json`. The client reads it and passes what it
says as the arguments of `deploy`; it is stored in the folder so that the
folder says what it is to whoever looks at it later.

### Code runs only as the account it was compiled for

`#[psibase::service(name = "todo")]` compiles the name into the module:
its tables are opened under `todo`. Deployed to `mytasks`, its first read
or write of a table fails (`mytasks cannot read from another service's
prefix: todo:0`: the database gives a service only its own rows). Nothing
on chain can check the name in a module, so it is not checked there:
`app.json`'s `account` is what the command holds the deploying account
to. A query service compiled as `todo+1` may read `todo`'s rows: the
sub-accounts of one primary share read access.

### The site's settings are files of the site folder

They are served from where they are, and change with the site in the one
write that switches it (SITES.md, "Settings"). `app.json` repeats them so
that the folder says what it is; the files are what counts.

| Setting | How it is set | State |
|---|---|---|
| single-page mode | a file `_spa` in the site folder (any content) | works |
| content policy | a file `_csp` in the site folder: the policy, one line, `{{root}}` for the network's host. A page that runs in the dock needs `frame-ancestors 'self' home.{{root}}` in it | works |
| cache | none: every file is sent with its content id as `ETag` and `Cache-Control: no-cache` (kept by the browser, asked for again each time, answered `304`) | not a setting |

### An app with a query service serves its own pages

An account whose query service is registered as its server gets no `site`
folder behind its back (SITES.md, "Who answers"): the query service ends
its `serveSys` with `serve_site(&request, "site")` (Rust) or
`serveSite(request, "site")` (C++), and that is what serves `/site`. An
app of pages only (no code) needs nothing: the folder is served by the
rule for an account with no server.

### Schemas

The folder carries none and deploy sets none. (`psibase push` packs an
action's JSON arguments by the schema `packages` holds for the service,
which only `packages.setSchema`, sent by the account, sets.) Where an
app's schema goes is a later step of #2482.

## The two actions

```
setcode.authCode(service: AccountNumber, codeHash: Checksum256)
ipfs.deploy(folder: String, code: [CodeFile { sub: u8, name: String }], site: Option<String>) -> [u8]
```

**`setcode.authCode(service, codeHash)`** is an account's consent, for the
rest of the transaction it is in, to ONE `setCode` of `service` by any
sender, with code whose sha-256 is `codeHash`. The sender is `service`
itself or, for a numbered sub-account, its primary (`app` for `app+1`).
The `setCode` that uses the consent removes it. Nothing is stored: it is
held in the service's memory, which lives for one transaction (below).
`setCode` sent by the account itself needs no consent, as before.

**`ipfs.deploy(folder, code, site)`**, sent by the app's account:

1. `folder` is a path in the sender's own files (`/todo-1`).
2. For each of `code`: `name` is a file of that folder, and the code of
   the sender (`sub` 0) or of its sub-account `sub` (`1`: `+1`, …). If the
   account already runs it, the file is skipped: nothing is read, copied or
   billed, and no consent is needed. Otherwise its bytes are read and
   `setcode.setCode(account, 0, 0, bytes)` is called, which uses the
   consent the sender gave with `authCode` for exactly those bytes.
3. With `site`: that sub-folder of `folder` becomes `/site` of the sender's
   files, as `setPath("/site", id)` does (nothing is copied: the same id
   under one more name). If it is the site already, nothing is written.
4. The answer is the `sub`s whose code was set.

If anything is refused, the whole transaction is: code and pages change
together or not at all.

**Why these arguments.** A path, not a content id: the action then works
only on what the sender's own files name, which the store guarantees is
stored whole, and a release keeps a name to roll back to. `sub` as a
number: the action cannot be told to set the code of an account that is
not the sender or one of its numbered sub-accounts. Explicit code files
and site: the chain parses no JSON. The code hashes are not arguments:
`authCode` is where the account names them, and `setCode` checks them.

**What "already runs it" compares.** The sha-256 of the file's bytes as
stored against the code hash `setCode` recorded for the account. A file of
one chunk (up to 1,048,576 bytes) is named in its folder by exactly that
hash, so the comparison reads nothing. A larger file is named by its tree
of chunks, so its chunks are read and hashed to compare (and `setCode` is
still not called when it is what runs). The execution version is not
compared: code that is skipped keeps the version it was deployed under.
With compressed code (#2480) the stored bytes are no longer the code:
`store::changed_code` (the service) and `files_deploy` (the command line)
are the two places that must then compare what `setCode` records for
compressed code.

### A code file must be where a transaction can read it

A chunk's bytes are kept in one of two tiers (FORMAT.md): objective (0), a
row a transaction can read; replicated (1), a row every node has and
serves and no transaction reads. Pages belong in the second. `setCode` is
called inside a transaction, so a code file's chunks must be in the first:
`putChunks(chunks, 0)`. `deploy` refuses a code file that is not:

    the code file service.wasm is stored where no transaction can read it:
    put its chunks again in the objective tier (putChunks with tier 0), then deploy

Putting the same chunks again with tier 0 moves them; the file's id and the
folder's do not change. `psibase files upload` stores the code files that
`app.json` names in the objective tier, and puts again as objective any of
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

| | emitter | key | value: 40 bytes, the account (u64 little-endian) then the hash | when |
|---|---|---|---|---|
| code | `setcode` | the account, 8 bytes little-endian | `CodeSet { account: AccountNumber, codeHash: Checksum256 }` | every time the code an account runs changes: `setCode` (direct, or with `authCode` as `deploy` calls it) and `setCodeStaged`. `codeHash` all zeros: the code was removed |
| site | `ipfs` | the account, 8 bytes little-endian | `SiteSet { account: AccountNumber, folder: Checksum256 }` | every time the folder `/site` of the account's files becomes another folder: `deploy`, `setPath`, `mkdir`, `mv`, `cp`, `unpin`, whether they name `/site`, something under it, or the whole files. `folder` all zeros: there is no `/site` folder |

Both are kept 30 days (the most `merkle` keeps a proof). What does not
change emits nothing: code that is skipped, a site that is already that
folder. The latest event under (emitter, key) and its proof:
`merkle+1`'s `proof(emitter, key)` (key in hex).

`setcode` emits where nothing that sets code can go round it: in the
service itself, after the code row and the code are written. It is a
system service and `merkle` a user package installed after it, so there is
no package dependency: `setcode` emits when `merkle` and `events` have
code and `events` has opened the tree of the block's merkle events (its
new action `merkleOpen`: true from its `init` or its first block on).
`ipfs` depends on `Merkle` and asks `merkleOpen` too. **Not covered: the
code and the sites a boot sets** before that (the chain's first services
and the packages of the boot: an emit there fails, so none is made), and
code on a chain without `merkle`. What a chain starts with has to be
attested some other way. **Nor the code of `merkle` and `events`
themselves**: the emit runs through both, so it would run the code being
set, and a faulty one could never be replaced
(`Merkle/service/src/tests.rs` sets a `merkle` that fails every call). A
`merkle` that fails stops every other change of code and of a site until
it is set right.

A UI event for each, so that a page and the dock can show that a new
version is live:

| | service | event | audience | data |
|---|---|---|---|---|
| code | `setcode` | `CodeChanged` (bit 1; it was there before) | public | PSSZ `{ service, codeHash, vmType, vmVersion }` |
| site | `ipfs` | `UI_SITE_CHANGED` (index 1) | the account itself | the account (u64 little-endian), then the 32 bytes of `folder` |

### Checking what is served against a proven event

Not built; this is what the two hashes are of.

- **A wasm.** `CodeSet.codeHash` is the sha-256 of the module's bytes as
  `setCode` was given them: hash the bytes served as the account's code and
  compare. (With compressed code, #2480, it must be said whether this is
  the hash of the compressed or of the inflated bytes.)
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
# Only what the chain does not have is sent; the code files that app.json
# names go to the objective tier, everything else to the replicated one.
psibase files upload ./todo-1 -S todo -a <node> [-s <key>]

# Deploy it: ONE transaction (authCode for each code file that changed,
# then ipfs.deploy). Prints what was set and what was skipped.
psibase files deploy ./todo-1 -S todo -a <node> [-s <key>]


# The releases in the account's files; which one's site is live
psibase files ls -S todo -a <node>

# Roll back: deploy a folder that is ALREADY in the account's files, by its
# path. app.json and the code files' hashes are read from the chain: no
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
- `files deploy` reads `app.json` of the directory and refuses unless the
  account's folder at that path has the same id as the directory: what is
  deployed is what is on disk.
- On a first deploy the transaction also makes the sub-accounts that get
  code (`auth-delegate.newAccount`, owned by the account) and registers
  `+1` as the account's server (`http-server.registerServer`).
- `files upload` works for any directory (no `app.json`): `--objective
  <file>` stores a file where a transaction can read it. Hidden names
  (`.git`) are left out, links are not followed, empty directories are not
  uploaded, and a file named `<name>.br` is stored as the Brotli form of
  `<name>` (FORMAT.md, "Compressed files").

## Not built (later steps of #2482)

The Deploy button in Files; compressed code (#2480); the dependency check;
the removal of `stageCode`/`setCodeStaged` (the package installer still
uses them); what Packages becomes; deploying without signing in as the
app's account (#2481).
