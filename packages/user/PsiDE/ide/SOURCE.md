# Run PsiDE from a Git checkout

Use Node 22.13 or newer. Start in `packages/user/PsiDE/ide` on the Psibase revision you want to test. A standalone copy of this directory works too.

Git carries the IDE sources and [the input manifest](source-setup.json). A complete setup needs about 700 MiB of prepared files. The installer uses Node built-ins, reads no wallet or account credentials, and executes no code from the donor. There is no npm install step.

## Targeting bytemaster/next

This kit targets the compressed-code release on `bytemaster/next` at `f51c16cb95`, with PsiDE's App Store and Files services. Start the Rust node in a fresh data directory. Old chain data is incompatible. Rebuild your project against these inputs before deploying it.

`setCode` and `stageCode` take the uncompressed byte count (`inflatedSize`) immediately before the complete Brotli stream. The code identity is the SHA-256 digest of that stored stream. Files keeps the original Wasm in the folder and uses the same uncompressed Brotli framing for local and stored deployments. For the wire format and limits see [the stored code rules](../../../../doc/consensus/claims.md).

After restoring the kit, run these checks from the IDE directory. The first compiles a probe with the actual Wasm Rust compiler. It compares the linked Transact, Tokens, NFT and SetCode interfaces with the catalog, then checks the Tickets example, funding template and any additional project directories passed on the command line.

```sh
node test/sdk-abi.mjs
node test/cpp-service.mjs
node --test test/*.test.mjs
```

For a release ZIP, compare the editor's clean Chromium rebuild with the terminal report. The browser test uses Playwright Core and Chromium. Both builds must agree on the SDK, source, release and each file.

```sh
bin/clpsi pside verify app.zip --sdk "$PWD" --report json > report.json
node test/verify-release-browser.mjs app.zip report.json
# To check the standalone editor in an offline browser context
node test/verify-release-browser.mjs app.zip report.json /path/to/PsiDE-next.html
```

The [test chain](../test-chain/README.md) uses the funded native capture with a signed head and a proof budget. From a full checkout, `node prepare-test-kit.mjs` verifies the example, fork and offline CLI profile against that capture. Use `--update` only after regenerating and reviewing the capture.

For deployment integration tests, point these commands at matching executables and a package mirror built from this branch. Each starts a new node on a private Unix socket and discards its temporary files. The signed test uses a fresh P-256 key registered with `verify-br1` and also checks that an unrelated key is refused.

```sh
node test/deploy-signed.mjs "$PSINODE_RS" "$PSIBASE" "$PSIBASE_PACKAGE_DIR"
python3 ../../Ipfs/live/stored-deploy.py "$PSINODE_RS" "$PSIBASE" "$PSIBASE_PACKAGE_DIR"
```

## Restore from a trusted kit

Use a prepared PsiDE directory or an unpacked source kit from the same release. Pass the directory containing `sdk`, `client`, `cli` and `test`.

```sh
cd packages/user/PsiDE/ide
node source-setup.mjs --from /path/to/prepared/PsiDE
node source-setup.mjs --check
node pside.mjs web
```

Open the loopback URL printed by the last command. Stop it with Ctrl+C. To try a build and the local application chain, choose a new output directory.

```sh
node pside.mjs build examples/headcount --out /path/to/new/headcount-release
node --test test/project.test.mjs test/chain.test.mjs test/example-sources.test.mjs
```

The optional native installation includes both clpsi and its matching Vault module. The default check covers 411 files. There are 407 SDK inputs, two PsiDE command and client modules, and two native Tickets reference modules used by tests. The script checks each file's length and SHA-256, then recomputes the Web, Rust, C++ and Cargo profile locks including Git-tracked build drivers. The check works offline.

### Install one language

Use `--sdk cpp` or `--sdk rust` with either `--from` or `--site`. Both include Web tools. The sizes below include the two Tickets reference modules and exclude the optional native `clpsi`.

| Selection | Installed size | Builds |
| --- | ---: | --- |
| `--sdk cpp` | 144 MiB | Freestanding C++ projects with Clang and wasm-ld |
| `--sdk rust` | 586 MiB | Rust projects, Cargo, Rust Tickets and the funding template |
| `--sdk both` (default) | 678 MiB | Both languages and C++ Tickets, which uses Rust for its shared contract, query, verifier and plugins |

