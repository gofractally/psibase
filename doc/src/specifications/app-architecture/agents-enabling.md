# Repo Agent Enabling

This document proposes repo-wide adoption of `AGENTS.md` in `gofractally/psibase`
to give AI coding agents a single, version-controlled operational guide for
building, testing, navigating, and contributing to the repository.

## 1. What `AGENTS.md` is and why adopt it repo-wide

`AGENTS.md` is an open, tool-agnostic Markdown convention automatically read by
AI coding agents (Cursor, Claude Code, Codex, and similar tools) when they open
a repository or work inside a subdirectory.

Adopting it repo-wide provides:

- **One source of truth across tools:** Every agent reads the same build, test,
  style, and workflow instructions without maintaining separate per-tool config
  files that drift out of sync.
- **Faster onboarding and fewer mistakes:** Agents immediately know the
  repository's real toolchain (Nix flake, CMake, Rust workspace, `yarn`),
  architectural boundaries (core Wasm client plugins rather than Component
  Model/WIT), and conventions before touching code.
- **Scoped context without bloat:** Nested `AGENTS.md` files let subprojects
  add targeted guidance only when an agent is working in that subtree.

## 2. Proposed locations

Use a **root `AGENTS.md`** for repository-wide rules, paired with optional
**per-directory `AGENTS.md` overrides** for major subprojects:

| Location | Scope |
|---|---|
| `/AGENTS.md` | Repo-wide build commands, test workflows, Git/PR conventions, dependency policy, style rules, and pointers to core design specs. |
| `rust/clpsi/AGENTS.md` | Native terminal client (`clpsi`), broker/vault processes, live PTY tests, and Vim-inspired terminal navigation conventions. |
| `packages/user/Cli/AGENTS.md` | Browser terminal (`cli.<network>`), `cli-host.wasm`, the `cli` origin allowance, and xterm.js end-to-end tests. |
| `rust/psibase_client_plugin/AGENTS.md` | Core Wasm client-plugin macros (`interface!`, `export!`), `psio` schema exports, and the shared Ratatui `term` module. |
| `packages/user/AGENTS.md` | Conventions shared across user apps shipping `/client/client-plugin.wasm`, `/cli/cli.wasm`, and web UIs. |
| `external/psio/` (or a `psio` note in root) | Schema IR, `#[::psio::interface]`, and `pssz` packing rules where plugin macros interact with `psio`. |

Agents inherit root rules and layer any closer subdirectory `AGENTS.md` on top.

## 3. Repository-specific content for `AGENTS.md`

### Build commands (NixOS-first)

- Enter the reproducible development environment with the repository's Nix flake
  (`flake.nix`, e.g., `nix develop`) so compiler toolchains, Wasm targets, and
  native dependencies match CI.
- Top-level builds use CMake (`CMakeLists.txt`), which orchestrates C++
  services, Rust crates, Wasm client plugins, and terminal views.
- Rust crates live under `rust/` and build/test with standard `cargo` commands
  (`wasm32-unknown-unknown` for client plugins and terminal views).
- JavaScript and TypeScript packages use **`yarn`** exclusively (never `npm`).

### Testing approach

- **Rust workspace unit tests:** `cd rust && cargo test -p clpsi -p psibase_client_plugin -p psibase_broker -p psibase_vault`.
- **Native terminal integration tests:** Live PTY and multi-network test suites
  under `rust/clpsi/tests/`.
- **Browser terminal verification:** Playwright/end-to-end suites under
  `packages/user/Cli/ui/e2e/` and cross-host parity checks (`both-hosts.sh`).
- **Rule of thumb:** Run the narrowest relevant test suite after edits and
  report exact commands run and results.

### Branch, commit, and PR conventions

- Prefer one or a few logical, cohesive commits per branch rather than many
  small incremental commits.
- Never force-push or amend commits that have already been pushed without
  explicit owner approval.
- Do not edit or overwrite author-written PR descriptions unless explicitly
  asked.
- Write code comments and documentation to describe only the **current state**;
  do not embed branch history or stacked-PR narratives in comments or specs.

### Contributor access and identity pattern

- Write operations (pushing branches, opening PRs) against `gofractally/psibase`
  use the dedicated scoped work GitHub account (`cool-ant`) with a fine-grained
  token (`PSIBASE_GITHUB_TOKEN`) rather than personal or overly broad accounts.
- Never print, echo, log, or commit credentials or tokens; always pass secrets
  through environment variables or credential helpers.

### Coding and dependency style notes

- **Dependencies:** Pin and lock third-party dependencies in CI and builder
  images; avoid unpinned or automatic dependency bumps.
- **Client plugins:** Plain core WebAssembly modules with `psio` schemas (no
  WebAssembly Component Model or WIT).
- **Terminal UX:** Terminal navigation is explicitly designated Vim-inspired
  (prefer Vim modes, keybindings, and buffer-style switching wherever they fit).

### Pointers to existing design docs

Root `AGENTS.md` should link directly to canonical specifications rather than
copying them:

- [Client plugins specification](client-plugins.md)
- [Client plugins finding cleanup](client-plugins-finding-cleanup.md)
- [The terminal app: findings](terminal-findings.md)
- [App commands auto-generation proposal](commands-auto-generation-proposal.md)

## 4. Interaction with the existing documentation structure

`AGENTS.md` is a **thin, high-signal operational index**, not a replacement for
`doc/src/specifications/` or crate-level `README.md` / `DEMO.md` files:

- **Specs own the "why" and "what":** Architecture, wire formats, security
  invariants, and proposals stay in `doc/src/specifications/`.
- **`AGENTS.md` owns the "how to work here":** Commands, guardrails, repo
  layout pointers, and links to the authoritative specs.
- **No duplication:** If a rule or protocol is already specified in a doc,
  `AGENTS.md` summarizes the invariant in one line and links to the spec so
  edits only happen in one place.

## 5. Open questions

1. **`AGENTS.md` alone vs. tool-specific shims.** Should the repo ship only
   `AGENTS.md`, or also add thin tool-specific shims (for example, a `CLAUDE.md`
   pointer or `.cursor/rules/` glob-scoped rules) for tools that do not yet
   autoload nested `AGENTS.md` files?
2. **Preventing staleness.** What lightweight mechanism should keep `AGENTS.md`
   accurate as commands and directories evolve—a PR checklist item, a CI check
   verifying linked paths and documented commands, or periodic audits?
3. **Root file size budget.** How concise should the root `AGENTS.md` stay
   (for example, under 150 lines) so it fits comfortably in every agent's
   context window without drowning out task-specific instructions?
4. **Contributor-specific vs. repo-wide rules.** Should personal/bot workflow
   details (such as the `cool-ant` account and token variable name) live in the
   committed `AGENTS.md` as an example, or be kept in an untracked local
   override (`AGENTS.local.md`) so other contributors are not tied to one
   account setup?
5. **Initial rollout scope.** Should the first PR land only the root
   `/AGENTS.md` and iterate, or ship the root file together with the `clpsi`
   and `Cli` subdirectory overrides?
