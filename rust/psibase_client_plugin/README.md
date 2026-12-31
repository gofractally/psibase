# psibase_client_plugin

The runtime of a psibase **client plugin** and of a **view**: everything
between the four-function wasm boundary and the `async fn`s an author writes.

A client plugin is an app's client side (its state, its logic, its commands),
the same bytes under any client. A view draws. Both are plain wasm modules:

```text
imports (module "psi"):  send(ptr, len)   log(ptr, len)   now_ms() -> u64
exports:                 alloc(len) -> ptr   deliver(ptr, len)   schema(out) -> len   memory
envelope (pssz):         { instance, request, in_reply_to?, from, to, method, body,
                           on_behalf_of?, origin?, lends? }
```

| Module | What it is |
|---|---|
| `envelope` | the one message; addresses (`<service>`, `<service>/view`, `host`, `view`) |
| `rt` | the executor: one task per incoming request, woken by the reply it awaits; who sent a request belongs to the task. `rt::testing` is the host for a native build |
| `interface!` | an interface declared once. `#[psio::interface]` makes the argument records (pSSZ, JSON, schema) and the proxy; this crate adds the `async` handler trait and the dispatcher |
| `call` | what a proxy's functions return: `Call` (awaited), `Stream` (a subscription), nothing (an event) |
| `table`, `store` | tables, transient (linear memory) or persistent (kept by the host, each operation a message), one async API; `put_if` and `Batch` for writes that must not lose an update |
| `page` | every list is a connection: `Page` in, `Connection<T>` out, a size always given and capped at 100 |
| `host` | the broker's services: `query`, `subscribe`, `transaction().add().submit()`, `ask`, `sleep`, `user/service/chain/sender/origin` |
| `term` | a terminal view's screen: `Frame`, keys, mouse; with the feature `view`, a `ratatui` back end that draws into a frame and sends it |
| `export!` | makes a crate a module: the three exports and its schema |

## A client plugin, in short

```rust
use psibase_client_plugin::{self as pcp, host, interface, table, Result, Table, Page, Connection};

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Note { pub id: u32, pub text: String }
table!(Note, transient, u32, |row| row.id);          // or `persistent`

interface! {
    pub trait Api = "notes" {
        fn add(id: u32, text: String);
        fn list(page: Page) -> Connection<Note>;
    }
}

struct Notes;
impl ApiHandler for Notes {
    async fn add(&self, id: u32, text: String) -> Result<()> { Table::<Note>::new().put(&Note { id, text }).await }
    async fn list(&self, page: Page) -> Result<Connection<Note>> { Table::<Note>::new().range(page).await }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [Note],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Notes, &m.method, &m.body).await },
}
```

A caller (a view, another plugin): `api::Proxy(Remote::new("notes")).list(Page::first(20)).await?`.

Every type that crosses the boundary derives `PsszPack, PsszUnpack,
ToPsszSchema, JsonText` (psio): the last two are what `psicl describe` and
`psicl call` work from.

## Build and test

```sh
cd rust && cargo test -p psibase_client_plugin                 # native: the runtime against rt::testing
cargo build -p psibase_client_plugin --target wasm32-unknown-unknown   # imports only psi.*
```

A worked small example is `rust/psicl/tests/echo-plugin`; the real one is
`packages/user/Tokens/client-plugin`.

## Not built

Secondary keys on tables. A proc macro in the shape of `#[psibase::service]`
(the declarative `interface!`, `table!`, `export!` stand in for it).
