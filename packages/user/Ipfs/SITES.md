# An account's website, served from its files

(gofractally/psibase#2431, piece 4. The store itself: FORMAT.md.)

Publish a folder that holds an `index.html` and it is live at
`https://<account>.<network>/`. Nothing is installed or switched on for the
account: the http service knows the rule. What publishing is, and why a
folder kept at `/site` of your files is not yet published: next.

## What is published

(gofractally/psibase#3374.) An account's pages are the folder its CODE
ENTRY of the kind `SITE_KIND` (1) names. An entry is in a row the node
keeps beside the account's code, written by `setcode.setEntry(account,
kind, hash)`: by the account itself, or by a sender the account gave its
consent for exactly that entry (`authEntry`). The hash of this entry is
the digest of the folder's content id.

Every block header carries a root (`deploymentRoot`) that commits to the
entries and the code of every account that has either, as they are at the
END of that block. A reader who holds a header is shown an account's entry
by a proof under that root: a node started with
`PSIBASE_DEPLOYMENT_PROOFS=1` answers `/native/deployments/<account>` with
its head's header and the account's proof. So the folder an account's
address serves is named by a row that can be checked against a block
header, and not by a path of files that only the file store knows. The
root says which folder the entry names. It says nothing of whether the
file store serves that folder: that is the rule below.

Three actions take part. A tool that publishes sends all three in ONE
transaction, in this order:

1. `ipfs.setPath("/site", <id>)` (for an app folder, `ipfs.deploy`): the
   folder is KEPT in the account's files. A path is where a folder is
   kept: it publishes nothing, and nothing that is served is read from it.
2. `setcode.setEntry(account, 1, <the digest of id>)`, the account's own
   action: the entry NAMES the folder.
3. `ipfs.followEntry(account)`: the file store HOLDS the folder the entry
   names as the account's published one (its row `Published`), so that
   folder stays whole whatever the account's files become. HERE, and
   only here, the change of the account's site is proven and told (the
   merkle event `SiteSet` and the UI event for everybody; APP.md): once,
   where what the store holds becomes another folder, or none, with the
   folder now published, or the folder of all zeros.
   The ENTRY's own change is told by `setcode` where it is written
   (`EntryChanged`, kind 1), and a host that runs the account's client
   plugin listens for that too (gofractally/psibase#3446): between a
   `setEntry` and its follow, and after one that is never followed, the
   address answers "not there" by the rule below, and that event is what
   tells an open host of it.

**The rule.** The store serves an account's pages only while what it
holds as published is what the account's entry names. Both are read when
the pages are asked for (`store::site_of` in `service/src/store.rs`, the
one place the rule is decided).

| the entry | the store holds as published | `<account>.<network>/…` is answered |
|---|---|---|
| names a folder | that folder | its pages |
| names a folder | nothing, or another folder | 404, `nothing is published here: the file store does not hold the folder this account's entry names` |
| none | a folder | 404, `nothing is published here: this account's entry names no pages` |
| none | nothing | the account has no pages here: the not-found of whoever asked |

Never the folder the store followed last, and never the folder at a path.

- **How the two come to differ.** Every tool sends the three together, so
  only by a `setEntry` sent without the follow (to another folder, or the
  removal), and only until `followEntry` is sent.
- **Anyone may send `followEntry`**, for any account. It takes nothing
  from its sender but the account's name: it makes the store hold the one
  folder the account's own entry names, or let go where the account has
  no entry. It is refused, and nothing changes, where the entry names a
  folder the store does not have whole.
- **Any folder the store has whole can be published**, whoever stored it
  and whether or not a path of the account's files names it. A release
  kept under another name is published again by `setEntry` and
  `followEntry`, with no upload: that is the roll-back.
- **Taking pages down** is one transaction too: `setEntry` with the hash
  of zeros (the entry is removed), `ipfs.unpin("/site")`, `followEntry`.
- **What everybody is told, and when** (gofractally/psibase#3435). A
  publish, a roll-back and a take-down are each told once, from the
  follow: the folder now published, or the folder of all zeros where
  the store let go. A `followEntry` that finds the store in agreement
  with the entry tells nothing. A write to the account's files tells
  nothing of a site, at `/site` as anywhere: the account alone hears
  that its files changed. A boot publishes its sites after every
  package's postinstall, so they are proven and told as any other.
- **Who sends them.** `psibase install` and a boot
  (`SitePlan::switch_actions` in `rust/psibase/src/site_files.rs`, one
  group that no transaction splits), `psibase files deploy` and `psibase
  files upload --to site` (`psibase::publish_actions`). An upload to a
  path below it (`--to site/img`) changes the folder kept at `/site` and
  publishes nothing: the tool says so in one line, with the command that
  publishes. The Files app's own page: its banner's button Publish, which
  is the client plugin's `publish_site` (one transaction: the Accounts
  app's plugin adds `setEntry` once the person allowed it, then
  `followEntry`; the folder is the one kept at `/site`, which the page's
  uploads put there before and apart). The plugin's `publish` and the
  page's uploads keep a folder at a path and publish nothing.
- **Not covered: pages kept by `sites`.** A package without `site-store =
  "files"` keeps its pages as rows of the `sites` service (`data/<account>/`).
  Such an account has no entry, and no block header commits to its pages
  until the package moves them to Files. When this was written these
  were Branding, Host, HostLoginPrompt, Profiles, Sites and TestIssuers
  (the node's own packages, XAdmin and the like, keep theirs in the
  node's `x-sites` and are in no chain's header either way).
- **Not yet: the node program written in C++.** It has no table of code
  entries (native table 34): it refuses the put `setEntry` makes
  (`Unrecognized key in nativeConstrained`, `verifyWriteConstrained` in
  `libraries/psibase/native/src/NativeFunctions.cpp`). So a boot of this
  tree fails where the build's tester is that program
  (`PSIBASE_TESTER=cpp`), and that program cannot follow a chain that
  publishes a site, until it has the table.

## Who answers `<account>.<network>/<path>`

In this order. Nothing that was answered before the file store existed is
answered otherwise now.

1. **The server the account registered** (`registerServer`): an app's query
   service. As before.
2. **The `sites` service**: where there is no registered server, or the
   registered server has no answer. As before. `sites` stays functional
   until apps have moved.
3. **The account's published folder in `ipfs`** ("What is published":
   the folder its code entry names; called `site` below, which is its
   name in `serveSite` and no path), where `sites` has nothing at that
   path for the account (no answer, or its 404):
   - an account with NO registered server: the folder as a site
     (`serveSite`: its files, its index pages, and with `_spa` its
     `index.html` for a path that names no file);
   - an account WITH a registered server that had no answer: the folder's
     FILES ONLY (`serveSiteFiles`). A path that names a file, or a
     folder's index, is that file, with the folder's own headers (`_csp`,
     `_csp-paths`, caching). A path that names nothing is 404 and never
     the document: a mistyped `/graphql` or a missing JSON answer is never
     an HTML 200. `/common/...` is not answered on this path either.
