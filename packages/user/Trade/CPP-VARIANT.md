# The same Trade package with the C++ services

The package `Trade` is one thing whichever build of the services it carries: the same accounts, the same page,
client plugin, site settings and store listing, the same postinstall actions. This says exactly what the C++
service side provides, where it goes, and the one block that packs it. Nothing of the page tooling is needed
where the three wasm files are built: the page and the plugin are built in this tree (`Trade_js`,
`ClientPlugins`), or their two output directories are copied in.

## What the C++ side provides: six files

In the build directory (`${CMAKE_CURRENT_BINARY_DIR}`, where every C++ service's files are):

| file | account | what it is |
|---|---|---|
| `Trade.wasm` | `trade` | the action service |
| `Trade-schema.json` | | its schema (`psibase_schema`, as every C++ service; the package refuses a service without one) |
| `RTrade.wasm` | `trade+1` | the query service, registered as `trade`'s server |
| `RTrade-schema.json` | | its schema |
| `TradeIndex.wasm` | `trade+2` | the index service: an ordinary service with the action `index`, NO code flag |
| `TradeIndex-schema.json` | | its schema |

Built elsewhere: copy the six files into the build directory of this tree before the package target runs (or
point `WASM` / `SCHEMA` below at where they are, and drop `wasm` from `DEPENDS`).

## What the C++ code must do for the package to work

1. **`RTrade` serves the site's folder after its queries.** The site is kept in Files, and an account with a
   server of its own gets no site unless its server serves the folder (`packages/user/Ipfs/SITES.md`):

   ```cpp
   #include <psibase/serveSite.hpp>
   // serveSys: the queries first; where they have no answer:
   return psibase::serveSite(request, "site");
   ```

   Without it the page is not served, and `appstore.list` in postinstall would still pass (the folder exists)
   while every page load is "Nothing here yet".
2. **`RTrade` answers at `trade.<root>`** what the Rust query service answers: `POST /pql`, `GET /pql-schema`,
   GraphQL text at `/graphql`; the personal root only to that account's own request. The page and the plugin
   name no account: they ask their own host.
3. **The events are emitted by `trade`** (not by `trade+1` or `trade+2`), numbered as the Rust build numbers
   them (the plugin's one decoder).
4. **The index service is at `trade+2`** and `trade` sends its index requests to it (thread 2). Nothing
   registers it: no row, no flag, no install order beyond one block between the install and the first use.
   The NODE must run index threads: `psibase install --local XIndex XEvents` once on each node (node-local
   packages; not part of this package, a package of the chain cannot carry them).
5. **Reading the index from `RTrade`.** One of two, and the package block differs by one line:
   - the platform's `db` lets a query service open its app's index database: needs the `Db` package built from
     `claude/db-open-events` (108f622d11), which is NOT on head. Then no flag.
   - or `RTrade` opens database 18 itself and its code row is privileged: `FLAGS isPrivileged` on `trade+1`
     (a test arrangement: installing it needs the chain's admin). **This is what the Rust build's package has
     today**, and what the block below has.
6. No `init` action is sent (the Rust service has none). If the C++ `Trade` has one, add `INIT` under
   `SERVICE trade`.

## The one block that packs it (top `CMakeLists.txt`, in place of `cargo_psibase_package(... Trade.psi ...)`)

```cmake
# Trade with the C++ services. The page, the client plugin, the site's settings and the store listing are the
# same files the Rust build's package carries (packages/user/Trade/service/Cargo.toml, `data`).
set(TRADE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Trade)
set(TRADE_LISTING ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/AppStore/listings/trade)
psibase_package(
    OUTPUT ${SERVICE_DIR}/Trade.psi
    NAME Trade
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Trade: spot trading. Each market has a pool anyone can join and a book of orders at prices"
    PACKAGE_DEPENDS "Accounts(^${PSIBASE_VERSION}.0)" "AppStore(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
    SERVICE trade
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Trade.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Trade-schema.json
        SERVER trade+1
        SITE GLOB ${TRADE_DIR}/ui/dist/* /
        SITE ${ClientPlugin_FILE_trade} /client/client-plugin.wasm
        SITE ${TRADE_DIR}/site-settings/_csp /_csp
        SITE ${TRADE_DIR}/site-settings/_spa /_spa
        SITE ${TRADE_LISTING}/profile.json /listing/profile.json
        SITE ${TRADE_LISTING}/appstore/listing.md /listing/appstore/listing.md
        SITE ${TRADE_LISTING}/appstore/img/icon.svg /listing/appstore/img/icon.svg
        POSTINSTALL ${TRADE_DIR}/postinstall.json
    SERVICE trade+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RTrade.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RTrade-schema.json
        FLAGS isPrivileged          # drop this line with the Db of 108f622d11 (point 5)
    SERVICE trade+2
        WASM ${CMAKE_CURRENT_BINARY_DIR}/TradeIndex.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/TradeIndex-schema.json
    DEPENDS wasm ${Trade_js_DEP} ClientPlugins
)
```

and `packages/user/Trade/postinstall.json` (the two actions the Rust package's `postinstall` sends, same order):

```json
[
    { "sender": "trade", "service": "appstore", "method": "list",
      "data": { "folder": "/site/listing", "name": "Trade", "line": "Spot trading with a built-in market maker that anyone can join.", "category": "money" } },
    { "sender": "trade", "service": "http", "method": "setPublic", "data": { "isPublic": true } }
]
```

The rest is already in the tree and is the same for both builds: `Trade` is in `write_package_index(...)` and in
the install list, `Trade:trade` is in `CLIENT_PLUGIN_APPS` (which defines `${ClientPlugin_FILE_trade}`),
`user/Trade/ui:Trade_js` is in `web-apps.cmake`. Then `ninja` packs `Trade.psi` and `psibase install Trade`
finds it.

Without the page tooling on that machine: copy `packages/user/Trade/ui/dist/` and
`packages/user/Trade/client-plugin/dist/client/client-plugin.wasm` from a machine that built them (they are the
same bytes for both builds), replace `${ClientPlugin_FILE_trade}` by that file's path and drop
`${Trade_js_DEP} ClientPlugins` from `DEPENDS`.

## Differences from the Rust package that are not differences of behaviour

- `SITE` carries the files as they are; cargo-psibase carries most of them Brotli-compressed (`<name>.br`). The
  site's content id therefore differs between the two packages; the pages are the same.
- A site's folder is listed file by file for the listing (three files): `SITE` copies a directory only at its
  top level with `GLOB`.
- The Rust package's tests (`rs-test-Trade`) are the Rust service's own; the C++ build brings its own test
  target.

## How it was checked

The Rust package of this branch was installed on a fresh chain with `psibase install Trade` and walked from the
homepage (`packages/user/Trade/e2e/app-walk.mjs`). The C++ block above was NOT built here: there are no C++
Trade wasm files in this tree. Its keywords are those of `libraries/psibase/sdk/pack_service.cmake`
(`SITE`, `FLAGS`, `SERVER`, `POSTINSTALL`), used as `Invite` and `InviteService` use them.
