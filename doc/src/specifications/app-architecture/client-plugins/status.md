# What is built

[Client plugins](../client-plugins.md)

This is the implementation record, not a promise that every part of the design works.
Each row links to the page with the details.

| Page | Covers |
|---|---|
| [Browser host](browser-status.md) | frames, session state, receipts and consent |
| [Terminal client](terminal-status.md) | commands, sign-in, files and networks |
| [Shared terminal process](process.md) | attachment, isolation and tests |
| [Query transport](transport.md) | compiled queries, compatibility and fallback |
| [App support](apps.md) | wallet, Profiles, Contacts, dock and Forum |

## Runtime and broker

| Area | Built | Tested | Details |
|---|---|---|---|
| Plugin runtime, `clpsi` and the tokens wallet | built | `wallet_test.py` (ctest `clpsi-drivers`, label `live`) and `Tokens-client-tests` | [Wallet and payments](apps.md#wallet-and-payments), [Terminal implementation](terminal-status.md) |
| Broker as its own crate (`rust/psibase_broker`), linked by `clpsi` and built as `supervisor.wasm` | built | `rs-test-broker` (native); `wallet_test.py` C2 | [Broker behavioral parity](hosts.md#broker-behavioral-parity) |
| Broker behavioral parity across builds | partly: the same policy cases are not yet run against both builds | `rs-test-broker` and `Supervisor-live-wasm-test`, separately | [Broker behavioral parity](hosts.md#broker-behavioral-parity) |
| Packed page calls, results, events and schema requests | built for the browser host and Home | `rs-test-broker` (`tests/page.rs`), Supervisor `host-packed`, `frame-call-bytes`, `remote-call-bytes` and `live-wasm`, Home `carry-call-bytes` | [Packed page calls](#packed-page-calls) |
| Installing and sharing by account in Home | built | Home `direct-installs.test.ts` | [Account installs](#account-installs) |
| What an account is called | built, with played hosts only | `psibase_client_plugin/tests/names.rs`, `driver::tests`, `host/account-names.test.ts`, `psibase_broker/tests/names.rs`, `host/live-wasm.test.ts` | [What an account is called](hosts.md#what-an-account-is-called) |
| Which code checks a key (`host::key_checkers`) | built for the browser's host, with a played node or a played host only; `clpsi`'s answer to the call is not built | `psibase_client_plugin/tests/key_checkers.rs`, the auth-multi and auth-sig client plugins' `tests/checkers.rs`, `MultiAuth/client-plugin/tests/new_keys.rs`, `host/key-checkers.test.ts`, common-lib `test/checkers.test.mjs`, `plugin/checkers-request.test.ts`, `plugin/empty-bytes.test.ts`, `plugin/pql-request.test.ts` | [Which code checks a key](hosts.md#which-code-checks-a-key) |
| Failure kinds, including a subscription's end | built | `rs-test-client-plugin-runtime` | [Module boundary and versioning](modules.md#the-contract-has-a-version-and-grows-by-adding) |
| Contract version and frame hit regions | built | `psibase_client_plugin/tests/runtime.rs`; `wallet_test.py` C14 (its older-client checks are skipped unless older builds are supplied) | [Module boundary and versioning](modules.md#the-contract-has-a-version-and-grows-by-adding) |
| Packaging of `/client/client-plugin.wasm` in app packages | built: the build puts each app's client plugin where its package takes its site files from | `rs-test-client-plugin-imports` checks the built plugins' imports | [Module boundary and versioning](modules.md#the-wasm-boundary) |
| Desktop host `gupsi` | not built | none | [Overview](../client-plugins.md#dev-status) |

## Packed page calls

A browser host advertising `packed` accepts PSSZ calls to a page’s own plugin.
Home carries the request on the channel bound to that page’s origin and window.
The page can ask for the schema of its running plugin on the same channel.
Supervisor returns a copy so transferring the result leaves the schema available
for other pages. The broker checks arguments, replies and events against the
registered schema. Read-only restrictions also apply to packed calls. Pages
using the earlier text interface can share the host with pages receiving
packed events. The Dev Store includes its own typed client for this interface.

## Account installs

When the user selects Add, Home checks the account on the connected chain.
Review, add, open, share and remove use Home’s existing Vault-sealed app grid.
A share link opens the review step. This flow adds no plugin methods or
separate installation list.

## Live queries

| Area | Built | Tested | Details |
|---|---|---|---|
| Live query transport: plugin runtime, broker, browser host, page API and Home | built | `rs-test-client-plugin-runtime` (`tests/live.rs`), `rs-test-broker` (`tests/live.rs`), `Supervisor-live-wasm-test`, `Supervisor-ui-tests`, `Home-ui-tests` | [Schemas and live queries](queries.md#implementation) |
| Plugins serving live queries | built for Accounts, AuthDelegate, MultiAuth, Roles, VirtualServer, AppStore, Chat, Contacts, KeyRoots, Profiles, Psi and Tokens | each plugin's `tests/live.rs`, run by `Accounts-client-tests`, `auth-delg-client-plugin-tests`, `auth-multi-client-plugin-tests`, `Roles-client-tests`, `VirtualServer-client-tests`, `AppStore-client-tests`, `Chat-client-tests`, `KeyRoots-client-tests`, `Profiles-client-tests`, `Psi-client-tests`, `Contacts-client-tests` and `Tokens-client-tests` | [Schemas and live queries](queries.md#implementation) |
| Pages and terminal views on live queries | built: pages of Tokens, VirtualServer, AppStore, Psi, Profiles, Contacts and Accounts, and terminal views of Profiles, Psi, Contacts and Accounts | page walks `Profiles/ui/e2e/live.mjs`, `terminal.mjs`, `Psi/ui/e2e/live.mjs`, `AppStore/ui/e2e/live.mjs`, `Contacts/ui/e2e/live.mjs` (run by hand) | [Schemas and live queries](queries.md#implementation) |
| Page build step `psibase_page_queries` | built; used by the Tokens, VirtualServer, AppStore and Psi pages. Profiles, Home, Contacts, Accounts, MultiAuth and AuthDelegate prepare their queries with `pql-prepared.vite.ts` | `t-page-queries-example-test`, `rs-test-page-queries-example` | [Prepared queries](../../../development/front-ends/README.md#prepared-queries) |
| `Mutation` and `Subscription` roots in plugin schemas | not built; intents are methods a page calls | none | [Schemas and live queries](queries.md#the-interface-is-a-schema-a-view-reads-through-live-queries) |
| Fields resolved from another app's plugin | not built | none | [Schemas and live queries](queries.md#the-interface-is-a-schema-a-view-reads-through-live-queries) |

## Evidence

| Area | Built | Tested | Details |
|---|---|---|---|
| Evidence in a transaction, terminal (`host.submit_with`, the broker's rules, `clpsi`) | built | `packages/deprecated/EthBridge/tests/evidence_test.py` (run by hand) | [Evidence in a transaction](evidence.md#implementation) |
| Evidence in a transaction, browser host | built | `host/evidence.test.ts`, `host/host-evidence.test.ts` (`Supervisor-ui-tests`); `e2e/client-host.mjs` (run by hand) | [Evidence in a transaction](evidence.md#implementation) |
