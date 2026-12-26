# Rebuild an App Store release

The publishing flow for Git, GitHub, App Store and PsiDE is available in both an installed PsiDE and a prepared CLI SDK. In App Store, open the app’s **Developer** tab. Choose **Documentation**, **API explorer**, **Releases**, or **Git & source**. **Open in PsiDE** selects the exact revision. Fork to create a separate local project. A published snapshot has its own Git tree and root commit. The upstream repository, project path and publisher’s commit live in a separate field. They are useful provenance claims and are never executed as build instructions.

The local clone starts with the published snapshot. A fork records account changes in a child commit. It does not download every branch or private object from the upstream platform repository. Review the source, edit and rebuild. The nested previews of the development tools isolate the browser UI and use temporary data. They do not give a fork access to a real signing key, another app’s grants or the publisher’s account.

## Reproducibility check

Use a trusted SDK directory outside every project and output. The CLI launcher needs Node 22.13 or later on PATH. With a prepared checkout, the following commands run from this directory.

```sh
SDK="$PWD"
CLI="$SDK/bin/clpsi"
node source-setup.mjs --check --with-clpsi
node self-source.mjs git ../git-project
"$CLI" pside build ../git-project --sdk "$SDK" --clean --out ../git-release
"$CLI" pside verify ../git-release --sdk "$SDK" --report json
```

Replace `git` with `github` or `pside` for the other recipes. The maintainer exporter reads a full platform checkout. Given an independent repository, use its root directly in the build command. A publisher can pass the exporter a third argument, a JSON file with `account` and a newest-first `releases` array of `{version, label}` rows. Keep that file with release records for networks that restrict event history.

Verify always rebuilds through the locally installed tools. No project build script or publisher-supplied plugin binary runs on the verifier’s host. The pinned pipeline compiles source with Wasm rustc, links and optimizes the service, and reflects the fresh modules. The client reflection worker has no filesystem, credentials or network access. A schema documents the binary interface. It cannot establish the business meaning of an undocumented parameter.

The Chromium integration test needs Playwright Core and a Chromium executable. Set `CHROME` and, when Playwright is not on the normal module path, `PLAYWRIGHT_CORE` to its package directory or a project containing that dependency.

```sh
node test/self-worker.mjs ../git-project ../git-release
node test/self-worker.mjs ../git-project ../git-release tamper
```

## Bootstrap the next SDK

First build and verify `../pside-release` from `../pside-project` using the commands above. For an identical-source bootstrap check, extract just the released runtime. This test refuses executable or SDK drift from the installed trusted version. It is not a way to enroll an arbitrary SDK from an untrusted publisher.

```sh
node test/self-successor.mjs ../pside-release ../next-sdk
NEXT=$(cd ../next-sdk && pwd)
"$CLI" pside build ../pside-project --sdk "$NEXT" --clean --out ../stage-two
diff -qr ../pside-release ../stage-two
```

The successor contains the browser and CLI build drivers, SDK locks, deterministic compressor, plugins and the two rebuilt test-chain hosts. The bootstrap assumes audited, digest-pinned third-party toolchains, library objects, reference chain fixtures, and a host for Node or a browser. The proof covers application builds and the SDK distribution. It does not bootstrap rustc, LLVM, Node or the native clpsi launcher from source.

For SDK preparation use the base SDK instructions, then `node prepare-app-rust.mjs`, `node prepare-compressor.mjs /path/to/brotli-wasm-3.0.1.tgz`, `node lock-sdk.mjs`, and `node lock-self.mjs`. Rebuild the template pins, the three reviewed client binaries and reference catalog before regenerating the distribution manifest. A matching prepared SDK already contains these inputs. Changes to the build drivers or libraries require a new SDK digest. Keep old SDKs available for previous releases.

## Publication

A dry run validates the folder and account locally. The signed command rechecks the source-bearing release, stages content in Files and asks App Store to publish the exact folder ID. Git requires installation of its primary service and its query service, plus both schema registrations. GitHub and PsiDE have client plugins and no independent server code. Add `--list` to update the card with the deployed version.

```sh
"$CLI" pside deploy ../git-release --sdk "$SDK" --node "$NETWORK" --account git --list
"$CLI" pside deploy ../git-release --sdk "$SDK" --node "$NETWORK" --account git --list --psibase "$SDK/bin/psibase" --apply --sign "$APP_KEY_FILE"
```

Use an account you control and a signing key outside the release. Home’s Files permission accepts only uncompressed files up to 1 MiB each. Use CLI publishing for the large PsiDE distribution. With a metered node, stage large folders with `psibase files upload --chunk-delay-ms 1500` to pace transactions, then pass that exact same staging folder via `--folder` on deployment. Only missing content is transferred.

## Assemble independent applications

Give each nonessential app its own Git repository and independent tests. Publish a source snapshot, immutable SDK lock and schema with each release. Keep the chain’s full build as a composition of pins. Each team can update a pin after reviewing the API changes. App repositories should depend on typed interfaces and compatible runtime accounts. Only source libraries needed during compilation belong in the source build graph.

