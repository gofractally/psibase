# psibase_client_plugin

The runtime of a psibase **client plugin** and of a **view**: everything
between the four-function wasm boundary and the `async fn`s an author writes.

A client plugin is an app's client side (its state, its logic, its commands),
the same bytes under any client. A view draws. Both are plain wasm modules:

```text
imports (module "psi"):  send(ptr, len)   log(ptr, len)   now_ms() -> u64
exports:                 alloc(len) -> ptr   deliver(ptr, len)   schema(out) -> len   memory
envelope (pssz):         { instance, request, in_reply_to?, from, to, method, body,
                           on_behalf_of?, origin? }
```

| Module | What it is |
|---|---|
| `envelope` | the one message; addresses (`<service>`, `<service>/view`, `host`, `view`) |
| `rt` | the executor: one task per incoming request, woken by the reply it awaits; who sent a request belongs to the task. `rt::testing` is the host for a native build |
| `interface!` | an interface declared once. `#[psio::interface]` makes the argument records (pSSZ, JSON, schema) and the proxy; this crate adds the `async` handler trait and the dispatcher |
| `call` | what a proxy's functions return: `Call` (awaited), `Stream` (a subscription), nothing (an event) |
| `table`, `store` | tables, `transient` (linear memory) or kept by the host in one of its two buckets, `local` (this device) or `shared` (all devices of this user), each operation a message; one async API; `put_if` and `Batch` for writes that must not lose an update; the host's word that a kept table changed under the module |
| `page` | every list is a connection: `Page` in, `Connection<T>` out, a size always given and capped at 100 |
| `host` | the broker's services: `query`, `subscribe`, `transaction().add().submit()`, `ask`, `sleep`, `user/service/chain/sender/origin` |
| `term` | a terminal view's screen: `Frame`, keys, mouse; with the feature `view`, a `ratatui` back end that draws into a frame and sends it |
| `export!` | makes a crate a module: the three exports and its schema |

## A client plugin, in short

```rust
use psibase_client_plugin::{self as pcp, host, interface, table, Result, Table, Page, Connection};

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Note { pub id: u32, pub text: String }
table!(Note, transient, u32, |row| row.id);          // or `local`, or `shared`: see below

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
ToPsszSchema, JsonText` (psio): the last two are what `clpsi describe` and
`clpsi call` work from.

## Where a table is kept: `transient`, `local` or `shared`

Every `table!` says one of three words. There is no default: the author
chooses. A declaration with no word, or with `persistent` (the word a kept
table said before there were two buckets), does not compile, and the compiler
says to choose.

| Word | Where the rows are | Who else sees them |
|---|---|---|
| `transient` | the module's own memory; gone when the module starts again | nobody |
| `local` | kept by the host, for THIS DEVICE | the same plugin for the same user in another tab or frame of this device |
| `shared` | kept by the host, for ALL DEVICES OF THIS USER | the same, and the user's other devices |

The host keeps a plugin's state for it in those two buckets. A row is always
of one app and one user: no other app and no other user reads it, whichever
word its table says.

- Say `shared` for what is the person's own choice, opinion or list, which
  they expect to find on every device they use: a contact and its nickname, a
  setting, a remembered permission or "always trust", a "not now".
- Say `local` for what is about this device or this sitting: what this device
  has shown or asked, a read position it can rebuild, a copy of what the
  network holds, an upload under way, a key that only this device has, and
  anything the plugin already seals and carries between devices by its own
  rules.
- Where you cannot tell, say `local`.

TODAY BOTH BUCKETS ARE ON THE DEVICE THE ROW WAS WRITTEN ON: nothing carries a
`shared` row to the user's other devices yet. The word is what that will go
by, so choose it as if it were built.

A table has ONE bucket. Every call a kept table makes names its bucket to the
host (`table_get`, `table_range`, `table_apply`), and the host holds the table
to the bucket it was first named with: the same table named with the other
word is refused (`... a table has one bucket`), never served from two places.
A host remembers that for as long as the build of the plugin that said it
runs: a newer build that a host starts in its place (the browser's host, and
the terminal's) names its tables anew, so a build may say another word for a
table than the one before it.
One `Batch` may write tables of both buckets: it is one write on the device,
all of it or none. A plugin built before tables said a bucket names none, and
is refused in words that say what to do (`this plugin was built before tables
said local or shared: build it again`). Changing a table's word later does not
move its rows.

## A kept table can change under a module

The same plugin can run more than once for one user on one device (in some
browsers every frame of an app has its own host, and so its own instance), all
over the same kept rows. When another instance has written, the host tells
this one: a notification from `host`, method `table_changed`, body
`table::Changed { table, keys }` (which table, and the keys that were written
or erased; no keys: any row may have changed). It never carries a row: the
module reads what it wants by the calls it always uses. A module is not told
of its own writes, of another app's tables or another user's, or of a
`transient` table.

- A module whose live queries READ THE TABLE EACH TIME they are evaluated
  writes nothing: `export!` takes the host's word and answers every open live
  query again.
- A module that READ ITS ROWS ONCE and answers from memory names a handler,
  which runs first:

```rust
pcp::export! {
    interfaces: [api::Tag],
    tables: [Note],
    table_changed: |change: pcp::table::Changed| async move { read_again(&change.table).await },
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Notes, &m.method, &m.body).await },
}
```

  The live queries are answered again after it has returned, whatever it
  returned. Without a handler such a module shows another instance's write
  only when it starts again.

Nothing here is on a timer. One `clpsi` process is not told of what another
`clpsi` process of the same user wrote (its plugin reads the file at every
call, but its live queries are not answered again for it).

## Build and test

```sh
cd rust && cargo test -p psibase_client_plugin                 # native: the runtime against rt::testing
cargo build -p psibase_client_plugin --target wasm32-unknown-unknown   # imports only psi.*
```

A worked small example is `rust/clpsi/tests/echo-plugin`; the real one is
`packages/user/Tokens/client-plugin`.

## Not built

Secondary keys on tables. A proc macro in the shape of `#[psibase::service]`
(the declarative `interface!`, `table!`, `export!` stand in for it).