4. **Not found**, as before: for a page load, the "Nothing here yet" page
   (which now says to put an `index.html` in the site folder, and links to
   `https://ipfs.<network>/@<account>/site/`); otherwise a plain 404.
   The page is a file of the shared library's site, stored compressed and
   sent as stored, so a page load from a client that does not take Brotli
   gets the plain 404 too, not the page. No line of code says so: the
   page is asked of the file store with the client's own headers
   (`notFoundPage` in `HttpServer.cpp`), the answer without Brotli is 406,
   and a 406 is no page.

The rule is `siteFallbackApplies` in
`packages/system/HttpServer/src/HttpServer.cpp`, for a request (`serve`)
and for a query sent over the events socket (`query`). The file store may
not be installed: `ipfs+1` is asked only if it has code (one read of its
code row). The reply itself is made by the action `serveSite(account,
folder, request)` of `ipfs+1` (`query-service/src/site.rs`), which has the
store's table of content types: there is one copy of it.

A path decides for itself: with `/index.html` in `sites` and
`/css/site.css` only in `site`, the first is `sites`' and the second the
folder's.

**What that means for a site a light client proves.** The proof is of the
folder: its digest is in the event of the publish (`SiteSet`, emitted
where the store takes the folder up), and a light client makes every
reply from it. A row in `sites` is not under that id, and a browser asking
the node is sent the row first. So an account whose site is in Files must
have NO row in `sites`, or a browser and a light client are shown
different pages. Only the account itself can write such rows; a package
that keeps its site in Files (`SITE` in CMake, `site-store = "files"` in
cargo-psibase) writes none, and must not also carry `data/` for the same
account or call `sites.setcsp`. Checked on a booted chain by
`rust/node/psibrowser/dev/site-replay.py` (the rows `sites` holds for
vault and home: none) and by every reply carrying `Psibase-Site-Version`,
which only this rule sends. A chain that had the site in `sites` before
must remove those rows in the step that moves it.

