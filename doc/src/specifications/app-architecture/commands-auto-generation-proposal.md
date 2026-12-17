# Proposal: auto-generating an app's commands from its client plugin's schema

Status: proposal. It answers the open task "Review app commands for
auto-generation" in [client-plugins.md](client-plugins.md). Nothing here is
built yet.

## Summary

An app's one-line commands are methods named `cmd_<word>` that the plugin's
author writes by hand, next to the typed methods the app already has. Most of
them only call an existing method and turn its result into lines of text.
This proposal derives commands from the plugin's own `psio` schema instead:
the host reads the `schema` export every client plugin already has, maps each
exported method to a command, turns the words of the command line into the
method's typed arguments, calls the method, and renders the typed result as
text. The plugin author writes nothing extra. Hand-written `cmd_` methods stay
possible as overrides where a command needs more than a direct call and a
default rendering.

## 1. Current state of commands

### Where it lives

The new client-plugin architecture and its commands are on this branch
(`infra-doc-improvement` of gofractally/psibase). The fork avelsi-io/psibase
has only the legacy component-model supervisor and plugins on its branches;
it has no `rust/clpsi`, `rust/psibase_client_plugin` or
`rust/psibase_broker`.

| File | Role |
|---|---|
| `rust/psibase_client_plugin/src/command.rs` | the command convention: the `cmd_` prefix, `cmd_next`, and `Progress { lines, done }` |
| `rust/psibase_broker/src/reflect.rs` | reads a module's schema: JSON arguments to packed calls, packed results and events to JSON, `describe` text and TypeScript |
| `rust/clpsi/src/reflect.rs` | `clpsi call`, `clpsi describe`, and `clpsi <app> <word> …`: lists the `cmd_` methods, parses the command line, runs the command and its `cmd_next` steps |
| `rust/clpsi/src/main.rs` | routes `clpsi <app> <word> …` to the app's commands, and `clpsi <app>` alone to the terminal view |
| [client-plugins.md](client-plugins.md), "An app's commands" | the spec of the convention |

### The convention

A client plugin may declare methods `cmd_<word>(...) -> Progress`, made to be
asked in one line by a person or a script, with nothing drawn.
`Progress` is `{ lines: Vec<String>, done: bool }`.

`clpsi <app> <word> …` is such a line:

- a required parameter of the `cmd_` method is the next word of the line; an
  optional one is an option by its name (`--to @me/docs`, `--to=@me/docs`);
- the words left over are files or folders of the device, named by the user.
  The host takes each as chosen, and they are what the plugin's next
  `host.pick_files` answers. `-o <file>` is likewise what its next
  `host.save_file` answers. The plugin sees handles, as ever;
- `-o <file>` is where a file the command keeps goes; `--yes` approves its
  transactions; `--` ends the options;
- the lines are printed as they come. A command that takes long does a part
  of its work in each call and answers `done: false`; the host asks
  `cmd_next()` until it is done;
- a failure is the call's failure, in the plugin's words, and the process's
  exit status.

`cmd_help` is the app's own word on its commands; a word that is no command
lists them, from the schema, with the usage of each.

The command line is already read by the schema: `Plugin::commands` and
`Plugin::command_line` in `rust/clpsi/src/reflect.rs` look up `cmd_<word>` in
the schema, read each parameter's name and type, decide positional or option
from whether the type is optional, and build the JSON arguments. What is not
generic is *which* methods count as commands (only `cmd_` ones) and *what*
comes back (only `Progress`).

### `clpsi call` and `clpsi describe`

- `clpsi describe <app>` prints the plugin's methods, events and tables from
  its schema (`--json` for the schema itself, `--typescript` for the type
  maps a page uses).
- `clpsi call <app> <method> [json]` calls **any** method of the plugin with
  JSON arguments and prints the result as JSON. It names no file.

So every method is already callable from a command line, generically. The
`cmd_` methods add three things on top: words instead of a JSON argument
object, files of the device named as words, and human-readable lines instead
of JSON.

### Who has `cmd_` methods

Two plugins declare them:

- **todo** (`examples/todo/client-plugin`): `cmd_list`, `cmd_add(text)`,
  `cmd_done(id)`, `cmd_remove(id)`, `cmd_help`. The same interface already
  has `items(page)`, `add(text)`, `done(id)` and `remove(id)`, and each
  `cmd_` method is a thin wrapper: `cmd_add`, `cmd_done` and `cmd_remove`
  call the same transaction as `add`, `done` and `remove` and put the
  sentence it answers into `lines`; `cmd_list` reads `items` and formats
  each item as a line.
