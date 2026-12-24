# Files (`ipfs`)

A content-addressed file store with folders, on chain: an account's files, and its website
(the folder `site`). The format is in [FORMAT.md](FORMAT.md); the web page's layout in
[ui/MOCK.md](ui/MOCK.md).

A file's id and a folder's id are the content ids the IPFS tools give the same bytes and the
same directory under the profile `unixfs-v1-2025` (IPIP-0499: CIDv1, sha2-256, raw leaves,
chunks of 1 MiB, 1,024 links a node, a directory one node while it is at most 262,144 bytes):
`ipfs config profile apply unixfs-v1-2025`, then `ipfs add`. Two things in the profile are
not here: a folder too large to be one node is refused (the tools would shard it), and no
symlink can be stored. FORMAT.md has the vectors and what made them.

## From the terminal

`clpsi` shows the same things as the web page, over the same client plugin, with the same
words: files, folder, site, upload, download, unpin, storage, refund.

```sh
clpsi -a https://<network> ipfs        # your files, full screen (sign in first: `clpsi` alone, then "Sign in")
```

| Key | What it does |
|---|---|
| ↑ ↓ PageUp PageDown Home End | move; `Enter` or `→` opens a folder; `←` (or `Esc`) goes up; `Esc` at the top leaves |
| `u` | upload: you choose files and folders of this computer in clpsi's own chooser; then what it will cost is shown (what the network already has, new storage, cost) before anything is sent |
| `p` | publish a folder of this computer AS a folder here (`site`, say): it takes that folder's place in one step |
| `d` | download: keep the file on this computer (you say where) |
| `n` `r` `m` `c` | new folder, rename, move to a folder, make a copy |
| `x` | unpin; the storage released and the refund are shown first |
| `l` | the link to the file or folder, by path and by content |
| `g` | look at another account's files (`@name`): read-only |
| `a` | the apps that keep files for you (their folder is `apps/<app>`): what each uses of its quota; `x` stops one (its files stay), `a` allows it again |
| `Tab` | the uploads in progress: `Enter` continues one that failed, `x` cancels it |

**Choosing files of this computer.** The app never sees a path: clpsi shows its own chooser
(its bar says which app asked), and the app is given only what you chose there. In the
chooser: ↑ ↓ move, `→` opens a folder and `←` goes up, typing filters the list, a typed path
(`~/site/`, `/tmp/x`) is completed with `Tab`, `Space` marks files and whole folders (several,
across folders), `Enter` takes what is marked (or the file the arrow is on), `Ctrl-T` shows
hidden names, `Esc` leaves with nothing chosen.

**In one line, for scripts.** A word that is not an option is a file or folder of this
computer: your shell completes and expands it (`Tab`, `*.png`, `~/photos`), and each one you
name is taken as chosen by you. The app reads those and no others.

```sh
clpsi ipfs ls @alice/site                       # what is in a folder (@me: yours)
clpsi ipfs upload notes.txt shots/ --to @me/docs  # files, and folders whole, into a folder of yours (no --to: the top one)
clpsi ipfs publish ./dist --to @me/site         # the folder becomes that folder, in one switch (site: your website)
clpsi ipfs download @alice/site/index.html -o index.html   # -o a file, or a folder to keep it in
clpsi ipfs help
```

clpsi's own options (`-a <node>`, `--dev ipfs=<dir>`) go BEFORE `ipfs`. Each command prints
what it did, a line at a time (the cost before anything is sent), and fails with the reason
and a non-zero status. Hidden names (`.git`) in a folder you name are left out, and links in
it are not followed.

Against a live node: `live/boot.sh` boots one, and `live/terminal.py <build> <chain dir> <port>
<clpsi> <modules dir>` drives a real clpsi through all of the above (written; not yet run).

Built with the package: `/client/client-plugin.wasm` (`client-plugin/`) and `/cli/cli.wasm`
(`cli-view/`). Tests with no chain: `cargo test -p ipfs-client-plugin -p ipfs-cli-view --target
<host triple>` in `packages/user` (ctest: `Ipfs-client-tests`).

## An app's folder in a user's files (2026-12-11)

