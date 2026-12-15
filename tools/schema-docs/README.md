# schema-docs: the existing interface of every service, from its declared schemas

    tools/schema-docs/schema-docs <build-dir> --out <dir> --extract-queries

writes `<dir>/<account>.md` for every service of the build and `<dir>/INDEX.md`. It reads BUILT ARTEFACTS
ONLY (the `.psi` packages of `<build-dir>/share/psibase/packages`, and what the build wrote beside them),
never source text, and describes nothing by hand: where an artefact does not say something the document
says "not declared", and every section that could not be generated is listed at the end of `INDEX.md`
with the reason. Tracking: gofractally/psibase#2546. The generated documents are not committed.

Run it with Node 22 first on `PATH` (`python3 -I`, standard library only, for the tool itself).

## What each section is made from

| Section | From |
|---|---|
| 1. Header | the package's `meta.json` (name, version, scope, description, depends; dependents are the packages whose `depends` name it), the service file's `flags` and `server`. Language: "Rust" when the build wrote `<target>/wasm32-wasip1/release/<crate>.schema.json` for the account; otherwise not declared (a package does not say what a service is written in). |
| 2. Actions | `schema.actions` of `service/<account>.json`: arguments, result. No schema carries doc comments. |
| 3. Queries | the published query schema: `service/<account>.query-schema.graphql` (or `.json`) in the package when a build writes one (none does yet); otherwise `<queries>/<account>.graphql`, which `--extract-queries` writes (below). HTTP routes are in no schema: the document says which accounts declare `serveSys` and no more. |
| 4. Events | `schema.history`, `schema.merkle`, `schema.ui`. No declared UI event is "undeclared"; whether the service emits hand-packed ones is in no artefact. |
| 5. Tables | `schema.database`. Marked "implementation detail, not a contract". |
| 6. Client plugin | the plugin's own `schema` export (`plugin-schema.mjs`: Node instantiates the packaged wasm with inert imports and decodes the packed schema with the tree's JavaScript PSIO library); for a legacy plugin, the component's WIT (`wasm-tools component wit`), its exports and the packages they name. |
| 7. Audit | the row of `tools/client-state-audit` for the plugin at the account, and the typed-API findings of the declared schema (text members, by what their NAME says; an amount beside a bare token id; untyped bytes), each naming the action and the member. |
| Types | every named type the sections refer to, written out, resolved in the schema that names it. |

"Packed size" is whether the value is of fixed size and its largest size as the declared type tells it:
an upper estimate (the audit tool's), not a layout.

## The query schemas (`--extract-queries`)

A query service publishes its schema when asked (`GET /pql-schema`), not in a file. `--extract-queries`
builds and runs `query-schemas/`, a tester program (no node): it boots a chain with the build's packages
(`--boot PACKAGE`, default `DevDefault`), asks every network service's host, and prints the answers; the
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

## Files a later build may add

The tool prefers a declared file to an extraction. It looks, in the package, for
`service/<account>.query-schema.graphql` or `.json`; UI events are read from the schema's own `ui` member.
When the SDK writes the query schema and the UI events' schema into the package under other names, add the
names in `document()` (section 3 and section 4).

## Tests

`python3 -I tools/schema-docs/test/test_schema_docs.py`: on a made-up package, that every action is in the
document with its arguments and result, that a type reference resolves in its own schema, and that what
cannot be read is said and listed.
