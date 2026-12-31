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
unchanged: calls of the same view, each a press of the person. With nobody
signed in both fail as `not-signed-in`, before a table is read.

`key_of(account, app)` and `review_key(account, app)` are for THE APP
ITSELF and for the directory's own view. `app` must be the app whose plugin
or view calls (the rule `key_reply` has: `asking_app` of the request's
sender); or the sender is `key-roots/view`, which may name any app (the
account's panel, and a person's own call in a terminal, which is sent as
that view). Anybody else is refused with "an app's plugin is answered for
its own app: the app is the one whose plugin calls", FIRST: the node is not
read, no table is read or written, and the person is asked nothing. So what
this device holds for an app (the key in use there, the account's own
answer) is told to no other app's plugin, no other app's plugin makes the
device remember anything there, and no plugin has the person asked about a
key in another app's name.

`key_reply(account, app, ask, answer)` is for the app itself and nobody
else: THE DIRECTORY'S OWN VIEW IS REFUSED THERE WHATEVER APP IT NAMES,
`key-roots` among them (the app its own address reads as), in the words
any caller is refused in that does not hand over for its own app, and no
vault is asked anything for it.

IN `key_of`, `review_key` AND `key_reply` WHO MAY ASK IS SAID BEFORE
WHETHER SOMEBODY IS SIGNED IN. With nobody signed in, a plugin that names
another app than its own is refused in the words it is refused with when
somebody is (`key_reply`'s are "an app hands over what came in its own
messages: the app is the one whose plugin calls"), AND SO IS ONE THAT
HANDS OVER A TEXT THAT IS NO APP'S NAME: it is not told that the text is
no name. One that names its own app fails as `not-signed-in`, before the
account's text is read to its number.

THE ACCOUNT'S OWN KEY is one row for every app (`AccountKeyByNumber`): an app
asking about its own app is answered `changed` where that key changed, and
`review_key` asks the person about it, whichever app finds it. So that the
one row tells an app nothing more, `key_of` answers an app's plugin or view
`block` 0 and no `was`: the block a key was first read at on this device,
and the key that was used before, are answered to the directory's own view
alone.

`roots_of` is open to every plugin: it reads the chain and says nothing of
this device.

## An account's two texts

`key_of`, `key_reply`, `review_key`, `adopt_key`, `dismiss_key` and
`roots_of` take an account as EITHER OF ITS TEXTS: its name, or the text of
its number (for a hashed account `#` and 13 characters, which is not a
name; a readable account has the one text). Both are one account: what the
device remembers of it is found under either, an answer names the account
by the text it was asked under (`KeyOf.account`, `Entry.account`), and the
panel's list says it by its NAME. Refused, as before: what is no account's
text, and a numbered account (`name+3`). An APP is named by its name alone,
and a text that is no app's name is refused by every call that takes an
app. THE DIRECTORY'S OWN VIEW is told "... is not an app's name" by the
four calls in which it may name an app (`key_of`, `review_key`,
`adopt_key`, `dismiss_key`), where the call reads the text; `key_reply`,
which is no call of the view's, refuses it in its own words ("Who may
ask") whatever is in the app's place, and does not say that the text is
no name. AN APP'S PLUGIN is refused already by who may ask ("Who may
ask"): in `key_of`, `review_key` and `key_reply` by the rule that the app
is its own, and `adopt_key` and `dismiss_key` are that view's alone.
A call reads every text it was handed before it asks anybody: one that is
refused for a text has not had the host asked what an account is called.
The empty text in the app's place is the account's own key, in `adopt_key`
and `dismiss_key` alone (the second answers false for it: a key the chain
holds cannot be dismissed).

A text is read to its number once, where the call hands it over, and the
number is what is handed on. A NAME is needed for three things: the
directory's service (its queries take a registered name and no other
text), the host's vault calls (`key_ask`, `key_answer`, `key_answer_open`:
the host reads the account's published key by the name), and what a person
is shown.

- A NAME that is handed over is taken as the account's name, and the host
  is not asked about it. The service refuses a hashed name that is not the
  registered spelling, in the call that answers about it: that refusal is
  the one guard against a second spelling of a hashed number.
