# The log of what was sent: every transaction this browser pushes is written down, and an app reads it only by the person's leave

The Supervisor writes down every transaction it pushes as a person before the request leaves,
and adds what the node answered. The record is the person's, kept in the browser. An app
(Activity is the first) shows it to them, and reads it only after they said so in Home.

**No proof is in it.** Every answer in a row is the node's word. A proof that a block holds
the transaction, checked on the device, is a later stage; a row has room for it.

**No surprises.** The chain tells an account of every transaction applied as it. One this
browser did not send gets a row that says so, and Home is told at once (below, "No
surprises").

## What is kept

| | |
|---|---|
| a note | written to this origin's `localStorage` (`psibase-client-host-signed-pending:<name>`) by `noteSending`, synchronously, BEFORE the POST: the bytes (up to 16 KiB), the time, the host it goes to, and whose page sent it |
| a row | in IndexedDB `psibase-client-host-signed`, store `sent`, at `[chain, account, time, name]`: what `host/signed-rows.ts` reads from the bytes (the id, each action's sender, service, method and size, the block it named, its expiration or sequence, how many claims and signatures) and what the node answered (status, level, outcome, block, the id it named, its error text, the action a refusal named). A trace is never kept |
| a line | store `readers`, at `[chain, account, app]`: `{ allowed, at }`. An app that asked has one |
| the chain's event | on a row, `applied: { block, at }`: `transact` said the transaction was applied as the account in that block; `at` is when this browser heard it |
| a row "elsewhere" | `path: "elsewhere"`: a transaction applied as the account that this browser did not send. Its id, the block, when it was heard. No bytes, no app, no action: the event names none |
| told | on a row "elsewhere", `told` (ms): when Home said the person had been shown it (`signed-told`). Until then Home is given the row when it asks what was missed |
| a mark | store `sent`, at `[chain, ":" + account, id]`: where the row with that id is. It is how the event finds its row. (No text of an account has a `:` in it. `account` here and in a row's place is the account's one key, `filedAs`: a long name and the text of its number are the same.) |

The newest 5,000 rows of an account are kept. The log outlives a sign-out; "Erase what this
browser kept" removes it; clearing one app's host state removes that app's line.

A row's `state` is one word for what the node said: `sent` (no answer recorded), `unknown`
(the node stopped waiting), `accepted`, `in-block`, `final`, `not-in`. `differs` is true where
the node answered with another id than the one that was sent. A row the chain's event is on
is `in-block` at least, whatever its answer said and where none came.

## The seam: every place that pushes

`host/signed-log.ts`. One call before the request and one with the answer:

```ts
const sent = noteSending(bytes, { path, app?, shell?, person?, as?, background?, words? }, to);
// ... the POST ...
noteAnswered(sent, status, body);   // or noteResponse(sent, response)
```

`app` is the app whose page the transaction is for. A page shown inside Home is its own
app's: its row names that app, and `shell: "home"` says where it was shown (the terminal
page: `"cli"`). The signer says which (`supervisor.ts` `sendingFor`, from the check it made
for the transaction); a row never says Home for what the App Store's page sent.

A transaction no page asked for (an app's plugin sent it of its own accord, by the person's
switch "Background transactions") is noted with `background: true` and `words`, the words its
host gave for it. The signer says that too, from the transaction it was handed
(`HostTransaction.background`). Activity shows both.

Neither throws and neither delays a push. `host/signed-sites.test.ts` holds the list of
files that name `/push_transaction` and that each sender has its pair of calls: a new place
that pushes and does not note fails that test.

If the browser refuses the note (storage full or off), the push still goes. It is held in the
page's memory and folded from there, so it is lost only if the page ends first.

## No surprises: applied as you, and not sent from here

`host/signed-applied.ts`. `transact` tells each account a transaction was applied as that it
was (its history event `applied`: the id, to the top-level senders; nothing for one that
failed). The host of a signed-in person opens its event connection with its first page and
holds each id against the log:

| | |
|---|---|
| a row has the id | the event is written on it (`applied`). A push whose answer never came is `in-block` from then |
| a page of this browser said it is sending it | it is this browser's and is never called anything else. The event goes on its row when the page has written it |
| neither | the pages are asked to write their notes down. The id is still not there 400 ms after one said it did, or 5 s after the event if none answered: a row "elsewhere" is written and Home is told |

**How a host knows what a page is sending.** The event can come before the push's answer
(seen on a node: 20 to 150 ms before), and the page that sent is waiting in its push. So
`noteSending` also says it on this origin's `BroadcastChannel`
`psibase-client-host-signed-sending`: `{ sending: name, note, bytes? }` (the bytes beside the
note where the note is too small for them, up to 20 MiB, which is the most a node takes in a
request). A host reads the id from the bytes.
For what was sent before it listened it posts `{ fold: n }`; a page moves the notes to the
rows and answers `{ folded: n }` (`answerFolds`, in every `/host.html` frame).

**One telling for a browser.** Several hosts may hear one event (one for each account and
role, in the worker or in frames), and the node may hand an event twice. The row is written
by one find-or-insert in the log's database (`sawApplied`), and only the context whose call
inserted it tells. A page that writes the same id down later (it was this browser's after
all) takes the row "elsewhere" away, and its own row carries the event.

**What it means.** "Not sent from this browser" is said of every transaction sent as the
account from another browser, another device or the command line. Until a person's devices
tell each other what they send, this browser cannot tell those from one nobody of theirs
sent. It is the word of the node this browser is connected to.

## For a page: reading

```ts
const { rows, more } = await clientPlugin().signedLog(account, { limit, before, ask, onAsking });
const { rows: [row] } = await clientPlugin().signedLog(account, { at, name });   // one row, with its bytes (hex)
```

Rows come newest first, at most `limit` (and 200). To read on, ask from the last row's `at`
+ 1 and leave out the rows you have: two rows can be of one millisecond.

It rejects with a code: `no-leave`, `another-account` (the page is not signed in as that
account), `refused` (in a role; the terminal page; a malformed request), `unavailable`.

Which app is asking is never the page's say. It is the origin's, or the app Home made the
channel for.

**When the person is asked** (`host/signed-ask.ts`):

- A page of an app **in Home** reads, and the app never asked before: Home puts its question,
  and the call WAITS for the answer, however long (`onAsking` is called when it starts to
  wait). Leave given: the rows. Anything else: `no-leave`.
- After a "no" nothing asks again of its own accord. A call with `ask: true` has Home ask
  once more, and no sooner than a minute after the no. **A page passes `ask: true` only from
  the person's press on a button that says so.** The supervisor cannot see the press; the
  minute is what bounds an app that says it every time.
- A page at its own address is never asked for and is answered `no-leave`.

## For Home

Home's top page talks to the `/host.html` frame it holds, in the envelope of its `call`, as
for the outside hosts and the background switches (`host/signed-dock.ts`; the frame answers
ONLY the dock's top page, and tells only it).

**What this frame has** is in its ready message, and Home sends it nothing that is not named
there:

```ts
{ type: "CLIENT_HOST_READY", protocol, answers: [...], signedReader: "activity" }
```

| in `answers` | the frame has |
|---|---|
| `"signed"` | a page's `signed`, the question, and the five actions on the leave |
| `"signed-elsewhere"` | the notice below, and `signed-missed` and `signed-told` |

`signedReader` is THE APP FOR THE RECORD: the one app made to show the person this log. Home's
own code names no app, so the frame names it. It says nothing of leave (that app asks as any
other does) nor of whether the app is installed on this network.

**AWAITING THE OWNER'S WORD; HOME DOES NOT RELY ON IT YET.** A trusted host naming one app as
the place every notice leads is the owner's to decide, and so is how that app is chosen: a
constant here, a setting of the network's (written when the reader's package is installed), or
a setting of the person's in Home with the network's as its default. Until it is decided Home
opens the newest app the person gave leave to, and with none shows its line with nothing to
press. One thing a constant alone does not settle: on a network where the package is not
installed, the name says nothing of who holds that account there.

**Carry** (`Home/ui/src/carry.ts`): `signed` in `CARRIED` and in `BACK`, and `"signed"` in
`CARRIES`. Until Home says it carries `signed`, a page in Home is told the supervisor has no
such call and asks nothing.

**The question.** When a page Home carries reads and the app has no line, the frame sends on
THAT PAGE's channel:

```ts
{ kind: "dock-signed-ask",  session, ask, app }   // draw the question; `ask` is its number
{ kind: "dock-signed-over", session, ask }        // it is over: take it down
```

The words of the question are Home's. What must be true in them: the app will see every
transaction this browser sent as the person, each app they used and each action; it is all or
nothing; it can be taken back in Settings. `session` is the frame's own number (a question of
a frame that was replaced is not this one's). `dock-signed-over` comes once when the question
ends, whatever ended it (Home's own answer included), except where the page's channel closed.

Home answers by writing the line, with the first two actions below, on the same channel.
"Not now" and a question closed with nothing pressed are a `signed-deny`: the app then has a
line and Settings lists it. A question with no answer is over after five minutes, and no line
is written.

| action | Home sends (beside `type: "CLIENT_PLUGIN_REQUEST"`, `channel`, `action`) | answered |
|---|---|---|
| `signed-allow` | `{ id, app, asked: { app, shown_ms } }` | `{ id, ok: true }` |
| `signed-deny` | `{ id, app }` | `{ id, ok: true }` |
| `signed-leave` | on `dock/<app>`: `{ id }` | `{ id, ok: true, allowed, at? }`: that app's line (`at` absent: it never asked) |
| `signed-list` | on `dock`: `{ id, live? }` | `{ id, ok: true, apps: [{ app, allowed, at }] }`: every app with a line, of who is signed in, by name. With `live: true` the same message with the same `id` comes again after every change, until `signed-unwatch` or another live list |
| `signed-unwatch` | on `dock`: `{ id }` (the live list's `id`) | `{ id, ok: true }` |

`signed-allow` and `signed-deny` are taken on one of three channels:

| channel | what it is | the rule |
|---|---|---|
| the channel of a page of that app which Home carries | the answer to the question | the line's `app` is that page's app |
| `dock/<app>` | Home's own channel for the app | the line's `app` is the channel's; leave is GIVEN only while Home carries a page of that app |
| `dock` | the switch in Settings | only for an app that HAS a line; no page need be open. `shown_ms` is how long the row was in view |

A refusal is `{ id, ok: false, why }` and nothing changed:

| `why` | the check |
|---|---|
| `not-the-dock` | the message's origin is `home.<network>` in this frame's scheme and port, AND its window is this frame's parent, AND that parent is the top window; and the channel is one the action is taken on |
| `not-signed-in` | who Home is entered as, read by the frame at each message and at each change it tells; never from a message |
| `not-this-app` | the line's `app` is not the channel's app; or leave was asked on `dock/<app>` with no page of the app carried |
| `not-a-line` | `app` is not an account's name; in an allow, `asked` does not name the same app with a number |
| `too-soon` | an allow with `shown_ms` under 1200 |
| `not-asked` | on `dock`: the app has no line. Settings turns the switch of an app that asked, and of no other |
| `unavailable` | the browser refused the storage |

**The notice.** A transaction applied as the person that this browser did not send:

```ts
{ kind: "dock-signed-elsewhere", session, account, id, block, at, name }
```

`id` is the transaction's (64 hex digits), `block` the block the node named, `at` when this
browser heard it (ms). It comes on one of the channels Home's top page holds to the host,
whichever (on a node it came on `dock/appstore`): Home listens on all of them. It is posted
only to the dock's top page entered as `account`, and an id once to a frame. Each notice is
one transaction; nothing is batched here. What must be true in Home's words: it was applied
as the account and was not sent from this browser. Not "not by you" (their phone may have
sent it), and not "final".

**The row's place** is `at` and `name`: the row is `signedLog`'s, at `path` "elsewhere" with
that `id`, and one row is read by `signedLog(account, { at, name })`. The app for the record
shows it at `#/tx/<at>/<name>`, so a press on Home's line can open the reader app there (which
app that is: above, awaiting the owner's word). If that app has no leave yet, its first
reading puts Home's question.

**Posted once, and asked for after.** The notice is posted once for a browser, when the
transaction is found, and only where Home's top page is open then: a page loaded again is not
posted it again, and one found while Home was closed (another app's page was open) is a row
and no notice. So Home asks, on `dock`, when it loads, and says when the person was shown:

| action | Home sends | answered |
|---|---|---|
| `signed-missed` | on `dock`: `{ id }` | `{ id, ok: true, missed: [{ id, block, at, name }], more }`: the rows "elsewhere" of who is signed in that Home has not said the person was told of, newest first, 50 at the most. `more` is true or false: there are others |
| `signed-told` | on `dock`: `{ id, ids }` | `{ id, ok: true }`. `ids`: transaction ids, 64 at the most a call (more, or anything that is not such a list: `not-a-line`). An id with no such row changes nothing |

Home says `signed-told` for what a notice brought and for what `signed-missed` listed alike,
once its line has been in view. Home's rule for "in view" (its code, pull request 2667): the
line shown in a visible page for 1200 ms, or pressed, or closed by the person; a system
notification alone does not count. It sends the ids 64 at a time, each call after the answer
to the one before, and does not send a refused call again in that load. A notice whose `name`
is missing or malformed Home drops and logs: the two ship together. An answer to `signed-missed`
that is not in the table's shape (a row that is no row, more than 50 rows, a `more` that is not true or
false) Home takes as no answer at all: it shows nothing, logs it, and says `signed-told` of none of
it, so every row is listed again at the next load. A row that was told keeps when (`told`, ms) and is not listed
again; it stays in the log.

**Whose rows, and in which spelling.** `signed-missed` is answered for who is signed in, read by
the frame, never for a role: entering a role is no reason to ask again, and Home does not (it asks
once for each entry of the account, and again after leaving it and coming back). The notice is
the person's too, never a role's (below, "Not built"). The notice's
`account` is the name as Home's own page said it when it connected (its hello), whole: a name too
long to be spelled in its number comes as its 24 or so characters, not shortened. Home must read
an account of any length the chain takes there, and by the shared account pattern, not an app's
(checked against Home's reader at `e0445848f1`: it reads the answers for every kind of name, and
drops the notice for a name longer than 18 characters). Refusals are the table's above (`not-the-dock` on any channel but
`dock`). What was applied while no page at all was open is not found by either (#2719).

**The press is Home's word**, as for the outside hosts and for the same reason
(OUTSIDE-HOSTS.md, "What it takes on the dock's word"): the supervisor's frame cannot see a
press made in the page above it.

## For a developer or a test now

In the `/host.html` frame's own context (the browser's console with that frame chosen, or a
test's script evaluated in it):

```ts
await signedLog.rows(user, { before?, limit? })    // the rows, with their bytes
await signedLog.readers(user)                      // [{ app, allowed, at }]
await signedLog.setReader(user, app, allowed)      // write a line
await signedLog.forgetReader(user, app)            // as if the app never asked
```

No page of an app and no plugin can reach that object.

## What a hostile app can do

- It cannot read the log without leave: `no-leave`, the same whether there are rows or none.
  An app does not read even the rows it sent itself.
- It cannot give itself leave. No request of the page library writes a line.
- It can have Home ask the person: once without a press, then at most once a minute while a
  page of it is open in Home and it claims a press each time. Each question is Home's, in
  Home's words, and "Not now" holds for the next minute.
- It cannot name another app or another account in a request.
- With leave it reads everything of that account on that network in this browser: each app
  the person used, each action, the bytes.
- It cannot keep its own push out of the log or write a row.
- It can crowd the log: older rows go past 5,000. It cannot pick which.
- What it or a node writes into a row is shown as text by Activity, never as markup.
- It cannot raise the notice of a transaction "not sent from this browser", and cannot keep
  one from being raised: the channel is this origin's, and what an app sends through the
  supervisor has a row. A transaction an app sends as the person is the person's own row,
  with the app's name on it.
- It cannot ask what the person was not told of, and cannot say they were told so that Home
  stays silent: `signed-missed` and `signed-told` are answered only to the dock's top page,
  on `dock`, for who is signed in. With leave it reads `told` on a row, as it reads the rest.

WHO HOLDS A KEY OF THE ACCOUNT and sends from elsewhere:

- is written down, by the id, in every browser of the person that has a page of the network
  open as the account at that time; Home there, if it is open, is told within about half a
  second of the node's answer to the sender (261 to 390 ms on a node);
- is NOT seen where no page was open (below, "Not built"), and, on a chain without
  gofractally/psibase#2720's fix, NOT where the transaction has more than 64 other senders
  before the account: such a chain tells the first 64 (`maxUiEventAudience`; `Transact.cpp`).
  With the fix the chain says it in one event for each 64 senders, all of the same id, and
  every sender is in one of them; the reader takes the one that names its account and needs
  no change (`signed-applied.test.ts`, "MORE THAN 64 SENDERS");
- can crowd the log: each transaction is a row, and past 5,000 the person's oldest go.

## Not built

- A proof. A row says only what the node answered.
- THE NEW ACCOUNT'S FIRST TRANSACTION. In a sign-up the invite's own page sends two
  transactions by itself, from its own origin (`packages/user/Invite/ui/src/accept.ts`): the
  one that makes the account, signed with the invite's key, and the account's first, which
  takes the invite's gift and which the vault signed with the account's own key. Neither
  passes this origin, so neither has a row. The second is the person's own and belongs in the
  log; the walk says so on every run. (A way: the vault's window hands its bytes and the
  node's answer on with the rest of what it carries to Home.)
- Any other page that signs and sends by itself with the page library's `rpc.ts`
  (`signAndPushTransactionToBlock`): it holds its own key and does not pass this origin.
- WHAT WAS APPLIED WHILE NO PAGE LISTENED (the browser closed, the connection down) is not
  noticed. It takes a reading of the chain's history of `applied` for the account when the
  connection is back, from the block it last heard.
- A person's devices telling each other what they send ("no surprises", the owner,
  2026-12-19). Until then every send from another device is "not sent from this browser".
- Home's notification itself (its words, the system notification) is Home's, and so is
  asking `signed-missed` when it loads. With Home closed, nothing is shown until Home or
  Activity is opened; a notice with no page open is the push service's.
- More than 64 senders in one transaction: the chain tells the first 64, until
  gofractally/psibase#2720's fix is on it.
- An action a service takes AS the account inside another's transaction is not announced:
  the event is about who sent.
- A sign-up's first transaction as the new account is sent by the invite's page (above) and
  has no row. It is applied before the account has a host here, so nothing is said of it. One
  whose answer was lost and that lands later would be called "not sent from this browser".
- A log in the command-line client.
- A push in a role is filed under the role's account, not the person's.
- NOTHING LISTENS AS A ROLE'S ACCOUNT. Every host, a role's too, listens as the signed-in person
  (a role's host is the person's with its plugins told the role). So the notice's `account` is
  always the person's, Home is never posted one for a role, and `signed-missed` has none. What
  is applied as a role's own account (a shared account's approved send today; a send made
  directly as the role once that is built) is not marked on its row by the event and is not
  called "not sent from this browser" in anybody's browser.
- Rows are plain at rest in the browser.
- A NAME WITH NO SPELLING IN ITS NUMBER (long names: an account or a method whose name does
  not fit the number is a hash of it) is written in an action as the codec writes such a
  number, `#` and 13 characters: an action's sender, service and method are read from the
  bytes, and the log does not ask Accounts for a spelling. One name is spelled all the same,
  the reader's own: the log is the account's by either text (`filedAs` in `signed-rows.ts`),
  a row the plugin pushed is filed by the sender in its bytes, the person reads by name, and
  the row is handed over under that name, with that name where an action's sender is the
  same number. Leave to read is kept the same way. Another long-named sender, a service or a
  method with no spelling stays number text.
- Fuel per transaction in a row (a row is additive: it has room).

## Tests

`src/host/`: `signed-log.test.ts` (the notes, the rows, the store), `signed-sites.test.ts`
(every place that pushes), `signed-reader.test.ts` (whose log, the leave, the dock's five
actions), `signed-ask.test.ts` (when the person is asked, what ends a question),
`frame-signed.test.ts` and `frame-signed-ask.test.ts` (through the real frame),
`page-signed.test.ts` (the page library's side). `src/plugin/signed-push.test.ts` (a
plugin's push through the real request path). Activity: `packages/user/Activity/tests/`.
No surprises: `signed-applied.test.ts` (the event as a node sent it, pinned; own, said,
asked, elsewhere, twice, several hosts, the late row), `signed-said.test.ts` (the channel, on
a real `BroadcastChannel`), `host-applied.test.ts` (the host opens its connection and tells
the dock, and only it), `frame-background.test.ts` (the frame's gate), `signed-erase.test.ts`
(the eraser), `signed-missed.test.ts` (what the person was not told of: both stores, the
dock's two actions and who they are answered to, the app the frame names),
`signed-long-names.test.ts` (an account whose name is too long for its number).

ON A NODE: `ui/e2e/signed-log.mjs`, Chromium with a virtual passkey against a running chain
(`tools/page-load/boot-chain.sh`, then `psibase install Activity`):

```
PSIBASE_HOST=<host> PLAYWRIGHT_CORE=<dir with node_modules/playwright-core> node signed-log.mjs <https-port>
```

A new account sends a transfer from the wallet's page; the row's id is the id the node
answered and the SHA-256 the walk takes of the bytes as they left the browser; the row holds
those bytes and the node's level, outcome and block. Then: every push the browser made has a
row if a document of this origin sent it; a refused push is a row; the log outlives the tab;
no app reads it without leave; with leave the page library's call gives the rows; a
transaction from the App Store's page inside Home names the App Store, shown in Home; signed
out, nothing is read and the rows are kept. The leave is written by the walk in this
origin's frame, standing in for Home. It was seen to fail on a supervisor with no log and on
one that does not note the node's answer.

ON A NODE, ONE ACCOUNT ON TWO DEVICES: `ui/e2e/signed-applied.mjs`, two Chromium profiles
that share nothing and an account held by a key file imported on both:

```
PSIBASE_HOST=<host> PSIBASE=<the psibase client> CHAIN_DIR=<the node's directory> PLAYWRIGHT_CORE=<dir> node signed-applied.mjs <https-port>
```

What device A sends is its own row with the event on it, and Home is posted nothing. Device B
sends: device A, which did nothing, has a row "elsewhere" with the id that left B and the
block the node told B, and Home's top window on A is posted one notice. The other way round.
A payment TO the account is nobody's row. Home loaded again, and every tab closed and opened
again: nothing is posted twice, and the next one is posted once. An app with leave reads the
row. It was seen to fail on a supervisor without this (no event on the row) and on one that
tells at the first miss (Home is posted a notice for the device's own send).
