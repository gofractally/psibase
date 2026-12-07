# Files: where to try the page

A chain is running for this, on the Rust node (`psinode-rs`), booted 2026-12-07.

## Open

| what | address |
|---|---|
| Files (signed in: your own files) | https://ipfs.files.lvh.me:8741/ |
| The example account's site folder (read-only) | https://ipfs.files.lvh.me:8741/@demo/site/ |
| The example account's website address | https://demo.files.lvh.me:8741/ |
| Wallet | https://tokens.files.lvh.me:8741/ |
| Node admin | https://x-admin.files.lvh.me:8741 (one-time password in `/tmp/files-chain/admin-enroll-password.txt`) |

The identity gate is on, as on a deployment: every address above first sends
a visitor who is not signed in to the sign-in page.

**Sign up**: open the Files address, press the development provider's button
under "New here?", choose a name, make the passkey. You land on your own
files. There is no account to sign in as: `demo` has no key (it was made by
the command line and only holds the example site: `index.html`, `style.css`,
`logo.png` in `site`).

**The website address** (`demo.files.lvh.me`) shows what is in the account's
`site` folder: `<account>.<network>/` is `index.html` of that folder, served
on the account's own address, where its stylesheet, scripts and pictures
load (SITES.md). The same page opened from the Files address
(`ipfs.files.lvh.me/@demo/site/index.html`) is shown as its text: there it
is somebody's file on the Files app's address, sandboxed and never sent as
a page, on purpose (FORMAT.md, "What a file is served as"). The chain above was brought to this on 2026-12-07 without a restart
(`live/upgrade-site-serving.sh`: Ipfs, CommonApi and HttpServer installed
again, in that order), and `demo` made its site public (`setPublic(true)` on
the `http` service), so its website opens for a visitor who is not signed
in. Another account's site is seen by signed-in visitors only, until it does
the same.

## Fuel (billing is ON)

Sign-up gives a new account one standard buffer of fuel. It pays for folders,
moves, copies, unpins and small files. **It does not pay for a large file**:
a file over 1 MiB is sent 2 MiB to a transaction, which costs more than the
buffer holds. The uploads strip then says "Could not finish: Your account
does not have enough fuel to pay for this." with **Continue**. Give the
account fuel from the treasury, then press Continue:

```sh
PSIBASE_HOST=files.lvh.me /Users/dlarimer/agents/app/ipfs/packages/user/Ipfs/live/fuel.sh \
    /Users/dlarimer/agents/app/ipfs-build /tmp/files-chain <your account>
```

## What works

- Your own files: the folder tree, the list with size and type, the path
  line, New folder, Upload files, Upload folder, files and folders dropped
  on the list, on a folder row or on a folder of the tree, rename in place
  (menu or F2), a row dragged onto a folder, and the row menu: Download,
  Rename, Move to…, Make a copy, Copy link, Copy link by content, Unpin
  (also the Delete key).
- Before an upload: the files, the two ways of keeping them, the storage,
  Upload / Cancel. Before an unpin: what leaves and the storage released.
- The uploads strip: progress, Continue after a failure, Cancel.
- A dropped folder is one publish: inside the folder it was dropped on, or
  in its place (offered first when it is dropped on `site` itself).
- Somebody else's files (`/@<account>/…`): the same page, read-only.
- Download of any file, part by part and checked.
- Light and dark, from the account menu's Theme.

## What does not work yet

- **Links to a file over 1 MiB** (Copy link, Copy link by content) answer
  501 "not implemented" from the query service: the node cannot send a file
  of several parts as one reply yet. The page adds a note to such a link.
  Download works.
- **A site's file over 1 MiB** answers 501 at the website address too, for
  the same reason (SITES.md, "Limits").
- **Prices**: the plugin gives an estimated cost and an estimated refund
  (the billing service's quotes when asked; a transaction is settled at
  the price when it is applied) as a raw number of the billing token's
  smallest unit, with neither its name nor its decimals. The page shows
  "Estimated cost: not available yet" and the storage; the terminal view
  shows "about" and the raw number.
- **"Already stored on the network"** is shown only for "for contracts".
  Kept "for pages and apps", the plugin's estimate counts a small record of
  each part, not the file's bytes, so nothing can be said from it.
- **How many files a folder holds** is not in the unpin dialog ("everything
  in it"): the plugin's entry has no count.
- **Signed out**: with the identity gate on, the page's own signed-out
  screens (the sign-in prompt, an account's files without an account) are
  never reached: the node's sign-in page comes first. They are covered by
  the unit tests only.
- **A download is held in memory** until it is whole, then saved.
- **Move to…** lists the folders the tree has shown (open a folder once and
  it is listed).
- **An upload left unfinished by an earlier visit** needs its file chosen
  again to continue; one that had not been read through can only be
  cancelled.
- An empty folder inside a dropped folder is not made.
- No fuel meter in the top bar (no shared one exists for a page that uses
  only the host).
- Not tried: real Safari, a phone.

## The node

- Binary: `/Users/dlarimer/agents/app/ipfs-build/rust-node-target/release/psinode-rs`
- Data: `/tmp/files-chain`. Log: `/tmp/files-chain/node.log`. Pid file:
  `/tmp/files-chain/psinode.pid`.
- Stop: `kill $(cat /tmp/files-chain/psinode.pid)`
- Start again (the same chain, with what is on it):

  ```sh
  cd /Users/dlarimer/agents/app/ipfs-build
  PSINODE_RS_PREFIX=$PWD PSIBASE_ADMIN_ENROLL_PASSWORD=$(cat /tmp/files-chain/admin-enroll-password.txt) \
  nohup ./rust-node-target/release/psinode-rs /tmp/files-chain --producer prod --host files.lvh.me \
      --listen https://127.0.0.1:8741 --listen /tmp/files-chain/socket \
      --tls-cert ~/.psibase-dev-ca-lvh/files.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/files.lvh.me.key \
      >> /tmp/files-chain/node.log 2>&1 &
  echo $! > /tmp/files-chain/psinode.pid
  ```
- A new chain under another name: `PSIBASE_HOST=<name>.lvh.me
  PSIBASE_CA=$HOME/.psibase-dev-ca-lvh DEMO=1 live/demo-chain.sh <build-dir>
  <port> <new chain dir>` (DevDefault, XSignup with the development
  provider, XIndex, XEvents, Tokens, Www, Ipfs).
- After a change to the page: `ninja share/psibase/packages/Ipfs.psi` in the
  build tree, then `psibase install … --reinstall Ipfs` over the socket.

## Tests

- `yarn vitest run` in `ui/`: the words and paths, the steps taken with the
  plugin, what the list and the dialogs draw, and the page itself over the
  plugin mocked at its API (drops, dialogs, the strip).
- `ui/e2e/files.mjs <port>`: Chromium with a virtual passkey on a chain
  booted by `live/demo-chain.sh`.