- FOR THE TEXT OF A NUMBER the host says the name (`host::account_names`),
  in one call for a list: all the texts of one `roots_of`, and every page
  of noted keys where the list of changed keys is made. A name it says is
  believed only where it is a name of that number. An answer that is not
  one name for each number asked is refused ("the host answered another
  number of account names than were asked"), and no name of it is read.
  With nobody signed in the call fails as `not-signed-in` before the host
  is asked.
- A NUMBER THE HOST HAS NO NAME FOR (nobody registered it, or the host has
  no such call): the directory takes a name, so it is not asked, and NO
  WORD IS MADE IN ITS PLACE. `key_of`, `review_key` and `adopt_key` FAIL,
  with "the host could not say what the account `#...` is called" (the
  text they were asked under); or, for the account's own key with nothing
  remembered of the account, `adopt_key` answers false: there is nothing
  to adopt, which is found by the number before a name is needed. Nobody
  is asked for a name there, the directory is not asked and the person is
  not: one row of the device's own table is read (`AccountKeyByNumber`).
  No table is written, and nothing is held for the list
  of changed keys. The vault's calls are handed an account's
  name or are not made: `key_reply` answers none for such an account. A
  noted key of such an account is left as it is when the list is made,
  and is not listed. A NOTE IS ERASED ONLY BY WHAT THE DIRECTORY ANSWERED
  about its account, or by the person's own adoption.
- `roots_of` IS ANOTHER MATTER and answers as before. It answers a list:
  an entry asked under the text of a number the host has no name for says
  `no-account`, the directory is not asked about it, and the other entries
  are answered all the same. That is the entry's answer and nobody's word
  on a key: `roots_of` notes, holds and erases nothing on the device.

## The tables on the device

Every key member that names an account is the account's NUMBER, 8 bytes
(`AccountNumber`), never a text of it. An app is an account and is its
number too. A row about the account's own published key holds the number 0
in the app's place (`NO_APP`: no account has it).

| table | key | the row |
|---|---|---|
| `AccountKeyByNumber` | account | the account's published key in use |
| `AppKeyByNumber` | account, app | the account's row in the app, in use |
| `ChangedKeyByNumber` | account, app or 0 | a key found changed, not yet answered |
| `AskedByNumber` | app | how many keys the app made the device remember |
| `AnswerByNumber` | account, app | the account's own answer in use |
| `DifferingAnswerByNumber` | account, app | an answer that differs, shown |
| `DismissedAnswerByNumber` | account, app | the last answer dismissed |
| `AskByNumber` | account, app | the ask made for the account |

These tables were kept before under the names `AccountKey`, `AppKey`,
`ChangedKey`, `AskedBy`, `Answer`, `DifferingAnswer`, `DismissedAnswer` and
`Ask`, with a text in the key. No code reads, turns or removes a row under
one of those names: a host's store that is not emptied by a version step
keeps the old rows, unread.

SO ON A DEVICE THAT RAN THE PLUGIN BEFORE, EVERYTHING IT HELD STARTS ANEW,
and the person is asked nothing about it. That is all of the following:

- WHAT IT REMEMBERED of other accounts' keys. The key an account has
  published now is used as a first contact, and so is its row in an app.
- A CHANGED KEY THE PERSON HAD NOT YET ANSWERED ABOUT. The note is not
  listed, and the key the chain holds now is used.
- A CHANGED KEY THE PERSON REFUSED ("Do not use the new key"), the
  account's own or its row in an app. The refusal wrote nothing: it was
  the remembered key and its note, and both are old rows. The key the
  chain holds now is used.
- AN ACCOUNT'S OWN ANSWER THAT WAS THE KEY IN USE, where the app has no
  published row (nothing dismissed, nothing that differed). It is no
  longer used: `key_of` answers the first-contact child, with a new ask
  where one is made (THE ASKS, below), until the account answers again.
- AN ACCOUNT'S OWN ANSWER THE PERSON DISMISSED. Where the app has no
  published row, `key_of` answers the first-contact child, with a new ask
  where one is made (THE ASKS, below); when the account answers that ask
  with the key that was dismissed, that key is the key in use.
- AN ANSWER THAT DIFFERED AND WAS SHOWN, not yet chosen. `key_of` answered
  `changed` with no key while it waited. Where the app has no published
  row, it answers the first-contact child now, and the account's next
  answer is used as in the case before. Where the app has a published
  row, it answers that row and no ask is made, so no answer of the
  account's is taken there (one is taken only for an ask this device
  made).
