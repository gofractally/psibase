---
name: psibase-app
description: Build or change a psibase app (an on-chain service, its query service, its client plugin, and its views - a page and a terminal view) so that it follows the project's one pattern. Use when creating a new package under packages/, adding actions, tables, events, queries, plugin fields or intents, or screens to an existing one, reviewing such a change, or answering how a call gets from a page to the chain.
---

# Building a psibase app

An app is four parts: a service, its query service, its client plugin, and its views (a page and a terminal view). This file says how to work; the rules of the client side, each with its source, are in the `psibase-client-state` skill (`.claude/skills/psibase-client-state/SKILL.md`). **Read that skill before you touch a plugin, a page, an event or a query.**

## The client side in one paragraph

Unidirectional data flow with a normalized client store and live queries. The client plugin (`/client/client-plugin.wasm`, async Rust that never blocks) is the store. The service's UI events keep it current. A view declares what it needs as a query prepared at build time, and is answered again when the answer changes; it sends intents back and keeps no logic and no words. An app is on the model only when it has both halves: view <-> plugin (live queries) and chain -> plugin (events, folded). The plugin's interface is a schema: `Query` (live), `Mutation` (intents), `Subscription` (the plugin's events). Decided 2026-12-17, gofractally/psibase#2583; the transport is built, the rest partly: `psibase-client-state` rules 26 to 40 say what is built, with file and line.

`doc/src/specifications/app-architecture/client-plugins.md` is the design of the hosts, the broker and the vault (decided 2026-12-01). It predates live queries and does not describe them; #2583 extends it. Keep its "What is built" section current when you land work on it.

**Old-style plugins are being removed.** An old-style plugin is a `plugin/` crate with WIT files, served as `/plugin.wasm` and run through the in-browser translator. gofractally/psibase#2585 is the inventory and the order: the dead ones first (owner, board reply, 2026-12-17: "Delete all eight."), then each app's in the landing that moves its page; Workshop and Packages stay as they are for now and no new code depends on them. **A new app never adds a `plugin/` WIT crate**, and nothing new may depend on synchronous XHR. The two guide pages, `doc/src/development/apps/README.md` and `call-flows.md`, describe the old-style plugin and UI: use them for the service and the query service only.

The numbered rules in THIS file were written by a session from code it read (commit `79e10ee813`, a draft for review) and are not the owner's unless a line says so.

## Copy from these, not from elsewhere

Profiles is the first app on the model. It is on the Profiles branch at `243cf76d99` (published as `claude/profiles-live`), not on `bytemaster/head` yet; every path in this table is of that branch, under `packages/user/Profiles/`. Tokens follows (#2583, order of work) and is not converted: do not copy its page or plugin as the pattern yet. Its interface changed on this base (#2582: no `symbol` service; a token is `issuer.name`).

| For | Read (Profiles branch 243cf76d99) |
|---|---|
| A page's live queries | `ui/src/plugin-live.ts` (`plugin.live(...)` at `:65`), `ui/src/hooks.ts` with `hooks-live.ts` and `hooks-dummy.ts`, `ui/src/queries/*.graphql` |
| A page that is a view only | `ui/src/page.ts` |
| A page's tests on recorded bytes | `ui/src/plugin-live.test.ts`, `ui/src/fixtures/*.bin` |
| The plugin's schema | `client-plugin/api/schema.graphql`, `client-plugin/api/src/live.rs` |
| The plugin: `live`, intents, pending | `client-plugin/src/lib.rs` (`live` at `:593`, `export!` with `contract: 2` at `:898`), `client-plugin/src/query.rs` |
| The fold of the service's event, and `followed` | `client-plugin/src/picture.rs:645-650`, `:193-201`. Not a pattern for storing an image: that moves into Files |
| A UI event with bounded text | `core/src/lib.rs:53-80` (`ProfilesUi::Changed`, `BoundedString` members, `MAX_CHANGED_DATA` at `:27`), emitted in `service/src/lib.rs:144-151` |
| The terminal view | `cli-view/src/lib.rs` (`live::watch` at `:96`), `model.rs`, `queries.rs` (`pql_query!`) |
| The tests and the walks | `ctest -R 'Profiles-client-tests|Profiles-ui-tests'`; `ui/e2e/live.mjs` (the page), `ui/e2e/terminal.mjs` (the terminal view beside the page) |

Preparing a page's queries: The page build step and its run time are on this base (they came with the train, `a822760a17`): `psibase_page_queries` (`web-apps.cmake:266`), the workspace package `packages/psio-pql-runtime` (its npm name is `psio`; a page imports `psio/pql-runtime`), and the example `tools/page-queries-example`; `doc/src/development/front-ends/README.md`, "Prepared queries", says how to use them. Use that. Profiles still uses a Vite plugin of its own, `ui/pql-prepared.vite.ts`, which is INTERIM: do not copy it. The Accounts and auth-service pages are built the same way as Profiles (relayed as the owner's word to the Profiles session, 2026-12-17).

A Rust service with its query service: `packages/user/Escrow/service` and `query-service` (its `plugin` and `ui` are old-style). The runtime: `rust/psibase_client_plugin` (`src/live.rs`, `src/host.rs`).

**Do not model new work on** any `plugin/` crate (WIT, `psibase_plugin`, `#[authorized(Level)]`, `define_trust!`, `add_action_to_transaction`), on a page that calls one (`packages/shared-ui/lib/plugins`, `hooks/plugin-function`), or on `Exchange`, `Favor`, `Signing`, `Evaluations` or `package-templates/basic-01`. They are the old style or depart from the pattern. A client plugin of contract 1 (a page that calls methods and wires `on(event)` handlers) also predates the model: a session once described it as the new design and the owner corrected it (`project_live_query_proof.md`, a local note).

Some pages of the book are out of date: anything showing `#[derive(Pack, Unpack, ToSchema)]` or the word fracpack describes removed code. Use the `psio::` derives shown in the guide.

## The rules, in one place

1. State changes only through service actions. Query services never write. UIs never build transactions.
2. A view talks only to its own app's client plugin. It never calls another app's plugin, never fetches, and never holds query text.
3. The plugin is the model; a view is the view. A view keeps no logic and no words (`psibase-client-state`, the model paragraph and rule 22j). Pending state is the plugin's (rule 22n).
5. A client plugin is async Rust that never blocks (`psibase-client-state` rule 22h). It reads nothing because time passed and does not call `host::sleep` (rule 31).
6. Who may call a plugin's field or intent is decided from the broker's stamps (sender and origin), never from an argument; what crosses apps follows [Asking another app for something](#asking-another-app-for-something).
7. Plugin functions take and return typed values. The owner (2026-12-14): "service APIs need to be effecient, densly packed, strongly typed... string parsing is inscure, slow, error prone"; "independent fields like {amount + symbol} should probably be a type". No JSON text and no hex between page, host, plugin and node: a query is prepared bytes, an answer is packed bytes read through generated types, and bytes reach the page as a `Uint8Array` (`psibase-client-state` rules 20, 21, 29).
8. Reads are served by a query service on the `<service>+1` account, and to a view by the plugin's live queries. Lists are connections with typed cursors. Every query is bounded, and every lookup by key has a capped list form (`psibase-client-state` rules 35, 36).
9. A private query checks only that the request's user is the user asked about. What another app may learn is decided by the owning app's plugin, which returns the least that serves.
10. A hand-written mirror of a service interface (Rust under `rust/psibase/src/services/`, C++ under `include/services/`) is always added together with its schema test (`verify_schema`, `CHECK_SCHEMA`).
11. An action service is designed to run in one 64 KiB page of memory. See [One page](#one-page).
12. The owner (2026-12-14): "each service is responsible for emitting UI events that allow the client-plugin to transform the state to mirror the on-chain state". See the `psibase-client-state` skill. See [Events that keep a query in sync](#events-that-keep-a-query-in-sync).
13. Every event states who may read it: public, or a list of at most 64 accounts. A UI event always has readers; only a history event may have none. An event carries only what every one of its readers may see, so an action that changes things with different readers emits one event for each group of readers. History and UI events together cover every change a query can show, and no change is reported twice to the same reader.

14. A person is shown by my contact's name, else their profile's name, else the account (#2583). The account name itself follows [Showing an account name](#showing-an-account-name).
15. A table a plugin keeps on the device declares its location: this device, or all devices of this user. There is no default (#2584; NOT BUILT, so today there is one location).

The two guide pages are a session's draft (#2286); where they differ from the owner's words in `psibase-client-state`, the guide is wrong (the guide's "nothing is pushed", its stateless per-call plugins, and its checklist line asking for events only where a history view needs them).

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
- **An event is enough on its own.** It names the exact record that changed, with its whole key (for example account, token, sub-account and counterparty, not just the account), and gives the new value or the exact change. The client plugin must not need another read, and must never have to guess which of several records was meant.
- **Typed fields, not text.** Amounts are the stored integer type, never a formatted decimal string. Flags, names and ids are fields. Nothing a page must act on is put in a memo or a sentence.
- **One event type per kind of change.** Do not fold different changes into one event with an `action` string that the reader must switch on when the changes touch different records.
- **Audience equals query access.** The readers of an event are exactly the accounts whose query results it changes. Leave one out and their page goes stale; add one and you have disclosed something the query would have refused. A forgotten audience must never turn into public.
- **A UI event is never to nobody.** It is not stored, so one that is delivered to no one did nothing. Emitting one is a mistake in the service; find the reader or drop the event.
- **A history event may be to nobody.** It is stored, and the query that reads it later decides who may see it. It is then not streamed to anyone, so if the change it records shows in a live query, something that is streamed must report it too.
- **Group changes by reader before choosing events.** For each table (or field, if a row mixes them) write down who may read it. For each action, group what it changes by that reader set and emit one event per group, carrying only that group's data. A burn changes a private balance and a public supply: one event to the account with the amount, one public event with the new totals.
- **Share an event only when its whole content is shared.** A transfer can be one event to both parties, because each may know the amount moved. It must carry the amount, not the new balances: a new balance belongs to one reader only.
- **Each event updates rows of one reader set.** A reader who receives two events for one action (the private one and the public one) must be able to apply both without counting anything twice.
- **A reader who gains access has missed the past.** When an action adds someone to a row's readers (a first balance of a token whose details only holders may see), every earlier event about that row went by without them. Emit a notice to that account alone carrying the row's current values (`tokenNotice(token, precision, flags, icon)`), with absolute values so that receiving it twice is harmless. This matters only when the row is not public; a public row can be fetched by the page when it first sees the id.
- **A change for a large group is a public, opaque notice.** "Everyone who holds token T" does not fit an audience of 64 accounts. When a non-public row with many readers changes, emit a public event that says only what to fetch again (an id or a tag a member recognises), never the new values. A member who cares fetches the row through the query, which is where access is checked; everyone else learns only that something changed. Such a notice is not applied to the state: it is the one case where the page asks again. Give it its own event type, and do not use it for a row whose readers fit in an audience. Use it sparingly: every notice makes every interested member ask again, which is polling under another name. It suits changes that are rare (a token's flags, its icon), not ones that happen with every action.
- **Public events cannot be filtered by key.** A subscription selects a service and event types, not a token or a market. Give a frequent public change its own event type so that only pages that show it subscribe, and keep it small.
- **Emit in the order the state changes.** A reader applying events one at a time must never pass through a state the service was never in (a balance below zero, a record debited before it was credited).
- **Queries read only what events report.** A field computed from the service's own tables is fine. A field read from another service (an owner held as an NFT, a stored file's hash) stays in sync only through that service's events: say so next to the field, or keep the value in your own table and emit your own event. No field may depend on the time or the block of the query.
- **History or UI.** A history event is something a person actually sees and that must still be there after the page is loaded again: a transfer, a mint, an offer made or accepted. It is the record. A UI event exists only to keep a query's answer current on a page that is open: new totals, a changed setting, a changed icon. If nobody would look for it in a list tomorrow, it is a UI event.
- **A UI event is never stored.** It is streamed to the connections that are live when it happens and then it is gone. Nothing may depend on reading one later: whatever it reports must already be in a table, where the query finds it. A node that keeps UI events is weakening the chain's privacy; that is for test chains and debugging only, so never design a feature, a recovery path or a test fixture that needs it.
- **A result knows its block.** A query result carries the block it was read at, and the client plugin applies the events of later blocks only. Events arrive a block at a time, in the order they were emitted.
- **Stay inside the limits.** An audience is at most 64 accounts, which is deliberate: it bounds how far one event can be broadcast. A list is for the few people an event concerns; beyond that it is a group. An event's data is bounded too, and a service has at most 56 event types across all kinds; the numbers are in `psibase/UiEvent.hpp`.

The design is gofractally/psibase#2311: read it before designing events. A Rust service declares its UI events as one enum under `#[psibase::ui_events]` (`rust/psibase/src/ui_events.rs`); the limits are in `libraries/psibase/common/include/psibase/UiEvent.hpp:63-64` (data at most 2048 bytes, audience at most 64). A plugin follows only its own service's events (`psibase-client-state` rule 30). Do not invent a subscription mechanism.

## Showing an account name

The owner's rule (2 December 2026): **an account name that is referred to is never plain text.** Wherever a view shows the name of an account (a person, an app, a custodian, the signed-in user), in a browser or in the terminal, it is shown the same way everywhere:

- with the `@` mark in front (`@exchange`, `@alice`), which is the indicator that does not depend on colour, and in one distinct style (the shared component in a page; the reserved name colour in the terminal). Never by colour alone.
- whole and exact: never shortened in the middle, never re-cased, never broken across lines; a name too long for its place wraps as a unit or the place grows.
- through ONE function or component per kind of client (the shared-ui component in a React page; one function in a plain page; the terminal's one helper), so no view formats a name by hand.
- as a link where there is something to open: an app's name goes to its site (`https://<account>.<root>`), a trustee's "your account" to its `/account`; a name with nothing to open is styled the same and is not a link.
- only for names the PROGRAM put there. Text a user or another app wrote (a memo, a message) is never scanned for `@words` and styled as an account: that would let a memo impersonate one.
- for the unique account name and nothing else: a display name from a profile is the account's own claim about itself and is never given the `@` or the account style, so the style always means "this is the unique name".
- in a sentence that asks the user to decide something (an approval, a transfer), the name that matters stands out more than the words around it, and is repeated on the button.

## Asking another app for something

This is the owner's flow for one app asking another to act for the user (decided 2026-12-02; the example is the exchange asking the wallet to move the user's tokens). It applies to every request across apps: a payment, a read of private data, a permission. **Use it; do not invent another.** What is built is listed at the end.

**The parts.** `A` is the asking app (the exchange), `O` the owning app (tokens: it owns the user's balances and the rules about them). Each has a client plugin and views. The supervisor (the broker, `supervisor.wasm`) carries every message and stamps each one with who sent it and which app's view started the chain of requests; a plugin never learns that from the caller's own words.

**The flow.**

1. `A`'s plugin asks `O`'s plugin through the supervisor for exactly what it wants done (for a payment: token, amount, where to, and optionally "may I do this without asking in future"). `A` never builds an action of `O`'s service itself.
2. `O`'s plugin consults ITS rules for this user and this asking app (the app as the supervisor stamped it).
   - **A permission that covers the request exists:** `O`'s plugin adds its own action to the transaction `A` is building (the supervisor's shared transaction) and answers yes. Go to step 7.
   - **None exists:** `O`'s plugin stores a record of the request in its own table (who asked, as stamped; the user; exactly what was asked; whether a standing permission was asked for; where to return; when it was made) under a new one-time id that cannot be guessed, and REFUSES with the kind `needs-user` and that id. Nothing is added to any transaction.
3. The supervisor returns the refusal to `A`'s plugin, and `A`'s view tells the user plainly what happens next: "you are about to be taken to the wallet to approve this transfer". `A` keeps what the user had entered (a draft) so nothing is lost by leaving.
   **Under the dock, which is how apps run, steps 3, 4 and 6 are Home's:** see "Under the home dock" below; no page navigates and `A`'s call is held. **For a page on a host of its own in a browser:** `O`'s `host.present` is answered "not shown" for every request that another app's page started, so the refusal with its id comes back to `A`'s page at once and nothing is held (the user is looking at `A`'s tab). Open pages of `O` are told that a request waits, as a hint (the event `host:request-waiting` with `O`'s own route, the id, and who asked as the supervisor stamped it); a page may say so and must not navigate on it. Bringing `O`'s page to the front from `A`'s is not built. `O`'s plugin does nothing different under either host: it awaits `present`, then refuses; the difference is only in what `present` answers.
4. `A` sends the user to `O`'s own view with the id and nothing else that matters: for a page on a host of its own, a navigation to `O`'s approval page (`https://<O>.<root>/approve.html?request=<id>&user=<account>`: a small document of its own that loads only the host, not the app's whole page; write the `.html`, since a path without a dot is answered with the app's single page); in the terminal the supervisor brings `O`'s view to the front (`host.present`). **What `O` shows comes from the record its plugin stored, never from the address.**
5. `O`'s view looks the id up through its own plugin. If the record is there, is this user's, and is not used or expired, it shows who is asking (the stamped app) and exactly what, and the user approves or declines: once, or as a standing permission with limits the USER chooses. The decision is saved by `O`'s plugin in its own settings, and nowhere else: a standing permission is `O`'s plugin's own row, `O`'s plugin decides from it each time, and the host keeps no record of one (the owner, 2026-12-16: the Supervisor does not track standing permissions; the client plugin does, and though it reads and writes its saved state through the host, the decision is always the plugin's). A later transaction is signed without asking on `O`'s plugin's word.
6. `O`'s view returns the user to `A`: `O`'s plugin calls `host.dismiss` (the dock takes the approval page down; the terminal goes back); a page on a host of its own navigates to the return address in the RECORD.
7. `A` asks again through the supervisor, the same request. `O`'s plugin now finds the permission, adds its action to the transaction `A` is building, and answers yes. `A` adds its own actions and submits ONE transaction: the transfer and what it pays for are applied together or not at all.

**Under the home dock (the default experience; the owner, 2026-12-08).** Apps run as frames of the trusted page `home.<root>`, with the dock on the left. The flow above is the same, and steps 3, 4 and 6 lose their redirects. The owner's words: "in root home.app then home just loads token iframe on top and there are no redirects through bridge and back." As built (code facts): when `O`'s plugin calls `host::present` for a request that `A`'s docked page started, the supervisor tells the dock `dock-present` on `A`'s channel and holds `A`'s call (`packages/user/Supervisor/ui/src/host/host.ts:1344-1361` at `243cf76d99`: the docked branch, `dock-present` sent at `:1359`; the branch for a page on a host of its own, never presented, is `:1362-1384`). The dock puts `O`'s own approval page, `https://<O>.<root>/approve.html?request=<id>&user=<account>`, in a slot of its own on top; the address is the dock's, built from the supervisor's word, and nothing a page said is in it. The dock draws the bar over it (whose page it is, and who asked) and nothing inside: the question is `O`'s (`packages/user/Home/ui/src/main.ts:3482-3496`). When `O`'s plugin says the decision is made (`dismiss`; the supervisor sends `dock-dismiss`, `host.ts:1421-1430`), the page comes down and the held call is answered. If the person closes it, the dock says `undecided`; the supervisor only relays that close and keeps no decision of its own, and the call that waited is answered with `O`'s PLUGIN's own refusal (`host.ts:607-617`). One at a time. So a framed page never navigates for this, and `A` does not have to ask again by hand.

**Who navigates (the owner, 2026-12-08).** "in home/iframe approach wallet never navigates only communicates via the home supervisor... in independent page, supervisor tells wallet (tokens gui, level) to redirect". So: under home NO app page navigates, ever; every hand-over between apps is a message through home's supervisor, and home changes which frame is shown. On pages of their own, a page navigates only because the SUPERVISOR told that top-level page to (to `O`'s approval view, and from `O` back to the return address in the record); a page does not decide a cross-app navigation by itself, and never navigates to an address another page or plugin handed it.

**Nobody but `O` asks about `O`'s actions.** Not the supervisor, not home, not `A`. The owner: "home screen cannot ask the question, it can only bring up the tokens interface so tokens can ask the question." Home's part is to show whose interface is speaking (it draws the app's name) and to switch. Do not design a supervisor-drawn or home-drawn "A wants to do <O's action>" prompt.

**Three mistakes this section exists to stop (each was made on the bridge, 2026-12-08):**

- "The host cannot confirm another app's action, so a confirmation page of the supervisor is needed." No: `O`'s plugin holds the permission, and `O`'s own approval view asks for it.
- "Then do it as two transactions: one on `O`'s page (a deposit), one on `A`'s." No: get the permission first, then ONE transaction that both plugins add to. Funds must not be parked between two presses.
- Building `O`'s action, or anything of the whole transaction, in `A`'s plugin or page. `A` only ever sends `O`'s plugin a message.

**A proof travels the same way.** When `A`'s transaction needs evidence that only `O` can stand behind (the relay's proof of a message from another chain), `A` hands its open transaction to `O`'s plugin, which attaches the evidence for its OWN package's verify service (`SharedTransaction::evidence`, the host's `tx_prove`) and returns what `A` must put in its own action. Attached evidence adds no action, so it needs no question; it cannot share a transaction with another app's ACTION until the host signs a one-time approval.

**The owning app may be signed in as somebody else, or as nobody.** Each app is entered as a user of its own on a device, so arriving at `O`'s view proves nothing about who is using it there. A request belongs to the user `A` was running as when it was made, and it is reviewed and decided AS THAT USER or not at all:

- The address names the user the request was made as (`user=<account>`). It is a HINT and nothing more: `O`'s view checks that it has the form of an account name, compares it with the user it is entered as, and never shows or does anything else on the strength of it.
- The same user: go on.
- Another user, or nobody: if the named account is already connected to `O` on this device, `O` says so in words ("this request was made as alice; the wallet is open as bob") and switches when the user presses, never by itself. If it is NOT connected, `O` does not say the name at all (a link must not make `O` show an account as if it knew it): it offers its ordinary sign-in, which takes no name from an address. Then it continues with the same request. If the user will not switch, the request stays undecided.
- After a switch the RECORD under that user is the only truth: no record for that id there means nothing of a request is shown, and nothing is said about whose it might have been.
- Why the name travels in the address and is not looked up in something the host keeps: a browser may give a frame of the supervisor different storage under each app's page, so what was written under `A`'s page cannot be counted on under `O`'s.
- Nothing of a request is shown, and no decision is saved, under any user but the request's own. A permission granted is that user's permission to `A`, kept in that user's settings.
- In the terminal there is one user for every app of a session, so this case does not arise there.

**An unknown request.** A visit to `O`'s approval or deposit page WITHOUT a record behind it (no id, an id nobody stored, another user's, a used or expired one: a link from anywhere) is the only case where `O` shows its caution ("Read the name before you deposit: <name>. Anyone can make an account with a name close to one you know."). A known request is identified by the supervisor's stamp, not by a name somebody typed.

**Rules for whoever builds either side.**

- The asking app is whoever the supervisor says started the request. Never take it from an argument, a URL or the page.
- The id is random (at least 128 bits), single-use, bound to (chain, user, asking app), and short-lived. It is not a secret that grants anything: it only names a record on this device.
- The address carries the id (and, coming back, at most a hint such as `status=declined`). Amounts, tokens, names and return addresses are read from the record. A hint is never trusted: `A` learns the outcome by asking again.
- The return address is stored when the request is made and must be on `A`'s own origin. `O` never redirects to an address taken from the URL.
- A one-time approval covers exactly the recorded request and is consumed by it. A standing permission is scoped (asking app, kind of action, token, destination) and bounded (per transaction and in total or per period, with an end date), is the user's choice on `O`'s screen whatever `A` asked for, and can be seen and taken back in `O`'s settings.
- A decline is remembered for that request only. `A` must take "no" without asking again in a loop: the user repeats the action if they change their mind.
- `O`'s plugin authors every action of `O`'s service. `A`'s plugin authors only `A`'s.
- Both plugins answer only the callers they mean to: a method that reads or reveals something that is the user's alone checks the stamped sender and the stamped origin first and refuses everybody else in the same words whatever the answer would have been.
- Pending requests are bounded per asking app and expire; a request table is not a place another app can fill.

**Fixed addresses between an app that holds funds and the wallet.** An app that holds tokens for users (a trustee: an exchange, a bridge) and the wallet link to each other at addresses that do not vary by app, so neither needs to know the other's pages:

- `https://<trustee>.<root>/account[?token=<id>]`: "your account at this app": the signed-in user's accounts there and their history in that app's own terms. Every trustee app serves it.
- `https://<wallet>.<root>/token/<id>/<trustee>/<type>[/<tag>]`: "this account in your wallet": one account's balance and its movements.
- `https://<wallet>.<root>/deposit?…` and `/withdraw?…`: a plain link carrying what to move. It has no record behind it, so it is an unknown request and shows the caution; an app that can ask through the supervisor should ask that way instead.
- A trustee app's client plugin answers `account_kinds() -> [(type, name)]` to anybody: the names of the kinds of account it keeps ("Trading balance"). The wallet shows such a name under the app's account name, never larger than it.

**A user's own named accounts.** A user may keep tokens in accounts of their own beside the main balance. The account's name IS the tag of its address in the ledger: UTF-8, 1 to 16 bytes, padded with zero bytes at the end, no zero byte inside, printable characters only, no space first or last, compared exactly. It is not a hash and it is stored nowhere else, so it is there on a new device. A tag that does not read as such text is shown as hex.

**What is built (8 December 2026; the dock's approval slot checked at `243cf76d99`) and what is not.** Built: the dock's approval slot (`dock-present` / `dock-dismiss` / `undecided`, see "Under the home dock"); the supervisor's stamps; `needs-user` with a held request delivered once more; `host.present` / `host.dismiss` in the terminal; in the browser, a request made for another app's page always answered to that page at once with its id, and open pages of the asked app told the hint; a persistent request table and standing permissions in tokens' client plugin (`request_permission`, `request_payment`); the wallet's approval page in the browser, which reads a request by its id (`/approve.html`); `O`'s plugin loaded by the host for a page of `A` when no tab of `O` is open; the host signing under a standing permission on the owning plugin's word (not on WebKit; `host::vouch` / `unvouch` and the host's own record were removed 2026-12-16); the shared transaction (`tx_open` / `tx_add` / `tx_submit`); **a one-time approval the host signs under**: `O`'s plugin adds its action with ITS WORD that the user allowed it (`SharedTransaction::add_allowed`, `Once` or `Standing`), and both hosts then sign `A`'s one transaction with no question (gofractally/psibase#2463; the rule and what it rests on are in `packages/user/Supervisor/SHARED-TRANSACTION.md`); the wallet's `/deposit` and `/withdraw` pages (reached by a plain link with the caution always shown). An action `O`'s plugin adds WITHOUT that word is still asked about by the terminal and refused by a browser, so say the word only at a line that has just used up an approval or counted a permission, and add that line to the list in `rust/psibase_broker/tests/allowed_sites.rs`. NOT built: the exchange asking this way (its page links to `/deposit` today); the bridge asking this way (its plugin still calls the wallet's `deposit_into`, which says no word and is to be removed); the flow on WebKit for an app on a host of its own (the approval saved under `O`'s page is not found under `A`'s: the home dock is the path that should work there, not yet confirmed on Safari); the host telling a page where to go (see "Who navigates"); the transaction's id in a browser's answer (it is empty). Until they are, say so in what you build and do not fake the flow with a link that carries the amounts.

## How to work

**Before writing.** Say which of the four parts the change touches and why. A new piece of state needs all of: table and action, the UI event that reports the change, a query-service field, a field of the plugin's schema with the fold that keeps it current, and its place in the page and in the terminal view. For each new or changed action, write down its largest input and the event it emits; for each query field, the events that change it; for each plugin field, where its value comes from (the service, derived, or another app's plugin) and who may select it.

**Order.** Service, tables and UI events; then the query service; then the client plugin (its schema first, then the fold of the events, then `live` and the intents); then the page and the terminal view, with their queries prepared against the plugin's schema. Each layer depends only on the ones before it. (Working practice.)

**New package.** Create the layout in the guide, then register it: `packages/user/Cargo.toml` (each crate), the root `package.json` (the UI), and the root `CMakeLists.txt` (`cargo_psibase_package`, the package lists that should include it, `CLIENT_PLUGIN_APPS` at `:687` and `CLI_VIEW_APPS` at `:725`). Follow Profiles' layout (`client-plugin/`, `client-plugin/api/`, `core/`, `cli-view/`, `ui/`), not the guide's `plugin/`.

**Changing a deployed service.** Never renumber a table, reorder its keys, or change a stored record's layout without a migration action. Ask before changing an action's signature: every mirror, plugin and UI that uses it changes with it.

**Using another app.** Your plugin asks that app's client plugin through the broker: a call, or a live query on it with `live::watch` (`psibase-client-state` rule 27), batched where a page shows many rows (rule 35). Your view never does. The answer becomes a field of your own plugin's schema. The owning plugin may need the person's permission first: under the dock your call is held while that app asks in its own page. Before you design any step that crosses apps, check it against "Asking another app for something" above, step by step, and say in your plan which plugin decides and where the user is at each step.

**When the pattern does not cover something** (a local development loop for the UI, a `Mutation` or `Subscription` root, a field resolved from another app, WebSockets): say so and ask. Do not invent a mechanism, and do not reach around the plugin with a direct fetch.

## Check your work

- `cargo psibase test` in the package, with a test for each new action, including one that the wrong sender is refused.
- A replay test for each query: take its result, run actions that change it, apply the emitted events in order with a function that reads nothing else, and compare with a fresh result. Cover every action that can change the query. If the test harness cannot read the events, say so rather than skipping the test silently.
- For the action service's wasm, report the memory it declares, where its constants end, and its stack size (`wasm-objdump -x -j Memory`, `-j Data`, `-j Global`), and the size of its largest action as added up under [One page](#one-page).
- The plugin's tests with a played host, and the terminal view's with a played plugin (as `Profiles-client-tests`); the page's unit tests on recorded request and answer bytes (as `Profiles-ui-tests`).
- The client-state audit: `ctest -R '^client-state-audit$'`, and paste your plugin's row. Its checks, as `tools/client-state/README.md` names them: static S1 to S5 from the built packages (text where a type belongs, bytes declared as text, the plugin's imports, a UI event without a bound or over 2,048 bytes; S6 is not built), and dynamic D1 to D10 run by `packages/user/ClientStateAudit` from a scenario your service's tests supply (D1 subsets answered from memory, D2 every account equal to the query service, D3 no repeated read after events, D4 a new instance starts empty, D5 compiled queries only, D6 one subscription, D7 the outsider is sent nothing, D8 events are PSSZ of their declared type, D9 the host's comparison, D10 never answered inside an entry). Without a scenario D1 to D10 are not run: say so.
- A live walk on a running chain: a change made in the terminal view shows in the open page with nothing pressed, and a change made in the page shows in the terminal. Name the one browser engine you walked (Chromium, or WebKit with `WALK_BROWSER=webkit`, as `packages/user/Profiles/ui/e2e/live.mjs` does on the Profiles branch `243cf76d99`). That file is the page half; the terminal half is `packages/user/Profiles/ui/e2e/terminal.mjs`.
- The UI builds with no type or lint errors (`yarn build` in `ui/`).
- Rust is formatted with `tools/check-rustfmt.sh --write` before a commit; the landing call checks it (`rs-test-fmt`).
- State what you ran and what you did not. A plugin or UI that was built but never run in a browser has not been tested.