The C++ selection includes the service runtime, PSIO, Psibase headers, libc++ and the Boost subset used by the service profile. See [C++ service support](README.md#c-service-support) for the Psibase libraries needed to build a standalone C++ service.

Repeat the command with the other language to add it to the same checkout. For example, start with C++, check it offline, then add Rust and check the complete installation.

```sh
node source-setup.mjs --from /path/to/prepared/PsiDE --sdk cpp
node source-setup.mjs --check --sdk cpp
node source-setup.mjs --from /path/to/prepared/PsiDE --sdk rust
node source-setup.mjs --check
```

The selected check verifies each required file and any already installed files from the other language. It recomputes all four locks using the reviewed manifest for omitted files. Only the complete check requires both compilers. Use the same `--runtime-only` flag for setup and checking when you omit native test fixtures.

An assembled Files release has `site/sdk`, `client` and `cli`. The installer recognizes this layout too. Use a release assembled with `--with-tools` and supply the separate native Tickets references.

```sh
node source-setup.mjs --from /path/to/pside-release \
  --tickets-from /path/to/prepared/PsiDE/test/native-ticket-reference/release
```

## Restore from a chain

Supply the **PsiDE app origin** on a network serving the matching full SDK. Replace the example hosts with your own trusted origins. A hosted PsiDE site provides `/sdk/…`, `/cli/cli.wasm` and `/client/client-plugin.wasm`. It omits the native Tickets test references.

```sh
node source-setup.mjs --site https://pside.network.example --runtime-only
node source-setup.mjs --check --runtime-only
```

This installs the runtime files. The two excluded fixtures belong to a particular historical Tickets build. For the complete tests, add the local `--tickets-from` directory shown above or use a Tickets site that still serves **exactly that build**. A more recent Tickets deployment can have different Wasm. Rerunning setup reuses every matching file.

```sh
node source-setup.mjs --site https://pside.network.example \
  --tickets-site https://tickets.network.example
node source-setup.mjs --check
```

Only the requested app origins receive file requests. Redirects and embedded credentials are rejected. HTTP is available only on loopback. For a private CA, use Node's `NODE_EXTRA_CA_CERTS` with the trusted CA file. Check that the network permits direct downloads of large Wasm modules. The largest input is approximately 99 MiB.

## Terminal checks

The platform-specific `clpsi` executable is optional. Use a matching local build on your PATH. On Apple silicon, a kit containing the pinned macOS binary also supports the following commands.

```sh
node source-setup.mjs --from /path/to/prepared/PsiDE --with-clpsi
node source-setup.mjs --check --with-clpsi
PATH="$PWD/bin:$PATH" ./test-chain.sh tickets
```

Only a local kit can supply this executable. The terminal script uses a temporary unsigned profile and a disconnected transport. Browser automation separately needs Playwright and the requested browsers. See [the project README](README.md) for the test matrix.

## Integrity and recovery

Trust the Git revision containing the script and manifest. File checks establish equality with those reviewed inputs. They cannot establish who built the original compilers or whether the compilers are trustworthy. Review the kit's provenance separately.

Setup stages missing files on the same filesystem and verifies the entire selection before installing complete files through hard links. It refuses links, special files, conflicting contents and unexpected files under the managed SDK and module directories. It leaves existing files in place. If the operation is interrupted, rerun it. For a version mismatch, use a clean checkout and a matching donor. Keep your edits and avoid replacing the manifest to bypass an error. Keep prepared directories and any interrupted `.source-setup-*` staging directory out of Git.

## Paths for maintainers

A few preparation tools default to `../psibase` for the standalone layout. Inside the monorepo that path would point to a sibling of `ide`. Instead pass the root explicitly, four levels up. Hydration itself needs no Psibase build tree.

```sh
# Run inside packages/user/PsiDE/ide.
export PSIBASE_SRC="$(cd ../../../.. && pwd -P)"
export PSIBASE_PACKAGE_DIR="$PSIBASE_SRC/build/share/psibase/packages"
node prepare-home.mjs "$PSIBASE_SRC" --check
```

Use the same root argument with `prepare-deps.mjs`, `prepare-live.mjs`, `prepare-accounts.mjs`, `prepare-client-api.mjs`, `import-tickets.mjs` and `pack-browser.mjs`. The Python tool `prepare-sdk.py` reads `PSIBASE_SRC`. These tools need their own prepared checkout, package mirror or build caches and can replace generated files. Run them in a dedicated maintenance copy. The [Cargo preparation guide](prepare-cargo-sdk.md) covers the separate compiler and library inputs. The sibling `../client-plugin`, `../cli-view` and `../test-chain` directories contain the platform-side sources.

### Pin a new kit or native clpsi

Only maintainers updating a reviewed release should regenerate the manifest. In a fully prepared directory containing all SDK files, modules, fixtures and the intended `bin/clpsi`, run the following. The script emits deterministic JSON on stdout and verifies the profile locks before producing output.

```sh
node source-setup.mjs --print-manifest > source-setup.json.new &&
  mv source-setup.json.new source-setup.json &&
  node source-setup.mjs --check --with-clpsi
git diff -- source-setup.json
```

For a native-only refresh, expect only the `bin/clpsi` length and digest to change. Review any other differences before including the manifest in the release. Keep native tools and development SDKs containing absolute build paths private.

## Reproduce the hosted PsiDE folder

With the matching runtime inputs installed, use Node 22.22.2 with Brotli 1.2.0.
Choose a new directory outside the checkout and run the command from this folder.

```sh
node assemble.mjs /path/to/new/pside --release
```

This checks the Web, C++, Rust and Cargo profiles, includes both toolchains, builds
the offline manifest from the decoded files, and then encodes the larger SDK assets
for Files. Compare the resulting folder ID with the version in the App Store. Discard
the output if assembly fails. The uncompressed development option is `--with-tools`.

This step reproduces the hosted package from pinned inputs. The compiler binaries,
libraries, CLI and client plugin remain bootstrap inputs. Rebuilding them from
their sources is a separate requirement for a self-hosting SDK.
