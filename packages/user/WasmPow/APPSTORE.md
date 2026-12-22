# LuckyBlock on the Psibase AppStore

The store displays **LuckyBlock** under **Games**. The service account remains
`wasmpow`, with `wasmpow+1` answering HTTP requests and GraphQL queries.

## Build the release

From the repository root, using a configured Psibase build directory, Node
and `unzip`, run

```sh
cmake --build "$BUILD" --target LuckyBlock
APP="$BUILD/share/psibase/apps/LuckyBlock.app"
```

If you have already built the matching `WasmPow.psi`, the equivalent last
step is

```sh
node packages/user/WasmPow/tools/app-folder.mjs \
    "$BUILD/share/psibase/packages/WasmPow.psi" "$APP"
```

With no arguments the script reads the Cargo release package in
`packages/user/target/wasm32-wasip1/release/packages` and writes
`LuckyBlock.app` beside it. Each build replaces the generated folder. Keep
any releases you want to retain elsewhere.

The folder contains the two uncompressed services with their schemas, the
Brotli-compressed client plugin, the pages, worker and generator, and the
[store listing](appstore/listing.md). The [manifest](psibase.json) supplies
the content policy served from `site/_csp`. The build rejects packages with
extra services or service flags. It also checks the store's asset size limits.

The [profile](profile.json) has no source URL while this code is local.
Once a public revision is available, add its HTTPS URL as `links.source`
and rebuild. The icon and banner are original SVG drawings. The three
screenshots are real Chrome captures at 1280 × 800 with `?practice=1`.

## Test without publishing

Use the checkout's `psitest-rs` and matching package registry, including
`VerifyWasm`, `Ipfs`, `AppStore`, `SetCode`, `Tokens` and `WasmPow`. The package
and folder must come from the same build. From the repository root, run

```sh
CARGO_PSIBASE_PSITEST="$BUILD/bin/psitest-rs" \
LUCKYBLOCK_APP="$APP" \
cargo psibase --manifest-path packages/user/Cargo.toml -p wasmpow test luckyblock_deploys
```

The [deployment test](service/src/folder_test.rs) uploads the release to
an isolated test chain, deploys it through Files and lists the app. It
checks the card, terms, description and screenshots, then requests the
site and browser modules. A player opens the first work round and submits
a winning proof. The test
checks that the app and its query service still run the original code
without verifier or privileged flags. The chain test also verifies that a batch
mined for another chain ID cannot earn credit here. When `LUCKYBLOCK_APP` is unset, the
test uses the package binaries and source metadata directly.

## Deploy and list

These commands write to the selected network. Use a network with the
dynamic Wasm proof capability and the shared `VerifyWasm` package
(`verify-wsm` under `root`), Files, Tokens, the updated Supervisor and
AppStore already installed. The CLI shows
the manifest's dependencies but does not install them. The account
`wasmpow` must exist, have resources for the upload, and authorize the
transactions. Set `NODE` to the API URL and `KEY` to the signing key file.

```sh
RELEASE=/luckyblock-1
psibase files upload "$APP" --to "$RELEASE" -S wasmpow -a "$NODE" -s "$KEY"
psibase files deploy "$APP" --to "$RELEASE" -S wasmpow -a "$NODE" -s "$KEY"
psibase files list   "$APP" --to "$RELEASE" -S wasmpow -a "$NODE" -s "$KEY"
```

Use the same unchanged folder for all three commands. For each update
choose a fresh release path, deploy it, then list it again. AppStore
matches the listing to the account's currently deployed site.

Files creates the query subaccount and registers its HTTP route on first
deployment. It skips package postinstall actions. On a fresh deployment the
first live pull calls `tick`, which creates the app-owned POW token and
opens a round. Sign in at the address printed by the deploy command.
Append `?practice=1` for local scoring without transactions. Networks
that require a session can require sign-in even to load the page.

See the [Files deployment format](../Ipfs/APP.md), [AppStore listing
format](../AppStore/STORE.md) and [artwork requirements](../AppStore/ICONS.md).
