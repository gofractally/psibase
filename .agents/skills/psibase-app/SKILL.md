---
name: psibase-app
description: Build, change or review a psibase app (service, query service, client plugin, page or terminal view). Use when creating a package, adding an action, table, query, event, plugin field, intent or screen, making a cross-app request, displaying an account name or tracing a call from page to chain.
---

# Psibase app

An app has four parts:

| Part                                          | What it does                                                                   |
| --------------------------------------------- | ------------------------------------------------------------------------------ |
| Service                                       | Changes state through actions.                                                 |
| Query service on `<service>+1`                | Answers queries.                                                               |
| Client plugin at `/client/client-plugin.wasm` | Holds client state, makes decisions, supplies wording and builds transactions. |
| Views: a page and a terminal view             | Display the plugin's answers and send it intents.                              |

Data moves one way: intent → plugin → action → service → UI event → plugin → live query → view.

**Load [psibase-client-state](../psibase-client-state/SKILL.md) before working on a plugin, view, event or query.**

Read the references that apply:

| When                                                                                              | Read                                                      |
| ------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Any step involves another app, including a payment, permission, private read or joint transaction | [asking-another-app.md](references/asking-another-app.md) |
| A view shows an account or a person                                                               | [account-names.md](references/account-names.md)           |
| You add or change an action in a service                                                          | [service-memory.md](references/service-memory.md)         |
| The app holds tokens for users or links to the wallet                                             | [wallet-links.md](references/wallet-links.md)             |

For changes to this skill, see [psibase-guidance](../psibase-guidance/SKILL.md).

## Boundaries

- Only service actions change state. Query services never write.
- A view talks only to its own app's client plugin. It never calls another app's plugin, uses fetch or builds transactions.
- The plugin authorizes calls to fields and intents using the sender and origin stamped by the broker, never an argument.
- A private query checks that the requesting user is the subject of the query. The owning app's plugin decides what another app may learn and returns only what that app needs.
- Add a schema test with every hand-written copy of a service interface, in Rust or C++.
- Use a `client-plugin/` crate. Never add a legacy `plugin/` crate or introduce dependencies on legacy plugins or synchronous XHR. When you move an app's page to its client plugin, remove the app's legacy plugin in the same change. Leave Workshop and Packages as they are for now.

If these rules leave a gap, describe it and ask. Do not invent a mechanism or bypass the plugin.

## Copy from

| For                                                       | Read                                                                                                                                                  |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Plugin schema, live queries, event fold and pending state | Profiles' client plugin                                                                                                                               |
| UI event with bounded text                                | Profiles' event declarations and service                                                                                                              |
| React page                                                | AppStore                                                                                                                                              |
| Page without React                                        | [Profiles](../../../packages/user/Profiles/ui/src/main.ts)                                                                                            |
| Terminal view                                             | Profiles                                                                                                                                              |
| Reading another app's data                                | [VirtualServer watching Tokens](../../../packages/system/VirtualServer/client-plugin/src/lib.rs)                                                      |
| Asking another app to act                                 | Bridge's client plugin asking Tokens' client plugin                                                                                                   |
| Rust service and query service                            | Profiles' [service](../../../packages/user/Profiles/service/src/lib.rs) and [query service](../../../packages/user/Profiles/query-service/src/lib.rs) |

Copy only the part named in each row. Other packages and the basic package template may use older patterns:

- A plugin exported without `contract: 2` predates live queries.
- For packaged pages, use [Preparing queries](../psibase-client-state/references/live-queries.md#preparing-queries), not a package's temporary Vite script.
- Images stored in the plugin's picture, as in Profiles, are moving to Files.

Use the book's app overview and call flows only for services and query services. Their plugin and UI sections are outdated. Pages showing fracpack or unqualified packing and schema derives are also outdated. Use the `psio::` derives.

## Steps

Build in dependency order:

### 1. Plan

Identify which of the four parts change and why. List:

- for each new or changed action: its largest input and the events it emits;
- for each query field: every action that can change it;
- for each plugin field: whether the value comes from the service, is derived or comes from another app's plugin, and who may select it;
- for each cross-app step: which plugin decides and where the user is.

For new state, include a table and action, a UI event, a query-service field, a plugin field with its event fold, and a place in both views.

_Done when_ the list covers every action, query field and plugin field in the change.

### 2. Service

Write the tables, actions and UI events. Test each action, including a case that rejects the wrong sender.

In a deployed service, never renumber a table, reorder its keys or change a stored record's layout without a migration action. Ask before changing an action's signature: every mirror, plugin and view that uses it must change too.

_Done when_ every action that changes a query field emits an event describing the change and `cargo psibase test` passes.

### 3. Query service

Implement queries as described in [Reads](../psibase-client-state/SKILL.md#reads) and the [plugin interface reference](../psibase-client-state/references/plugin-interface.md).

_Done when_ every query is bounded and every lookup by key has a list form.

### 4. Client plugin

Write the schema, the event fold, the live queries and the intents, in that order.

_Done when_ the plugin tests pass with a simulated host.

### 5. Views

Write the page and the terminal view against the plugin's schema.

_Done when_ both views show the change using the same plugin fields and intents.

### 6. Register a new package

This step is for user packages built with Psibase. For an app deployed as a folder, see [the app registry](../../../APPS.toml) and [its checks](../../../tools/check-app).

Follow Profiles' layout for the service, query service, shared declarations, client plugin and its API, terminal view and page.

Register the package in these files:

- [packages/user/Cargo.toml](../../../packages/user/Cargo.toml): each crate;
- [package.json](../../../package.json): the UI;
- [web-apps.cmake](../../../web-apps.cmake): the page and its `psibase_page_queries`;
- [CMakeLists.txt](../../../CMakeLists.txt): `cargo_psibase_package`, `CLIENT_PLUGIN_APPS`, `CLI_VIEW_APPS` and every applicable package list.

_Done when_ all four files contain the required entries.

### 7. Verify

- `cargo psibase test` in the package.
- Every check under [Verify](../psibase-client-state/SKILL.md#verify) in `psibase-client-state`.
- The memory report in [service-memory.md](references/service-memory.md) for any new or changed action.
- The page's unit tests with recorded request and answer bytes, as in Profiles.
- The page's build, with no type or lint errors. Use [the page's build definition](../../../web-apps.cmake) for packaged pages.
- [Rust formatting before a commit](../../../README.md#build).

_Done when_ your report marks each check as passed, failed or not run. Report a plugin or page as untested if you built it but never ran it in a browser.