### An app with a server of its own names its folder

An account's registered server answers first, with its own headers. Where
it has no answer, the FILES of the folder `site` are served (3 above): that
is enough for an app whose site is files at fixed addresses (a plugin, a
page, its scripts). A server that wants single-page routing (`_spa`), or
its pages from another folder, serves them itself from the folder of its
files that IT names, by one call:

    Rust   psibase::serve_site(&request, "site")          -> Option<HttpReply>
    C++    psibase::serveSite(request, "site")            -> std::optional<HttpReply>
           (#include <psibase/serveSite.hpp>)

    #[action]
    fn serveSys(request: HttpRequest, ...) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_site(&request, "releases/v7"))
    }

The app is the one the request's host names. The folder may be several
names deep. That is "the document root is a setting the query service
holds":

- **A release is a change of that folder's name.** The new pages are
  uploaded to another folder over as many transactions as it takes; they
  are live when the server names it. Naming the old one again is the
  roll-back.
- **The pages and the service change together** when the name is written
  in the server's code: the `setCode` that installs the new server is the
  switch. An old page never talks to a new service, nor a new page to an
  old one. (A server may keep the name in a row instead and change it by
  an action in the same transaction as the `setCode`:
  `test-site/app` does, for the tests.)
- For an account with no server the same switch is publishing another
  folder ("What is published"): `setEntry` with the new folder's digest
  and `followEntry`, in one transaction, with `setPath("/site", <the new
  folder's id>)` before them where the folder is kept under that name.
  The tree that was live is let go by the store with that follow, and is
  released unless something else names it: to be able to go back, keep
  it under another name first (`cp("/site", "/previous")`, one entry).

### A package's site

Where the two rules of a package's site are checked. That the package
names `Ipfs`: when it is built (`cargo psibase package` stops) and when a
chain is booted (`validate_dependencies`, called from
`rust/psibase/src/boot.rs` only). `psibase install` does not check that
line: it asks that the chain has the file store. That one account has
files for one store only (`data/` or `site/`, never both in a package):
at boot, and by `psibase install` where it orders the packages of the run.
Rows an account already has in `sites` from elsewhere are the installer's
other check (it refuses the move where it cannot ask).

A package's service says `site-store = "files"` in its
`[package.metadata.psibase]` and depends on `Ipfs`; its `data` is then kept
at `/site` of the service account's files and published as the account's
site by the install (step 3), and its server ends with
`serve_site(&request, "site")`, which answers from the published folder
(gofractally/psibase#2443; the wallet, `tokens`, does). `psibase install`,
an upgrade and `--reinstall`:

0. (where the package is BUILT: `cargo psibase package` compresses each
   file of the site with Brotli at quality 11 and carries it as
   `site/<account>/<path>.br`, where that saves 5% and the file is not
   compressed already: FORMAT.md, "Compressed files". A package put
   together by CMake (`psibase_package … SITE`) is compressed by the same
   program and rule, `cargo-psibase compress-site`. The wallet's site
   is 5.3 MB of files and is carried, stored and sent as about a quarter
   of that);
1. compute the site's chunks, file trees and folders, and so its id, where
   the command runs (`psibase::SitePlan`, over `ipfs-core`): of the bytes
   the package carries, as they are. Nothing is compressed at an install,
   so the same package gives the same ids wherever it is installed;
2. ask the chain what it has of them (`have`) and upload the rest: chunks
   in any order (`putChunks`, at most two an action, in the replicated
   tier: `psibase::SITE_TIER`), then file trees and folders in order.
   Nothing names them yet;
3. send ONE transaction with the package's `setCode` actions, THE
   SWITCH from the app's account (`setPath("/site", <id>)`,
   `setcode.setEntry(account, 1, <the digest of id>)`,
   `ipfs.followEntry(account)`: "What is published") and its postinstall
   actions. A reader of any block has the old pages with the old code or
   the new pages with the new code
   (`service/src/tests/install.rs` looks after every transaction, and
   cuts the switch in three to show that none of them publishes alone).

