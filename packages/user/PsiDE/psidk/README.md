# PsiDE host tool

Build this branch's launcher from the platform root with
`cargo build --release --locked --manifest-path packages/user/PsiDE/psidk/Cargo.toml`.
Use the resulting `packages/user/PsiDE/psidk/target/release/psidk` on your PATH.
It runs the prepared PsiDE helper in a trusted SDK selected with
`--sdk /absolute/path` or `PSIDK_SDK`. Use Node 22.13 or newer for this
JavaScript SDK. Browser tests also require Playwright Core and a browser.
This launcher is separate from the standalone native compiler distribution.

Invoke this program yourself for local workflows. Neither the terminal
client nor a downloaded plugin starts it. Use `clpsi pside help` for the
installed app's commands. That plugin handles templates, selected project
inspection, bundled scenario tests and reviewed release staging. It cannot
run a compiler or do a clean rebuild until the proposed
[generic job capabilities](https://github.com/gofractally/psibase/issues/3504)
are available. An inspection or a matching pin is never a successful rebuild.

## PsiDE projects

Run the project checks from the directory containing `pside.json`, or pass
the project directory after the command.

```sh
psidk --help
psidk audit .
psidk audit --standards
psidk test .
psidk test ./my-app --list
psidk test ./my-app --browser webkit --json
```

## Reproducible Debug and Release builds

A profile-aware PsiDE SDK reads the optional `build-profiles.json` file beside `pside.json`. Commit it to share defaults with the editor and other builders. For example, this project favors source-level debugging during development and a small Release module.

```json
{
  "default": "debug",
  "debug": { "optLevel": "0" },
  "release": { "optLevel": "s" }
}
```

The available levels are `0`, `1`, `2`, `3`, `s` and `z`. Level 0 is the clearest choice for stepping through source. Optimizers can inline code or merge instructions from several lines. The selected level applies to project code. The SDK's precompiled dependencies retain their own build settings.

```sh
export PSIDK_SDK=/absolute/path/to/PsiDE
psidk build ./my-app --out ./debug --profile debug
psidk build ./my-app --out ./release --profile release
psidk debug ./my-app --module site/tables.wasm --method tables --args '[13,6]' --breakpoint services/demo.cpp:6
psidk verify ./debug
psidk verify ./release --profile release
psidk locate ./debug --module site/tables.wasm --offset 0x123
```

Debug traces one standalone Wasm export and shows the source location of a breakpoint or trap. Supply a project-relative breakpoint path and line. Omit `--args` for a method with no arguments. Pass i64 arguments as strings such as `"42n"`. The local command uses a private source snapshot, its SDK and the compiler cache. The combined compile and trace has a two-minute limit. Use the editor's Debug panel for plugin and service scenarios.

For an existing trap, replace the module path and byte offset with those in the failing Wasm stack frame. The offset can be decimal or hexadecimal. The lookup reads a local build directory or ZIP in a read-only Node process.

Build uses the project default when `--profile` is omitted. Projects without configuration default to Release. The two profiles use separate compiler cache entries. Debug builds and configured releases include `build-profile.json` in their output. Verify reads the recorded selection and rebuilds cleanly. Its optional `--profile` requires a match, so a release check can reject a Debug bundle. For an SDK without profile support, omit the profile flag and use an unconfigured project.

## Parallel application builds and verification

From a prepared PsiDE SDK directory with Node 22.13 or later, choose a new
output directory outside the project. Both commands accept `-j N` or
`--jobs N` to cap concurrent compiler jobs. Omit the option for automatic
selection.

```sh
psidk build examples/tickets --sdk "$PWD" --out ../tickets-release
psidk verify ../tickets-release --sdk "$PWD" -j 4 --report json
```

Automatic selection uses up to 12 available CPUs. It reserves 2 GiB of
available memory and budgets 3 GiB per job, with a minimum of one. If memory
information is unavailable it uses one. An explicit limit from 1 through 256
overrides this estimate. The compiler starts only jobs whose dependencies
are ready, so a higher limit may have no effect. The verification report
includes `jobs.limit`, `jobs.peak` and `jobs.fallbacks` for SDKs with job
reporting.

Use `-j 1` to run serially or `--clean` on a build to bypass the compiler
cache. Verification always rebuilds cleanly. Older SDKs without support
for restricted compiler workers run serially and reject explicit limits
above one. The SDK and project locks determine release contents. The
worker count is a local execution setting.

## Measure data efficiency

Run a project in the local Home preview. Open **Data efficiency** to inspect the session and download JSON. The Test chain panel also reports the service operations in a scripted replay. Its bundled Tickets scenario uses a fixed reference build. Use the project preview to measure changes to your own compiled code.

Compare the same user actions on the same starting state. Check the first load separately from a warm subscription. A refused transaction may still perform reads. Transaction bytes include action arguments. Proofs, schema responses, PQL bodies, UI and history events, plugin deliveries and live answers are shown separately. Adding these stages together double-counts data. Row writes count the value bytes sent to the database before compression. Equal offsets are a clue to large rewrites, and identical answers can accompany legitimate pending and confirmed updates. The optional gzip number compares compiled service modules only. Disk usage depends on the node's storage engine.

### Run from psidk

Use a trusted, prepared IDE directory as the SDK. From that directory run the following commands with Node.js 22.13 or newer, Playwright Core and Chromium installed. For installations outside the project, set `PLAYWRIGHT_CORE` to the package directory and `CHROME` to the browser executable.

```sh
psidk efficiency --sdk "$PWD" templates/funding --report json
psidk efficiency --sdk "$PWD" examples/tickets
```

The runner compiles the project and drives the Home scenario in `tests/home.json` on a disposable chain. It fails if no service measurements are available. `psidk test-ui` includes measurements with the test result. For a controlled comparison of both apps, use `node test/efficiency-benchmark.mjs GIVE_RELEASE TICKETS_RELEASE` with two compiled release directories. Build each Tickets revision with `--clean`, the same SDK and the same language. To use the original Funding schema append `--baseline` after both release directories. The benchmark requires the Tickets source lock to match this SDK and reports the implementation, module hashes and sizes. Compare the same modules with the same compressor. The bundled native replay fixture uses a separate compiler configuration.
