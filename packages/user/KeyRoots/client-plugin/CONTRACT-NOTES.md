# The key roots plugin's live fields

`key-roots`'s client plugin answers two fields as live queries, for the
account's panel in Home: the keys that changed (Home's notice in the user
menu) and the account's published keys (rows of Home's Settings). A view
opens a query once and is answered again when what it selects changes.
Nothing is read because time passed: there is no timer, pause or retry in
the plugin.

## Who may ask

`live(query)` and `refresh()` are for THE DIRECTORY'S OWN VIEW and nobody
else: the request's sender is `key-roots/view` (`is_own_view`, the rule
`changed_keys`, `adopt_key` and `dismiss_key` have always had). Home's dock
asks as that view. An app's plugin, an app's view and another app are
refused with "only the account's own panel opens a live query of the key
roots directory"; nothing is read or subscribed to for them.

`adopt_key(account, app, now)` and `dismiss_key(account, app, now)` are
unchanged: calls of the same view, each a press of the person.

## The schema

Published as `api/schema.bin` (what queries are prepared against;
`key_roots_client_api::live::SCHEMA`) and, with every description,
`api/schema.graphql`. A test of the plugin holds both files to the
resolvers.

```graphql
type Query {
  changedKeys: ChangedKeys
  publishedKeys: PublishedKeys
}
type ChangedKeys  { keys: [ChangedKey!]!  more: Boolean!  full: [String!]! }
type ChangedKey   { account: String!  app: String!  was: String!  now: String!  answer: Boolean! }
type PublishedKeys { rows: [PublishedKey!]!  more: Boolean! }
type PublishedKey  { app: String!  kind: Int! }
```

A field that fails is null and its reason is among the answer's errors:
`not-signed-in` for nobody, otherwise why the directory could not be read,
in words (the host's own, or the directory's own sentence when it refuses).

Each item (`Live`) also says:

