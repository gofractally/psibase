---
name: psibase-app
description: Build or change a psibase app (an on-chain service, its query service, its browser plugin, and its React UI) so that it follows the project's one pattern. Use when creating a new package under packages/, adding actions, tables, queries, plugin functions or UI screens to an existing one, reviewing such a change, or answering how a call gets from a page to the chain.
---

# Building a psibase app

The pattern is documented for people in two pages. **Read both before writing code**; this file only adds how to work.

- `doc/src/development/apps/README.md`: the four parts, the rules, code for each part, the checklist.
- `doc/src/development/apps/call-flows.md`: how a call travels, the async direction, known limits.

## Where the client side is going: read this first if you touch plugins, the supervisor, a UI's data path, or `clpsi`

`doc/src/specifications/app-architecture/client-plugins.md` is the owner's design for the client side (decided 2026-12-01, partly built) and wins over this file and the two guide pages where they disagree. In short: an app ships one `/client-plugin.wasm` (a live, never-blocking state machine written as async Rust with psio-packed messages; its API is the UI) and one view per kind of client; every message crosses the broker (`supervisor.wasm`); keys are in a vault only the broker reaches; every list is a connection; a request about another app's data is shown by that app's own view. Rules 4 and 5 below ("nothing in memory between calls", "no `async`") describe the LEGACY per-call `/plugin.wasm` and are the opposite of the rule for a client plugin. Nothing new may depend on synchronous XHR. Do not "fix" client-plugin code toward the legacy rules, and do not model a new client plugin on a legacy plugin: copy from `packages/user/Tokens/client-plugin`, `rust/psibase_client_plugin` and `rust/clpsi`. Keep that page's "What is built" section current when you land work on it.

## Copy from these, not from elsewhere

| For | Read |
|---|---|
| A complete Rust app | `packages/user/Escrow/` (service, query-service, plugin, ui) |
| Typed plugin results, trust levels with whitelists, native plugin tests, a C++ mirror header | `packages/user/Tokens/` |
| A C++ service with a Rust plugin | `packages/user/Invite/` |
| A UI that calls only its own plugin, with typed hooks | `packages/user/Config/ui/` |
| Shared UI code | `packages/shared-ui/` (`lib/plugins`, `lib/graphql/graphql-auth.ts`, `hooks/plugin-function`) |

**Do not model new work on** `Exchange`, `Favor`, `Signing`, `Evaluations/plugin`, or `package-templates/basic-01`. They predate or depart from the pattern (JSON-text plugin functions, REST query services, stand-alone UI builds, the older trust macros). The same goes for any plugin that uses `define_trust!` or calls `add_action_to_transaction` directly.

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
14. All data is serialized in psio's formats and in nothing else. A stored row, an action's arguments, an event and a message between plugins are **pssz**: a type declared once with the `psio::` derives, with a bound on every string and list. A database key is psio's `key` form. A value whose shape the code that stores it does not know (a free-form document, settings another app defines) is **pjson**. A query is GraphQL, sent as **pql** and answered in pssz (`serve_pql`); JSON text exists only at the edge, for a browser or a tool. Do not pack bytes by hand: no varints, bit fields, delta-coded lists or private layouts, and no JSON text in a row. To make data smaller, change what a row holds (bound its fields, choose narrower integers, put more facts in one row), never how it is encoded. Bytes a user supplies that the service does not interpret (compressed text, a file) are a bounded byte-list field of a pssz record. Where none of the three fits, say so and ask. The formats are described in the design book under psio (pssz, pjson, pql, "Choosing a format").

