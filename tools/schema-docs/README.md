# schema-docs: the existing interface of every service, from its declared schemas

    tools/schema-docs/schema-docs <build-dir> --out <dir> --extract-queries

writes `<dir>/<account>.md` for every service of the build and `<dir>/INDEX.md`. It reads BUILT ARTEFACTS
(the `.psi` packages of `<build-dir>/share/psibase/packages`, and what the build wrote beside them)
for every TYPE, and the source tree only for what no schema carries (below), labelled with `path:line`.
It describes nothing by hand; every section that could not be generated is listed at the end of
`INDEX.md` with the reason. Tracking: gofractally/psibase#2546. The generated documents are not committed.

Run it with Node 22 first on `PATH` (`python3 -I`, standard library only, for the tool itself).

## What each section is made from

| Section | From |
|---|---|
| 1. Header | the package's `meta.json` (name, version, scope, description, depends; dependents are the packages whose `depends` name it), the service file's `flags` and `server`. Language: "Rust" when the build wrote `<target>/wasm32-wasip1/release/<crate>.schema.json` for the account; otherwise not declared (a package does not say what a service is written in). |
| 2. Actions | `schema.actions` of `service/<account>.json`: arguments, result. No schema carries doc comments. |
| 3. Queries | the published query schema. Preferred: `service/<account>.query.graphql` in the package (a sub-account `a+1` as `service/a/1.query.graphql`), which the build writes for a service that declares its query root. Otherwise `<queries>/<account>.graphql`, which `--extract-queries` writes (below). The document says which source it used. HTTP routes are in no schema: the document says which accounts declare `serveSys` and no more. |
| 4. Events | `schema.history`, `schema.merkle`; UI events from `service/<account>.ui-events.json` in the package when the build wrote one (preferred), else the schema's `ui` member, else "undeclared"; whether a service emits hand-packed ones is in no artefact. |
| 5. Tables | `schema.database`. Marked "implementation detail, not a contract". |
| 6. Client plugin | the plugin's own `schema` export (`plugin-schema.mjs`: Node instantiates the packaged wasm with inert imports and decodes the packed schema with the tree's JavaScript PSIO library); for a legacy plugin, the component's WIT (`wasm-tools component wit`), its exports and the packages they name. |
| 7. Audit | the row of `tools/client-state-audit` for the plugin at the account, and the typed-API findings of the declared schema (text members, by what their NAME says; an amount beside a bare token id; untyped bytes), each naming the action and the member. |
| Types | every named type the sections refer to, written out, resolved in the schema that names it. |

"Packed size" is whether the value is of fixed size and its largest size as the declared type tells it:
an upper estimate (the audit tool's), not a layout.

## Where the schema is silent: the source tree

The declared schema is the basis for TYPES. For what no schema carries, a document says what the source
tree says (`--source TREE`, default the tree this tool is in; `--source ""` for none), quoted or shown as
it stands and labelled with `path:line`. Nothing is interpreted or invented; where the source is not
found or the build files do not say, the document says exactly that.

| What | How it is read |
|---|---|
| Implementations and which is shipped (section 1) | Rust: a `#[psibase::service(name = "...")]`; C++: the header whose `service` constant is the account, with a `PSIBASE_DISPATCH` in a `.cpp` of its folder. A `dispatch = false` module, or a header with no dispatch, is listed as "interface only". A Rust module that names an `interface = "..."` is the implementation of the module it names, and its entry says where that module is. A line that is a comment (`//`, `///`, `//!`) is not read for a declaration. Shipped: `cargo_psibase_package(PATH ...)` covers the Rust crate, or `psibase_package(... SERVICE <account> WASM <file>)` packs a file that is not a cargo output (C++). |
| An action's comment (section 2) | the `///` lines above the `#[action] fn` (Rust) or above the method's declaration in the header (C++), of the shipped implementation, matched by the action's name. Where the shipped Rust implementation names an `interface`, the comments are those of the module it names, which is where the actions are declared. |
| HTTP routes and a query root served from source (section 3) | by pattern in the implementation's files: a path written as text on a line with `target`, `path` or a match arm, the methods named within four lines, the comment above it; and the lines that call `serveGraphQL` / `serve_graphql` / `serve_pql`. A route dispatched another way is not found, and the section says so. |
| UI events (section 4) | `source-sites.json` beside this file: for each service that emits, the emit site, the events, their numbers, their audience and their packer, each a `path`, `line` and the `symbol` that line holds. The document shows the source block at each. A service with no emit call in its source "emits no UI events". |
| Source against schema (section 7) | the action names each implementation declares, against the schema's. A module that names an `interface` is not a second declaration: the module it names is the one compared. |

`source-sites.json` is kept true by the tests: an entry whose line no longer holds its symbol fails, and
so does a service that has an emit call in its source and no entry.

## The query schemas (`--extract-queries`)

A query service publishes its schema when asked (`GET /pql-schema`), not in a file. `--extract-queries`
builds and runs `query-schemas/`, a tester program (no node): it boots a chain with the build's packages
(by default `DevDefault` and every other network package by its own name, so that a service no set brings
is on the chain too; `--boot PACKAGE` names them instead), asks every network service's host
(`GET /pql-schema`, then `GET /graphql` for a service of the older kind), and prints the answers; the
tool writes `<build-dir>/schema-docs/queries/<account>.graphql` (the schema as SDL, by `query-schema.mjs`)
and `status.json` (what each account was answered). A later run without the flag reads that folder.
An account in no booted package, a host that answers 404 and a node-local service are "not yet extracted",
with that reason.

## Other programs it uses

- `node` (22) and the compiled JavaScript PSIO library in `<build-dir>/schema-docs/psio-js`: the tool
  compiles it there the first time (`compile-psio-js.sh`, with the TypeScript compiler of the admin page's
  workspace); `--psio-js DIR` names another copy.
- `brotli`: a package's site files are compressed. `wasm-tools`: a legacy plugin's WIT.

A program that is missing costs the sections that need it, which then say so; it never fails the run.

## Tests

`python3 -I tools/schema-docs/test/test_schema_docs.py`: on a made-up package, that every action is in the
document with its arguments and result, that a type reference resolves in its own schema, and that what
cannot be read is said and listed.