- THE ASKS. The old ones are not sent again. A new ask is made in an old
  one's place where ALL OF THIS HOLDS: an app's plugin or view asks
  `key_of` about its own app, for another account than the signed-in one;
  the answer is the first-contact child; the app is under its bound of
  what one app makes the device remember; and the vault makes an ask, for
  the published key the plugin read (the host reads the key for itself).
  Where one of these does not hold THE FIRST TIME (the device holds no
  ask it made for the account in the app yet), the answer has no ask. An
  ask that was made is kept: while the account's published key is the one
  it was made for, an answer that has an ask has that one, the vault is
  not asked again, and the app's count does not matter to it. ONCE THE
  ACCOUNT'S PUBLISHED KEY IS ANOTHER and the answer is the first-contact
  child again (the person adopted the new key), an ask is made anew as
  the first was, BUT FOR THE BOUND: the app's count does not matter to
  it and does not go up, and the new ask is kept in the earlier one's
  place. (The directory's own view, which asks about any app, is given
  no ask.)
- THE COUNTS of what each app made the device remember: an app that was
  said to be full is no longer said so.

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

Every published key row of the signed-in account, as the directory holds
them, without the keys: `rows` (`app`, `kind`) and `more`.

| `kind` | the row | `app` | constant (`key-roots-core`) |
|---|---|---|---|
| 1 | the account's key for an app, plain (`AppKey`) | the app | `KIND_PLAIN` |
| 2 | the account's key for an app, extended (`AppKey`) | the app | `KIND_EXTENDED` |
| 3 | the account's own row, its first-contact key (`Account`) | empty | `KIND_ACCOUNT` |
| 4 | the account's two key roots (`Roots`) | empty | `KIND_ROOTS` |

1 and 2 are what the directory stores in an app key's row and takes in
`publishAppKey`, which takes no other number; 3 and 4 are never stored and
no app key can have them. They are the numbers the Supervisor's frame and
Home use for the same rows (`KIND_ACCOUNT = 3`, `KIND_ROOTS = 4`,
`Supervisor/ui/src/host/publish-roots.ts`; `app` `""`, `ACCOUNT_ROW`).
WHERE THEY DO NOT LINE UP: the frame lists a row of kind 3 or 4 ONLY when
it holds a key this device's passkey does not make (`other`), and it has a
kind 0 for a key that was removed and is held; the directory lists rows 3
and 4 whenever they are there, and knows neither `other` nor kind 0.

The order is: kind 3 if there, kind 4 if there, then the app keys in the
order of the apps' numbers, at most 256 of them. `more` is exact: the
account has more app keys than the 256 listed.

They are read from the directory's query service, `myPublishedKeys`, which
answers the asking account alone: its row of `Account` and of `Roots` by
their primary key (the account), and one range of `AppKey`'s primary key
(the account, then the app), read one row past what is listed so that
`more` is known. At most 259 rows, no scan. (`myAppKeys` is unchanged.)

What makes the directory be asked:

- THE FIRST QUERY that selects the field: while one is open the plugin
  keeps one subscription to its service whose query is `myPublishedKeys`;
  its answer is the first read.
- THE DIRECTORY'S EVENT `KeyPublished` that names the signed-in account
  (any kind): one read, at the block of the event or later. Several in one
  block are one read. An event of another account, or the same record from
  another service, is nothing.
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

- AUDIENCE: `account`, and nobody else. Never public. (`initAccount` is
  sent by `auth-sig`: the new account is told, not the sender.)
- EMITTED only where the stored row changed:

  | action | when | `kind` | `app` | `on` |
  |---|---|---|---|---|
  | `publishAppKey` | it wrote the row (there was none) | the row's, 1 or 2 | the app | true |
  | `removeAppKey` | it removed a row | the removed row's | the app | false |
  | `publishAccount` | it wrote the row (there was none) | 3 | none (0) | true |
  | `initAccount` | it wrote the new account's row | 3 | none (0) | true |
  | `removeAccount` | it removed a row | 3 | none (0) | false |
  | `set` | it wrote a pair (the first, or a replacement) | 4 | none (0) | true |

  An action that finds the row there and leaves it (`publishAppKey`,
  `publishAccount`, `set` "from none" over a pair), a removal of no row,
  and anything refused emit nothing. `publishAppKey` only creates, so an
  app key is replaced by removing it and publishing another: two events.
  Roots are never removed: kind 4 is always `on`.
- NOT EMITTED by `publishStatement`: it fills a member of the account's
  own row, no key row is added or removed, and nothing uses a statement
  key yet.
- COST: 19 bytes of data, 58 bytes as the record the service hands the
  node (with its one reader and what names the event): one host call and
  one copy of those bytes into the block's buffer, in the transaction that
  changes the row. The node stores none of it. A transaction that changes
  none of these rows pays nothing.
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
5. The Settings rows are the newest answer of `publishedKeys`: each is
   `{ app, kind }`, which is a `KeyRow` with Home's own numbers (1, 2 an
   app's key; 3 the account's own row and 4 its roots, both with `app`
   `""`). `more`: say that there are more than the 256 listed. What the
   field cannot say (`other`, and the rows of kind 0) Home still takes
   from the Supervisor's frame, and lays over these rows by `app` and
   `kind`: see below.
