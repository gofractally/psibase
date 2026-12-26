# Native application guide for service-v1

Use this profile for a Rust action service, read-only query service, Home client plugin and React view. Start with the native configuration tool in an empty project. Choose an unused primary account of 2–12 lowercase ASCII letters and digits beginning with a letter. Avoid Rust keywords, system accounts and test identities. Below, replace `a` with that exact account, including in crate names. The query account is `a+1`.

## Project inputs

Keep the generated Cargo manifests, lock and profile paths intact. Check each Cargo.toml for its available dependencies. Hyphens in package names become underscores in Rust imports. Write these files yourself.

| Path | Required role |
| --- | --- |
| `a_package.rs` | Publicly re-export both service crates `a` and `r_a`. |
| `shared/a_types.rs` | Crate `a_core`. Shared domain types, UI event enum and public `query` module exporting `Query`. |
| `services/a.rs` | Crate `a`. Public tables and action service. |
| `services/a_query.rs` | Crate `r_a`. HTTP and PQL for `a+1`. |
| `shared/a_api.rs` | Crate `a_client_api`. Plugin interface and public `live` module exporting `Root`. |
| `client/a_plugin.rs` | Plugin implementation, Home dispatch, node reads and transaction construction. |
| `ui/main.tsx`, `ui/index.html` | React entry and matching root element. Use a module script with source `/ui/main.tsx`. |
| `ui/queries/*.graphql` | At least one selection against the client schema. Use unique filename stems. |

Modules can be inline or use a relative `#[path = "..."]` next to the crate root. Declare external services used by components in `pside.json` and include a short `reason` when using the dependencies add or update tool. PsiDE manages `psibase.json` and its security policy. Check SDK contracts with the dependencies tool. Keep generated schemas, Wasm, build scripts and compiled libraries out of source inputs.

## Ledger, events and the two query roots

- Define `pub mod tables` with `#[psibase::service_tables]`. Annotate each persisted row with `#[table(name = "...Table", index = N)]` with a unique, stable index. Mark its key method `#[primary_key]`. Use numbered `#[secondary_key(1)]` methods for additional indexes. Typical row derives include `Clone`, `Debug` and psio's `PsszPack`, `PsszUnpack`, `PsszView`, `ToPsszSchema`, `JsonText`, `Serde`. Expose selected fields through types deriving `psio::GraphqlObject`.
- Annotate the action service module with `#[psibase::service(name = "a", tables = "tables", ui_events = "a_core::Ui")]`. Mark callable functions `#[action]`. With `psibase::*` in scope, use `get_sender()`, table `read()` or `read_write()`, `get_index_pk().get(&key)`, `put(&row)`, and `abort_message` on failure. Validate authorization, current state, input bounds and checked integer arithmetic on every write. Bound returned lists.
- The build requires a UI event schema. Define `Ui` in core using `#[psibase::ui_events]` and distinct `#[bit(N)]` variants with named fields. Emit a small public change or invalidation with `.emit_public()` where appropriate. Keep private data out of public payloads. Include only stable identifiers if the client will refresh.
- The node root must be `a_core::query::Query`. Use `#[psio::graphql_object]` on its impl. One way to avoid a dependency cycle is to store a boxed read trait from core and implement it in the query service. Read the primary service's tables via `a::tables` and `Table::with_service(primary_account)`.
- On the query service use `#[psibase::service(name = "a+1", query = "Query")]` with that root imported. Its `#[action]` named `serveSys` takes `request: HttpRequest`, `socket: Option<i32>`, `user: Option<AccountNumber>` and returns `Option<HttpReply>`. Check the sender is `psibase::services::http_server::SERVICE`. Route through `serve_pql(&request, &root)`, with optional `serve_site(&request, "site")` fallback. Honor the supplied user when filtering private reads.
- The client projection lives in `a_client_api::live::Root`. Annotate its impl with `#[psio::graphql_object(name = "Query")]`. Both schemas must publish a GraphQL type named `Query`. The compiler extracts the two service wrappers, action and event schemas and both query roots. Inspect `schema/node.graphql` for plugin reads and `schema/schema.graphql` for UI selections.

## Home plugin

Use `psibase_client_plugin` (abbreviated `pcp`) and its `interface!` macro in the API crate. Export `SERVICE` as the primary account string and `SCHEMA` as bytes from `include_bytes!("../client-plugin/api/schema.bin")`. Declare `pub trait Api = "a"` inside the macro with ordinary method declarations. Include `login(user: String, service: String, chain: String)`, `pql(query: Vec<u8>) -> Vec<u8>`, `live(query: Vec<u8>) -> psibase_client_plugin::live::Live`, and your typed operations.

