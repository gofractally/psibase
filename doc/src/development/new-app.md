# Creating an app

`psibase new` creates a standalone app in its own directory, outside the psibase repository:

```sh
psibase new my-app
cd my-app
cargo psibase install
```

Then open `http://my-app.psibase.localhost:8080/`, log in, and press **Increment**.

## What you get

| Path         | Contents                                                                                     |
| ------------ | -------------------------------------------------------------------------------------------- |
| `Cargo.toml` | The package crate and Cargo workspace. `cargo psibase package` builds `MyApp.psi` from here. |
| `service/`   | The `my-app` service: a per-account counter with an `increment` action and `/graphql`.       |
| `plugin/`    | The `my-app:plugin` plugin. The UI calls it to query the service and to submit actions.      |
| `ui/`        | A static page uploaded to the app's subdomain. It imports `/common/common-lib.js` from the node, so it has no build step. |

## Requirements

- Rust with the `wasm32-wasip1` target
- `cargo-psibase` and `cargo-component` (0.15)
- A running chain (see [psinode](../run-infrastructure/cli/psinode.md) and `psibase boot`)

## Plugin interfaces

Plugins import other apps' WIT interfaces. The psibase SDK ships these in `share/psibase/wit/`, and `psibase new` copies the ones the template uses into `plugin/wit/deps/`. To use another, copy it from the SDK into `plugin/wit/deps/` and list it under `[package.metadata.component.target.dependencies]` in `plugin/Cargo.toml`.

## Where the psibase crates come from

The `psibase` and `psibase_service` crates must come from the same source as the `cargo-psibase` that builds the app. Mixing them fails when linking the service, with `undefined symbol` errors such as `kvGet`. `psibase new` writes one of these into `[workspace.dependencies]` in the root `Cargo.toml`:

| Source | When `psibase new` uses it |
| ------ | -------------------------- |
| `git = "…", rev = "<commit>"` | `psibase` was built from a source tree whose `rust/` has no uncommitted changes and whose `HEAD` is on a remote branch. The URL is that remote's, rewritten to HTTPS. Also `--git-rev <rev>` (with optional `--git-url <url>`). |
| `path = "<tree>/rust/…"` | The source tree exists but can't be used from git (local changes, or `HEAD` not pushed). Also `--psibase-src <dir>`. |
| crates.io version | No source tree, or `--crates-io`. Builds without a source tree, such as Nix builds, can set `PSIBASE_GIT_REV` (and optionally `PSIBASE_GIT_URL`) when compiling `psibase` to get git dependencies instead. |

To move an app to a newer psibase, change the `rev`.