- **Ipfs** (`packages/user/Ipfs/client-plugin`): `cmd_ls(path)`,
  `cmd_upload(to?)`, `cmd_publish(to?)`, `cmd_download(path)`, `cmd_help`,
  `cmd_next`. These are not thin wrappers: they drive the multi-step upload
  and download work (`choose`, `send_chosen`, `keep`, `work`) a piece per
  call, take the files the user named through `pick_files`, and format
  listings with sizes and types.

The wallet (Tokens) and the other client plugins have no `cmd_` methods, so
today they have no `clpsi tokens <word>` commands; they are reached with
`clpsi tokens`, their terminal view, or with `clpsi call`.

### Why the hand-written `cmd_` methods are a problem

- **Author burden and duplication.** In todo, four of the five `cmd_`
  methods repeat methods that exist, and `cmd_help` repeats by hand the
  list of commands and their parameters, which the schema already knows.
- **Two interfaces for one app.** A method and its command can drift apart
  (names, parameters, behaviour), and the schema describes both as if they
  were different things.
- **The client matters.** The architecture's first principle is that the
  client plugin's API is the UI: a web page, a terminal view and a native
  window share one data source and one command path. A set of methods made
  for one kind of client, the command line, cuts against that symmetry.
- **Uneven coverage.** An app gets commands only if its author writes them.

## 2. Proposed mechanism

### Where the type information comes from: the `psio` schema

A client plugin is a plain core WebAssembly module. It exports
`schema(out) -> len`, which returns its packed `psio` schema: the interfaces
it answers, each method with its parameter names, parameter types and result
type, the events, and the tables' row types, with all named types. The
plugin's `export!` builds it at build time from the `interface!`
declarations; the host calls it once the module is loaded. The broker crate's
`Reflect` already turns that schema into everything a command generator
needs: the list of methods, each parameter's name and type as text
(`type_text`), whether a type is optional, and conversion between JSON and
the packed arguments and results.

The schema is the plugin's own description of its surface. It holds no
outbound references to other plugins, which does not matter here: a command
is a call to one method of one app's plugin.

**Build time or load time.** The same mapping can run at either point:

- *at load time (proposed default)*: the host (`clpsi`, or any host with a
  command line) reads the schema of the plugin it just started, as it does
  today for `cmd_` methods, and derives the commands. Nothing is generated
  or stored, and the commands always match the deployed plugin;
- *at build time*: a build step reads the schema from the built module (by
  instantiating it natively or calling its `schema` export) and writes a
  command description, for example for shell completion or documentation.
  It is optional; the commands themselves do not need it.

### Why WIT applies only to legacy plugins

Legacy plugins are WebAssembly Components. Their interfaces are declared in
`.wit` files (`world.wit`, `impl.wit`), and compiling to a component bakes
the WIT import and export declarations into the component binary. A command
generator for legacy plugins would read those component exports.

New client plugins are plain core modules with no `.wit` files and no
component metadata. With every message packed by `psio` and one way in and
one way out, WIT typing adds nothing. The typed interface is the `psio`
schema, so for new client plugins the `schema` export is what replaces the
component's WIT exports as the source for generated commands.

### Which methods become commands

By default, every method of the plugin's interfaces, except:

- events (interfaces named `*.events`);
- methods the host calls, not a user: `login`;
- conventions meant for other callers: `card` (the landing page);
- methods whose parameters include a handle another plugin passes, such as
  the `tx` of todo's `add_to`, which is for another app's plugin only;
- the existing `cmd_` methods themselves, which keep their present meaning.

