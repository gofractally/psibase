# PsiDE · Psi Development Environment

Start with [Home, Tickets and release verification](Home-and-verification.md) for a complete walkthrough and the terminal equivalents.

## Test a native draft

In **AI**, choose **New app · empty project**. The [agent](AI-assistant.md) can initialize a [Rust service project](templates/skills/psibase/NATIVE.md) with no starter code. It can build and exercise the app with separate accounts and test Wallet approvals. Open the checked copy and select **Test UI** to play with the result. The app console shows output from the isolated view. The build log shows transaction methods. A test-chain reset discards the ledger.

Native projects use `tests/home.json` for browser actions. Run the same file with `clpsi pside test-ui DIR`. For scripted plugin, permission, ledger and live-query checks, run `clpsi pside agent --project DIR --tool chain --path tests/ledger.json` with the local SDK selected.

## Open the app

**Browser.** Open the supplied PsiDE.html directly in Chromium or WebKit. It contains the editor, templates and local compiler packs. It works with networking disabled. Select **New**, choose Rust, C++ or React, and enter the target account. The account is a project setting. Creating a project makes no network changes. Build with Command or Ctrl + Enter.

**Interactive terminal.** On a network with this version of the pside app installed, use the following.

```sh
clpsi pside
```

For a local override, from this folder on a configured clpsi network, use `clpsi --dev "pside=$PWD" pside`. Up and Down choose the language. Type the account name, Tab previews the starter files, and Enter opens the host's save chooser. Confirm the output location. Extract the ZIP before opening the folder in the editor.

**Scripted setup.** The same account handles the following commands. For a local override put `--dev "pside=$PWD"` before the account name.

```sh
clpsi pside templates
clpsi pside new hall --template rust -o hall.zip
clpsi pside new venue --template cpp -o venue.zip
clpsi pside new desk --template react -o desk.zip
```

The terminal plugin handles starter creation and service tests. The web editor handles editing, commits, compiling and reviewed publication. The standalone HTML can read public App Store releases on request. It has no wallet or deployment authority. The bundled native clpsi adds local verification and a headless browser runner.

## Local test chain

Select **Tickets** for the interactive Home session. **Test UI** exercises the browser project’s `tests/home.json`. The interactive session uses the Home carrier, ClientHost, supervisor, Tickets, NFT and Tokens plugins and local LiveQuery updates. It adds the pinned HTTP, Accounts, NFT and Tokens query services to the portable kit. App transport, identity, decision screens, blocks and camera hardware are simulated. One account is active at a time. For headless UI checks run `./bin/clpsi pside test-ui examples/tickets --sdk "$PWD"` with Node, Playwright Core and a matching Chromium installation.

Select **Test chain → Run tests** for Tickets. Use **Edit in Tickets** to open the script. The selector lists the active project’s tests/chain.json and tests/NAME.chain.json scripts. Choose branch.chain.json to try a checkpoint, an account change and a PQL assertion. Read [the scripting guide](examples/tickets/tests/README.md).

With the matching command plugin installed, use `clpsi pside test tickets` or `clpsi pside test file tests/chain.json --report json`. For a disconnected run with an existing clpsi executable, extract the source or CLI archive and use these commands from its root. They need no node, JavaScript runtime or login.

```sh
export PATH="$PWD/bin:$PATH"
sh test-chain.sh
sh test-chain.sh file examples/tickets/tests/chain.json --report json
sh test-chain.sh file examples/tickets/tests/branch.chain.json
sh test-chain.sh file test/profiles-chain.json
```

The launcher invokes clpsi with a temporary unsigned profile and a disconnected transport. It deletes the temporary profile when done. A local test never borrows your current account, signs a transaction or publishes a package.

The web worker and the terminal plugin use the same Rust interpreter and locked 0.29.0 test kit. A native psitest chain supplies the 197-row starting point at block 45. The lock covers 11 service code hashes and 5 action schemas from a local package mirror. Each run compares the native code identities before execution. The supplied reference covers 22 transactions, 97 Tickets, NFT and Tokens row changes, 59 application events and 12 packed query responses. The scanner also makes a fresh PQL read, bringing the total to 13. The reference is included in the kit fingerprint. The host comparison digest covers the kit, service list, final rows, events and execution results.

This is an application test chain. It executes real service code in a bounded interpreter, with a fresh in-memory database and a pending block. It uses test account authorization, direct local RPC and no billing. It does not sync an arbitrary live network, simulate peer consensus, certify CPU or storage charges, or model reconnects and live account sessions. The separate browser scenario covers the preview iframe and Home interactions. The Tickets browser project builds the page against its generated plugin schema and runs locally rebuilt application services. The service tests run against the pinned chain kit independently of edits to that page. Use native psitest and a full integration environment before rollout.