The installer's account sends and pays for the uploads and lets go of them
in that transaction; the app's account holds the site. In a boot the same
actions are among the boot's transactions, after those of `Ipfs` (the
dependency orders them). The folder that was the site is released by the
switch; to keep it, copy it to another name first.

## What a path names

- `/` and a path that ends in `/`: `index.html` of that folder.
- A folder's path without the `/`: `302` to the path with it (the query
  string kept).
- A file: the file.
- Anything else: `404 Not found` (plain text) if the folder has an
  `index.html` of its own (it is a site); otherwise no answer, and the
  caller's not-found applies (4 above).
- Only `GET` and `HEAD`. A path cannot leave the folder (`..` is no name).
- A path under `/common/` is never a site's: it is the shared library and
  the common queries, on every host. `serveSite` has no answer for it, so
  an app's server that ends with `serve_site` leaves it to `sites`, which
  is asked next.

## The reply

A site's file is served on the ACCOUNT'S OWN ORIGIN. So it is NOT
sandboxed: its pages, scripts, styles and images work, and what they may
do is what any app's may. (The same file asked of the Files app,
`ipfs.<network>/@<account>/site/…` or `/ipfs/<id>`, keeps
`Content-Security-Policy: sandbox; default-src 'none'`: there it is
somebody's file on the Files app's origin. That is unchanged.)