6. Call `refresh` (`ask("key-roots", "refresh")`) on a press of the person
   ("Check again"), and nowhere else. It answers nothing; what it read is
   in the open queries' next answers. With no query open it reads nothing.
7. Show `followed` false as "not live" beside the Settings rows; the rows
   are then as of the last read.
8. A field that is null: show the reason from the answer's errors.

## What a page still cannot be told

- WHETHER A PUBLISHED KEY IS THIS DEVICE'S (`other` on a Settings row), and
  THE ROWS OF A KEY THAT WAS REMOVED AND IS HELD (kind 0: no row on the
  chain). They are marks the Supervisor's frame keeps on this device in
  the host's own table (`packages/user/Supervisor/ui/src/host/publications.ts`,
  `MARKS_TABLE`), not the plugin's: the vault answers a plugin only about
  its own app's key. The field therefore has no `other` and no row of
  kind 0. (The frame shows rows of kind 3 and 4 only when they are
  `other`; the field lists them whenever they are there.)
- A KEY OF SOMEBODY ELSE THAT CHANGED ON THE CHAIN and that no plugin on
  this device has asked for since: nobody here is told (`KeyPublished` goes
  to the account whose key it is). It is found when an app's plugin next
  calls `key_of` for that account. For a key that is already listed,
  `refresh` reads its word again.
- WHAT ANOTHER HOST'S INSTANCE OF THE PLUGIN NOTED. There is one instance
  of the plugin for each host (`rust/psibase_broker/src/broker.rs`,
  `members`: one member for each app's address). Where the person's pages
  share one host (a SharedWorker for all their tabs,
  `Supervisor/ui/src/host/frame.ts`, "PLAN A"), another app's `key_of`
  runs in the instance that holds the query, and the query is answered
  again directly. Where there is more than one host, nothing announces
  one host's finding to another (no channel was added), and whether it
  shows at all depends on whether the two read the same tables. A host
  keeps a plugin's tables in IndexedDB of the supervisor's origin, a row
  for each [chain, user, app, table, key]
  (`Supervisor/ui/src/host/tables.ts`, `indexedDbBackend`), and neither
  the host nor the plugin keeps a copy of a row: every making of the list
  reads the database. So:
  - A BROWSER WITHOUT SharedWorker (a host in each tab's frame): the same
    database for the same user, so the same tables. A key another tab's
    plugin noted is listed here at the next opened query or `refresh`
    (and at any other making of the list: see the table above), not
    before.
  - SAFARI (one host for each app's top-level page, `host/remote.ts`):
    NOT the same tables. IndexedDB at the supervisor's origin is there per
    top-level origin, and an app's tables "are seen only under that app's
    own pages" (`host/tables.ts`, the note "ON SAFARI"). In Safari the
    changed-keys list in Home follows the plugins that run under Home's
    own page (the apps opened in Home's frame). What a plugin under
    another app's own top-level page noted is NOT listed here, neither at
    the next opened query nor on `refresh`; it is found here when a plugin
    under Home's page next calls `key_of` for that account.
  - A ROLE IN USE (its own host, `host/acting.ts` `hostKey`): NOT the same
    tables. That host's tables are the role account's
    (`host/deps.ts`, `indexedDbBackend(chain, env.told ?? user)`): a key
    noted while acting as the role is listed for the role, not for the
    person.
- That an app is full is said when it becomes so; which keys were not
  remembered because of it is not known to anybody.

## One-shot on purpose

- `key_of`, `key_reply`, `review_key`, `roots_of`: an app's plugin asks
  when it seals or opens something (the first three about its own app
  only: "Who may ask").
- `changed_keys`: kept as it was (every noted key is read now, a key that
  cannot be read is left out in silence). What it finds is also what the
  open live queries say from then on.
- `adopt_key`, `dismiss_key`, `refresh`: presses.
- The plugin's reads of `keysOf` for a noted key: one for each making of
  the list that needs it (see the table above), never repeated by itself.

## Not checked

- No node and no browser ran: the fields were run against the plugin's
  played host (`tests/live.rs`, `tests/common`).
- That the node runs the subscription's query (`myPublishedKeys`) as the
  signed-in account for a plugin of `key-roots` was not run on a node. The
  query service answers only a request of the account's own session at
  `key-roots`' address.
- Safari's and a role's separate tables are stated from the tree's own
  notes and code (above), not from a run in a browser.
