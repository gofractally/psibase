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
| In-place PSSZ reads | The SDK retains validated replies for table, call, query and streaming views. The browser broker passes binary pages through unchanged. Supervisor reads table requests and events in place. The native driver packs scans from borrowed rows. | `psibase_client_plugin/tests/read_views.rs`, broker `table_wire` tests, `clpsi` driver isolation tests, Supervisor table, event and sync tests | [Read buffers](browser-status.md#read-buffers) |
| Browser table transport | The Wasm broker and Supervisor pass PSSZ requests, replies and changed keys. IndexedDB orders binary keys, stores row bytes directly and groups up to 64 simultaneous point and range reads per app, user and chain. Within one transaction, reads of the same table share pagination probes and use bounded bulk reads for dense keys. | `table-wire.test.ts`, `tables.test.ts`, `live-wasm.test.ts` (contracts 1 and 2), `test/table-benchmark.mjs` in Chromium and WebKit | [Browser tables](browser-status.md#binary-table-transport) |
| Live peer channels | Home authenticates each foreground frame. Supervisor routes binary app messages, presence, receipts and call invitations. Media remains in the accepted call. | Supervisor `peer-transport.test.ts`, Home `peer-permission.test.ts`, both `peer-live.test.ts` suites, Chat and Teams `tests/peer.users.json` | [Live peer channels](browser-status.md#live-peer-channels) |
| Home direct installs | Home stores a Vault-sealed list in one shared client row per network and account. Concurrent offline edits resolve as one row. Install links require review and do not publish an App Store transaction. | Home `client-plugin/tests/direct.rs`, `direct-installs.test.ts` | [Browser host](browser-status.md) |
| Background peer delivery | Home owns consent and contact privacy. Supervisor runs authenticated WebRTC transfers and typed plugin callbacks while Home is open and unlocked. | Supervisor `peer-service.test.ts`, `peer-transport.test.ts`, Home `peer-permission.test.ts`, Mail `tests/attachments.users.json` | [Background apps](browser-status.md#background-apps-in-home) |
| Same-account shared tables | Browser Supervisor replicates Contacts, sealed Chat history and fetched Mail while Home is open. A locally registered Wasm projection is optional. The CLI runs the same lab via `clpsi pside test`. Native terminal tables stay local. | Supervisor `shared-sync.test.ts`, `device-home.test.ts`, `test/home-device.mjs`, Contacts, Chat and Mail `tests/devices.users.json` | [Browser host](browser-status.md) |
| Broker as its own crate (`rust/psibase_broker`), linked by `clpsi` and built as `supervisor.wasm` | built | `rs-test-broker` (native); `wallet_test.py` C2 | [Broker behavioral parity](hosts.md#broker-behavioral-parity) |
| Broker behavioral parity across builds | partly: the same policy cases are not yet run against both builds | `rs-test-broker` and `Supervisor-live-wasm-test`, separately | [Broker behavioral parity](hosts.md#broker-behavioral-parity) |
| What an account is called | built, with played hosts only | `psibase_client_plugin/tests/names.rs`, `driver::tests`, `host/account-names.test.ts`, `psibase_broker/tests/names.rs`, `host/live-wasm.test.ts` | [What an account is called](hosts.md#what-an-account-is-called) |
| Which code checks a key (`host::key_checkers`) | built for the browser's host, with a played node or a played host only; `clpsi`'s answer to the call is not built | `psibase_client_plugin/tests/key_checkers.rs`, the auth-multi and auth-sig client plugins' `tests/checkers.rs`, `MultiAuth/client-plugin/tests/new_keys.rs`, `host/key-checkers.test.ts`, common-lib `test/checkers.test.mjs`, `plugin/checkers-request.test.ts`, `plugin/empty-bytes.test.ts`, `plugin/pql-request.test.ts` | [Which code checks a key](hosts.md#which-code-checks-a-key) |
| Failure kinds, including a subscription's end | built | `rs-test-client-plugin-runtime` | [Module boundary and versioning](modules.md#the-contract-has-a-version-and-grows-by-adding) |
| Contract version and frame hit regions | built | `psibase_client_plugin/tests/runtime.rs`; `wallet_test.py` C14 (its older-client checks are skipped unless older builds are supplied) | [Module boundary and versioning](modules.md#the-contract-has-a-version-and-grows-by-adding) |
| Packaging of `/client/client-plugin.wasm` in app packages | built: the build puts each app's client plugin where its package takes its site files from | `rs-test-client-plugin-imports` checks the built plugins' imports | [Module boundary and versioning](modules.md#the-wasm-boundary) |
| Desktop host `gupsi` | not built | none | [Overview](../client-plugins.md#dev-status) |

## Publishing a site from PsiDE

PsiDE asks Accounts, Files and optionally App Store to approve the release in their own views before it opens a shared transaction. Accounts fronts setcode, Files checks the staged folder and activates it, and App Store can append a strict listing. PsiDE submits once. The broker checks who can append actions. PsiDE is responsible for including the complete sequence.

- The broker tests in `rust/psibase_broker/tests/atomic_publication.rs` cover handle ownership, participant permissions and submission. The Supervisor consent suite checks the signing policy.
- In the pinned PsiDE checkout, [the publication tests](https://github.com/gofractally/pside/blob/d826afb24f538d63d5bceb1883cdbee63da0d756/docs/publication.md) run the four Wasm plugins through the broker using simulated host services. They also test the live sandbox and build its debugger variant.
- The App Store service tests named `a_failed_listing_rolls_back` use signed transactions in an isolated chain. When testing changes to both Files and App Store, load both freshly built package indexes ahead of the default kit. On a POSIX host, pass the paths to `appstore-index.json` and `ipfs-index.json` separated by a colon in `CARGO_PSIBASE_PACKAGE_PATH` when running the Wasm tests with `psitest-rs`. Building two packages alone leaves each test runner with its own local index and the installed peer.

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
