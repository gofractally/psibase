# trade: the shared page and client plugin (branch `claude/trade-ui`)

Base `c6b235727` (bytemaster/head). Built to `trade-spec-stage1.md` with Amendments 1 to 6, the
addendum and the note to Amendment 6. What the text leaves unsaid: `SPEC-PROBLEMS.md`. How a
service package takes the page and plugin: `packages/user/Trade/UI-WIRING.md`.

| time | commit | what works |
|---|---|---|
| 12-12 02:32 | f2abaaa41 | client plugin: interface, queries (public and personal apart), event decoding and fold, every action; native tests |
| 12-12 04:55 | aa46e1310 | plugin brought to Amendments 3 to 6 (one decoder for the eight UI events, numbers 0 to 7; deposit through the wallet's plugin to the set-aside {user, trade, 16}; u128 kept from either JSON form; lists that trail the events joined with them). The page: market view, ticket for every action, orders with left and to-claim from the public levelChanged, funds, pool, history; phone width, light and dark. Runs over a mock of the service (`yarn build:mock`); browser test `ui/e2e/mock.mjs` green in headless Chromium, with the main-thread measurements. Wired into the yarn workspace, `web-apps.cmake` and `CLIENT_PLUGIN_APPS`. NOT yet run against a real service. |
| 12-12 05:40 | 1097380b8 | FIRST WALK AGAINST THE RUST BUILD (its service code is f09f1c854, checked out at dfe28ebcd; it predates Amendments 3 to 6). 9 steps passed, 3 failed. WORKS: sign-up and arrival; the public queries (market, asks, trades) and `me(user)`; token names from the wallet; DEPOSIT as one transaction of two plugins through the wallet's approval page and back with the amount kept; place, take (pool and level), join, leave accepted by the chain; `poolChanged` and `poolShareChanged` read and shown with no reload. DOES NOT: `levelChanged` and `orderChanged` are not read (a placed order and a taken level showed only after a reload): that build still packs them otherwise than E2/E4. NOT DIAGNOSED (no session outside the browser to ask the query service): the book showed one bid level where the set-up placed two; a sell pushed by the maker from the command line showed no effect; claim/cancel and withdraw/history steps did not finish. To run again: the commands below. |

| 12-12 06:20 | (this commit) | Amendments 7 and 8 in (an order's `open`, asked for and used for Claim, with one retry without it for a build from before G3; the mock's sell legs). SECOND WALK, against the Rust build at 3a93d5d03 (Amendments 1 to 6; three services), headless Chromium, the C++ node `psinode`: **12 of 12 steps passed, every one of the 10 changes shown BY ITS EVENT, none needed a reload**: sign-up; deposit through the wallet's approval as one transaction; place; take from the pool and from a level; another account's sell changed the order's left and to-claim (20 PSI -> 0.0001 PSI left, 20.2 to claim) with no reload; claim; cancel; join; leave; withdraw; history. The first walk's undiagnosed points did not recur (they were of the older build). Not yet walked: a build with Amendments 7 and 8 (none reported), the C++ build, Safari, the home dock. |

## The walk against a real build (exact commands)

```sh
W=/Users/dlarimer/agents/app/trade-ui; T=$W/build/tools      # psinode, psibase, cargo-psibase, psitest, share/ (copies)
# the build's package (Rust): a checkout of its commit, psio at the pin, then
git -C /Users/dlarimer/psibase worktree add --detach /tmp/trade-ui/rs-build <commit>
git clone /Users/dlarimer/agents/app/storage-curve/external/psio /tmp/trade-ui/rs-build/external/psio && git -C /tmp/trade-ui/rs-build/external/psio checkout fe1b43a67f98ee958fff1d03c440a5a3a264c570
(cd /tmp/trade-ui/rs-build && PATH=$T:$PATH CARGO_BUILD_JOBS=2 $T/cargo-psibase package --manifest-path packages/user/Trade/Cargo.toml --target-dir $W/build/rs-target)
# this tree's page and plugin
(cd $W/packages/user/Trade/ui && PATH=/opt/homebrew/opt/node@22/bin:$PATH yarn build)
(cd $W/packages/user && CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=$W/build/user-target cargo build -r --target wasm32-wasip1 -p trade-client-plugin && mkdir -p Trade/client-plugin/dist/client && cp $W/build/user-target/wasm32-wasip1/release/trade_client_plugin.wasm Trade/client-plugin/dist/client/client-plugin.wasm)
# one chain (a new host name each time), the walk, and the end
export PSIBASE_HOST=tradeui3.localhost
bash $W/packages/user/Trade/ui/e2e/walk-chain.sh $T 8953 /tmp/trade-ui/chain $W/build/rs-target/wasm32-wasip1/release/packages/Trade.psi
# from a directory with node_modules/playwright-core, holding copies of packages/user/{Trade,Home,Tokens}/ui/e2e/*.mjs at the same relative paths (/tmp/trade-ui/e2e is one):
cd /tmp/trade-ui/e2e && cp $W/packages/user/Trade/ui/e2e/walk.mjs packages/user/Trade/ui/e2e/ && PATH=/opt/homebrew/opt/node@22/bin:$PATH NODE_EXTRA_CA_CERTS=$HOME/.psibase-dev-ca/ca.pem PSIBASE=$T/psibase CHAIN_DIR=/tmp/trade-ui/chain SHOTS=/tmp/trade-ui/shots node packages/user/Trade/ui/e2e/walk.mjs 8953
kill $(cat /tmp/trade-ui/chain/psinode.pid); rm -r /tmp/trade-ui/chain
```
| 12-12 10:00 | d6669b7d0 | STAGE 1b, step 1 (Amendment 11, C4 b and c): the DEPTH CHART (canvas: buy and sell orders stacked on the pool's own band, ±% window, pointer readout with orders and pool apart, the edge of what is held marked) and the trades list beside the charts with a time column. Live by `levelChanged` / `poolChanged` / `traded` through the store's one frame; drawn at most once a frame, only on screen. On the demo chain (port 8951) since 10:02. |
| 12-12 10:20 | (this commit) | **dock-ready**: (a) in a frame of the dock the page draws no header, no account and no sign-in control (`ownsTab()`); its first line is the market; both appearances, the person's choice before the first paint (`/common/preferences.js`), the charts' colours read again when it changes. (b) `packages/user/Trade/site-settings/_csp` (Tokens' policy: `frame-ancestors 'self' home.{{root}}`); the package line is in UI-WIRING.md. (c) account names through `components/account-name.tsx` (`@name`, one style); the page itself shows no account name except in the mock's chrome: the real header's is the shared account menu's. (d) the deposit is one code path: in the dock the call is answered after the wallet's approval that the dock raises (the library never gives `needs-user` there); at its own address the wallet's sentence and one button, the draft kept. Not walked in a real dock by me. (e) timers: the page has NONE (`setInterval` only in the mock's bot); it asks for animation frames only when an event or the pointer marked something, and charts off screen are not drawn. Tests: `e2e/mock.mjs` with `?dock`. |