Rules 11 to 14 are newer than the two guide pages and win where they disagree (the guide's "nothing is pushed", and its checklist line asking for events only where a history view needs them).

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
   **In a browser this is the ONE flow, whether or not a page of `O` is open in some tab:** `O`'s `host.present` is answered "not shown" for every request that another app's page started, so the refusal with its id comes back to `A`'s page at once and nothing is held (the user is looking at `A`'s tab). Open pages of `O` are told that a request waits, as a hint (the event `host:request-waiting` with `O`'s own route, the id, and who asked as the supervisor stamped it); a page may say so and must not navigate on it. Bringing `O`'s page to the front from `A`'s is not built. `O`'s plugin does nothing different under either host: it awaits `present`, then refuses; the difference is only in what `present` answers.
4. `A` sends the user to `O`'s own view with the id and nothing else that matters: in a browser a navigation to `O`'s approval page (`https://<O>.<root>/approve.html?request=<id>&user=<account>`: a small document of its own that loads only the host, not the app's whole page; write the `.html`, since a path without a dot is answered with the app's single page); in the terminal the supervisor brings `O`'s view to the front (`host.present`). **What `O` shows comes from the record its plugin stored, never from the address.**
5. `O`'s view looks the id up through its own plugin. If the record is there, is this user's, and is not used or expired, it shows who is asking (the stamped app) and exactly what, and the user approves or declines: once, or as a standing permission with limits the USER chooses. The decision is saved by `O`'s plugin in its own settings; a standing permission is also told to the host (`host::vouch`), which is what lets a later transaction be signed without asking.
6. `O`'s view returns the user to `A` at the return address in the RECORD (in a browser a navigation back; in the terminal `host.dismiss`).
7. `A` asks again through the supervisor, the same request. `O`'s plugin now finds the permission, adds its action to the transaction `A` is building, and answers yes. `A` adds its own actions and submits ONE transaction: the transfer and what it pays for are applied together or not at all.

**Under the home dock (the default experience; the owner, 2026-12-08).** Apps run as frames of the trusted page `home.<root>`, with the dock on the left; an app on a host of its own is an opt-out that needs a compelling reason. The flow above is the same, and steps 3, 4 and 6 lose their redirects: when `O`'s plugin answers `needs-user`, HOME loads `O`'s frame on top of `A`'s, `O` asks in its own interface, and home takes it away again; `A` then asks again (step 7). The owner's words: "in root home.app then home just loads token iframe on top and there are no redirects through bridge and back." So a framed page never navigates itself for this: it reports the refusal upward and its host decides how `O`'s interface is shown.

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

**What is built (8 December 2026) and what is not.** Built: the supervisor's stamps; `needs-user` with a held request delivered once more; `host.present` / `host.dismiss` in the terminal; in the browser, a request made for another app's page always answered to that page at once with its id, and open pages of the asked app told the hint; a persistent request table and standing permissions in tokens' client plugin (`request_permission`, `request_payment`); the wallet's approval page in the browser, which reads a request by its id (`/approve.html`); `O`'s plugin loaded by the host for a page of `A` when no tab of `O` is open; `host::vouch` / `unvouch` and the host signing under a standing permission (not on WebKit); the shared transaction (`tx_open` / `tx_add` / `tx_submit`); **a one-time approval the host signs under**: `O`'s plugin adds its action with ITS WORD that the user allowed it (`SharedTransaction::add_allowed`, `Once` or `Standing`), and both hosts then sign `A`'s one transaction with no question (gofractally/psibase#2463; the rule and what it rests on are in `packages/user/Supervisor/SHARED-TRANSACTION.md`); the wallet's `/deposit` and `/withdraw` pages (reached by a plain link with the caution always shown). An action `O`'s plugin adds WITHOUT that word is still asked about by the terminal and refused by a browser, so say the word only at a line that has just used up an approval or counted a permission, and add that line to the list in `rust/psibase_broker/tests/allowed_sites.rs`. NOT built: the exchange asking this way (its page links to `/deposit` today); the bridge asking this way (its plugin still calls the wallet's `deposit_into`, which says no word and is to be removed); the flow on WebKit for an app on a host of its own (the approval saved under `O`'s page is not found under `A`'s: the home dock is the path that should work there, not yet confirmed on Safari); the host telling a page where to go (see "Who navigates"); the transaction's id in a browser's answer (it is empty). Until they are, say so in what you build and do not fake the flow with a link that carries the amounts.

## How to work

**Before writing.** Say which of the four parts the change touches and why. A new piece of state needs all four: table and action, a query, a plugin function, a screen. Decide the trust level of each new plugin function and say what the user would be told. For each new or changed action, write down its largest input and the event it emits; for each query field, the events that change it.

**Order.** Service and tables, then the query service, then the plugin (WIT first, then Rust), then the UI. Each layer depends only on the ones before it.

**New package.** Create the layout in the guide, then register it in three places: `packages/user/Cargo.toml` (each crate), `packages/package.json` (the UI), and the root `CMakeLists.txt` (`cargo_psibase_package`, and the package lists that should include it).

**Changing a deployed service.** Never renumber a table, reorder its keys, or change a stored record's layout without a migration action. Ask before changing an action's signature: every mirror, plugin and UI that uses it changes with it.

**Using another app.** Import its plugin in your plugin's `impl.wit` and `Cargo.toml`, call it from your plugin, and return a typed result of your own. Expect a permission prompt the first time, which abandons the call; the UI must make repeating the action natural. Before you design any step that crosses apps, check it against "Asking another app for something" above, step by step, and say in your plan which plugin decides and where the user is at each step.

**When the pattern does not cover something** (a local development loop for the UI, run-time plugin linking, WebSockets, delivering events to a page): say so and ask. Do not invent a mechanism, and do not reach around the plugin with a direct fetch.

## Check your work

- `cargo psibase test` in the package, with a test for each new action, including one that the wrong sender is refused.
- A replay test for each query: take its result, run actions that change it, apply the emitted events in order with a function that reads nothing else, and compare with a fresh result. Cover every action that can change the query. If the test harness cannot read the events, say so rather than skipping the test silently.
- For the action service's wasm, report the memory it declares, where its constants end, and its stack size (`wasm-objdump -x -j Memory`, `-j Data`, `-j Global`), and the size of its largest action as added up under [One page](#one-page).
- Native `#[cfg(test)]` tests for plugin logic that does not touch the host.
- The UI builds with no type or lint errors (`yarn build` in `ui/`).
- Go through the checklist at the end of the guide and report any item you could not meet, with the reason.
- State what you ran and what you did not. A plugin or UI that was built but never run in a browser has not been tested.