- `block`: the block the published keys are as of; 0 for a query that
  selects only `changedKeys` (they are this device's, of no block).
- `followed`: whether the node sends this plugin the directory's events.
  It is about `publishedKeys`. For a query that selects only `changedKeys`
  it is always true: that field does not come from the node's events.
- `pending`: never set.

### `changedKeys`

The members and meanings of the one-shot `changed_keys`, made by the same
code (`review` in `src/lib.rs`): `keys` at most 128 (`account`; `app`,
empty for the account's own published key; `was` and `now`, fingerprints;
`answer`, true for an account's own answer that differs, the one kind that
can be dismissed), `more`, and `full` (at most 16 apps that made the device
remember as many keys as one app may).

It is made from the plugin's tables on this device and, for each noted key,
THE DIRECTORY'S WORD AS THIS INSTANCE LAST READ IT, which it keeps in
memory. (The fingerprint `now` of a key the chain holds is not in any
table: it is the chain's.)

It is made again, and every open query answered again if its answer
differs:

| what happened in this instance | read of the node for the list |
|---|---|
| `key_of` found a key changed and noted it | none: the word `key_of` just read is used |
| `key_reply` kept an answer that differs | none: the word `key_reply` just read is used |
| `adopt_key` adopted a key, `review_key` did | none (the call's own one read, as before) |
| `dismiss_key` dismissed an answer | none |
| `key_of` noted an app as full, or no longer full | none |
| `key_of`, `adopt_key` or `review_key` read another word on a noted key than held (it moved on, or is as remembered again) | none: that word is used |
| the one-shot `changed_keys` ran | its own: every noted key, as before |
| `refresh` | every noted key, once |
| a query that selects it is opened | only a noted key whose word this instance does not hold (noted before it started, or by another instance): once |

A noted key that is no longer one that changed is dropped from the table
when the list is made, as the one-shot call does.

A read that fails makes the field fail with the reason. It stays so until
the list is made again and that key can be read: on `refresh`, when a query
is opened, or when one of the rows of the table above happens.

### `publishedKeys`

The directory's rows of the signed-in account's own app keys: `rows`, one
for each app (`app`, its name; `kind`, 1 plain, 2 extended), in the order
of the apps' numbers, and `more`. They are read from the directory's query
service, `myAppKeys`, which answers the asking account its own rows by the
table's primary key (account, then app): one range of an index, no scan.
`more` is true when the directory answered as many rows as it answers at
most (256): the account may have more. (The directory does not say whether
it cut its answer; saying so exactly needs a query added to its query
service that reads one row more.)

What makes the directory be asked:

- THE FIRST QUERY that selects the field: while one is open the plugin
  keeps one subscription to its service whose query is `myAppKeys`; its
  answer is the first read.
- THE DIRECTORY'S EVENT `KeyPublished` that names the signed-in account:
  one read, at the block of the event or later. Several in one block are
  one read. An event of another account, or the same record from another
  service, is nothing.
- `refresh`: one read, now.
- A QUERY OPENED while the events are not followed, or while the last read
  is a failure: one read, now.

An answer of an earlier block than what is held is dropped. Between events
nothing is read. When the subscription ends the plugin subscribes again at
once (the host holds it until the node can be asked); `followed` is false
from the end until the next subscription's events begin, and what is held
is then replaced by that subscription's own answer. A node that sends no
events is therefore answered once and said as not followed.

When the last query that selects the field is let go of, what is held is
dropped and the subscription is let go of at its next message.

## The event

Declared in `packages/user/KeyRoots/core` (`key_roots_core::ui::KeyRootsUi`),
re-exported by the service as `key_roots::KeyRootsUi`, decoded by the
plugin by the same declaration.

```
KeyPublished { account: AccountNumber, app: AccountNumber, kind: u8, on: bool }   // bit 0
```

- AUDIENCE: `account`, and nobody else. Never public.
- EMITTED by `publishAppKey` when it writes a row (`on` true, the row's
  kind) and by `removeAppKey` when it removes one (`on` false, the removed
  row's kind). Publishing over a row that is there and removing a row that
  is not write nothing and emit nothing. `publishAppKey` only creates, so a
  key is replaced by removing it and publishing another: two events.
- NOT EMITTED by any other action (`set`, `publishAccount`,
  `publishStatement`, `initAccount`, `removeAccount`): the service names
  kinds only for app keys, so the account's first-contact key and its roots
  have no event.
- COST: 19 bytes of data, 58 bytes as the record the service hands the
  node (with its one reader and what names the event): one host call and
  one copy of those bytes into the block's buffer, in the transaction that
  changes the row. The node stores none of it. A transaction that changes
  no app key row pays nothing.
- The service's declared actions, tables and events of before are
  unchanged: `service/declared-shapes.json` was written before the event
  was added and a test compares the service's declarations with it. (A UI
  event is declared in a document of its own, `key-roots.ui-events.json`.)

## What Home must send and call

Today Home calls `changed_keys` once and again 4 s after start
(`packages/user/Home/ui/src/main.ts`, `KEY_NOTICE_AFTER_MS`,
`readChangedKeys`), and reads the Settings rows from the Supervisor's frame
(`readKeyRows`).

1. Prepare, when Home is built, against `api/schema.bin` of this crate
   (psio's `prepareArtifact`, as `packages/user/Profiles/ui` does), and
   read each answer with the reader made for the query:

   ```graphql
   { changedKeys { keys { account app was now answer } more full } }
   { publishedKeys { rows { app kind } more } }
   ```

   They may be one query or two. A query that selects only `changedKeys`
   opens no subscription.
2. Open each on the dock's own channel to `key-roots` (the channel `ask`
   opens, `dock/key-roots`): the request `live` with the prepared bytes,
   `live-stop` to let go of it. Home's `carry.ts` has `ask` for the dock's
   own calls and carries `live` for pages; the dock has no live query of
   its own yet. That is a change in Home (and nothing in this plugin).
3. The notice in the user menu is the newest answer of `changedKeys`:
   `keys.length`, `more`, `full`. Remove the timer and the second read.
4. Adopt and Dismiss stay `ask("key-roots", "adopt_key" | "dismiss_key",
   { account, app, now })`. The open query is answered again without the
   key: Home reads nothing after the press.
5. The Settings rows of app keys are the newest answer of `publishedKeys`
   (`{ app, kind }`, which is a `KeyRow`).
6. Call `refresh` (`ask("key-roots", "refresh")`) on a press of the person
   ("Check again"), and nowhere else. It answers nothing; what it read is
   in the open queries' next answers. With no query open it reads nothing.
7. Show `followed` false as "not live" beside the Settings rows; the rows
   are then as of the last read.
8. A field that is null: show the reason from the answer's errors.

## What a page still cannot be told

- WHETHER A PUBLISHED KEY IS THIS DEVICE'S (`other` on a Settings row), and
  the rows of a key that was removed and is held (kind 0). They are marks
  the Supervisor's frame keeps on this device in the host's own table
  (`packages/user/Supervisor/ui/src/host/publications.ts`), not the
  plugin's: the vault answers a plugin only about its own app's key. The
  field therefore has no `other`.
- THE ACCOUNT'S FIRST-CONTACT KEY AND ITS ROOTS (Home's rows of kind 3 and
  4): the directory has no event for them and the field does not list
  them. They stay the frame's.
- A KEY OF SOMEBODY ELSE THAT CHANGED ON THE CHAIN and that no plugin on
  this device has asked for since: nobody here is told (`KeyPublished` goes
  to the account whose key it is). It is found when an app's plugin next
  calls `key_of` for that account. For a key that is already listed,
  `refresh` reads its word again.
- WHAT ANOTHER INSTANCE OF THE PLUGIN WROTE. There is one instance of the
  plugin for each host (`rust/psibase_broker/src/broker.rs`, `members`:
  one member for each app's address), and one host for all of a person's
  tabs where the browser shares a SharedWorker between them
  (`Supervisor/ui/src/host/frame.ts`, "PLAN A"). Then another app's
  `key_of` runs in the instance that holds the query, and the query is
  answered again directly. Where there is more than one host for the
  person (Safari: one for each app's page, `host/remote.ts`; a browser
  without SharedWorker: one for each tab; a role in use: one for each
  account told, `host/acting.ts` `hostKey`), a key noted by the instance
  of another host is not announced to this one. It is listed when a query
  is opened here or on `refresh`, if this host reads the same tables. No
  channel between hosts was added.
- That an app is full is said when it becomes so; which keys were not
  remembered because of it is not known to anybody.

## One-shot on purpose

- `key_of`, `key_reply`, `review_key`, `roots_of`: an app's plugin asks
  when it seals or opens something.
- `changed_keys`: kept as it was (every noted key is read now, a key that
  cannot be read is left out in silence). What it finds is also what the
  open live queries say from then on.
- `adopt_key`, `dismiss_key`, `refresh`: presses.
- The plugin's reads of `keysOf` for a noted key: one for each making of
  the list that needs it (see the table above), never repeated by itself.

## Not checked

- No node and no browser ran: the fields were run against the plugin's
  played host (`tests/live.rs`, `tests/common`).
- That the node runs the subscription's query (`myAppKeys`) as the
  signed-in account for a plugin of `key-roots` was not run on a node. The
  query service answers only a request of the account's own session at
  `key-roots`' address.
- The service's chain tests of who is told (`service/src/event_tests.rs`)
  are compiled with the suite but were not run where they were written:
  the borrowed package set did not boot with this tree's tester.
