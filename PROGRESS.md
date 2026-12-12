# trade: the shared page and client plugin (branch `claude/trade-ui`)

Base `c6b235727` (bytemaster/head). Built to `trade-spec-stage1.md` with Amendments 1 to 6, the
addendum and the note to Amendment 6. What the text leaves unsaid: `SPEC-PROBLEMS.md`. How a
service package takes the page and plugin: `packages/user/Trade/UI-WIRING.md`.

| time | commit | what works |
|---|---|---|
| 12-12 02:32 | f2abaaa41 | client plugin: interface, queries (public and personal apart), event decoding and fold, every action; native tests |
| 12-12 04:55 | (this commit) | plugin brought to Amendments 3 to 6 (one decoder for the eight UI events, numbers 0 to 7; deposit through the wallet's plugin to the set-aside {user, trade, 16}; u128 kept from either JSON form; lists that trail the events joined with them). The page: market view, ticket for every action, orders with left and to-claim from the public levelChanged, funds, pool, history; phone width, light and dark. Runs over a mock of the service (`yarn build:mock`); browser test `ui/e2e/mock.mjs` green in headless Chromium, with the main-thread measurements. Wired into the yarn workspace, `web-apps.cmake` and `CLIENT_PLUGIN_APPS`. NOT yet run against a real service. |