```sh
node workspace-cli.mjs workspace.json --repo git=/checkout/git --repo github=/checkout/github --repo pside=/checkout/pside --out ../composed
```

Each project has a name, a logical repository name, an optional subdirectory, an immutable Git commit or file hash, and separate `build` and `runtime` arrays. The resolver reads immutable Git objects from explicitly provided checkouts. It deduplicates equivalent pins, rejects conflicting pins and build cycles, reports runtime cycles, and writes a composition lock. Fetch missing commits in the release pipeline with its own read-only permissions. No nested submodules, checkout hooks or remote credentials need to reach a project.

Keep chain boot and emergency recovery procedures in the platform repository. Move unprivileged applications first. Require purpose-built upgrade tests for privileged services before replacing an installed authorization or account service.

## App Store

Run `node prepare-appstore-rust.mjs` in a prepared checkout after generating the Cargo and application profiles. Run `node prepare-appstore-web.mjs /absolute/path/to/the/yarn/workspace` with the platform's pinned Yarn dependencies. Run `node lock-self.mjs` after both steps. The SDK pins the tool inputs and dependencies. The standalone [App Store](https://github.com/gofractally/appstore) checkout supplies the service, query service, plugin, shared UI components, React source, live queries, approval page and listing. Use `node self-source.mjs appstore NEW_DIRECTORY` to export a fresh maintainer copy.

The network assigns the publication role to @appstore. Use a separate test network for upgrades. Verify the service and schemas, preserve the existing catalog and dock, and publish a test listing before upgrading a running network. The App Store interface uses the terminal upload path for multi-chunk files. Its IDE preview uses an in-memory catalog.

## Compiler workers

In Editor settings, **Build threads** chooses Auto or a limit from one through four. Auto considers the browser's CPU and memory hints and uses a single thread on mobile. Each ready Rust target has an isolated compiler filesystem. Crate dependencies and the schema generation pass determine which targets may run together. A single-threaded build provides a comparison for parallel builds. The compiler cache stays in the coordinating worker. Verification skips the cache at any concurrency.

## Document a published interface

The independent repositories keep two source files under `docs/`. Use
`api-reference.md` for a guide readers can open on GitHub or in the Developer
tab. Use `api-reference.json` for searchable notes next to the actual wire
signatures. Keep these files when importing updated code from the platform
checkout. See [Tickets](https://github.com/gofractally/tickets/tree/main/docs)
for actions and UI events and [GitHub](https://github.com/gofractally/github/tree/main/docs)
for a client plugin.

The JSON format is `psibase.explorer`, version 1. The `files` object maps each
path under `schema/` to the lowercase SHA-256 of its exact built bytes.
For each interface with entries, `schemas[path]` holds its `sha256` and
`entries`. Keys are `section/scope/name` as rendered by the shared reader.
For example, `Actions/tickets/assign` describes an operation and
`Client/github/authorize` describes a client call. Write a `description`, a
`params` object keyed by argument name, `returns` for nonempty results and
an `example` string where useful. Explain who may call the operation, units,
optional values, and the fields inside a serialized request. Use placeholders
for credentials. Signatures, type references and parameter lists come from
the schema. The explorers ignore notes whose schema hash no longer matches.

After changing a service, plugin, query or event, review the clean build's
schema diff. Update the notes and Markdown, record the reviewed hashes,
rebuild and run this check against the release directories. It uses the same
reader as the two explorers and requires a complete reference. It cannot check
the accuracy of prose or whether a code example works.

```sh
node test/check-release-reference.mjs ../git-release ../github-release
```

## Maintain TypeScript support

Clone the independent app repositories for an application build. The
platform export script also supports bootstrapping from the platform tree.
In PsiDE, edit the paired `.mts` files listed by `editorSources`. Run
`node emit-editor.mjs` to refresh the directly served development modules
and `node emit-editor.mjs --check` to check for drift. Only the TypeScript
originals and their declaration files go in the independent source snapshot.

The SDK pins the compiler and declarations. A maintainer refreshing the web
toolchain can run these commands in a prepared platform checkout. Supply an
already verified App Store folder containing the compiled client schema.
The store declaration pack supplies its dependency types and an offline
schema for pre-build editing. Builds always prepare queries against their
actual generated schemas.

```sh
node prepare-typecheck.mjs ../../../..
node prepare-appstore-types.mjs ../../../.. /path/to/verified/appstore-release
node emit-editor.mjs
node lock-sdk.mjs
node lock-self.mjs
node --test test/strict-contracts.test.mjs test/ai-intellisense.test.mjs
```

Review the new lock digests, update each affected project and template,
and regenerate the inventory with `node source-setup.mjs --print-manifest`.
Rebuild and verify every affected snapshot. Check the App Store release with
`node test/appstore-types.mjs /path/to/appstore-release`.
