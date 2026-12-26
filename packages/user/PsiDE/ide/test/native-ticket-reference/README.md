# Tickets in PsiDE

Choose **Build** to compile the React page and four PQL queries. The preview uses a local test chain. **Test chain** runs the scripted scenarios in a separate chain. See [the script guide](test/README.md) to change an actor, test a refusal, or compare a PQL answer in the browser and clpsi.

## Test the full browser flow

In the Home frame, start with @bob, open Winter market and buy a ticket. Approve the NFT receipt and payment. Show the code and close it. Change to @door, choose Check in, open Winter market and use Start camera to select the saved QR. Scan it again to check rejection. @alice hosts the example and can assign more Ushers. Use @carol and @other for accepting transfers and buying resales. Each starts with 100.00 of token #1. **Reset** creates a new chain and deletes local test passes. Closing the editor also discards the chain.

**Test UI** runs `test/home.json` on a clean local chain. It can approve only the simulated dialogs in this preview. The separate **Test chain** uses `test/chain.json` for the portable service checks.

## Open and save the source

In the project selector choose **Tickets**. Expand **service → src** and choose **lib.rs** to edit the event ledger. Enable **Vim** beside the filename for modal editing. **Git** records a local snapshot. **Source** exports the entire working tree, including Rust files. **Release ZIP** includes the built website, listing, packaged client modules and the full project snapshot in `source/`. Check for private data before sharing.

When reopening a cached copy from an older PsiDE, the editor adds missing Rust files and reference data once. It keeps existing edits. An imported project remains a separate copy. To compare it with this example, switch projects in the selector. **Restore** replaces the selected built-in example with its original files, so export your changes first.

## Follow a purchase

1. Open `src/events.tsx` to inspect the offer, then `src/lib/plugin.ts` for the typed arguments. The page sends the purchase to the Tickets client plugin.
2. Read `client-plugin/src/lib.rs` to follow the shared transaction through Wallet, NFT, Tickets and admission key registration. The interface is in `client-plugin/api/src/lib.rs`.
3. Open `service/src/lib.rs` for prices, inventory, settlement and the NFT callback. `core/src/lib.rs` defines the values and events shared with clients. `query-service/src/lib.rs` handles private reads.
4. Follow `client-plugin/src/node.rs` for the prepared node requests and `client-plugin/src/picture.rs` for the live view. The React subscription lives in `src/lib/live.ts`. Compare the plugin schema in `schema/schema.graphql` with the service schema in `schema/node.graphql`.
5. Open `client-plugin/src/pass.rs` for QR validation and `verify/src/lib.rs` for the proof service. See `service/src/tests.rs`, `service/src/audit.rs` and `client-plugin/tests/live.rs` for native checks. The clpsi view is in `cli-view/src/lib.rs`.

## What changes when you build

| Edit | Result |
| --- | --- |
| `src/*.tsx`, `src/lib/*.ts`, CSS, `index.html` | The next build uses the edited page. |
| `src/queries/*.graphql` | The PQL compiler checks each selection against `schema/schema.bin` and generates its typed module. |
| `test/*.json` | Select the edited script in **Test chain** and run it. |
| `release/` | The release ZIP copies these files, including the prebuilt client and CLI Wasm. |
| Rust, Cargo manifests, native API definitions | The editor, Git history and source export keep your changes. These crates need a Psibase workspace build. The browser keeps running the compiled service kit. |

`tickets.lock` records the source commit, package tree, Rust files, shipped plugin hashes, and service identities from the selected Tickets package. Its source commit identifies the imported Rust package. Your own project history includes the browser page, test scripts and any local changes. The two schema copies serve separate builds. The Rust macros read `client-plugin/api/`. The browser prepares the page using `schema/`. Regenerate both together when changing a public type.

## Rebuilding native changes

The bundled standalone Rust compiler handles freestanding libraries. Tickets uses workspace crates, procedural macros, generated schemas and the Psibase service packaging tools. Export **Source** to keep your edits. Use a configured checkout containing the matching Tickets package and compare your edited Rust paths with `packages/user/Tickets/`. Apply the intended file changes at the same relative paths. The root `src/lib.rs` is the package crate. Browser UI files correspond to `ui/src/` in the checkout. Keep the checkout’s Markdown parser import when porting edits to `src/markdown.tsx`. PsiDE supplies it under `@psibase/markdown`. The checkout references the same parser in the App Store package. For a native package, map profile and listing changes from `release/` to `listing/`, and policy changes from `release/site/_csp` to `site-settings/_csp`.

The package depends on the checkout’s workspace, including Wallet and NFT client APIs, the broker ABI and PQL macros. For example, `client-plugin/src/node.rs` resolves the wallet schema from the sibling Tokens package. Run Cargo from that checkout. Pointing it at the exported project alone cannot resolve these dependencies.

From the checkout root, use the configured Psibase build to regenerate the UI, client and CLI before packaging. With cargo-psibase, psitest-rs and the prepared package mirror available, run the client and service checks as follows.

```sh
cargo test --locked --manifest-path packages/user/Cargo.toml -p tickets-client-api -p tickets-client-plugin -p tickets-cli-view --tests
cargo psibase test --manifest-path packages/user/Tickets/service/Cargo.toml -p tickets
```

A service replacement requires a new matching chain kit and native test fixture. Follow `packages/user/PsiDE/test-chain/README.md` in the platform checkout. An app listing or browser UI build cannot replace a service. Compare the rebuilt client and CLI modules to the release copies when updating the example. Keep test credentials and private keys out of this project.

## Verify the supplied example

In the independent PsiDE source archive, `node import-tickets.mjs PATH_TO_CHECKOUT PATH_TO_TICKETS_PSI` compares the example’s imported Rust files with the committed Tickets package in the checkout. It verifies the package archive against the chain kit, checks service hashes and compares both prebuilt client modules byte for byte. This checks the recorded inputs. Independent verification of a native compiler’s output requires rebuilding those inputs.

For an intentional SDK refresh, work in a clean copy. Update the two browser schema files and both release binaries to match the new kit. Pass `--update` to the import command to replace the imported Rust files, action schemas and `tickets.lock`, then run `node examples.mjs` and `node --test test/example-sources.test.mjs`. Review removed paths separately when a crate is renamed.
