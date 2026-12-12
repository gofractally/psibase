# Taking the shared page and client plugin into a `trade` package

`packages/user/Trade/ui` (the page) and `packages/user/Trade/client-plugin` (account `trade`'s
client plugin) are one copy for both builds of the service. They are already in the yarn
workspace (root `package.json`), in `web-apps.cmake`'s page list (`user/Trade/ui:Trade_js`), in
`packages/user/Cargo.toml` (`Trade/client-plugin`, `Trade/client-plugin/api`) and in
`CLIENT_PLUGIN_APPS` of the top `CMakeLists.txt` (`Trade:trade`). A service builder adds only
what is below.

## What the build leaves where

| what | made by | file |
|---|---|---|
| the page | `yarn build` in `packages/user/Trade/ui` (target `Trade_js`) | `packages/user/Trade/ui/dist/` (`index.html`, `assets/`) |
| the client plugin | the `ClientPlugins` target: `cargo build -r --target wasm32-wasip1 --manifest-path packages/user/Cargo.toml -p trade-client-plugin` | copied to `packages/user/Trade/client-plugin/dist/client/client-plugin.wasm` |

## The lines the package definition must contain

In the ACTION service's `Cargo.toml` (the crate whose account is `trade`), Rust build:

```toml
[package.metadata.psibase]
server = "r-trade"          # the query service's crate: account trade+1, registered as trade's server
data = [
    { src = "../ui/dist", dst = "/" },
    { src = "../client-plugin/dist", dst = "/" },
    { src = "../site-settings", dst = "/" },   # the page's content policy (_csp): lets home.<root> frame it
]
```

and in the top `CMakeLists.txt`, beside the other packages:

```cmake
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Trade.psi
    PATH packages/user/Trade
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Trade_js_DEP} ClientPlugins
)
```

A C++ build puts the same two directories into the package's `data/trade/` (the page's files at
`/`, the plugin at `/client/client-plugin.wasm`) the way `Invite` does in the same file
(`psibase_package(... DATA GLOB ${...}/ui/dist/* / DATA ${...}/client-plugin/dist/client/client-plugin.wasm /client/client-plugin.wasm ... DEPENDS ${Trade_js_DEP} ClientPlugins)`),
and registers the query service as `trade`'s server.

## What the page needs of the package, whichever build

- **Three services** (Amendment 6): the action service `trade`, the query service `trade+1`, the
  index service `trade+2`. The page and plugin never name `trade+1` or `trade+2`: the plugin asks
  its OWN app's host (`https://trade.<root>/graphql`, or `/pql` with the schema at `/pql-schema`
  where the query service publishes one: the host chooses by itself), and the node routes that
  to whatever `trade` registered as its server. So **there is no account to configure in the
  page or the plugin** (the text's W5 and V7 are met by the registration alone).
- `trade`'s site must serve `/index.html` and `/client/client-plugin.wasm` (the two `data`
  lines). A path without a dot is answered with the page (`/?funds=back` is where the wallet
  sends the user back after an approval).
- The events must be emitted by the account `trade` (not by the query or index service): a
  subscription is to the plugin's own service.
- THE CONTENT POLICY is `packages/user/Trade/site-settings/_csp`, deployed at `/_csp` of `trade`'s site (the
  `site-settings` data line; a C++ package: `SITE .../packages/user/Trade/site-settings/_csp /_csp` as Invite has).
  It is Tokens' policy word for word: `frame-ancestors 'self' home.{{root}}` (exactly the dock may frame the page,
  nothing wider), `frame-src supervisor.{{root}} vault.{{root}}`, `connect-src 'self' profiles.{{root}}
  tokens.{{root}}` (the shared account menu's avatar and token icons at the page's own address; the page itself
  fetches nothing), no script but its own. Without it the dock shows an empty box.
- For a VISITOR to see the market on a network with the sign-in gate, `trade`'s host must be
  public: `{ sender = "trade", service = "http", method = "setPublic", data = { isPublic = true } }`
  in `postinstall` (as Mining has), and the query service must itself refuse `me(user)` to a
  request that is not that user's. Without it the page still works: a visitor is led to sign in
  first (SPEC-PROBLEMS P16).
- The account `trade` needs fuel if anything is uploaded to its site after installation
  (`e2e/walk-chain.sh` gives it some).
- Dependencies of the package: `Tokens` (deposits and withdrawals; the wallet's client plugin
  adds the transfer), `Sites`, `HttpServer`, `Accounts`, `Transact`, `Supervisor`.

## Serving the page and plugin without rebuilding the package (development)

Upload the two directories to `trade`'s site of a running chain:

```sh
psibase -a <node> upload -r packages/user/Trade/ui/dist / -S trade
psibase -a <node> upload packages/user/Trade/client-plugin/dist/client/client-plugin.wasm /client/client-plugin.wasm -S trade
```

The page alone, with no chain at all (a test double of the service and of the plugin):
`yarn build:mock` in `packages/user/Trade/ui`, then serve `dist-mock/` from any static server;
`?user=alice` signs in, `?bot` keeps somebody trading, `?theme=dark`.
