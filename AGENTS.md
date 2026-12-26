# psibase

psibase is a protocol and node (`psinode`) for self-hosted web applications. This file maps the repository for coding agents. Follow a pointer only when its condition applies.

## Layout

| Path | Contents |
|---|---|
| `libraries/`, `programs/`, `native/` | C++ node (`programs/psinode`), libraries and programs |
| `rust/` | Rust SDK, tools (`cargo-psibase`), `clpsi` terminal client, client-plugin runtime, broker and vault |
| `rust/node/` | Rust node, a Cargo workspace of its own with its own `Cargo.lock` |
| `packages/` | Apps: services, query services, client plugins, pages and terminal views |
| `apps/` | Chain apps outside `packages/` |
| `doc/src/` | Specifications (`specifications/`) and development guides (`development/`) |
| `doc/consensus/` | Consensus documents, and `paths.txt`, which lists the consensus paths |
| `tools/` | Checks and helpers |
| `tests/` | Test runner, `run-suite.sh` |

## Build and test

- Development environment: [README.md](README.md) (dependencies, build, build flags), or `nix develop` on Linux ([nix/README.md](nix/README.md)).
- Full build, from the repository root:

  ```sh
  git submodule update --init --recursive
  mkdir build && cd build
  cmake -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=psidk ..
  make -j $(nproc)
  ```

- Tests of a build: `tests/run-suite.sh <build-dir>`, for example `../tests/run-suite.sh . -j $(nproc)` from `build/`. Run one test with ctest arguments, such as `ctest -R '^client-state-audit$'` in the build directory.
- Rust workspace unit tests: `cd rust && cargo test -p clpsi -p psibase_client_plugin -p psibase_broker -p psibase_vault`. The Rust node is tested from `rust/node/`.
- App package tests: `cargo psibase test` in the package.
- Rust formatting: `tools/check-rustfmt.sh` checks; `tools/check-rustfmt.sh --write` formats, before a commit.
- Consensus twins: `tools/check-consensus-twins.py <base>..<tip>`.
- JavaScript and TypeScript use yarn. Root `package.json` has `yarn build:all` (every workspace) and `yarn build:pkg <name>` (one app's UI). A page's `yarn build` alone does not generate its prepared queries; the CMake build does, and outside it `ninja <Page>_js` in the build directory. See [Prepared queries](doc/src/development/front-ends/README.md#prepared-queries).

## Hard rules

- **Consensus twins.** Consensus code exists in C++ and in Rust, and a change to one side lands with the change to the other in the same piece of work. [doc/consensus/paths.txt](doc/consensus/paths.txt) says which paths are consensus. A commit that must touch one side only says so on a line of its own: `Consensus-twin: none, <why>`.
- **Client plugin status.** If you change what is built or tested in client plugins, their hosts or the broker, update [What is built](doc/src/specifications/app-architecture/client-plugins/status.md) in the same pull request.
- **Name by intent.** Name functions for what they do, not how, and don't extract helpers just to cut lines.

## Code comments

Comments may only be added to developer-facing code — that is, WIT files in the legacy system or their equivalents in the current system.

Never add a comment to code that a third-party developer would not see. The only exceptions are safety notes and notes that keep mirrored code in sync.

Comments state current behavior concisely — no implementation coupling, no what-it-isn't comments, no prompt residue, and no details that will rot.

## If you're changing this, read that

| When | Read |
|---|---|
| You build, change or review a psibase app: a service, query service, client plugin, page or terminal view | The [`psibase-app`](.agents/skills/psibase-app/SKILL.md) skill |
| You work on client state, live queries, UI or history events, a query service's schema, data sources for pages or terminal views, the plugin runtime, either host or the broker | The [`psibase-client-state`](.agents/skills/psibase-client-state/SKILL.md) skill |
| You work under `packages/` | [packages/AGENTS.md](packages/AGENTS.md), for the front-end infrastructure rules |
| You change consensus code, in C++ or Rust | [doc/consensus/paths.txt](doc/consensus/paths.txt), and the consensus twins rule above |
| You change client plugins or their hosts | [Client plugins and their hosts](doc/src/specifications/app-architecture/client-plugins.md), and [What is built](doc/src/specifications/app-architecture/client-plugins/status.md) for what is built and tested |
| You build a page that shows live data | [Prepared queries](doc/src/development/front-ends/README.md#prepared-queries) |
| You edit `AGENTS.md`, a skill or other agent guidance, or handle feedback on agent output that might lead to a guidance change | The [`psibase-guidance`](.agents/skills/psibase-guidance/SKILL.md) skill |
