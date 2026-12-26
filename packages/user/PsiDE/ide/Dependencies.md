# Typed dependencies in PsiDE and clpsi

Open **Application → Dependencies → + Add dependency**. Choose an account and use **View API** for docs or **View bindings** for the generated source. The source selector defaults to the SDK snapshot for offline work. When PsiDE is connected to Home, **Connected network** reads the installed schema from Packages.

| Goal | Action | What changes |
| --- | --- | --- |
| Explain a relationship in an App Store listing | **Add dependency** | `psibase.json` records the account and purpose. |
| Call a deployed service | **Add interface** | `dependencies.lock` records the methods and PSIO schema digest. The project keeps a copy in `deps/<account>/contract.json`. |
| Share code inside a project | Add a crate or headers under `libraries/<name>/` | The compiler links local source. Each target compiles its own copy. |
| Import another publisher’s code | **Add source library** | The editor copies source and pins its tree digest and the publisher name you enter. Verify the publisher independently. Review imported code because it runs with the app’s authority. |

Enter required method names separated by commas, or leave the field blank when adding to require every action. **Check compatibility** compares each pin to the selected target. Choose **Update interface** to adopt a new contract. Keep the existing pin if the new fields and methods are unnecessary. Runtime declarations, typed imports and permissions have independent lifecycles.

## A consumer built in either language

Tickets uses the same service contract for both builds. Open `services/tickets.cpp` to see native calls such as `to<Tokens>().getToken(token)`. The C++23 service compiles selected-method assertions against the generated declarations. It uses PSIDK dispatch, storage, transaction reads and inline calls directly. Its schema comes from the shared Rust declarations with a compile-time C++ conformance check. The verifier, query service, CLI view and client plugin remain Rust.

A service with a new interface can include `<generated/services/user/Tokens.hpp>` in the C++ service profile and call `to<pside::interfaces::tokens::Tokens>().getToken(id)`. For a Cargo project add the following to the consumer’s `service/Cargo.toml` dependency table.

```toml
[dependencies]
pside-tokens = { path = "../deps/tokens/rust" }
dates = { path = "../libraries/dates", features = ["calendar"] }
```

The generated Rust crate provides `pside_tokens::Wrapper::call().getToken(id)`. The wrappers encode the action and decode the return value. The deployed Tokens service owns the ledger and checks authorization. Generated paths are virtual during compilation. Do not create replacement files under those paths.

For the example local dependency, supply `libraries/dates/src/lib.rs` and `libraries/dates/Cargo.toml`.

```toml
[package]
name = "dates"
version = "0.1.0"
edition = "2021"

[features]
calendar = []
```

Local crates may depend on other relative path crates, declare simple features and use existing workspace libraries. SDK-owned dependencies and procedural macros remain pinned by the Cargo profile. Registry downloads, arbitrary build scripts and native macros are outside this resolver. The freestanding templates use `library.json` for sibling dependencies and feature names. A reusable source library directory can contain both Rust source and `include/dates.hpp`, its license and a README.

```json
{"name":"dates","dependencies":[],"features":["calendar"]}
```

## Commands

From the prepared PsiDE directory, set `CLPSI_PSIDE_SDK` to its absolute path. Use a fresh directory for each output. A project can also be a built folder containing its complete `source/` tree.

```sh
export CLPSI_PSIDE_SDK="$PWD"
bin/clpsi pside deps list examples/tickets
bin/clpsi pside deps check examples/tickets --report json
bin/clpsi pside deps bindings examples/tickets --account tokens --out ../tokens-api
bin/clpsi pside deps add examples/tickets --account profiles --out ../with-profiles
bin/clpsi pside deps update examples/tickets --account tokens --network https://network.example --out ../updated
bin/clpsi pside deps check examples/tickets --network https://network.example
bin/clpsi pside deps vendor examples/tickets --source ../dates --publisher calendar --out ../with-dates
bin/clpsi pside build examples/tickets --out ../release
bin/clpsi pside verify ../release
bin/clpsi pside deps export ../release --account tickets --out ../tickets-api
```

For restricted networks, provide a short-lived token from `psibase login` in `PSIBASE_TOKEN` and explicitly enable `--use-login` for that HTTPS network. Set `CLPSI_PSIDE_CA` to a trusted, absolute CA PEM path when appropriate. Omit the flag for anonymous reads. The CLI does not forward an ambient token to a network chosen by an agent.

For a coordinated upgrade use `--source DIR` in place of `--network`. Supply `interfaces/<account>/service.schema.json`, `service/<account>.json`, or `<account>.json` for each provider. For a wallet selection also supply the client plugin as `<account>.wasm` or its stored `.wasm.br` file. A node query uses `<account>.bin` for the query schema. A failed comparison returns a nonzero exit code.

## What the check proves

* The build consumes pinned source offline. It extracts each linked service schema and emits a Rust crate, reflected C++ header, TypeScript declarations, PSSZ vectors, checked docs when present and an interface manifest under `interfaces/<account>/`. `interfaces/imports.json` binds module digests to required contracts, binding digests, recognized call sites and library fingerprints. Verify rebuilds these outputs with the cache disabled.
* Requests must be readable by the new provider. Responses and selected events must remain readable by the existing consumer. The checker applies PSIO evolution rules in those directions. Optional `events` such as `merkle.proven` and `tables` such as `service.1` can be declared in each lock entry. Key types must remain equivalent. The checker reports exact matches, compatible changes, incompatibilities and unavailable contracts separately.
* A lock entry can carry node `queries` or plugin `liveQueries`. Node queries are prepared against the target query service. Tickets reads wallet data from the Tokens plugin. The checker prepares those selections against a reviewed schema, verifies the target plugin bytes against the catalog, and requires review on a changed plugin. It never executes a dependency’s plugin to learn its schema.
* Home and the CLI check typed imports before staging a site and again before requesting release. A changed target stops the release. There is still a window before the transaction executes. The App Store does not enforce schema revisions in the activation transaction. Installing service code remains a separate network operation.
* Declared requirements are authoritative. Direct wrapper calls provide additional diagnostics. Computed targets, aliases and custom packing can escape source recognition. Keep the required list complete and run integration tests for changes in fees, permissions, side effects and business behavior. Compatible wire types alone cannot establish those properties.

## Agent workflow

The editor and CLI share the project tools described in [AI assistant](AI-assistant.md). Start with `exec_command` and `read_file`, inspect `dependencies` and API docs, stage an `apply_patch` change, then run type checking, build, tests and Verify. The command parser implements a bounded set of familiar read operations on project snapshots. It never launches the host shell. Local Git and draft tools keep track of revisions. Publication and live account approval remain under user control.