## Source debugger

Open a Rust or C++ file, choose **Debug**, set a breakpoint with F9 and press F5. Select a call frame to inspect its parameters and locals. Use F10 to step over, F11 to step into and Shift + F11 to return. Standalone functions support live suspension or replay. Test-chain scenarios record a trace you can step through in either direction. The [debugging guide](Debugging.md) covers Tickets, the agent and scripted clpsi runs.

## Vim mode

Open **Editor settings → Key bindings** or click **Vim** next to the file name to switch between the standard editor and CodeMirror with Vim bindings. The preference applies across projects and persists in browser storage when available. The status line shows the current mode. Use `i` to insert, Escape for Normal, `v` for Visual, `/` to search, `u` to undo and `Ctrl+R` to redo. Vim also supports commands such as `:%s/old/new/g`. Enter `:w` to save locally or `:build` to build and preview. Both work offline. Project autosave and the regular build shortcut remain active. Each file opens with a fresh undo history. Binary assets stay read-only.

The bundled `vim.mjs` contains the third-party notices. To rebuild only this optional module, run `npm ci --ignore-scripts` then `node bundle.mjs` in `vim-tools/`. To exercise both browser engines with Playwright Core installed, run `node test/vim-browser.mjs` or supply a standalone HTML file as its last argument for an offline run.

## Edit with AI

Click **AI** to work with the current project or **New app · empty project** to start from zero. Inside Home, choose **Connect in AI** to add OpenAI, Claude, Gemini, Grok or local models. Close AI and use **Refresh models** in PsiDE to choose which models to share. Pick one marked **@ai**. Approve requests separately for each app and model, with optional token limits. The [assistant guide](AI-assistant.md) covers the available models, local setup and limits. Review each proposed change and run the checks before opening a separate copy.

