# What is built

[Client plugins](../client-plugins.md)

This is the implementation record, not a promise that every part of the design works.
Keep each entry with its test coverage and outstanding gaps.

- [Browser host](browser-status.md) — frames, session state, receipts and consent.
- [Terminal client](terminal-status.md) — commands, sign-in, files and networks.
- [Shared terminal process](process.md) — attachment, isolation and tests.
- [Query transport](transport.md) — compiled queries, compatibility and fallback.
- [App support](apps.md) — wallet, Profiles, Contacts, dock and Forum.

## Runtime and broker

- `rust/psibase_client_plugin` (runtime), `rust/clpsi` (terminal host), the tokens client
  plugin and terminal view (`packages/user/Tokens/client-plugin`, `cli-view`): live balances,
  paged lists, history, sending and settling transfers, tested against a node by
  `rust/clpsi/tests/wallet_test.py` (not in ctest).
- `rust/psibase_broker`: the broker as its own crate, linked by `clpsi` and built as
  `supervisor.wasm`; no question per transaction for a user's own view on its own service; one
  transaction across plugins.
- **[Broker behavioral parity](hosts.md#broker-behavioral-parity):** `rs-test-broker`
  runs the native tests. The browser host's `live-wasm.test.ts` exercises live queries
  through `supervisor.wasm` when the test modules are available. These are separate tests;
  [running the same policy cases against both builds](work.md#engineering-tasks) is open work.

- **[What an account is called](hosts.md#what-an-account-is-called)** (#2699, 18 December 2026): `host::account_names`, `host::account_of` and
  `rt::user_number` in the runtime (`psibase_client_plugin/src/host.rs`, `rt.rs`; the rule
  every host answers by and the played host in `names.rs`). The broker carries both calls
  with no change of its own. Answered by the browser's host (`Supervisor/ui/src/host/host.ts`
  through `pql.ts` and `shared-ui/lib/account-resolver.ts`, where the one store of names
  behind every app's reads became one for each app and one for the host) and by `clpsi`
  (`driver.rs`, `Naming`). Tests: the cases of
  `psibase_client_plugin/tests/data/host-account-names.json` in all three
  (`psibase_client_plugin/tests/names.rs`, `driver::tests`, `host/account-names.test.ts`),
  `psibase_broker/tests/names.rs` (two apps' plugins, the app the broker names), and
  `host/live-wasm.test.ts` (a real plugin through the real `supervisor.wasm`: the wire).
  With a played node only: NOT yet run against a node, in a browser or under a real `clpsi`.
  _Not built:_ a wording helper for a plugin's sentences; one request shared by two calls of
  an app that ask the same number at the same time (each makes its own).

- **[Which code checks a key](hosts.md#which-code-checks-a-key)** (#3275, 26 December 2026): `host::key_checkers` in the runtime
  (`psibase_client_plugin/src/host.rs`): no argument, and the body of the node's
  `GET /common/checkers` as bytes, which the host does not read. Answered by the browser's
  host (`Supervisor/ui/src/host/host.ts` through `deps.ts` and common-lib `checkers.ts`,
  `fetchCheckersBytes`): one request a call to the host of `transact`, as nobody, nothing
  kept, the bytes handed on as hex text, and each of the three failures of the rule in its
  sentence, of the kind `host`. Asked by the client plugins of auth-multi and auth-sig
  (`MultiAuth/client-plugin`, `AuthSig/client-plugin`: the name a key's checker is shown
  under, and in auth-multi the id a new key is given), which read the bytes with the one
  reader, `psibase_checker_list`. Tests:
  `psibase_client_plugin/tests/key_checkers.rs` (the host played by hand); the two plugins'
  `tests/checkers.rs` and `MultiAuth/client-plugin/tests/new_keys.rs` (a played host, a host
  that fails, a host without the call); `host/key-checkers.test.ts` and common-lib
  `test/checkers.test.mjs` (a played node).
  The plugins that are components read the same list with the http plugin's `get-bytes`:
  the browser's plugin host (`Supervisor/ui/src/plugin/plugin-host.ts`) asks the node for it
  every time, from neither of its two memories of a plugin's queries, and hands an empty list
  (a 2xx of bytes with no body) on as zero bytes
  (`plugin/checkers-request.test.ts`, `plugin/empty-bytes.test.ts`: the browser's request played).
  A prepared query (pql) of such a plugin goes by the http plugin's `post-pql`: the bytes to
  `/pql` of the plugin's own service as `application/x-pql`, the answer's bytes handed back
  (`plugin/pql-request.test.ts`); asked by auth-sig's plugin for an account's record.
  With a played node or a played host only: NOT yet run through the built `supervisor.wasm`,
  against a node or in a browser. _Not built:_ `clpsi`'s answer to the call.

- Failures carry a kind (`declined`, `chain`, `unknown-outcome`, `instance-ended`,
  `not-signed-in`, `host`, `needs-user`, `refused`; `needs-user: no-terminal: …` is the
  terminal host's word for "nobody is there to be asked", which is not `declined`); a subscription's end too (`no-place`,
  `lost`, `too-slow`, `reset`), and the wait before a full node is asked again is the host's.

- The contract's version (`contract()`, refused in words on a mismatch) and `Frame::hits`
  as a trailing optional, with a test that an older clpsi runs today's views and today's
  clpsi runs older views.

- The client plugins that pack a service's actions are built for `wasm32-wasip1` with six
  inert WASI imports because the `psibase` crate needs them.
- Legacy plugins and client plugins keep grants separately. See [standing permissions](signing.md#standing-permissions).

Packaging is partial: `packages/system/MultiAuth/ui/roles-ui.cmake` ships
`/client/client-plugin.wasm` for MultiAuth, Roles and AuthSig. Other apps still use
`tools/clpsi-demo` to upload modules. The desktop host `gupsi` is not built.

## Live queries

- **Transport.** A module of contract 2
  (`export! { contract: 2, ... }`, `rust/psibase_client_plugin/src/macros.rs`), `fn
live(query: Vec<u8>) -> Live`, `live::serve` (the next item is sent only when its packed
  bytes differ from the last), `live::open` and `live::watch` for another module
  (`src/live.rs`); the broker's side for a page (`rust/psibase_broker/src/live.rs`: the app's
  own view only, a query of at most 64 KiB); the browser host (`Supervisor/ui/src/host/host.ts`,
  at most 64 a page); the page's `clientPlugin().live(...)` (`common-lib/src/client-plugin.ts`);
  an answer of at most 8 MiB (`rust/psibase_client_plugin/src/live.rs:45`, `MAX_ITEM_BYTES`;
  `common-lib/src/messaging/client-plugin.ts:58` and `Home/ui/src/carry.ts:96`,
  `LIVE_ITEM_MAX_BYTES`); Home carrying it to the supervisor's frame and back in bytes
  (`Home/ui/src/carry.ts`). The dock's approval slot with the call held (`host.ts`,
  `dock-present` / `dock-dismiss`; `Home/ui/src/main.ts`, "ASKING").
- **Profiles.** `Live.followed`; a published schema with a `Query` root and descriptions
  (`packages/user/Profiles/client-plugin/api/schema.graphql`), `live` and pending state in the
  plugin, the service's public `Changed` event with bounded text and its fold, a page
  (`ui/src/plugin-live.ts`) and a terminal view (`cli-view`) on the same queries, a list form
  (`profiles(accounts)` in a live query: a miss is null at its place,
  `client-plugin/src/query.rs:183-188`; the plugin's CALL of the same name, which other apps'
  plugins use, still answers a miss as an empty profile until a follow-up aligns it), the field `permission(what)` and the method
  `request_permission(what, why)`. Its page prepares its queries with a Vite plugin of its own
  (`ui/pql-prepared.vite.ts`), which is interim. Its walks: `ui/e2e/live.mjs` (the page) and
  `ui/e2e/terminal.mjs` (the terminal view beside the open page, a change each way).
- **Page build.** The build step
  `psibase_page_queries` (`web-apps.cmake`), the workspace package for the run time
  (`packages/psio-pql-runtime`, imported as `psio/pql-runtime`) and the example
  `tools/page-queries-example`. No app's page uses the step yet.
- **Gaps:** `Mutation` and `Subscription` roots (intents are methods a page calls, in
  JSON); the caller class of a field refused by the broker (Profiles decides it inside the
  plugin); a field resolved from another app's plugin; typed cursors in the pinned PSIO (gofractally/psio#31: not
  established); any app but Profiles. Most plugins still send
  query text and read JSON (`host.query`).

## Evidence

- **Evidence in a transaction:**
  `host.submit_with` and its bounds in the runtime; the broker's rules (the host's list of
  an app's verify services, the key verifiers refused, the [rules for shared transactions](evidence.md)) with
  tests; `clpsi` reads the list from `packages` and `auth-delg`, puts the claims after
  the key's claim and the proofs after the signature, and says what a transaction carried;
  `packages/deprecated/EthBridge/tests/evidence_test.py` (out of the build with the bridge) publishes an ETH bridge deposit with its proof from a
  client plugin against a node. _The browser host's side:_ `supervisor.wasm`
  exports `host_lists_verifiers` and `set_verifiers` and hands the host call `verifiers`
  (`{"app"}`) and a submit's `evidence` to the host as JSON; the host reads the list from
  the chain with nothing of the plugin's (`host/verifiers.ts`, the terminal's rule and
  requests: `accounts` `getAccount`, `auth-delg` `owner`, `packages` `installed`, the auth
  services and the owners now), answers the
  broker, and THE CHECK reads it again at each of its three places (the host, the frame of
  the page that asked, the signing frame's side) and treats a transaction with evidence as a
  case of its own ([eligible actions](evidence.md), never under `submit_under`, never asked about,
  the bounds again). The signing frame's side adds each checked piece through the legacy
  `transact` plugin's `add-evidence` and compares what is pushed with what was checked,
  claims and proofs included; the key claim in front must be the key the vault signed
  with and its proof the signature it made, and a transaction with evidence always has it.
  _Limits there:_ the [browser proof limits](evidence.md) apply; an account that signs with no
  key sends no evidence, and one that signs with anything but one key cannot use the host;
  and the list is kept by the broker until the host ends (the terminal forgets it when the
  app's module changes; the check's own reads are of the moment). A plugin can send a host
  call named `verifiers` itself: all it obtains is a new read of its own app's list (the
  app is the broker's stamp, never an argument; one read at a time for an app).
  `e2e/client-host.mjs` reads the pushed claims and proofs from the bytes, and with the
  test service `VerifyMirror` (`packages/psibase_tests`, a service carrying the verify
  flag) deployed on the test app's account it shows a transaction with evidence APPLIED
  through the browser host and a wrong proof refused by the chain.

The runtime checks `submit_with` in `rust/psibase_client_plugin/src/host.rs`.
The browser path spans `rust/psibase_broker/src/wasm.rs`, `host/verifiers.ts`,
`host/consent.ts` and `packages/system/Transact/plugin/shared/open_tx_table.rs`.
