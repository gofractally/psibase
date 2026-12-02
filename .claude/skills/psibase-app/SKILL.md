---
name: psibase-app
description: Build or change a psibase app (an on-chain service, its query service, its browser plugin, and its React UI) so that it follows the project's one pattern. Use when creating a new package under packages/, adding actions, tables, queries, plugin functions or UI screens to an existing one, reviewing such a change, or answering how a call gets from a page to the chain.
---

# Building a psibase app

The pattern is documented for people in two pages. **Read both before writing code**; this file only adds how to work.

- `doc/src/development/apps/README.md`: the four parts, the rules, code for each part, the checklist.
- `doc/src/development/apps/call-flows.md`: how a call travels, the async direction, known limits.

## Where the client side is going: read this first if you touch plugins, the supervisor, a UI's data path, or `clpsi`

`doc/src/specifications/app-architecture/client-plugins.md` is the owner's design for the client side (decided 2026-12-01, partly built) and wins over this file and the two guide pages where they disagree. In short: an app ships one `/client-plugin.wasm` (a live, never-blocking state machine written as async Rust with psio-packed messages; its API is the UI) and one view per kind of client; every message crosses the broker (`supervisor.wasm`); keys are in a vault only the broker reaches; every list is a connection; a request about another app's data is shown by that app's own view. Rules 4 and 5 below ("nothing in memory between calls", "no `async`") describe the LEGACY per-call `/plugin.wasm` and are the opposite of the rule for a client plugin. Nothing new may depend on synchronous XHR. Do not "fix" client-plugin code toward the legacy rules, and do not model a new client plugin on a legacy plugin: copy from `packages/user/Tokens2/client-plugin`, `rust/psibase_client_plugin` and `rust/clpsi`. Keep that page's "What is built" section current when you land work on it.

## Copy from these, not from elsewhere

| For | Read |
|---|---|
| A complete Rust app | `packages/user/Fractals/` (service, query-service, plugin, ui) |
| Typed plugin results, trust levels with whitelists, native plugin tests, a C++ mirror header | `packages/user/Tokens/` |
| A C++ service with a Rust plugin | `packages/user/Invite/` |
| A UI that calls only its own plugin, with typed hooks | `packages/user/Homepage/ui/`, `packages/user/Config/ui/` |
| Shared UI code | `packages/shared-ui/` (`lib/plugins`, `lib/graphql/graphql-auth.ts`, `hooks/plugin-function`) |

**Do not model new work on** `Exchange`, `Favor`, `BtcBridge`, `EthBridge`, `Signing`, `Tokens/ui`, `Evaluations/plugin`, or `package-templates/basic-01`. They predate or depart from the pattern (JSON-text plugin functions, REST query services, stand-alone UI builds, the older trust macros). The same goes for any plugin that uses `define_trust!` or calls `add_action_to_transaction` directly.

Some pages of the book are out of date: anything showing `#[derive(Pack, Unpack, ToSchema)]` or the word fracpack describes removed code. Use the `psio::` derives shown in the guide.

## The rules, in one place