In desktop Chrome with the updated Home shell, **Share preview** asks for access to the rendered app. Choose whether to allow optional local model review and how long Home should remember the decision. The browser asks you to choose its source each time you start a new share. See the [image review instructions](AI-assistant.md#share-a-preview-with-a-local-model).

## Try the prompt lab

Choose **Prompt lab → Build example → Test UI** to build One Seat and run the simulated booking scenario. Open **AI** and ask to change “Print studio” to “Open studio”. This example uses local React state. The advanced import is a fallback for a separate chat. Keep credentials out of project files.

## What each starter contains

- **Rust** runs a small `no_std` Rust 2021 function from a React seating planner. The Wasm rustc uses its own linker.
- **C++** compiles the seating calculation with Wasm Clang and wasm-ld. The freestanding C++20 module runs without system headers or a standard library.
- **React** starts with a TypeScript checklist and a stylesheet. It keeps the original `src/`, `test/ui.json` and `release/` layout.

For a Rust or C++ starter named `my-hall`, edit `services/my_hall.rs` or `services/my_hall.cpp` and `ui/MyHall.tsx`. The account remains `my-hall` in both manifests. The `components` list in `pside.json` identifies the browser Wasm module and UI in Application View. The build writes the public package and its source snapshot separately from the working tree.

Use **Test UI** to exercise `tests/ui.json`. For the same checks in clpsi, run `./bin/clpsi pside test-ui /path/to/my-hall --sdk "$PWD" --report json` from the SDK folder with Node 22.13+, Playwright Core and Chromium. Review `AGENTS.md`, update the policy in `ui/_csp` and `psibase.json`, and replace the artwork, screenshots, profile, listing and terms in `appstore/` before publishing.

Every starter includes a README, tests, project settings, SDK lock, frontend, site policy, profile, icon, listing and terms. Replace the sample content. Review the complete release directory before sharing it. The examples also include Tickets, which uses a separate locked Cargo profile to compile its three services, client plugin, CLI view, ten schema files, four PQL queries and React UI. See [the dependency pack](prepare-cargo-sdk.md) for the network maintainer workflow. The example supports its pinned dependency graph. Adding dependencies or arbitrary build scripts requires a new profile.

## Use PsiDE offline in Home

Install Home as a PWA and open PsiDE once while online. Wait for **Offline ready** in the footer. This saves the editor, examples, local Git and web tools. Online builds load language tools on demand. Open **Offline ready** to install either SDK or both for disconnected builds. The dialog shows the additional storage needed and the requirements of the selected project.

| Project | Offline tools |
| --- | --- |
| React, TypeScript and web builds | Included with the editor |
| Freestanding C++ starter | C++ SDK with Clang and wasm-ld |
| Rust starter, Rust Tickets, funding | Rust SDK with Cargo and the pinned Psibase libraries |
| C++ Tickets | Both SDKs for the C++ ledger, Rust query service, verifier, client plugin and CLI |

Check that the tools you need say **Ready**. Launch Home offline and select **Open PsiDE**, or launch the saved `/@pside/` route directly. Local edits and branches share the same browser storage as your online workspace. Keep the same browser profile. Check readiness again after an SDK update.

The Cargo lock covers both Tickets implementations. It pins the Rust dependency manifest and the hashes of Clang, wasm-ld and the PSIDK service pack. The Rust ledger can build without downloading those C++ binaries. The C++ driver checks their bytes against the pins before compiling.

The Rust offline installation retains every Cargo input in the selected SDK manifest. Builds prefetch the inputs seen in a representative build. Every dependency still has a directory entry and its original size. If the compiler or a macro needs a file outside that set, PsiDE retries the build once in a fresh filesystem with all inputs verified. This saves transfer and memory during typical builds without limiting which files can be read. Adding dependencies outside the installed Cargo graph still requires a new profile.

### C++ service support

The C++ starter still builds a freestanding C++20 site module. The Tickets profile uses the network's C++23 PSIDK service pack. It includes target headers for Psibase, PSIO, Boost and libc++, native service wrappers, the service runtime and the libraries needed by Tickets. The linker exports the service entry points `start` and `called`.

The compiler searches SDK headers first, followed by generated dependency headers under `deps/<account>/cpp/include` and project headers under `libraries/<name>/include`. The `generated/` prefix in `services/tickets.cpp` selects the schema-derived declarations alongside the SDK wrappers. Changes to either set of inputs invalidate the compiler cache. See [Preparing the dependency SDK](prepare-cargo-sdk.md) for the maintainer steps.

The disconnected editor has no Home session, signing authority, Vault or network access. Review and commit locally. Return to Home when connected for GitHub, the App Store and network AI. Anyone with access to that browser profile can see local projects. Browser storage can be cleared or evicted. Keep a separate backup.

## Work locally and keep history

Click **GitHub** in the footer to inspect a repository's branches and commit graph. **Compare with…** shows two histories together. Open a selected revision as an unlinked copy or switch to the sync controls. See [GitHub setup and history](GITHUB.md).

Browser edits are saved in IndexedDB. Imported folders become browser copies. A folder import does not ingest an existing .git directory. Click **Git** in the footer to commit, restore an older working tree, or export a Git bundle. Use **Branch…** at any revision, **Compare files**, **Merge…** or **Rebase…**. Rewriting local commits creates a backup branch. **GitHub** can fetch and publish the complete ancestry of a selected branch. For projects that use snapshot sync, those controls remain available separately. The author field accepts a name or a name and email. The bundle includes deleted files in previous commits. Review it before sharing. Local storage can be cleared or evicted. Keep a separate backup. A standalone file's storage can vary by browser profile and location.

**Source** downloads the current files, including uncommitted changes. **Release ZIP** exports built files with fixed metadata and the entire source snapshot under source/. Review this public folder for secrets before sharing. **Verify** rebuilds from this snapshot with the trusted local SDK. You can check the most recent build, a ZIP or a public App Store version. Git is optional. Git history's **Build record** becomes available when the last successful locked build matches the committed tree. The detached record includes the SHA-1 Git commit and tree IDs plus independent SHA-256 fingerprints of the source, prepared SDK and build. It has no signing authority. The current App Store does not enforce independent rebuilding or Git IDs.

```sh
git clone hall.bundle hall
git -C hall fsck --full --strict
```

## Compare the two implementations

In **Application** view, expand **Services**. The two @tickets rows open `services/tickets.rs` and `services/tickets.cpp`. Choose the active version from **Service** and press **Build**. The selector writes `implementation` in `pside.json`. Editing either file leaves the other available. The package always contains both sources and a single active event ledger. Switching the service gives the preview a fresh local chain.

The C++23 ledger implements all nine actions with PSIDK dispatch, tables and PSIO reflection. It calls Tokens and NFT directly through typed C++ service wrappers. At compile time, the generated interfaces check the full reflected Tickets API and the methods Tickets uses on Accounts, NFT, Tokens and Transact. Each dependency can add unrelated actions independently. The SDK runs Clang, wasm-ld and Binaryen in Wasm. Both ledgers use the same table layout, RPC service, admission verifier, client plugin, CLI, UI and test scenarios.

Use **Files** to see the physical layout. Cargo finds each Rust library through an explicit path in its manifest. **Generated** opens read-only output files after a build. The editor remembers your view and Vim mode.

## Explore linked accounts

See [Typed dependencies](Dependencies.md) for generated C++ and Rust interfaces, library imports, compatibility checks and CLI examples.

In **Application**, expand **Dependencies** and select **+ Add dependency**. Search the installed SDK, read an API before adding it, and give the account a purpose for the listing. The picker edits the app manifest and marks the project changed. A rebuild includes the new declaration. Adding an account does not grant it permissions, import a Rust crate or install a service. To remove a declaration, reopen the picker and select **In project**. The sidebar keeps references required by a component or a package.

Try `setState` under **@tokens**. The `DepositPolicy` enum shows what each value means, with the compiled `u8` beside it. **+ Add note** saves Markdown in project source. To document your own service, build Tickets and open **Services → @tickets → API docs**. Search `assign` and follow its source link to a Rust or C++ annotation. Choose **+ Write docs** for supplemental Markdown.

[Service documentation and examples](API-documentation.md) describes the tags, schema checks and generated `schema/tickets.docs.json`. The SDK accepts matching `service/<account>.docs.json` files next to a package’s schema. The SDK reference is a snapshot. The listing verifier checks generated documentation when it rebuilds the source. It cannot certify that the prose describes all runtime behavior.

Open **Dependencies → @tokens**, search for `transfer`, expand the action and choose `Address` in its signature to inspect that type. Choose **Client** for plugin calls or **Live queries** for the subscribed view. **Queries** shows the service’s read interface. Available sections depend on the package. Select **Used by** to open a declaring file, or use the back button to return to your previous editor position.

The list merges application component declarations, the dependencies and reasons in `psibase.json`, and named Psibase packages and install actions in Cargo manifests. For Tickets this includes @nft, @tokens, @appstore, @home, @accounts, @http, @ipfs, @transact and @verify-r1. Its own services appear under **Services**. The references come from the network SDK snapshot and work offline. The package version and digests are in **SDK package**. Undeclared runtime calls cannot be discovered from metadata. An unknown account stays visible even if its interface is unavailable.

## How builds work

PsiDE and `clpsi` share a JavaScript build driver. The project’s `pside.json` selects a recipe. The driver hashes the installed SDK inputs and checks them against `pside.lock` before using the persistent cache. The browser runs the driver in a worker. The CLI runs it in a restricted Node process. Both execute the same Wasm compilers against a virtual filesystem.

* **Rust** uses a Cargo-compatible subset. SDK preparation resolves the external crates and features. The driver checks each Cargo manifest against that graph, orders the local crates, and runs `rustc` and its procedural macros. Adding new dependencies or changing features requires a new graph. General Cargo workspaces and arbitrary `build.rs` scripts are unsupported.
* **C++** uses Clang and the Wasm linker directly. The standalone template builds a freestanding module. For Tickets, Clang and wasm-ld build the service using the pinned PSIDK headers and libraries. There is no CMake configure step.
* **Tickets** first builds the API with an empty schema. The generator reflects the service types and writes the real schemas. A second API pass consumes those bytes. The driver links the services, runs Binaryen, embeds and checks the schemas, prepares PQL queries and bundles the UI with SWC and Rollup.

### Release optimization and reproducibility

Clean builds, cached builds and Verify use the same release flags. Rust passes LLVM bitcode from project crates and the SDK’s rebuilt platform libraries to its in-process linker. C++ uses full LTO on the application and compatible PSIDK libraries. Both linkers run single-threaded. Independent compiler jobs can still run in parallel. The service pass through Binaryen follows linking, then PsiDE adds the generated schemas. Debug keeps project sources, line information and conventional object files for stepping. SDK libraries and platform-specific assembly can still contain previously compiled code.

An upgraded toolchain has a different SDK digest. Keep the original kit when reproducing an older release. To move a working copy forward, select the matching SDK profile, update its lock deliberately and review a clean build and its tests before publishing.

To compare both Tickets implementations run the following command from a prepared SDK with Node.js 22.13 or newer, Playwright Core, Chromium and clpsi. Set `PLAYWRIGHT_CORE`, `CHROME` and `CLPSI_BIN` to select external installations.

```sh
node test/tickets-lto-benchmark.mjs "$PWD" /path/to/new-results
```

Use a separate output directory and set `PSIDE_TEST_ENGINE=webkit` to repeat the comparison with Playwright WebKit. Set `WEBKIT` only when selecting an external WebKit installation matching your Playwright version. PsiDE uses a fresh compiler module for each Rust crate in WebKit. The compiler bytes, job arguments and output checks remain identical.

The destination must be new. The runner records clean build times, worker counts, module sizes, hashes and complete releases. It compares every file from the editor and clpsi, then packs the CLI folder with the editor’s fixed ZIP settings and checks that archive against the browser download. Use each kit’s own matching lock when measuring changes to the compiler. Compare the application sources separately from the SDK pin.

## Parallel builds and verification in clpsi

Run these commands inside the prepared `ide` directory. Omit `-j` to let clpsi choose a worker limit. Set `-j 1` for serial execution or pass `--jobs N` to select an explicit limit from 1 to 256.

```sh
./bin/clpsi pside build examples/tickets --sdk "$PWD" --out ../tickets
./bin/clpsi pside build examples/tickets --clean -j 4 --sdk "$PWD" --out ../tickets-clean
./bin/clpsi pside verify ../tickets-clean --sdk "$PWD" -j 8 --report json
```

Automatic selection caps the number of available CPUs at 12, reserves 2 GiB of available memory and budgets another 3 GiB per job. It uses one job when it cannot determine memory availability. An explicit override bypasses this estimate. Use a lower limit when memory is tight.

For Cargo projects, `limit` is the maximum number of simultaneous jobs. `peak` counts concurrently dispatched compiler and optimizer calls, excluding cache hits. `fallbacks` counts failed worker dispatches that were retried locally. These fields are also under `jobs` in the verification JSON. Each worker receives a private virtual filesystem. Only the parent writes cache entries or release files. An older SDK without the restricted worker protocol uses serial mode by default.

A job can start once its dependencies finish. Tickets generates schemas from the first API pass. Its servers can link while the API recompiles with these schemas. The plugin and CLI wait for that second pass. Even on a many-core host this graph has at most five simultaneous final targets. Single-threaded linkers and a stable output order preserve release bytes. Verification bypasses the compiler cache at every setting.

To reproduce the worker benchmark, export both browser releases with the LTO comparison above. Then run the benchmark on the same projects. These results include elapsed time, observed concurrency, release hashes and, on macOS and Linux, sampled peak RSS for the Node compiler process.

```sh
node test/tickets-jobs-benchmark.mjs "$PWD" ../tickets-results ../tickets-jobs
```

Use `--jobs 1,2,4,8,12,18,auto`, `--languages rust,cpp` or `--modes build,verify` to select subsets. The runner works serially by default. Point it at the same output directory to reuse matching completed cases after an interruption.

## Compiler cache

Builds and AI build/test tools reuse successful compiler outputs across sessions. The log shows hits and misses. Keys include the verified SDK, command, environment and relevant inputs. Rust tracks files actually read, including macro inputs, plus file sizes observed through metadata and the set of available project and generated paths. C++ keys include all mounted sources and headers. The optimizer uses the linked module bytes. The worker also keeps the last service build in memory for UI-only changes.

Browser storage uses IndexedDB for the current origin. The CLI uses the platform cache directory under `PsiDE/compiler-v1`. To relocate it, set `PSIDE_CACHE_DIR` to an absolute directory outside the project and SDK. Each store retains up to 256 MiB or 2,048 entries and evicts the least recently used entries first. Cached artifacts may contain source strings and paths. They stay local and separate from project snapshots. If storage is unavailable, builds can still run.

Choose **Editor settings → Clean build** to bypass both caches once. **Clear cache and rebuild** removes all projects’ compiler entries for this browser origin and repopulates the current build. The CLI equivalents are `clpsi pside build ... --clean` and `clpsi pside build ... --clear-cache`.

**Verify always rebuilds from source** without opening the persistent store or using a previous preview. A local checksum detects damaged cache entries. Anyone with write access to the developer’s profile could replace both bytes and checksum. Use Verify to check the release independently.

Run `node test/compiler-cache-browser.mjs` in a prepared SDK with Playwright and Chrome to test both Tickets variants across browser restarts, AI checks, edits and independent verification. Run `node test/compiler-cache-cli.mjs` for cross-process checks of both language templates, AI tools, corruption recovery and cache controls. Set `CLPSI_VERIFY_BIN` to use a matching native executable on another platform.

## Hosted deployment

In a signed-in PsiDE window inside Home, choose **Deploy** on a site project. Review the icon, banner, description, screenshots and terms. **Edit listing** returns to the source. Use **App Store** in the sidebar for artwork and profile fields.

1. Choose the publishing account. **Choose in Home** changes the active identity. **New primary account** opens Invite. Review the gift, fuel and network fee before creating a separate account for this device. Finish passkey setup, then open PsiDE from that account. You may have to add PsiDE again. Home currently requires a primary account to approve the Files allowance and App Store release. Leave any delegated role before publishing.
2. Choose **Change account and rebuild** if the target differs. PsiDE updates the project and rebuilds its snapshot. Check the destination, the included source and the site this will replace. Keep credentials and private files outside the project.
3. Choose **Deploy @account**. The first upload asks for a Files allowance. The suggested amount covers approximately three builds. The app account also needs fuel. A file may be up to 1 MiB. If the allowance runs out, change it in **Files → Apps → PsiDE**.
4. The App Store presents the exact folder ID and listing. Choose **Publish and list** to activate the site and create or update the card together. Declining leaves the current site in place. Staged content remains in Files.
5. Edit and choose **Deploy** again. PsiDE rebuilds changed files and remembers the target for the next review. **Release ZIP** remains a separate export.

This network’s App Store can publish a site, its client and CLI modules and its source. Installing on-chain service code requires a separate service deployment. Tickets needs its three service accounts, so use its Home preview for local testing. The standalone HTML has no network signing authority. A configured loopback signer is restricted to the account it was started with.

## For maintainers

The standalone Node 22+ harness below is for repeatable tests, verifying browser builds and packaging. The browser and terminal wizard start without it.

```sh
node pside.mjs verify ../hall --record ../hall.pside.json
node pside.mjs build ../hall --release --out ../hall-build
node pside.mjs build examples/tickets --out ../tickets-build
node pside.mjs verify ../tickets-build --report json
node pside.mjs schema embed INPUT.wasm SCHEMA_DIR FINAL.wasm
node pside.mjs schema extract FINAL.wasm NEW_DIRECTORY
node pside.mjs schema verify FINAL.wasm SCHEMA_DIR
node --test test/*.test.mjs
```

Use a new output directory outside the source. Rebuilding from a snapshot requires no Git checkout. With --release, a clean locked checkout can also produce a detached Git record beside the release. Checking a detached Git record with --record requires a matching committed SHA-1 tree of regular non-executable files including pside.lock. The schema finalizer operates after optimization, embeds already-generated schema records in a psibase.schemas section and extracts them without executing guest code. The Tickets profile uses Rust macro reflection and a final packaging pass for embedding. The freestanding starter profiles still use explicit schema inputs.

For a source checkout, see [preparing the IDE](SOURCE.md) to restore the pinned SDK. The prepared source ZIP and local kit include all compiler packs and the native macOS arm64 clpsi executable. To stage them again, use prepare-rust.mjs with PSISERVE_ROOT and prepare-cpp.mjs with PSISERVE_LLVM_ROOT pointing to the corresponding prepared Psiserve builds. lock-sdk.mjs computes the four SDK input digests for a new release. Updating them requires regenerating templates, rebuilding the terminal modules and reviewing changes to the lock. The toolchains are development builds and may contain local build paths. Keep the development SDK and its output private. Absolute build paths in the platform libraries survive linking into the generated Tickets binaries.

For a newly prepared dependency pack, see [the packaging tools](cargo-tools/README.md) and [Cargo SDK preparation](prepare-cargo-sdk.md). From a fresh copy of the SDK, run the following before rebuilding the standalone HTML and hosted site.

```sh
node install-cargo.mjs /path/to/new/pack
node lock-sdk.mjs
cp sdk/cargo.lock examples/tickets/pside.lock
cp sdk/cargo.lock templates/funding/pside.lock
cp sdk/rust.lock templates/rust/pside.lock
node profile-cargo.mjs
node examples.mjs
```

The harness also supports `node pside.mjs web` for a loopback server and `node pside.mjs --help` for local operations. Deployment is a dry run unless explicitly enabled. Use a dedicated release directory with no keys or private information. The optional loopback signing bridge is disabled by default.

The platform checkout contains the account modules, Files and App Store changes alongside the IDE source in `packages/user/PsiDE/ide`. SDK maintenance scripts expect a matching prepared Psibase checkout, the pinned Yarn cache and a prepared Psiserve build. pack-browser.mjs emits the offline document from these prepared assets. assemble.mjs with a new folder name and --with-tools creates the hosted app folder.

## Measure data efficiency

Run a project in the local Home preview. Open **Data efficiency** to inspect the session and download JSON. The Test chain panel also reports the service operations in a scripted replay. Its bundled Tickets scenario uses a fixed reference build. Use the project preview to measure changes to your own compiled code.

Compare the same user actions on the same starting state. Check the first load separately from a warm subscription. A refused transaction may still perform reads. Transaction bytes include action arguments. Proofs, schema responses, PQL bodies, UI and history events, plugin deliveries and live answers are shown separately. Adding these stages together double-counts data. Row writes count the value bytes sent to the database before compression. Equal offsets are a clue to large rewrites, and identical answers can accompany legitimate pending and confirmed updates. The optional gzip number compares compiled service modules only. Disk usage depends on the node's storage engine.

### Run from clpsi

Use a trusted, prepared IDE directory as the SDK. From that directory run the following commands with Node.js 22.13 or newer, Playwright Core and Chromium installed. For installations outside the project, set `PLAYWRIGHT_CORE` to the package directory and `CHROME` to the browser executable.

```sh
./bin/clpsi pside efficiency --sdk "$PWD" templates/funding --report json
./bin/clpsi pside efficiency --sdk "$PWD" examples/tickets
```

The runner compiles the project and drives the Home scenario in `tests/home.json` on a disposable chain. It fails if no service measurements are available. `clpsi pside test-ui` includes measurements with the test result. For a controlled comparison of both apps, use `node test/efficiency-benchmark.mjs GIVE_RELEASE TICKETS_RELEASE` with two compiled release directories. Build each Tickets revision with `--clean`, the same SDK and the same language. To use the original Funding schema append `--baseline` after both release directories. The benchmark requires the Tickets source lock to match this SDK and reports the implementation, module hashes and sizes. Compare the same modules with the same compressor. The bundled native replay fixture uses a separate compiler configuration.

## Source and tests for the application chain

PsiDE-test-chain.patch is the backend and clpsi delta on top of the earlier PsiDE starter commit cdc4e5a3bf. The node development archive supplies the combined platform patch starting from the Tickets commit f7e5272f37. Apply one matching patch series in a compatible checkout. Read packages/user/PsiDE/test-chain/README.md there for native replay, the supported host ABI and kit regeneration. The application test chain and command plugin are already compiled in this archive.

With Playwright Core, Chromium and WebKit available, run `node test/chain-browser.mjs PATH_TO_PsiDE.html` and `node test/vim-browser.mjs PATH_TO_PsiDE.html` to test the offline document. The chain check runs a changed assertion, a Vim correction and both browser engines. Also run test/home-browser.mjs for interactive scripts and settings, test/market-browser.mjs for event creation and trading, and test/wasm-verify-browser.mjs with CLPSI_VERIFY_BIN pointing to the new clpsi for cross-host build checks. Each takes the standalone HTML path as its first argument. The test files import Playwright Core from the project or the directory specified by PLAYWRIGHT_CORE. Use `node --test test/*.test.mjs` with Node 22 for the application harness tests.

## Rebuild and check the complete Tickets release

From this directory use Node 22.13+ and the included Apple silicon executable, or a matching build of clpsi. Use an empty parent folder for test output. The following checks also use Playwright Core with Chromium and WebKit.

```sh
mkdir ../cargo-qa
./bin/clpsi pside build examples/tickets --out ../cargo-qa/release --sdk "$PWD"
./bin/clpsi pside verify ../cargo-qa/release --sdk "$PWD" --report json > ../cargo-qa/clpsi.json
node test/macro-browser.mjs
CHAIN_SHOTS=../cargo-qa node test/cargo-browser.mjs chromium ../PsiDE.html
CHAIN_SHOTS=../cargo-qa node test/cargo-browser.mjs webkit ../PsiDE.html
PROVE_EDIT=1 CHAIN_SHOTS=../cargo-qa node test/cargo-browser.mjs chromium ../PsiDE.html
node test/cargo-compare.mjs ../cargo-qa
node test/cargo-tamper.mjs ../cargo-qa
```

The comparison checks the entire folder, all three verification reports, all five embedded schema sections and ten regenerated schema files against a native reference. The files in `test/native-ticket-reference` are regression fixtures, excluded from the browser build and compiler filesystem.


### Compare the ledgers from clpsi

Copy `examples/tickets` to a second working directory and set its `implementation` to `cpp` in `pside.json`. One way to do this is to switch the service in PsiDE and unzip **Source**. From the SDK folder, build and verify both working directories in separate locations.

```sh
./bin/clpsi pside build examples/tickets --sdk "$PWD" --out ../rust-release
./bin/clpsi pside build ../tickets-cpp --sdk "$PWD" --out ../cpp-release
./bin/clpsi pside verify ../rust-release --sdk "$PWD"
./bin/clpsi pside verify ../cpp-release --sdk "$PWD"
node test/tickets-parity.mjs ../rust-release ../cpp-release
```

The parity test installs the rebuilt service modules into separate test runtimes. It checks the ten schemas, reference transactions, exact event payloads, access checks and edge cases. Use `TICKETS_IMPL=cpp` with `test/cargo-browser.mjs` or `test/market-browser.mjs` to select the other service in browser tests.

### Refresh the offline API data

With a trusted Psibase checkout and its package mirror, run `node prepare-accounts.mjs` and `node prepare-client-api.mjs ../psibase`. Set `PSIBASE_PACKAGE_DIR` to the installed package mirror. The maintainer tools use the local package index and pinned client identities. Review changes to `prepare-client-api.lock.json` before running any changed plugins. The editor reads static data from `sdk/accounts.json` and `sdk/client-api.json`. Check the result with `node --test test/account-api.test.mjs test/client-api.test.mjs` and `node test/account-browser.mjs`.

## TypeScript and IntelliSense

Open a TypeScript file. **Ctrl+Space** offers completions. Point at a symbol or use **Ctrl+I** for its type and documentation. **F12** follows a definition, **Shift+F12** finds references and **F2** previews a rename. Review the edits before applying them. The shortcuts work with standard editing and Vim. The language service runs in a worker on this device.

Build and Verify enforce `"typescript": "strict"` in this project's `pside.json`. The editor, compiler worker, Git and AI adapters, and release explorer have TypeScript sources. Shared runtime libraries use ES modules. Templates and examples are projects in their own right. Open them separately to check them against their own schemas. Editor builds use the pinned compiler without running scripts from the checkout.

### Typed inter-app calls

Keep the exact client contract under `deps/<account>/client-api.json`. Use `import type` for the generated client methods. The SDK checks a project's own pinned client contract against the compiled plugin. For example, PsiDE checks that Git's signing payload and response still match the adapter it calls.

```ts
import type { Methods } from "@psibase/github";
type Authorization = Methods["authorize"]["args"];
const request: Authorization = { repo: "gofractally/pside", write: false };
```

For service calls, pin the service through **Dependencies**. Use the generated `Service` interface inside an authorized adapter. The Tokens service requires a token ID, structured addresses, an integer quantity in base units, a memo, data, flags and terms. Let the caller provide the authorized arguments and policy for the transfer.

```ts
import type { Service } from "@psibase/tokens";
type Transfer = Parameters<Service["transfer"]>[0];

export function transfer(tokens: Pick<Service, "transfer">, args: Transfer) {
  return tokens.transfer(args);
}
```

The type import generates no runtime code or permissions. A client plugin still requests the operation through the normal authorization flow. Validate untrusted input at runtime and test rejected permissions as well as success.

### Agent tools

Use `typecheck` for project diagnostics and `intellisense` for symbol queries. Positions accept one-based line and column or a zero-based UTF-16 offset. Rename returns proposed edits for review. On the command line, point `SDK` at a prepared installation and run these commands from this project.

```sh
"$SDK/bin/clpsi" pside agent --sdk "$SDK" --project . --tool typecheck
"$SDK/bin/clpsi" pside agent --sdk "$SDK" --project . --tool intellisense \
  --query '{"kind":"diagnostics","path":"ui/desk.mts"}'
```

## Run project tests from a terminal

From the checkout, use a matching local SDK with the browser test driver. The native host selects the SDK and runs its existing Node adapter. Both entry points run the same test session as the editor’s Tests tab.

```sh
clpsi pside test .
clpsi pside test . --list
clpsi pside test . --browser webkit --json
clpsi pside test . --all
clpsi pside test . --ui
clpsi pside audit .
pside test .
```

Use `--suite NAME` or `--suite NAME --case NAME` with exact names from `--list`. Use `--all` for nested project suites. Run `--ui` separately for a project with a Home or UI script. The default engine is Chromium. Use `--json` or `--report json` for automation. A test command returns 0 for success, 1 for failed checks and 2 for configuration or runner errors.

Use an SDK with Playwright Core and an installed matching browser, or set `PLAYWRIGHT_CORE` to the absolute directory of a trusted installation and `CHROME` or `WEBKIT` to a trusted executable. The test command downloads nothing. For another trusted SDK, add `--sdk /absolute/path/to/ide` to the native command. Never select an unreviewed project directory as the SDK. A bare app name in the native test command may resolve to a legacy plugin scenario. Use an explicit directory for local projects.

Each run starts a disposable browser. Project checks use the editor’s test sandbox and its local Wasm ledger. The UI scenario drives a separate editor context. Browser requests are restricted to local SDK reads, with privileged routes blocked. This is a development tool, not a system-wide network isolation boundary. Tests need no sign-in, wallet, chain, model provider or deployment authority. Agent tools do not automatically acquire control of this browser.