The plugin's own access checks still apply: a generated command is sent the
same way `clpsi call` sends it (as the app's view), and a method that refuses
that caller refuses the command.

If `cmd_<word>` exists, it is the command `<word>` and overrides the
generated command for the method `<word>`. So every command that exists
today keeps working unchanged, and an author writes a `cmd_` method only
where the generated one is not enough.

### Parameter mapping

The rules are the ones `clpsi <app> <word>` already uses for `cmd_`
methods, applied to any method:

| Parameter type | On the command line |
|---|---|
| required scalar (`string`, integers, floats) | the next word, `<name>` |
| optional scalar (`T?`) | `--name <value>` or `--name=<value>` |
| `bool` | `--name` for true, `--no-name` for false; or a word `true`/`false` |
| enum or variant of names | a word, checked against the names in the schema |
| list of scalars | the option repeated, or comma-separated; or `--name-json '[…]'` |
| record (`Page`, `Address`, `Draft`, …) | `--name-json '{…}'`, plus, for a record whose members are all optional scalars, `--name.<member> <value>` (for `Page`: `--page.first 20`, `--page.after <cursor>`) |
| bytes (`Vec<u8>`) | a file of the device: the word names the file, taken as chosen, and the host reads it; or `@file` |
| anything else | `--name-json <json>` |

Text is kept as text where the type is `string`; numbers and booleans are
read as JSON, as today. `--yes`, `-o <file>` and `--` keep their present
meaning. Files named as leftover words keep working for methods that call
`pick_files`, and for `cmd_` overrides.

A nested record such as `Page` is the main new case: `clpsi call` takes it
as JSON today, and a generated command should offer the dotted options above
so that a list can be asked for without writing JSON.

### Calling and rendering the result

The host packs the arguments by the schema, sends the call as the view, and
gets the packed result back, as `clpsi call` does. It then renders the
result by its type:

| Result type | Default rendering |
|---|---|
| nothing | nothing (success is the exit status) |
| `string` | the text, as a line (todo's `add` answers a sentence) |
| scalar, enum | its JSON text |
| record with a `text` member (`Receipt`) | the `text` sentence, which the plugin writes for views |
| other record | one `member: value` line per member |
| `Connection<T>` | a table of the rows' members, a header with the block it is as of, and a note with the cursor when there is a next page |
| list | one line per element, or a table for records |
| optional | the value, or a line saying there is none |
| bytes | written to `-o <file>`, or hex on standard output |

`--json` prints the result as JSON instead, exactly as `clpsi call` does,
for scripts. A failure is printed in the plugin's words, with a non-zero
exit status, as today.

#### Receipt renderer

- **Schema-driven detection:** Inspect the method's return `AnyType` in
  `psio::pssz::schema_ir`. When the resolved type is a record/object containing
  a `String` member named `text` (matching the `Receipt` struct convention used
  by Tokens, Exchange, Bridge, and similar plugins alongside fields like
  `transaction`/`id`, `block`, and optional `note`), select the receipt
  renderer.
- **Conceptual generated wrapper:** After `Reflect` unpacks the packed response
  into JSON, the generated command wrapper emits a one-line rendering step:

  ```rust
  // Conceptual wrapper emitted/dispatched for Receipt-shaped returns
  let value = reflect.call_json(method, args)?;
  if let Some(text) = value.get("text").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
      println!("{text}");
  }
  ```

- **Fallback:** If the returned record does not match the `Receipt` shape (no
  string `text` member, or `text` is empty), fall back to the generic record
  renderer (`member: value` lines). Passing `--json` bypasses the text renderer
  and prints the full JSON record for scripts.

#### Connection renderer

- **Schema-driven detection:** Inspect the method's return `AnyType` in
  `psio::pssz::schema_ir`. Match the Relay-style `Connection<T>` shape: a
  record containing `edges` (a list of `{ node: T, cursor: String }`),
  `pageInfo` (`{ hasNextPage, hasPreviousPage, startCursor, endCursor }`), and
  `block` (`u32`).
- **Conceptual generated wrapper:** Unwrap each `edge.node` into aligned table
  columns derived from `T`'s schema members, print a block header when
  `block > 0`, and emit a next-page cursor prompt when `pageInfo.hasNextPage`
  is true:

  ```rust
  // Conceptual wrapper emitted/dispatched for Connection<T>-shaped returns
  let conn = reflect.call_json(method, args)?;
  if let Some(block) = conn.get("block").and_then(|b| b.as_u64()).filter(|&b| b > 0) {
      println!("as of block {block}");
  }
  render_table(&node_fields, extract_nodes(&conn["edges"]));
  if conn["pageInfo"]["hasNextPage"].as_bool() == Some(true) {
      if let Some(cursor) = conn["pageInfo"]["endCursor"].as_str() {
          println!("next page: --page.after {cursor}");
      }
  }
  ```

- **Fallback:** If the return type does not match the `Connection<T>` shape,
  fall back to the generic list renderer (one line per item or a plain record
  table) or the generic record renderer (`member: value`). If `T` itself is a
  scalar or nested structure that does not fit flat table columns, print one
  line per node (or compact JSON per row). Passing `--json` always prints the
  raw `Connection` JSON.

#### Optional ANSI color and table borders

One-line CLI output can add optional color and bordered tables with **zero new
dependencies**, because the `clpsi` binary already depends on `crossterm`
(`0.28`) and `unicode-width` (`0.2`) and already uses `std::io::IsTerminal` for
TTY checks:

1. **Shared styling helper (`crossterm::style`):** Add a small styling helper
   in `clpsi` that wraps `crossterm::style::Stylize` and disables all ANSI
   escape codes whenever any of the following hold:
   - `--no-color` is passed on the command line,
   - the `NO_COLOR` environment variable is set and non-empty (neither
     `--no-color` nor `NO_COLOR` is implemented yet),
   - `--json` is passed, or
   - the target stream (`stdout` for results, `stderr` for errors/warnings) is
     not a TTY (`!stream.is_terminal()`).

   When enabled, emit standard ANSI semantic colors so they adapt to the user's
   terminal theme: red for errors (`clpsi: ...`), yellow for warnings, green
   for success/receipt confirmations, and bold/dim accents for headers and
   metadata. Avoid caution orange (`rgb(255, 135, 0)`), which `clpsi` reserves
   for host approval chrome in full-screen TUI views.

2. **Table borders for `Connection<T>` results:** In the schema-driven
   `Connection` renderer, measure cell widths with `unicode-width` and draw
   Unicode box-drawing borders (`┌ ┬ ┐ │ ├ ┼ ┤ └ ┴ ┘ ─`) with dim borders and
   bold column headers when writing to an interactive TTY. When piped
   (non-TTY) or when `--no-color` is set, drop ANSI codes and fall back to
   plain space-aligned columns so output remains easy for scripts to parse.

3. **Integration points:**
   - **Global CLI flag:** Add a top-level `--no-color` flag to `clpsi`'s CLI
     options and pass a resolved `Style` config (separate stdout/stderr TTY
     checks) into command execution and top-level error reporting.
   - **Error and warning output:** Route `clpsi`'s top-level `stderr` error
     line (`clpsi: {error:#}`) through the red error helper and notice/warning
     lines through the yellow warning helper.
   - **Result renderers:** Wire the `Receipt` renderer to style confirmation
     sentences with the green success helper, the `Connection` renderer to use
     the bordered table helper on TTYs (and plain columns otherwise), and leave
     `Progress` lines and `--json` output unstyled so existing `cmd_` plugins
     and scripts are unaffected.

4. **Implementation steps:**
   1. Add the `--no-color` flag to `clpsi`'s CLI parser and implement the
      `Style` helper module (`crossterm::style` + `NO_COLOR` + `IsTerminal`).
   2. Update `clpsi`'s top-level error and warning printers to use `Style`.
   3. Implement the `unicode-width` box-drawing table helper with plain
      non-TTY fallback and plug it into the `Connection` renderer.
   4. Wire `Receipt` confirmation output through `Style` and add unit/CLI tests
      verifying colored TTY output, `--no-color`, `NO_COLOR=1`, `--json`, and
      piped non-TTY output.

### Help

`clpsi <app> help` and `clpsi <app> <word> --help` are generated from the
schema: the list of commands with their usage (`Plugin::commands` already
builds such usage lines for `cmd_` methods), and for one command its
parameters, their types, and whether each is required. A `cmd_help`, if the
plugin has one, is printed after the generated list.

The schema does not carry doc comments: a method's `///` text in Rust is
not stored in the `psio` schema. Generated help therefore shows names and
types only, unless documentation is added (see open questions).

## 3. Examples

### todo: `add`

Rust declaration (`examples/todo/client-plugin/api/src/lib.rs`):

```rust
fn add(text: String) -> String;
```

Schema, as `clpsi describe todo` shows it:

```text
  add(text: string) -> string
```

Generated command:

```text
$ clpsi todo add "Buy milk"
Added "Buy milk" to your to-do list
```

`text` is required, so it is the next word. The result is a string, so it is
printed as a line. This replaces `cmd_add`, which today does the same thing
by hand.

### todo: `items`

```rust
fn items(page: Page) -> Connection<Item>;
// Item { id: u32, text: String, done: bool }
```

```text
  items(page: Page) -> Connection<Item>
```

```text
$ clpsi todo items --page.first 20
id  text       done
1   Buy milk   false
2   Call mum   true
(as of block 109)

$ clpsi todo items --json
{"edges":[…],"pageInfo":{…},"block":109}
```

This replaces `cmd_list`. The table is the default rendering of a
connection; `cmd_list`'s own format (one item per line, "Nothing to do…")
can stay as a `cmd_list` override if it is preferred.

### todo: `done` and `remove`

```text
$ clpsi todo done 1
$ clpsi todo remove 2
```

from `fn done(id: u32) -> String` and `fn remove(id: u32) -> String`.

### Tokens: `send` and `balances`

```rust
fn send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt;
fn balances(page: Page) -> Connection<BalanceLine>;
```

The wallet has no `cmd_` methods today. Generated:

```text
$ clpsi tokens send 1 bob 5.0000 "" --require-ack
Sent 5.0000 PSI to @bob: applied in block 12

$ clpsi tokens send --token 1 --to bob --amount 5.0000 --memo "" --no-require-ack

$ clpsi tokens balances --page.first 10
…
```

`Receipt` has a `text` member written for views ("Sent 5.0000 PSI to @bob:
applied in block 12"), so that sentence is printed. Required parameters are
positional; any parameter can also be given by name. Signing and approval
are unchanged: the broker asks the user as it does for any call, and
`--yes` approves.

### Help

```text
$ clpsi todo help
clpsi todo                    your list, full screen
clpsi todo items [--page.first <n>] [--page.after <cursor>]
clpsi todo add <text>
clpsi todo done <id>
clpsi todo remove <id>
clpsi todo add-to --tx <tx> <text>        (refused: for another app's plugin)
```

(The exact wording of generated help is to be settled.)

## 4. Where hand-written overrides or annotations are still needed

- **Multi-step work split across calls.** Ipfs uploads and downloads do a
  bounded piece of work per call and go on with `cmd_next`. A generated
  command calls one method once. Such commands stay as `cmd_` methods, or a
  method is added that does the whole job inside the plugin.
- **Files chosen by the user.** Methods that take files through
  `host.pick_files` have no parameter for them; the files are leftover words.
  This works unchanged for `cmd_` overrides. For generated commands, a way to
  say "this method takes the chosen files" is needed.
- **Custom human formatting.** A listing with aligned columns, sizes in
  human units and notes (Ipfs `cmd_ls`) is better than a default table. A
  `cmd_` override keeps it.
- **Streaming output and progress.** A command that prints as it goes, or a
  subscription, needs more than one result.
- **Interactive flows.** A command that asks questions in the middle, or
  fills in a form step by step (tickets), is a view's job, not a one-line
  command's.
- **Hiding methods.** Internal or host-only methods, and methods meant for
  another app's plugin, should not be offered as commands.
- **Names.** A command word that differs from the method name, or aliases.
- **Documentation.** Help text beyond names and types.

Annotations are one way to express some of these without a `cmd_` method:
hide a method, name files it takes, choose a rendering. The `psio` schema
has an `attributes` list on each method and parameter, which could carry
them, but the `interface!` macro does not put doc comments or custom
command attributes there today. Adding them would be a change to `psio` or
to the plugin macros.

### Proposed mechanism for marking internal methods

To exclude host lifecycle hooks, internal helpers, and cross-plugin plumbing
from command generation without giving up opt-out ergonomics, a plugin author
can place a custom attribute such as `#[psio(internal)]` directly above
non-user-facing method definitions inside the `psibase_client_plugin::interface!`
macro block.

How the pipeline works end to end:

1. **Macro capture and schema support already exist.** The `interface!`
   declarative macro already captures arbitrary method-level attributes
   (`$(#[$fmeta:meta])*`) and emits a trait decorated with `#[::psio::interface]`.
   Because Rust proc macros run on the host at compile time before Wasm code
   generation, Wasm compilation adds no constraints. The `psio` schema IR also
   already defines an `attributes` list of `{ "name", "value" }` entries on
   each method (`Func.attributes`).
2. **Proc-macro handling.** `#[::psio::interface]` recognizes
   `#[psio(internal)]` (and strips it from the generated `ApiHandler` trait so
   Rust compiles cleanly without unknown-attribute errors), emitting an
   `internal` entry into the method's schema attributes during
   `SchemaBuilder::insert_interface`.
3. **Schema export.** `export!` packs the schema IR—including each method's
   `attributes` list—into the core Wasm module's `schema` export with no
   changes to the Wasm boundary.
4. **Load-time filtering.** When `clpsi` loads a plugin, its `Reflect` layer
   reads `func.attributes` from the exported schema and skips any method
   marked `internal` when generating CLI commands.

Using the `todo` client plugin (`examples/todo/client-plugin/api/src/lib.rs`)
as a concrete example:

Before:

```rust
interface! {
    pub trait Api = "todo" {
        fn login(user: String, service: String, chain: String);

        fn items(page: Page) -> Connection<Item>;
        fn add(text: String) -> String;
        fn done(id: u32) -> String;
        fn remove(id: u32) -> String;

        fn add_to(tx: u64, text: String) -> String;
    }
}
```

After (opt-out with `#[psio(internal)]`):

```rust
interface! {
    pub trait Api = "todo" {
        #[psio(internal)]
        fn login(user: String, service: String, chain: String);

        fn items(page: Page) -> Connection<Item>;
        fn add(text: String) -> String;
        fn done(id: u32) -> String;
        fn remove(id: u32) -> String;

        #[psio(internal)]
        fn add_to(tx: u64, text: String) -> String;
    }
}
```

In the exported `psio` schema IR (`schema.interfaces[0].funcs`), user-facing
methods such as `add` keep `"attributes": []`, while marked methods such as
`add_to` and `login` carry `"attributes": [{ "name": "internal", "value": "" }]`.
This resolves open question 11 with an opt-out approach: user-facing methods
require no boilerplate, while non-user-facing methods declare their visibility
right beside their signatures.

## 5. Generic runtime fallback TUI view

Beyond one-line CLI commands, the same `psio` schema reflection can power a
**generic runtime fallback TUI view**—acting as Swagger UI for the terminal
whenever an app ships a client plugin (`/client/client-plugin.wasm`) without a
hand-written terminal view (`/cli/cli.wasm`).

### Approach: runtime reflection, not code generation

Rather than generating per-app Rust source code at build time, one shared
generic view interprets the plugin's `schema` export at load time:

- **Zero per-app boilerplate or template drift:** Updating the generic view
  improves every app that relies on it without regenerating or recompiling app
  crates.
- **Clean override model:** When opening an app in `clpsi` or `cli.<network>`,
  the host loads `/cli/cli.wasm` if the app serves one. If `/cli/cli.wasm` is
  absent (404) and `/client/client-plugin.wasm` is present, the host loads the
  generic fallback view with that plugin's schema. Hand-written views continue
  to override the fallback for apps that need bespoke UX.

### Components to build

A three-pane Ratatui layout driven by `psio::pssz::schema_ir::Schema`:

1. **Method picker (left pane):** Lists callable methods from
   `schema.interfaces`, excluding `.events` interfaces and methods marked
   `#[psio(internal)]` (such as `login` and cross-plugin helpers). Selecting a
   method loads its parameter form.
2. **Parameter form (top-right pane):** Built dynamically from `func.params` and
   their resolved `AnyType` definitions:
   - `String`, integers, floats, and account names → single-line text inputs
     with basic type validation.
   - `bool` → toggle control (`[x]` / `[ ]`).
   - `Option<T>` → present/null toggle wrapping the inner field.
   - Enums and variants → cycleable dropdown/selector.
   - Flat structs (one level deep, such as `Page`) → indented sub-fields.
   - Deeply nested records or `Vec<T>` → inline JSON input box.
3. **Results pane (bottom-right pane):** Renders responses and errors from the
   invoked method:
   - `Connection<T>` or `Vec<Struct>` → scrollable Ratatui table, with basic
     `Next`/`Prev` paging controls when `pageInfo` is present.
   - Plain `String` → wrapped readable text.
   - Arbitrary structs or values → scrollable pretty-printed JSON.
   - Optional collapsible tail of incoming `.events` notifications.

### Integration with the existing shared terminal module

- **Navigation paradigm:** Terminal navigation is explicitly designated
  Vim-inspired; whenever an opportunity arises to navigate with a Vim paradigm
  (modes, keybindings, buffer-style switching, or similar), it should be taken.
- **Shared UI layer:** Built on `psibase_client_plugin::term` (`Screen`,
  `FrameBackend`, `Key`, `Mouse`, `Hit`, `numbered`) and `ratatui`, so the
  same fallback view renders identically in native `clpsi` and the browser
  terminal (`cli.<network>`).
- **Broker and reflection layer:** Form values are assembled into JSON and
  encoded into packed `pssz` bytes using `psibase_broker::reflect::Reflect`,
  then dispatched over the standard broker path (`view -> broker -> plugin`).
  All host sandboxing, origin isolation, and transaction approval prompts
  remain unchanged.

### Limitations

- **Nested records and variable-length lists:** Form rendering becomes unwieldy
  past one level of nesting and falls back to raw JSON editing, which suits
  developers more than everyday users.
- **No streaming progress or multi-step wizards:** Chunked calls (`cmd_next`),
  streaming progress updates, and interactive multi-step flows do not fit a
  single-method form.
- **Connections and paging:** Generic `Connection<T>` tables can support basic
  cursor stepping (`Next`/`Prev`), but custom filtering, sorting, and live
  in-place row updates still require a custom view.
- **File pickers (`host.pick_files`):** The schema alone does not indicate
  that a method expects user-chosen files unless an explicit attribute marks
  it.
- **Domain formatting and help copy:** Raw parameter names lack friendly
  labels, token decimal formatting, or byte-size units until doc comments and
  schema attributes are populated.

### Implementation steps

1. **Fallback resolution in hosts:** Update `clpsi` and `cli.<network>` app
   loading so a missing `/cli/cli.wasm` on an app with a client plugin falls
   back to the generic view instead of reporting no terminal view.
2. **Schema-to-form model:** Map `psio::pssz::schema_ir` method lists and
   `AnyType` parameters into an in-memory form state supporting text, bool,
   option, enum/variant, flat-struct, and JSON-fallback fields, respecting
   `#[psio(internal)]` filtering.
3. **Three-pane Ratatui view:** Build the method picker, parameter form, and
   results pane on `psibase_client_plugin::term::Screen` and `FrameBackend`
   with keyboard navigation and mouse hit regions.
4. **Reflect-backed invocation:** Wire form submission through
   `psibase_broker::reflect::Reflect` to pack JSON inputs, invoke the plugin
   through the broker, and decode responses and `.events` into the results
   pane.
5. **Connection table and error rendering:** Add automatic table rendering and
   `Next`/`Prev` paging for `Connection<T>` / `Vec<Struct>` results, plus
   clear display of validation and transaction errors.
6. **End-to-end verification:** Test against a plugin without a custom view
   (and confirm an app with `/cli/cli.wasm`, such as `todo`, still uses its
   custom view) in both native `clpsi` and `cli.<network>`.

## 6. Open questions

1. **Default set.** Should every method be a command by default, or only
   methods not excluded by a rule or annotation? How are methods for other
   apps' plugins and host-only methods recognised from the schema alone?
2. **Overrides.** Is "a `cmd_<word>` method replaces the generated command
   `<word>`" the right rule, and should `cmd_` methods stay in the schema
   as public methods?
3. **Approval.** A generated command can send a transaction. Is `--yes` and
   the broker's asking enough, the same as for `clpsi call … --yes`?
4. **Nested records.** Are dotted options (`--page.first 20`) wanted, or is
   `--page-json` enough?
5. **Rendering.** Which default renderings are wanted (tables, `Receipt.text`),
   and should a plugin be able to choose one?
6. **Documentation in the schema.** Should doc comments or command
   annotations be added to the `psio` schema so that generated help can
   explain each command and parameter?
7. **Long calls.** Generated commands call one method once. Is that enough
   for methods that take long, given that a command does a part of its work
   per call today?
8. **Other hosts.** Should the browser's terminal page, or scripts using
   `clpsi session`, offer the same generated commands?
9. **Names on the command line.** Should `_` in method names become `-` in
   command words, as `cmd_` words do today?
10. **Migration.** When generated commands exist, should todo's `cmd_add`,
    `cmd_done` and `cmd_remove` be removed, keeping only overrides that add
    something?
11. **Opt-in vs. opt-out markers for non-user-facing methods.** Some exported
    methods—such as internal helpers, cross-plugin plumbing, and lifecycle
    hooks—should not be exposed as CLI commands, while user-facing methods
    should be. The leading proposed solution is the opt-out
    `#[psio(internal)]` attribute mechanism described in Section 4 above
    (captured by `interface!`, emitted into `Func.attributes` in the `psio`
    schema export, and filtered by `clpsi`'s `Reflect` layer at load time).
    Confirm whether this opt-out attribute should be adopted over an explicit
    opt-in marker or allowlist convention.
