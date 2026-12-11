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
