# Bitcoin wallet

A self-custody Bitcoin wallet, served at `btcwallet.<network>`
(gofractally/psibase#2335). Its keys are the vault's
(gofractally/psibase#2334): the page asks the vault for public keys and for
signatures and never holds a private key. It has no service on the chain.

Owner: unassigned. State: live. Not installed by default; it is one of the
model apps of gofractally/psibase#2486.

## The parts

```
apps/btc-wallet/
  psibase.json          the manifest: account, site settings, what it depends on
  profile.json          name, summary, category, links (member names are interim: the store owns the format)
  terms-of-service.md   draft terms
  appstore/
    listing.md          what the store shows
    img/                icon.svg (the store's, see appstore/CREDITS.md) and screenshot-<n>.png, from the browser walk
  site/                 the page (React, TypeScript; BDK in WebAssembly follows the coins)
    src/lib/bitcoin/      addresses, coins, fees, transactions, the Esplora client; unit tests beside each
    src/lib/keys-vault.ts the only way to a key: the vault
  tests/
    browser.mjs         one browser walk as a first-time user
    walk.sh             how tools/check-app runs it
  build.sh              builds the page and makes btc-wallet.app/
  postinstall.json      for the package BtcWallet.psi only (see below)
```

There is no `server/`, `client/` or `cli/`: the wallet has no service, no
client plugin and no terminal view.

## Build, test, deploy

Node.js 22 first on PATH.

```sh
./build.sh            # the page, then btc-wallet.app/
./build.sh test       # 56 unit tests, no node needed
../../tools/check-app btc-wallet    # the four checks, on a fresh chain
```

`btc-wallet.app/` is deployed like any app folder
(`packages/user/Ipfs/APP.md`; `examples/todo/README.md`, step 4): `psibase files upload`, then
`psibase files deploy`, as the account `btcwallet`. The chain needs the
vault (`Vault`, in the default sets).

## What it depends on

- **The vault** (`vault`), through the supervisor's frame: keys and signatures.
- **Public Esplora servers** (`mempool.space`, `blockstream.info`): balances,
  history, fee estimates, broadcast. They are named in the site's content
  policy; nothing else can be reached.

## What does not fit the shape yet

- **The page is a workspace of the repository's yarn project** and uses
  `packages/shared-ui` and `packages/vite.shared.ts`, so this directory
  cannot be copied out and built alone, unlike `examples/todo`.
- **`postinstall.json` and the package `BtcWallet.psi`** (root
  `CMakeLists.txt`) are the old way onto a chain. They are kept so that
  `tools/vault-demo/install.sh` and `tools/page-load` go on working; the
  content policy is therefore written twice (here and in `psibase.json`).
  They go when packages do.
- **The content policy forbids framing** (`frame-ancestors 'none'`), so the
  wallet opens on its own host and not inside the dock. That is as it was;
  whether a wallet should be framed by the dock is not decided.
- **Outside hosts** are fixed in the content policy; the per-app list a user
  sets (gofractally/psibase#2456) is not built.
