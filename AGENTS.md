# Working on Psibase

Psibase is a protocol and node (`psinode`) for self-hosted web applications.
Start with the [task guide](#if-youre-changing-this-read-that) and read any
`AGENTS.md` along the path to the files you change. Follow the links for your
task even if your tool does not load skills automatically.

## Layout

| Path                                 | Contents                                                                                            |
| ------------------------------------ | --------------------------------------------------------------------------------------------------- |
| `libraries/`, `programs/`, `native/` | C++ node (`programs/psinode`), libraries and programs                                               |
| `rust/`                              | Rust SDK, tools (`cargo-psibase`), `psicl` terminal client, client-plugin runtime, broker and vault |
| `rust/node/`                         | Rust node, a Cargo workspace of its own with its own `Cargo.lock`                                   |
| `packages/`                          | Apps: services, query services, client plugins, pages and terminal views                            |
| `doc/src/`                           | Specifications (`specifications/`) and development guides (`development/`)                          |
| `doc/consensus/`                     | Consensus documents, and `paths.txt`, which lists the consensus paths                               |
| `tools/`                             | Checks and helpers                                                                                  |
| `tests/`                             | Test runner, `run-suite.sh`                                                                         |

## Build and test

- [Environment setup](README.md#environment-setup), [build and test runner](README.md#build) and [Nix development shell](nix/README.md#1-enter-the-development-shell).
- Full build, from the repository root:

  ```sh
  git submodule update --init --recursive
  mkdir build && cd build
  cmake -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=psidk ..
  make -j $(nproc)
  ```

- Tests of a build: `tests/run-suite.sh <build-dir>`, for example `../tests/run-suite.sh . -j $(nproc)` from `build/`. Run one test with ctest arguments, such as `ctest -R '^client-state-audit$'` in the build directory.
- Rust workspace unit tests: `cd rust && cargo test -p psicl -p psibase_client_plugin -p psibase_broker -p psibase_vault`. The Rust node is tested from `rust/node/`.
- App package tests: `cargo psibase test` in the package.
- Rust formatting: `tools/check-rustfmt.sh` checks; `tools/check-rustfmt.sh --write` formats, before a commit.
- Consensus twins: `tools/check-consensus-twins.py <base>..<tip>`.
- Direct GraphQL use: `python3 -I tools/check-direct-graphql.py .`; the rule and the list it holds to are in [its README](tools/direct-graphql/README.md).
- JavaScript and TypeScript use yarn. Root `package.json` has `yarn build:all` (every workspace) and `yarn build:pkg <name>` (one app's UI). A page's `yarn build` alone does not generate its prepared queries; the CMake build does, and outside it `ninja <Page>_js` in the build directory. See [Prepared queries](doc/src/development/front-ends/README.md#prepared-queries).

## Hard rules

- **Verification.** Run the checks required by the affected workflow. Report commands and results, including anything skipped and why.
- **Credentials.** Never print, log or commit credentials.
- **Guidance.** Base new or changed rules on the project owner's agreement or a fact verified in the code, never on an agent's own practice.
- **Archives.** Do not use files under `archived/` as inputs, edit them or link to them from live documentation.
- **Consensus twins.** Consensus code exists in C++ and in Rust, and a change to one side lands with the change to the other in the same piece of work. [doc/consensus/paths.txt](doc/consensus/paths.txt) says which paths are consensus. A commit that must touch one side only says so on a line of its own: `Consensus-twin: none, <why>`.
- **Client plugin status.** If you change what is built or tested in client plugins, their hosts or the broker, update [What is built](doc/src/specifications/app-architecture/client-plugins/status.md) in the same pull request.
- **Name by intent.** Name functions for what they do, not how, and don't extract helpers just to cut lines.

## Code comments

Comments may only be added to developer-facing code — that is, WIT files in the legacy system or their equivalents in the current system.

Never add a comment to code that a third-party developer would not see. The only exceptions are safety notes and notes that keep mirrored code in sync.

Comments state current behavior concisely — no implementation coupling, no what-it-isn't comments, no prompt residue, and no details that will rot.

## Client architecture

- **Target:** Design new work against the [client plugin principles](doc/src/specifications/app-architecture/client-plugins.md#the-principles). [Open questions](doc/src/specifications/app-architecture/client-plugins/work.md) are not decisions.
- **Current:** Check [what is built](doc/src/specifications/app-architecture/client-plugins/status.md) and the affected implementation before relying on a capability. Follow the [client-state workflow](.agents/skills/psibase-client-state/SKILL.md) for gaps.
- **Legacy:** Consult [coexistence](doc/src/specifications/app-architecture/client-plugins/migration.md) only to maintain, migrate or trace an existing dependency. Use [app boundaries](.agents/skills/psibase-app/SKILL.md#boundaries) for migration decisions.

## If you're changing this, read that

| When                                                                                                                                                                            | Read                                                                                                                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| You build, change or review a psibase app: a service, query service, client plugin, page or terminal view                                                                       | The [`psibase-app`](.agents/skills/psibase-app/SKILL.md) skill                                                                                                                              |
| You work on client state, live queries, UI or history events, a query service's schema, data sources for pages or terminal views, the plugin runtime, either host or the broker | The [`psibase-client-state`](.agents/skills/psibase-client-state/SKILL.md) skill and [compliance audit](tools/client-state/README.md)                                                       |
| You work under `packages/`                                                                                                                                                      | [Package guidance](packages/AGENTS.md)                                                                                                                                                      |
| You deploy an app as a folder                                                                                                                                                   | [App registry](APPS.toml) and [app checks](tools/check-app)                                                                                                                                 |
| You change consensus code, in C++ or Rust                                                                                                                                       | [Consensus paths](doc/consensus/paths.txt), [twin check](tools/check-consensus-twins.py), [shared vectors](doc/consensus/vectors/README.md#the-rule) and the consensus twins rule above     |
| You change client plugins or their hosts                                                                                                                                        | [Client architecture](#client-architecture)                                                                                                                                                 |
| You change a host, the broker or the runtime                                                                                                                                    | [Host and broker](.agents/skills/psibase-client-state/references/host-and-broker.md), [runtime interface](rust/psibase_client_plugin/README.md) and [registered tests](rust/CMakeLists.txt) |
| You change the terminal                                                                                                                                                         | [Native client](rust/psicl/README.md), [native tests](rust/psicl/tests/) and [page and terminal walk](packages/user/Profiles/ui/e2e/terminal.mjs)                                           |
| You build a page that shows live data                                                                                                                                           | [Prepared queries](doc/src/development/front-ends/README.md#prepared-queries)                                                                                                               |
| You change a build definition or identify a target's toolchain                                                                                                                  | [WASM targets and packages](CMakeLists.txt), [page builds and query preparation](web-apps.cmake) and [external dependency pins](cmake/PsibaseDependencies.cmake)                            |
| You edit the documentation                                                                                                                                                      | [Book contents](doc/src/SUMMARY.md)                                                                                                                                                         |
| You edit `AGENTS.md`, a skill or other agent guidance, or handle feedback on agent output that might lead to a guidance change                                                  | The [`psibase-guidance`](.agents/skills/psibase-guidance/SKILL.md) skill                                                                                                                    |
