# Network application build preview

This SDK profile adds canonical Accounts, NFT, Shared Auth (`auth-multi`) and Tokens recipes. It has a different lock from the live Git, GitHub and PsiDE releases. Use each profile only with projects carrying its matching lock.

## Rebuild a project

The portable preview contains complete extracted source projects under `projects/`. Use Node 22.13 or later and the included Apple silicon macOS CLI. The native launcher runs the SDK’s Wasm tools. The project supplies source files and its reviewed metadata. No external build scripts are needed.

```sh
SDK="$PWD/ide"
node "$SDK/source-setup.mjs" --check --with-clpsi
for app in nft accounts auth-multi tokens
do
  "$SDK/bin/clpsi" pside build "projects/$app" --sdk "$SDK" --clean --out "$app-release"
  "$SDK/bin/clpsi" pside verify "$app-release" --sdk "$SDK"
done
```

To independently rebuild the exact CLI output in a Chromium worker, select a Chromium executable with `CHROME`, install Playwright Core as a test dependency and run the following.

```sh
node "$SDK/test/self-worker.mjs" projects/nft nft-release verify-release
```

The maintainer checkout can export new snapshots with `node self-source.mjs nft NEW_PROJECT` and equivalent commands for the other three accounts. Refresh the extra dependencies with `node prepare-network-rust.mjs PATH_TO_CHECKOUT` and `node prepare-network-ui.mjs PATH_TO_CHECKOUT` after preparing the base dependency packs, then regenerate the SDK and self locks. The frontend dependency preparation needs the checkout’s locked Yarn environment. The final SDK build uses its pinned dependency pack, Rollup, SWC and the prepared style compiler.

## Installation boundaries

Treat the preview as a build and compatibility test. These identities are embedded in the services, peer interfaces and authority checks. Retargeting to an unrelated account is disabled. An ordinary fork cannot claim to be a network's account or authentication service.

- Accounts uses its C++ service and query with a Rust client and CLI view. Changing the network’s account service needs a separately reviewed recovery and upgrade path.
- Shared Auth includes the modern account creation page, invitations and details. Legacy sending and packed proposal review require a separate component. The preview explicitly disables those controls. Keep the existing production service and UI until that path is ready.
- Tokens includes the Wallet and approval UIs. Terms is a separately deployed service. The Wallet and some clients exceed the browser upload limit.
- NFT includes the service, query, client and approval site. Application-specific collections still belong to the apps that display them.

The bundled examples were taken while developing the SDK from its preceding source revision. The authoritative source is the included tree. For Shared Auth, the query declaration adds the query root so the SDK can extract SDL. The preview does not attest that these outputs have already replaced the active network's system packages.

On a disposable test chain, first installation over a system-owned query rolled back until its existing authority approved the query account’s delegation to the primary service. This is a one-time network governance decision. Normal subsequent updates succeeded with either the CLI or delegated browser transaction format. No live network authority is changed by building or verifying these projects.