Implement the generated `ApiHandler` in the plugin using async methods with `&self` returning `pcp::Result<T>`. Alias the API crate as `api`. In `pcp::export!`, set contract 2, interfaces `[api::api::Tag]`, tables `[]` if unused, and dispatch each `pcp::Incoming` to `api::api_dispatch(&handler, &m.method, &m.body).await` through an async move closure.

Only accept login notifications from `envelope::HOST`. For your own page check `host::origin()`, `host::service()` and `envelope::is_view(&host::sender())`. Get the current account from `host::user()`. An empty user is a guest. Require sign-in for writes and recheck identity after asynchronous operations.

### Read and refresh

Use `psio_pql_macros::pql_query!` with a module name, `schema = "api/node.bin"`, optional `scalars(AccountNumber = psibase::AccountNumber)`, and a node query literal. Build bytes with the generated `Variables` object's `.request()`. For one read await `host::query_as(host::PQL, bytes)`. Decode using the generated module's `read(&bytes)`. Check `Answer::Data` for errors and missing data, `Answer::Refused` and definition changes.

For a signed-in live request use `host::subscribe_pql(bytes)` and await `.next()`. Initialize from `update.answer`. On relevant `update.events`, either reopen the subscription for a fresh snapshot or apply confirmed changes. Use `event_wire::unpack_body`, check the service number and bit index, then `Ui::decode(1u64 << index, data)` with `psibase::UiEvents` in scope. Skip empty heads. Guests can read a public snapshot and keep the live request open until cancellation.

Project the result into `live::Root`. For readable names use `pcp::names::kept::written` inside `kept::worded_now`. Answer the UI's original query with `psio::graphql::service::answer(&root, &query, &Default::default())`. Publish via `pcp::rt::next` with a `psio::to_pssz` encoded `Live` containing `block`, `pending`, `followed` and `answer`. Drop the stream when the session ends.

### Writes and Wallet

For ordinary actions use `host::transaction()`, `.add(method, bytes)`, then `.submit().await`. Pack arguments in declaration order with `psio::to_pssz` on a tuple, including the trailing comma for one element.

For payments alias `tokens_client_api` as `wallet`. Construct `wallet::api::Proxy(Remote::new(wallet::SERVICE))`. Convert exact units with `to_decimal(token, units).await`. Await `host::open_transaction()` and call Wallet's `request_payment` with the handle from `tx.handle()`, token ID, decimal string, source and destination `wallet::Address`, memo, optional standing limits and return path, in that order. Use `Address::own(&name)` for personal balances and `None` for a one-time request. On approval, await shared `tx.add` for the corresponding application action and submit once. On refusal or preparation error await `tx.drop()`.

Enforce payment terms in the service. Inspect `transact::Wrapper::call().getTransaction()` and `get_current_action()`. Decode the associated Tokens transfer with `psio::from_pssz::<tokens::action_structs::transfer>`. Validate ordering, sender, service, method, token, addresses, amount, memo, flags, terms and data. Prevent counting a transfer twice. Check direct settlement with `tokens::Wrapper::call().canReceive` and `tokens::RECEIVE_LANDS`. Validate token identity and precision with `getToken` and `getNamed`. The local fixture uses token 1, issuer and name `psi`, precision 4.

## React and checks

Design for the Home iframe. Home shows the network, app icon, app name and signed-in Psibase account. Begin with task content and controls. Omit duplicate branding and account badges. Keep identities needed for actions, such as payment recipients, and preserve all approval flows.

Import `clientPlugin` from `@psibase/common-lib`. Parameterize it with a method map of `{args, result}` types and `Record<string, never>` for unused notifications. Call `plugin.call(method, args)` with named fields and decimal strings for JSON u64 values. A `page.graphql` file generates `pageQuery` in `./generated/page.pql`. Subscribe through `plugin.live(pageQuery.request(), onItem, onError)`, decode `pageQuery.read(item.answer)`, and handle refusals, definition changes and field errors. On `plugin.onSession` clear stale data and resubscribe. Dispose both listeners on unmount. Home handles sign-in via `account.switchTo`.

Build, inspect generated schemas, typecheck and run the compiled app on the local chain. Test two identities, authorization failures, refresh after writes and cancellation. For payments verify independent before and after balances, including rollback. Report which checks actually ran.

## Data efficiency checks

Use prepared binary PQL and selectable PSSZ fields, typed action arguments and bounded indexed pages. Fetch details on demand. Keep large immutable fields out of frequently rewritten rows. Batch missing records and scope live invalidation to affected subscriptions. Test a minimal projection and a record beyond the first page. Inspect the chain tool's `efficiency` action for response sizes, repeated live answers, row rewrites, scans and event delivery. Check measured inputs and outputs separately. A compressed Wasm size says nothing about query bandwidth or disk writes.