1. State changes only through service actions. Query services never write. UIs never build transactions.
2. A UI calls only its own plugin. It never calls another app's plugin and never fetches another service's address.
3. Logic lives in the plugin; the UI is the view.
4. Plugins keep nothing in memory between calls. One call is one transaction. Calls do not overlap.
5. Plugin code is written as straight-line synchronous calls. Do not add `async` to plugin Rust or WIT.
6. Every exported plugin function has `#[psibase_plugin::authorized(Level)]`, and its capability is described in `TrustConfig` in words a user would recognise.
7. Plugin functions take and return typed values. Account names and decimal amounts are strings. No JSON text, except `authorized.graphql`. A list of numbers (`list<u32>`, `list<u8>`) reaches the page as a typed array (`Uint32Array`, `Uint8Array`), not an array: the page's schema has to accept one, and a unit test should feed it one, because only a browser run shows the difference otherwise.
8. Reads are served by a GraphQL query service on the `<service>+1` account. Lists are connections. Every query is bounded.
9. A private query checks only that the request's user is the user asked about. What another app may learn is decided by the owning app's plugin, which returns the least that serves.
10. A hand-written mirror of a service interface (Rust under `rust/psibase/src/services/`, C++ under `include/services/`) is always added together with its schema test (`verify_schema`, `CHECK_SCHEMA`).
11. An action service is designed to run in one 64 KiB page of memory. See [One page](#one-page).
12. A page that has a query's result and then receives the service's events, in order, can compute what the same query would return now, without asking again. See [Events that keep a query in sync](#events-that-keep-a-query-in-sync).
13. Every event states who may read it: public, or a list of at most 64 accounts. A UI event always has readers; only a history event may have none. An event carries only what every one of its readers may see, so an action that changes things with different readers emits one event for each group of readers. History and UI events together cover every change a query can show, and no change is reported twice to the same reader.

Rules 11 to 13 are newer than the two guide pages and win where they disagree (the guide's "nothing is pushed", and its checklist line asking for events only where a history view needs them).

## One page

The target is the action service, not the query service or the plugin. Some services cannot meet it; aiming for it is what keeps a service small and its inputs bounded. Stack, constants and heap all share the 64 KiB.

- **Bound every input.** Each string, list and blob argument has a stated maximum, checked before anything is allocated from it. Add up the largest action: its packed arguments, plus every packed call it makes while the arguments are still held.
- **Do not carry large data through.** A service that receives a blob and passes it to another service holds it twice. Have the caller send it to the service that stores it, and take a hash or a path instead.
- **Never collect a table.** Walk an index and act on each row; do not build a `Vec` of rows. A loop over rows needs a stated bound, or it is split across actions.
- **Keep constants small.** Error text and `format!` are stored in the page and pull in the formatting code. In action paths use short fixed messages; do not format amounts or build prose for memos and events.
- **Keep the stack shallow.** No recursion, no large arrays or records by value on the stack.

No build setting selects the one-page layout yet, so do not add linker flags yourself. Report the numbers instead (see [Check your work](#check-your-work)), and if the service cannot fit, say which input or feature prevents it.

## Events that keep a query in sync

Design the queries and the events together. For each field a query returns, list every action that can change it, then make sure an event tells the page exactly how.

- **No silent change.** Every action that changes anything a query returns emits an event. That includes settings, creating and deleting empty records, and one-time configuration.
- **An event is enough on its own.** It names the exact record that changed, with its whole key (for example account, token, sub-account and counterparty, not just the account), and gives the new value or the exact change. The page must not need another read, and must never have to guess which of several records was meant.
- **Typed fields, not text.** Amounts are the stored integer type, never a formatted decimal string. Flags, names and ids are fields. Nothing a page must act on is put in a memo or a sentence.
- **One event type per kind of change.** Do not fold different changes into one event with an `action` string that the reader must switch on when the changes touch different records.
- **Audience equals query access.** The readers of an event are exactly the accounts whose query results it changes. Leave one out and their page goes stale; add one and you have disclosed something the query would have refused. A forgotten audience must never turn into public.
- **A UI event is never to nobody.** It is not stored, so one that is delivered to no one did nothing. Emitting one is a mistake in the service; find the reader or drop the event.
- **A history event may be to nobody.** It is stored, and the query that reads it later decides who may see it. It is then not streamed to anyone, so if the change it records shows in a live query, something that is streamed must report it too.
- **Group changes by reader before choosing events.** For each table (or field, if a row mixes them) write down who may read it. For each action, group what it changes by that reader set and emit one event per group, carrying only that group's data. A burn changes a private balance and a public supply: one event to the account with the amount, one public event with the new totals.
- **Share an event only when its whole content is shared.** A transfer can be one event to both parties, because each may know the amount moved. It must carry the amount, not the new balances: a new balance belongs to one reader only.
- **Each event updates rows of one reader set.** A reader who receives two events for one action (the private one and the public one) must be able to apply both without counting anything twice.
- **A reader who gains access has missed the past.** When an action adds someone to a row's readers (a first balance of a token whose details only holders may see), every earlier event about that row went by without them. Emit a notice to that account alone carrying the row's current values (`tokenNotice(token, precision, flags, iconHash)`), with absolute values so that receiving it twice is harmless. This matters only when the row is not public; a public row can be fetched by the page when it first sees the id.
- **A change for a large group is a public, opaque notice.** "Everyone who holds token T" does not fit an audience of 64 accounts. When a non-public row with many readers changes, emit a public event that says only what to fetch again (an id or a tag a member recognises), never the new values. A member who cares fetches the row through the query, which is where access is checked; everyone else learns only that something changed. Such a notice is not applied to the state: it is the one case where the page asks again. Give it its own event type, and do not use it for a row whose readers fit in an audience. Use it sparingly: every notice makes every interested member ask again, which is polling under another name. It suits changes that are rare (a token's flags, its icon), not ones that happen with every action.
- **For frequent changes to a large group: a group audience** (a proposal for the event system, not built; ask before designing around it). The group has a symmetric key kept in the service's state. The query that admits a member returns the key, and so can the notice sent to an account when it joins. The service emits the event in plain text and gives the group's key as the audience, in place of a list of accounts. (In this scheme public is the same form with key zero. It must still be something a service writes on purpose: an empty audience never means public.) The node, on the thread that serves sockets and not the one that runs the chain, encrypts the data to that key and sends it to everyone subscribed; members decrypt and apply it like any other event, and nobody asks again. The service runs no cipher, and a node that serves no pages does no encryption. Know what this is and is not:
  - It hides the data from other readers of the API and the stream, which is the same line the query draws. It hides nothing from a node operator: the key is in chain state and the event passes through the node in plain text. A node is expected to hold that text only until it has been sent, as with any UI event.
  - The node never needs to know who the members are. Admission is decided once, by the query that hands out the key.
  - A member who leaves still holds the key. Changing it means every remaining member must fetch the new one, by an opaque notice. Change it only when what a former member could read afterwards matters, and never on every departure of a group whose membership churns.
  - A member who joins can read whatever they recorded before joining, unless the key is changed then too.
  - Everyone sees that the group changed, when, and roughly how much.
- **Public events cannot be filtered by key.** A subscription selects a service and event types, not a token or a market. Give a frequent public change its own event type so that only pages that show it subscribe, and keep it small.
- **Emit in the order the state changes.** A reader applying events one at a time must never pass through a state the service was never in (a balance below zero, a record debited before it was credited).
- **Queries read only what events report.** A field computed from the service's own tables is fine. A field read from another service (an owner held as an NFT, a symbol, a stored file's hash) stays in sync only through that service's events: say so next to the field, or keep the value in your own table and emit your own event. No field may depend on the time or the block of the query.
- **History or UI.** A history event is something a person actually sees and that must still be there after the page is loaded again: a transfer, a mint, an offer made or accepted. It is the record. A UI event exists only to keep a query's answer current on a page that is open: new totals, a changed setting, a changed icon. If nobody would look for it in a list tomorrow, it is a UI event. Never emit both for one change.
- **A UI event is never stored.** It is streamed to the connections that are live when it happens and then it is gone. Nothing may depend on reading one later: whatever it reports must already be in a table, where the query finds it. A node that keeps UI events is weakening the chain's privacy; that is for test chains and debugging only, so never design a feature, a recovery path or a test fixture that needs it.
- **A result knows its block.** A query result carries the block it was read at, and the page applies the events of later blocks only. Events arrive a block at a time, in the order they were emitted.
- **Stay inside the limits.** An audience is at most 64 accounts, which is deliberate: it bounds how far one event can be broadcast. A list is for the few people an event concerns; beyond that it is a group. An event's data is bounded too, and a service has at most 56 event types across all kinds; the numbers are in `psibase/UiEvent.hpp`.

The design is gofractally/psibase#2311: read it before designing events. It is being built on the `claude/ui-events` branch (`emitEvent`, `psibase/UiEvent.hpp`, the `x-events` socket service). Check what the tree you are working in has before relying on any of it: where the Rust SDK declares history and merkle events only, design to these rules, emit as history events anything that would be a UI event and say which ones they are, and leave the UI refetching as the guide describes. Do not invent a subscription mechanism.

`packages/user/Tokens/` is not a model for events. Its amounts are strings, its three events are told apart by an `action` string, several actions emit nothing (`setUserConf`, `setBalConf`, `createSub`, `deleteSub`), and a recall does not say which balance it took from.

## How to work

**Before writing.** Say which of the four parts the change touches and why. A new piece of state needs all four: table and action, a query, a plugin function, a screen. Decide the trust level of each new plugin function and say what the user would be told. For each new or changed action, write down its largest input and the event it emits; for each query field, the events that change it.

**Order.** Service and tables, then the query service, then the plugin (WIT first, then Rust), then the UI. Each layer depends only on the ones before it.

**New package.** Create the layout in the guide, then register it in three places: `packages/user/Cargo.toml` (each crate), `packages/package.json` (the UI), and the root `CMakeLists.txt` (`cargo_psibase_package`, and the package lists that should include it).

**Changing a deployed service.** Never renumber a table, reorder its keys, or change a stored record's layout without a migration action. Ask before changing an action's signature: every mirror, plugin and UI that uses it changes with it.

**Using another app.** Import its plugin in your plugin's `impl.wit` and `Cargo.toml`, call it from your plugin, and return a typed result of your own. Expect a permission prompt the first time, which abandons the call; the UI must make repeating the action natural.

**When the pattern does not cover something** (a local development loop for the UI, run-time plugin linking, WebSockets, delivering events to a page): say so and ask. Do not invent a mechanism, and do not reach around the plugin with a direct fetch.

## Check your work

- `cargo psibase test` in the package, with a test for each new action, including one that the wrong sender is refused.
- A replay test for each query: take its result, run actions that change it, apply the emitted events in order with a function that reads nothing else, and compare with a fresh result. Cover every action that can change the query. If the test harness cannot read the events, say so rather than skipping the test silently.
- For the action service's wasm, report the memory it declares, where its constants end, and its stack size (`wasm-objdump -x -j Memory`, `-j Data`, `-j Global`), and the size of its largest action as added up under [One page](#one-page).
- Native `#[cfg(test)]` tests for plugin logic that does not touch the host.
- The UI builds with no type or lint errors (`yarn build` in `ui/`).
- Go through the checklist at the end of the guide and report any item you could not meet, with the reason.
- State what you ran and what you did not. A plugin or UI that was built but never run in a browser has not been tested.
