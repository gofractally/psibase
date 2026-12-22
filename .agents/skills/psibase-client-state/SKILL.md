---
name: psibase-client-state
description: Psibase client state and live queries. Use when working on a client plugin, UI or history events, a query service's schema, data sources for pages or terminal views, the plugin runtime, either host or the broker. Also use before adding a re-read, cache, timer or frame of another app.
---

# Client state

The **picture** is one user's view of one service's state. Each service's client plugin keeps its own picture in memory.

Implement both data flows, including for account and authentication pages:

- **Chain → plugin.** The service streams an event for every change a query can show. The plugin **folds** each event into the picture by applying the change it describes.
- **Plugin → view.** A view opens **live queries**. The plugin answers from the picture and sends a new answer whenever the result changes. The view sends **intents** back to the plugin.

The plugin is the model. Put any logic, wording or state a second view would have to duplicate in the plugin. Keep only view-specific state, such as scroll position or the open tab, in the view.

Read the references that apply:

| When | Read |
|---|---|
| You add or change an event or an action that affects query results | [events.md](references/events.md) |
| You implement or consume live queries in a plugin, page or terminal view | [live-queries.md](references/live-queries.md) |
| You change the browser or terminal host, the broker or the plugin runtime | [host-and-broker.md](references/host-and-broker.md) |

Base new or changed rules on the project owner's agreement or a fact verified in the code, never on an agent's own practice.

*Not built* marks a decision not yet implemented. Follow it as far as the code allows, report what is missing and do not build a workaround.

When implementing the client plugin design, update **What is built** in *Client plugins and their hosts*.

## The picture

- **Use the plugin's linear memory** for changing values under 8 KiB each. This avoids round trips through the broker.
- **Maintain one continuous WebSocket subscription.** A fork, gap, dropped socket, user change or page refresh invalidates the picture. Rebuild it from scratch after any break. Never persist the picture or write plugin code to undo or repair changes.
- *Not built:* after a break, the host should start a fresh plugin and reissue open queries. Today the same instance resubscribes.

Keep these outside the picture:

- **Large static data.** You may cache file and video blobs outside linear memory.
- **Persistent settings.** The broker stores these independently of the chain and keeps them across subscription breaks. Require the caller to choose a location for each persistent table: this device or all of the user's devices. There is no default. Store remembered permissions with their dates on all devices. *Not built:* only one location is available today.

## Reads

- **Ask the node only for new information**, on page load or when the user needs more data, such as older history. Never re-read just to check freshness, even before an action. A new block could change the answer anyway. Re-read only after an [opaque public notice](references/events.md) or when [the node lacks capacity](references/live-queries.md) for a subscription.
- **Track known values by field**, not by query text or bytes. After fetching a first and last name together, answer queries for either from memory.
- **Use the query schema as the contract.** Run the same SDK dispatcher as the query service over the plugin's in-memory data. Never share row types with the query service or mirror its tables in the plugin.
- **Forward the whole query if any field is unknown.** Signal the missing value with `client_picture::miss()` in the resolver. Refresh every field the answer covers.
- **The plugin may prefetch new data its views will need**, such as details of a token it sees for the first time. If an event could cheaply carry the data, change the event instead.
- **Never trigger reads on elapsed time.** Replace polling, plugin retry timers and calls to `host::sleep` with UI events or the host's subscription retry. Leave `host::sleep` itself in place. If a fact has no event, the service must emit one.
- **Prepare all new reads.** Use `host::query_as(host::PQL, …)` and `host::subscribe_pql` instead of the older calls that send text and return JSON.

## The interface

Publish two schemas per app: one for the query service's data and one for the client plugin's entire interface.

- **Schema roots.** Queries expose live reads, mutations express intents and subscriptions carry events from the plugin to its views. *Not built:* the mutation and subscription roots. For now, implement intents as plugin methods.
- **Intents** add actions from the plugin's own service to a transaction. For its own view, the plugin opens and submits the transaction. For another app's plugin, it adds to the caller's open transaction.
- **Queries never prompt.** Check for an existing permission with a query. Request permission or payment with a mutation. Include what you need and why, or the invoice, so the user can decide.
- **Describe each plugin field's source:** the query service, a derived value or another app's plugin. For another app's data, expose the field in your own schema. Your plugin calls the other plugin or opens a live query against it. Your view never does.
- **Declare who may call each field:** the app's own view, another app or anyone. *Not built:* the broker should reject other callers. For now, the plugin checks access.
- **Provide a capped list form for every lookup by key.** Return results in request order, with null at each missing key's position. Batch lookups in other plugins the same way: one request for a page's distinct accounts.
- **Use a connection for every list** and cap the page size. Use the list's typed key as the cursor, never text.
- **Use doc comments as schema descriptions.** Make the schema test fail if any public type or field lacks one, as in AppStore's client plugin.

## Types and bytes

- **Pass packed bytes (PSSZ)** between page, host, broker, plugin and node, including inside Home and the Supervisor. No JSON, decimal text or hex in transit. Convert only at the final display step, in the page itself if it needs a JavaScript object.
- *Not built:* the broker still sends plugin method results to the page as JSON. This affects performance, not correctness. Avoid it in new code without interrupting other work to fix it.
- **Use typed fields** for arguments, results and events. Never send text for a service to parse.
- **Group related fields in one type**, such as an amount and its token. *Not decided:* which types.
- Name a token `issuer.name`. There is no symbol registry.

## Frames

Never embed the supervisor or another app in a frame on an app page. Ask the page's parent, Home, to sign.

## Verify

A test must be able to fail without an API change.

- **Compliance audit.** Run `ctest -R '^client-state-audit$'` and paste the plugin's row into your report. New plugins must pass all checks.
- **Dynamic audit checks.** For every plugin with a picture, add a scenario to the service crate's tests, as in Tokens' picture tests. Verify both conditions:
  1. Run the same query twice, then query subsets of its fields. The repeated answer is identical. The repeat and subsets send nothing to the node and match the query service's answers.
  2. Run the scenario's transactions and apply the service's events. The plugin's answer matches the query service's for every account in the scenario.
- **Replay each query.** Start with its result and run every action that can change it. Apply the emitted events in order using a function that reads nothing else. The result must match a fresh query.
- **Simulated dependencies.** Test the plugin with a simulated host and the terminal view with a simulated plugin, as in Profiles' client tests.
- **Live walk in both directions.** A change in the terminal view must appear on the open page without user input there, and vice versa. Copy Profiles' page and terminal end-to-end tests. Report the browser engine tested (`WALK_BROWSER=webkit` for WebKit).
- **Sizes.** Report the sizes of the service wasm, plugin wasm and largest event. The service's memory budget does not cap code size.

*Done when* your report marks each check as passed, failed or not run.

## Ask first

Ask before relying on any of these undecided points:

- values of 8 KiB or more in the picture;
- when a list counts as present in the picture;
- whether an answer without a live subscription counts as a break;
- persistent tables for anything other than settings;
- how a plugin method accepts a user-entered amount.