An app keeps files for a user in the user's own files, in a folder of its own:
`@<user>/apps/<app>/…` (the design book's Files page, IP-R15 to IP-R19). The user's own hand
is not held by any of this: `/apps` is a folder of theirs like any other.

**On chain** (`service/src/apps.rs`; three tables, all new, nothing older is touched):

| Table | Row | Meaning |
|---|---|---|
| `AppGrant` | `{user, app, quota}` | the user lets `app` store up to `quota` bytes under `/apps/<app>` |
| `AppDefault` | `{app, quota}` | what a BUNDLED app has for every user who has not said otherwise (at most 1 MiB; set by this service's own account only) |
| `AppEnded` | `{user, app}` | the user ENDED this app's grant (`revoke`), whatever gave it: neither the network's default nor `grantFirst` gives it again, on any device; the user's own `grant` does, and removes the row |

| Action | Sender | |
|---|---|---|
| `grant(app, quota)` | the user | gives or changes the quota (0 ≤ quota ≤ 1 TiB), and takes back a `revoke`. A quota of 0 is a grant of its own meaning, not a revoke: the app may still take files out of its folder and can add nothing (a write is refused only where it leaves the folder larger than it was and over the quota). Sent alone from Files' Apps list, or with `appstore.add` of an app whose listing states a need (the larger of that and 262,144, one question) |
| `grantFirst(app)` | the user | THE FIRST GRANT of an app the account added (gofractally/psibase#2624): 262,144 bytes (`ADDED_QUOTA`, the service's own figure: the action has no amount), ONLY where the user has decided nothing about the app: no grant row, no ended row, no network default in force. Anywhere else it does NOTHING and is no error. It leads an app's first write with no question; it never fails that write, never brings back a grant the user ended, and never changes a quota the user gave |
| `revoke(app)` | the user | ends it and writes `AppEnded`, for every app; the app can then neither write nor take files out; the files stay until the user removes them |
| `setAppPath(app, path, id)` | the user | puts stored content `id` at `/apps/<app>/<path>`, making the folders above it; empty `id` removes. Refused without a grant, and where the folder would then hold more than the quota and more than before |
| `setAppPathIf(app, path, id, was)` | the user | `setAppPath`, set only if what is at the path is what the writer read: `was` is the content id read there, or none where nothing was (the write then creates, and is refused where a file is). Refused otherwise with the fixed words of `core::CHANGED_SINCE_READ`, and nothing changes. An empty `id` is refused: this form takes nothing out |
| `setDefault(app, quota)` | `ipfs` | the network's default for a bundled app (0 removes it) |

`setAppPath` is sent by the USER, like every write of their files; that it names the app is
what lets a client's host sign it for THAT app's page with no question (below).

**Queries** (`query-service/src/apps.rs`): the query service's first pql fields, published
at `/pql-schema` beside the older GraphQL (not migrated yet; a client's host and the node's
`/graphql` take a text the schema lacks to the older door): `appFolder(user, app)` and
`appFolders(user)` → `{app, granted, quota, used, byDefault, ended}`. A grant is public,
like the files. `ids(places: [{account, path}])` → for each place (a path from the top of an
account's files) the content id of the file or folder there, or null: in the order asked, at
most 64 places, each a keyed read for each name of its path (no folder is scanned); more
than 64, or a path that cannot be one, refuses the whole question
(gofractally/psibase#2914).

**The client plugin** (`ipfs.apps`, `client-plugin/src/apps.rs`). For ANOTHER APP'S PLUGIN
(the caller is the app: the broker's stamp, never an argument): `app_request(tier, bytes)`,
`app_usage(tier)`, `app_list(path)`, `app_read(path)`, `app_write(path, bytes)`,
`app_file(path)`, `app_write_if(path, bytes, was)`,
`app_remove(path)`, `app_read_of(account, path)`. FOR A FILE MORE THAN ONE WRITER CHANGES:
`app_file` answers the bytes WITH the id they were read at (`File { id, bytes }`, the id in
binary, 36 bytes, the bytes checked against it), and `app_write_if` writes only if the file
is still that id (`was`; none: only if nothing is there). It answers `WriteIf::Written(id)`
(the new id) or `WriteIf::Changed(now)` (not written; `now` is the id stored at this
moment, none where no file is). The plugin reads the path's id first and answers `Changed`
with nothing sent where it already differs; otherwise THE CHAIN decides in the write's own
transaction (`setAppPathIf`), and where it refuses (a writer came between), the plugin knows
the refusal by the service's constant, reads the id again and answers `Changed`. It tries
nothing again: the caller decides. `app_write` says nothing of what was read and replaces
what is there: for a file with one writer. A path is inside the app's folder (`.`
and `..` are refused). CONTENT IDS, so that an app knows whether what it kept of a folder is
still what is stored without reading it again: every entry of `app_list` carries its `id`
(36 bytes; a file's ends in the SHA-256 of its bytes; a FOLDER's is the hash of its entries,
so it is another id whenever anything under it changed and the same while nothing did);
`app_folder(path)` and `app_folder_of(account, path)` answer a folder's OWN id with its
entries from one read of the folder (`Folder { id, entries }`; the folder query says the id
of the folder it lists), so what is kept under an id is what the id names; a folder of more
than 200 entries is read in pages that each say the id, and is refused if it changed between
two of them;
`app_ids_of(places)` answers the ids of up to 64 places `{account, path}` in ONE query
(`ids`), in the order asked, none where nothing is, and is refused whole where a place
cannot be one; `app_id_of(account, path)` is the same for one place. With no grant, `app_request` and `app_write` put ONE question to the
user in this app's own page (`/approve.html`: who asks, for how much, an amount the user can
change) and answer `needs-user`; a refusal is kept and not asked again. With a grant a
write is one transaction (`putChunks` if the bytes are new, then `setAppPath`, or
`setAppPathIf` for `app_write_if`), sent under the grant: no question (the client's host
signs exactly that shape for the page's own app: Supervisor `host/consent.ts`). `app_write_into(tx, path, bytes)` and `app_remove_from(tx, path)` are
the same two, AS PART OF A TRANSACTION THE CALLING PLUGIN OPENED (`tx`: its handle): the
actions are added to it with this plugin's word that the user allowed them (the grant, read
from the chain just before), nothing is submitted here, and the write answers the file's
content id in binary (36 bytes: `ipfs_core::Cid::to_bytes`); with no grant nothing is added
(the write asks the user, the remove is refused).
THE FIRST USE BY AN APP THE ACCOUNT ADDED ASKS NOTHING (gofractally/psibase#2624): with no
grant, an app that the account added in the app store and that asks for no more than 262,144
bytes (`ADDED_QUOTA`) is given its place BY ITSELF. `app_request` answers that it may write;
`app_write` sends `grantFirst(app)`, the bytes and `setAppPath` as ONE transaction (the host
signs that shape for the app's own page and no other: one leading `grantFirst` of exactly
that app, `Supervisor/ui/src/host/consent.ts`; the amount is the chain's and no host reads
it); `app_write_into` adds the same three to the caller's transaction, and asks the app store's plugin to add the account's
adds that have not reached the chain (`appstore.files` `pending_into`). WHETHER THE ACCOUNT
ADDED THE APP is the app store's plugin's answer (`appstore.files` `added`, which knows an add
kept on the device and asks the chain for one that landed): never the app's own word, and the
app asked about is the CALLING app, by the host's stamp. Asked as before, in this app's page:
an app the account did not add, more than 262,144 bytes, an app the account said no to on
this device, and AN APP THE ACCOUNT STOPPED: "Stop" is `revoke`, which writes the chain's
`AppEnded` row; the plugin reads it by key with the folder and does not approve, and
`grantFirst` gives nothing where it is, so the Stop holds on every device and after a
device's data is erased. Nothing of it is kept on the device. All of it is of the account the plugin is told: while a
person acts as another account, the grant is in THAT account's files.
FOR THE APP STORE'S PLUGIN, and no other caller: AN APP WHOSE LISTING STATES A NEED IS GRANTED
IN THE TRANSACTION THAT ADDS IT. `app_grant_into(tx, app, min)` adds `grant(app, quota)` to
the transaction the store's plugin opened for its own `add`, where `quota` is the larger of
262,144 bytes and `min` (what the listing states), DECIDED HERE; it answers the bytes. The
person is asked ONCE, in this app's own page, one question for the add and the grant ("Add
@album? It may keep up to 3.0 MB in your files.", "Add app" / "Don't add", no amount to
change): while it waits the call ends `needs-user` (`ipfs add-<app>: …`); after a no,
`declined`, heard once; after a yes (good for ten minutes, and only for the number shown) the
grant is added with `Allowed::Once` and the yes is used up. An app that has at least that
much already is added with no question and no action. A `min` above the largest grant
(1 TiB) is refused in words with nobody asked: that is all "it does not fit" means, because
NO TOTAL IS KEPT FOR AN ACCOUNT (nothing sums its grants). `app_revoke_into(tx, app)` adds
`revoke(app)` to the store's transaction of removing the app, with no question (it gives
nothing away), where a grant is there to end; the files stay. After it the app's
`setAppPath` is refused, also to remove: the account deletes the files in Files.
For this app's OWN PAGE: `app_folders`, `app_set_quota`, `app_end(app,
delete)`, and the two calls of the approval page.

**On the app's own host** (`serveAppFile(app, account, path, request)` of `ipfs+1`): the
app's server answers ONE file of its own folder in a person's files (`apps/<app>/<path>` of
`account`): a profile's picture at the app's own address. Only the app, a sub-account of it
or its registered server may ask, and only for its own folder. The file is the person's, so
it is answered as on the Files host and never as a page of the app: the type its name says
(a picture's ending: that picture; any text or page: `text/plain`), `ETag` the content id
(304 to a matching `If-None-Match`), `Cache-Control: no-cache`, `nosniff`, and
`Content-Security-Policy: sandbox; default-src 'none'`. Nothing where no file is there.

**The page**: "Apps" under the user's own files: each app, what it uses of its quota,
"Change quota", "Stop", "Stop and delete its files", "Allow again".

**Decided here, and open** (the book's IP-O22 to O26 are not settled by this):
- A file of an app's folder is ONE chunk (at most 1,048,576 bytes), kept in the tier every
  node has (a transaction can check it is stored), in ONE transaction. `tier` is in the
  calls and only `files` (0) is taken; `x-files` is refused for now.
- A FILE MORE THAN ONE WRITER CHANGES (gofractally/psibase#3098; a setting written on each
  of a person's devices and from the terminal) is written with `setAppPathIf`: the writer
  says the id it read, and the chain refuses the write where the file is no longer that, so
  of two writers that read the same file the later one is told instead of replacing the
  earlier one's change. A compare in the writer's own plugin (read, compare, `setAppPath`)
  does not do this: both can pass it. The refusal's words are one constant
  (`ipfs_core::CHANGED_SINCE_READ`), the words of no other failure. What is compared is the
  entry of the folder the write reads to change it: no row is read for it and nothing is
  scanned. `setPathIf(path, id, was)` is the same for a path of the sender's own files (the
  check is in the one place both set a path: `store::set_path_expecting`); for `/` what is
  compared is the account's top folder.
- THE DEFAULT (IP-O26): no size below which an app need not ask. Instead a bundled app has
  a small default the user can see and end: today the dock (`home`), 64 KiB, and Profiles
  (`profiles`), 256 KiB, for the person's picture, set by this package's install. A
  PROPOSAL, not the owner's decision. STILL NEEDED after #2624 (an added app gets its grant
  at its first use, or with its add): for an app nobody adds. The dock is no app of the store, and a pre-added
  app is in every dock with no `add`, so no transaction carries a grant for either.
- The book's `setAppPath` has no removal and does not make folders; here an empty id
  removes and the folders above the file are made, so that an app's write is one action.
- An ended app's files stay and still count as the user's storage; "Stop and delete" removes
  the folder in the same transaction.

## From a service, inside its own action (gofractally/psibase#2592)

| Action | |
|---|---|
| `put(path, bytes, tier) -> id` | stores `bytes` (at most 1,048,576) as one file at `path` of the SENDER's files, in place of what was there, and answers its content id (text): `putChunks` of one chunk and `setPath` in one step, with the same id |
| `stat(ids) -> [{kind, size, tier} or nothing]` | for at most 64 content ids, in the order asked: file or folder, a file's whole size, where its bytes are kept; nothing for what is not stored whole. Reads small rows only: a replicated file's size is known, its bytes are not readable |
| `contentType(name) -> text` | the type a file of that name is served with on an account's site (the store's one table) |

Taking a file out is `unpin(path)`. FORMAT.md, "An account's files", has the contract.