| Header | Value |
|---|---|
| `Content-Type` | from the end of the file's name (`core::content_type_of`, FORMAT.md) |
| `Content-Encoding: br` and `Vary: Accept-Encoding` | on a file that is stored compressed (FORMAT.md, "Compressed files"): the body is the stored bytes, which a browser decodes. A request that does not take Brotli gets `406` and a sentence (with `Vary`, and the site's version); nothing is decompressed for it |
| `X-Content-Type-Options` | `nosniff` |
| `ETag` | `"<the file's content id>"`: of the bytes as stored (of a compressed file: the compressed bytes) |
| `Cache-Control` | `no-cache`: the browser keeps the file and asks each time whether it is still that one. A request whose `If-None-Match` names the id gets `304` and no body (the bytes are not read) |
| `Content-Security-Policy` | the policy `sites` gives a site by default, word for word (`{{root}}` replaced by the network's host and port); or the site's own (`_csp`, below); or the path's own (`_csp-paths`, below) |
| `Psibase-Site-Version` | the id of the site folder: the hash of everything in it. On every reply from a site folder (200, 304, 302, 404). All replies of one block name one version; a page already open can learn from it that the site changed under it. Nothing detects that yet |
| `Access-Control-Allow-Origin: *` and the two beside it, `Access-Control-Expose-Headers: ETag, Psibase-Site-Version` | as `sites` sends for a site's file |

The default policy is written twice (`sites` is C++, this is Rust); a test
asks `sites` for its default and holds the two equal.

**Who may see it.** The identity gate applies as for any app, before any
file is read: on a node that asks who is asking, a visitor with no session
is sent to sign in (a page load) or gets `401` (anything else), unless the
account called `setPublic(true)` on the http service.

**Where a tab lands.** To the http service an account's site is an app's
address like any other. On a network where the dock (`home`) said that it
has a page at its own address, which the package Home does, a browser tab
that opens `<account>.<network>/<path>` is sent to the same place in the
dock (`home.<network>/@<account>/<path>`), unless the account said that it
offers a page at its own address (`setOwnAddress(true)` on the http
service, sent by the account). A site meant to be read by anyone in a
tab, a personal website for one, sends that action. The default policy
lets the site itself and the dock frame a site's page
(`frame-ancestors 'self' home.{{root}}`), so the dock can draw a site
that keeps it. A site whose own `_csp` shuts the
dock out cannot be shown there: it says that it has a page at its own
address. Nothing checks the one against the other where a site is
published. A frame's load, a script's request and a client that does not
say it loads a tab's document are served the site's files as before, and
the http service adds `Sec-Fetch-Dest` to the `Vary` of every `GET` reply
of a site, whoever declared. The whole rule:
`doc/src/specifications/app-architecture/http-requests.md`, "Own-address
redirect".

## Settings: files in the folder

A setting is a file in the site folder, so it changes with the site, in
the one write that changes it, and is part of the version.

| File | Meaning |
|---|---|
| `_spa` (any content, may be empty) | single-page mode: a path with no extension in its last name that names nothing is answered with the folder's `index.html` (200). A file's name that names nothing is still 404 |
| `_routes` | in single-page mode, the paths that are the app's to route WHATEVER THEIR ENDING (gofractally/psibase#2740: the dock's address of an app's place, `/@auth-multi/new.html`, loaded by itself, was "Not found"). One prefix a line, each beginning with `/` (the dock's is the one line `/@`). A path that names no file and BEGINS WITH A LINE is answered with the folder's `index.html` (200). The match is of the characters, as written, against the path as the site has it (`/` and its names, each once, percent-decoded): `/@` is `/@app/new.html`, `/@app/a/b.js` and `/@x.js`; a name is no boundary, so `/docs` is `/docs.html` too, and who means what is under a folder writes its `/` (`/docs/`). A line that is just `/` makes EVERY path of the site that names no file its page: a missing `/assets/x.js` is then `index.html` with 200, which a browser that asked for a script refuses for its type (an error about the MIME type, where it had a 404 before): that is the site's own choice. A file that is there is still the file, under a listed prefix too; a path no line covers is answered as before; the settings' own paths are never routes a line lists, nor is a reserved path (`/common/…` on every host; `/client/…`, `/cli/…`, `/server/…` and the other reserved names of an app folder). **Used whole or not at all**: at most 4096 bytes and 32 lines that are not empty, each a prefix (it begins with `/` and a path of a site can begin with it: no empty name, no `.` or `..`, no control character, at most 16 names of at most 255 bytes), one chunk, stored as it is. A file that is not that lists NOTHING, and the site is answered exactly as one without it: never the good lines, never the first 32, and never a closed site (the safe side is the "Not found" the path had before). The rule and the one reader of the file are `ipfs-core`'s `site_routes`. The tools that build and install a package refuse such a file, with the line and why (`cargo psibase package`, the build's `compress-site`, `psibase install`); they ask the same reader the node uses (`ipfs-core`'s `site_routes`), so what they accept is what the node uses |
| `_csp` | the Content-Security-Policy of every reply of the site, in place of the default. One line of printable text, at most 4096 bytes, one chunk; `{{root}}` as in `sites`. **A `_csp` that is there and is not that closes the site**: every reply gets `default-src 'none';frame-ancestors 'none';base-uri 'none';form-action 'none';`, as for an unreadable `_csp-paths`. The default applies only where there is no `_csp` |
| `_csp-paths` | the policies of SINGLE PATHS, where they differ from the site's: a JSON object, path to policy (`{ "/frame.html": "default-src 'none';frame-ancestors {{root}} *.{{root}};" }`). What `sites` calls `setCsp(path, csp)`, as `_csp` is its `setCsp("*", csp)`. A key that ends in `/` is every path under it; any other is that one path. The path is that of the FILE SENT: `/` is `/index.html`, a folder's address its `index.html`, and the page a single-page site sends for a route is `/index.html`. Which applies: the path's own entry, else the longest `…/` entry it is under, else `_csp`, else the default. At most 65,536 bytes, one chunk, stored as it is. **A `_csp-paths` that cannot be read closes the site**: every reply gets `default-src 'none';frame-ancestors 'none';base-uri 'none';form-action 'none';`, rather than a page getting a policy its developer did not choose for it |
| `_immutable.txt` | the files the site's build named by their content: one path a line, from the site's top, no leading `/` (`assets/index-B7hKq2Lx.js`). A file on the list whose name also has a bundler's shape (under `assets`; before the extension `-` or `.` and eight base64url characters with a digit or a capital) is answered `Cache-Control: max-age=31536000, immutable`: a browser keeps it and does not ask again. Anything else of the site is `no-cache` (kept, asked about each time, 304), except at `?v=<its id>`. One chunk, stored as it is, at most 64 KiB; a list that is not that lists nothing. The shape alone is not taken at its word: a name given by hand can have it (`assets/photo-20240101.jpg`). `packages/vite.shared.ts` writes the list for every page built with it |

None is served as a page of the site. (In single-page mode the path of a
setting whose name has no ending, `/_spa`, `/_csp`, `/_csp-paths`, names
nothing and is answered with the single page like any route. `/_routes`,
where the site has the file, is "Not found" in every mode: the list of the
routes is not itself one.)

The rule that picks a reply's policy is written once, `ipfs-core`'s
`site_policy`, and called by `ipfs+1` and by a light client
(`rust/node/psibrowser/light`), which reads the same files from the folder
it proved: the policy it sends is the one under the site's root, never a
provider's.

Why files and not fields of the account's row: they are found in the row
of the site folder, which every request reads anyway. `_spa` costs no read;
`_csp` costs two (its chunk row and its bytes) for a site that has one, and
none for a site that has none. `_routes` costs two as well, AND ONLY ON A
MISS: it is read when the path named no file, the site is single-page and
the path's last name has an ending, that is, when the answer would
otherwise be "Not found". A file that is found, a route without an ending,
and every request of a site without the file cost what they did. Fields on
the account's row would cost no read either, but would not switch with the
folder (an app that names another folder would keep the old settings), and
would add to the one row kept per account.

What `sites` offered and this does not: switching caching off; a proxy to
another account's site.

## Reads for one request

Rows read from the database by `serveSite`, the site one name deep:

| | rows |
|---|---|
| the account's code entries (the node's row), to find the folder its entry names | 1 |
| the store's row of the folder it holds as the account's published one | 1 |
| the site folder (the path's first name, `index.html`, `_spa`, `_csp`: one row, searched) | 1 |
| each further folder of the path | 1 each |
| the file: its chunk row (which says where its bytes are), its bytes | 2 |
| `_csp`, where the site has one | 2 |
| `_csp-paths`, where the site has one | 2 |
| `_routes`, where the site has one (one chunk of at most 4096 bytes), for a path that names no file and whose last name has an ending, in single-page mode. Found by its name in the site folder's row, read already: no list, no scan | 2 |

| Request | `site` in ipfs | the same in `sites` today |
|---|---|---|
| `/` | 5 | 4 (configuration, `/` missed, `/index.html`, the data) |
| `/css/site.css` | 6 | 3 (configuration, the file's row, the data) |
| a path that names nothing | 3 (4 a folder down) | 3; for a page load 7 (it finds and reads the "Nothing here yet" page) |
| a file the browser has (304), or HEAD | one less | the same as a hit |

A folder level costs a read here and none in `sites`, whose key is the
whole path. The chunk row could be saved by trying one database and then
the other; it is not done.

**Before the folder is asked, `sites` is**, so a request served from the
folder also pays what `sites` reads to say it has nothing: 3 rows, or 7 for
a page load (it prepares its "Nothing here yet" page, which is then not
sent), and 1 for `ipfs+1`'s code row. So today `/` of a site in ipfs is
5 + 1 + 3 = 9 rows for a fetch and 13 for a page load, against 4 in
`sites`. That overhead is the price of "nothing existing changes" and goes
when `sites` leaves the path (piece 6); until then it can be cut by asking
the folder before `sites` prepares its not-found page, which is a change
to `sites`.

An app's own server calling `serve_site` pays only the first table.

## Limits

- **A file over 1 MiB is sent by the node, chunk by chunk** (piece 2 of
  #2431). It is more than one chunk, so `serveSite` does not answer with
  its bytes: it answers with the type and headers of the file and, as the
  body, the record of the rows that hold its chunks, in order (FORMAT.md,
  "A file of more than one chunk, as a reply"). The node sends those rows
  as the body, with the length, and answers ranges (video seeks, resumed
  downloads) and `HEAD` itself. `If-None-Match` is answered `304` here,
  before the file's tree is read. A file of more than 65,536 chunks
  (64 GiB) is not answered as one reply.
- A file stored compressed is sent only as Brotli: a client that does not
  say `Accept-Encoding: br` gets `406` (to `GET` and to `HEAD` alike).
  Browsers say it over https; most do not over plain http. Nothing is
  decompressed by the service. THE STORED ENTRY IS SENT AS STORED, with
  `Content-Encoding: br`, to every request that says
  `Accept-Encoding: br`, whoever makes it, also where the stored bytes are
  no Brotli stream at all (any bytes can be stored under a `.br` name; the
  client's own decoder says so): a service that reads a file through
  `serveSite` and passes the header gets the stored bytes and that header
  back, and relies on it (Profiles' avatars do). `_csp`, `_csp-paths`,
  `_spa`, `_immutable.txt` and `_routes` are stored as they are (the
  uploaders never compress them; either policy file stored compressed
  closes the site, and a `_routes` stored compressed lists nothing).
- THE PATH OF A FILE IS OF ITS NAMES. `//frame.html`, `/frame.html/` and
  `/%2Fframe.html` all send the file `frame.html`; its policy, its
  caching and a folder's redirect are those of `/frame.html` (`/` and
  the names, each once), never of the path as it was written. A redirect
  to a folder's address is to that path (`//docs` goes to `/docs/`, not
  to `//docs/`, which a browser reads as a host).
- A site answers for EVERY path of its host: one that is no path of a
  site at all (more than 16 names, a name over 255 bytes, a control
  character) gets the site's own 404 under the site's policy, not
  another service's page.
- `?v=<id>` keeps a file for a year, EXCEPT A DOCUMENT (`text/html`):
  the id is public, and a page framed as `frame.html?v=<id>` would stay
  in its visitors' browsers after it was replaced. (`sites` has the same
  `?v=` rule without the exception.) A SCRIPT is still kept by `?v=`,
  a service worker's included: `/sw.js?v=<id>` would not be asked about
  again. That is accepted because nothing uses that address: a worker is
  registered by its plain path, the plain `/sw.js` is `no-cache`, and a
  browser's update check asks the registered address. A site must not
  register its worker with a query.
- A type its name does not say is `application/octet-stream`.
- The site's own 404 is plain text; there is no `404.html` yet.

## Tests

`service/src/tests/site.rs`, on a simulated chain over HTTP: the order
(registered server, `sites`, the folder, not found); index pages and the
redirect; types; the tag and 304; that the policy is `sites`' default;
`_spa` and `_csp`; `_routes` (what a line covers and what it does not, a
file under a listed prefix, the settings' own paths, both sides of each
cap, one bad line among good ones); the switch in one write, with the
version on every reply; the identity gate with and without `setPublic`;
`serve_site` from an app's server with a folder it names. `live/site.py`,
on a Rust node with a real HTTP client and a browser.

## A chain that runs the packages of before

`live/upgrade-site-serving.sh <build-dir> <chain-dir>` installs Ipfs,
CommonApi and HttpServer again on a running chain, over the node's socket
(`psibase install --reinstall`; the versions are the same, so without
`--reinstall` nothing is installed). The node is not stopped. Rehearsed on
a chain booted from the older packages with `live/upgrade-check.mjs`: one
signed-in browser session across the upgrade sees the same files, served
as before, by the Files app; after it the account's address shows the page
with its picture.

## Moving a site out of `sites` on a running chain

A package whose site was in `sites` and is now kept here is upgraded from the command line, in two runs:

    psibase install --reinstall HttpServer Ipfs
    psibase install --reinstall <the packages>

The first run installs the http service and the file store TOGETHER (the http service first; the file store
depends on it). Only then is a site served for an account that has a server of its own (every plugin's files,
the shared library under `/common/`): the http service asks the file store for the account's site files where
the account's server gives no reply. Never the file store alone.

What `psibase install` checks before it sends anything, and refuses with words that say nothing was changed:

- the file store on the chain has the action `serveSiteFiles` (read from its stored schema). LIMIT: nothing on
  the chain says which http service is installed (packages carry the tree's one version and the http service
  gained no action with the rule), so the new file store under an old http service is NOT detected: that is
  what the first run's "together" is for.
- the account has nothing left in `sites` that the package being replaced does not list (a hand upload, a
  postinstall's `storeSys`), and no proxy there: `sites` answers before the file store, so such a file would
  go on being served over the site here. The account removes it first.
- a package does not carry both `data/<account>` and `site/<account>`.

KNOWN GAP: `psibase install` does not check that a package with a site in Files names `Ipfs` among its
dependencies (`cargo psibase package` and the boot check do). A package built without that line installs and
works on a chain that has the file store, with a dependency it does not declare, and can be ordered before
`Ipfs` in a run that installs both.

The account's settings in `sites` (single-page mode, a policy for every path, caching off) are put back to
their defaults in the same transaction. The Packages app does not move a site: it refuses such an upgrade and
names these commands. `tools/sites-in-both.py <node url> <package directory>` lists, for a running chain, every
account that has files (or a proxy) in `sites` and a site here; it exits 1 if there is one.

## What still uses sites

Stated here so that the two stores are not a hidden dual path: `sites` is
deprecated and is STILL INSTALLED (it is in every default set), because the
things below use it. Each needs a design before it moves; none has a
fallback added for it, and nothing new may be built on `sites`.

**User data kept in `sites` by a service.**

- Avatars. `packages/user/Profiles/service/src/lib.rs` stores and removes
  an account's avatar in `sites` under the account `profiles` (`storeSys`,
  `remove`); `packages/user/Profiles/query-service/src/lib.rs` reads it
  (`getProps`) to answer `profiles.<network>/avatar/<account>`.
- Token icons. `packages/user/Tokens/service/src/chain.rs` (`hardlink`,
  `getSize`, `remove`), and `packages/user/Tokens/terms/src/lib.rs`, which
  reads a file from `sites` (`getProps`, `getData`).
- The network logo. `packages/user/Branding/service/src/lib.rs` reads
  `/network_logo` from `sites` (`getProps`). No page or plugin uploads
  one now: the Branding plugin, which did through the old plugin of
  Sites, has left.

**The old plugin of Sites** (`sites:plugin`: uploads and settings of a
site in `sites`) has left the tree, after the plugins that imported it:
Workshop, the old plugin of Packages and the old plugin of Branding.

**Packages whose own files are still installed into `sites`** (`data/` in
the package, or a `sites` action in its postinstall):

- Profiles: its page and client plugin, and its policy (`setcsp`). Left
  whole until its avatars move: no account in two stores.
- Host: its nine plugin files (`DATA` in CMakeLists.txt). Parked.
- HostLoginPrompt: its page and plugin under the account `host`, and its
  policy (`setcsp` in `packages/user/Host/LoginPrompt/postinstall.json`).
  Parked.
- Sites itself: its client plugin.
- Genesis (`packages/user/Genesis/service/Cargo.toml`, `data`), the test
  issuers of Tokens (`packages/user/Tokens/test-issuers/*/Cargo.toml`) and
  `rust/test_package`.
- The vault's demo app, `vaultdemo` (`tools/vault-demo/install.sh`, in no
  package set): its policy is set in `sites`
  (`packages/user/Vault/demo-postinstall.json`, `setcsp`).
- Everything under `packages/deprecated` (in no package set): the Rust
  services there carry `data` and `plugins` with no `site-store`, several
  with `sites` actions in their postinstall (`setcsp`, `enablespa`), and
  Homepage sets its policy in `sites` (`postinstall.json`).
- The Ipfs test app (`packages/user/Ipfs/test-site`, IpfsSiteTest, in no
  package set) names Sites as a dependency.
- Node-local packages (XAdmin, XCommonApi, XProxy, XUsage) carry `data/`
  too; it goes to the node's own `x-sites`, which is not this service.

**Services and clients that ask `sites` about an account.**

- `packages/system/HttpServer/src/HttpServer.cpp`: where an account's
  registered server has no answer, and for an account with none, `sites`
  is asked before the folder `site` (the order at the top of this file);
  the "Nothing here yet" page asks `sites` whether the account has an
  index page or a proxy (`notFoundPage`). The entering-page check (is
  the vault's `/enter.html` there, for a signed-out visitor) asks `sites`
  first and then the vault's folder `site`, in the same order.
- `packages/user/Www/service/src/lib.rs`, `installed()`: an app is listed
  on the network's home if its account has `/index.html` in `sites`
  (`getProps`), asked first, or a front page in its folder `site`.
- The supervisor: `packages/user/Supervisor/ui/src/plugin/file-cache.ts`
  asks `sites.<network>/plugin-hashes` for the plugin files still kept in
  `sites`.

**Installers.** `rust/psibase/src/package.rs`, `rust/psibase-cli/src/main.rs`
(`psibase install`, `psibase upload`) and
`libraries/psibase/common/src/package.cpp` install a package's `data/`
into `sites` and its `site/` into Files; `rust/cargo-psibase` and
`libraries/psibase/sdk/pack_service.cmake` build both kinds. When a
package is removed, or an upgrade drops a service's server, the installer
registers `sites` as that account's server (`reg_server(…,
sites::SERVICE)` in `rust/psibase/src/package.rs`).

Moved in the same change that wrote this list, and no longer in it: the
file store's own page (`ipfs`: its own account's published folder, kept at
`/site` of its files, served by its query service) and the web terminal
(`cli`).
