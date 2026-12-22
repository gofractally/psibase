# The log of what was sent: every transaction this browser pushes is written down, and an app reads it only by the person's leave

The Supervisor writes down every transaction it pushes as a person before the request leaves,
and adds what the node answered. The record is the person's, kept in the browser. An app
(Activity is the first) shows it to them, and reads it only after they said so in Home.

**No proof is in it.** Every answer in a row is the node's word. A proof that a block holds
the transaction, checked on the device, is a later stage; a row has room for it.

## What is kept

| | |
|---|---|
| a note | written to this origin's `localStorage` (`psibase-client-host-signed-pending:<name>`) by `noteSending`, synchronously, BEFORE the POST: the bytes (up to 16 KiB), the time, the host it goes to, and whose page sent it |
| a row | in IndexedDB `psibase-client-host-signed`, store `sent`, at `[chain, account, time, name]`: what `host/signed-rows.ts` reads from the bytes (the id, each action's sender, service, method and size, the block it named, its expiration or sequence, how many claims and signatures) and what the node answered (status, level, outcome, block, the id it named, its error text, the action a refusal named). A trace is never kept |
| a line | store `readers`, at `[chain, account, app]`: `{ allowed, at }`. An app that asked has one |
| what is remembered | store `remembered`, at `[chain, account, the first 16 bytes of the id]`: `{ at, rows }`, the date the transaction was first sent and how many rows hold it now. The key's last part is bytes, not text |
| the count and the settings | store `accounts`, at `[chain, account]`: `{ whole, pruned, remembered, lines, bytes, keep? }` (`bytes`: the rows'; `lines`: how many remembered lines there are, held by a row or not). Written in the same database transaction as every write and removal of a row, so it is never counted again from the rows |
| the whole rows that have a large part | store `large`, at a row's own key, no value: the oldest row there is to prune is found without reading every row. A key there with no row under it (it should not be) is removed where it is met and ends no run |

The database is at version 2 (`HOST_SIGNED_VERSION`). One of an earlier form is made anew when
it is opened, not read: its rows and its leave are gone (`makeSignedStores` in
`storage-keys.ts`). There is no second way of reading a row.

### How much of a transaction a row keeps

| | What the row holds | When |
|---|---|---|
| whole | the bytes that were sent | the transaction is at most 1 MiB (`KEPT_BYTES`); whatever its size where everything is kept (below) |
| pruned | what is read from the bytes, as in any row, and each named action's arguments where they are at most 16 KiB (`SMALL_ARGUMENT`); arguments of more as their size and their SHA-256. The row says `pruned` | the transaction is larger; or the person's quota was reached (below) |
| remembered | no row: the first 16 bytes of the id and the date it was first sent | always, of every transaction that had an id, from its first writing; all that is left when the row has gone for its age or for the quota |

A pruned row still has the transaction's id, which is the SHA-256 of the whole packed
transaction, so bytes shown later can be checked against it, and a large argument against
its own hash. In the database a hash is its 32 bytes (the id, a large argument's SHA-256);
it is hex only where it is handed to a page to be shown.

What is remembered is what tells a transaction this browser sent from one it did not, after
the row is gone: half of the id is enough for that. It is never removed for age or quota.

A row names at most 64 actions (`MOST_ACTIONS`) and says how many there were. Bytes that
are not a transaction are kept up to the same bound; above it the row says their size and
why they could not be read.

EVERYTHING IS KEPT (`keptHere`) where the browser says it keeps this origin's storage
(`navigator.storage.persisted()` answered yes) OR Home told this window it is more than a
browser tab (the installed app, or a node of the person's own). Either is enough, and a tab's
word takes nothing back: a visit in a plain tab does not put a tab's limits on what the
installed app kept under a browser that keeps the storage. What Home told is held in the
window's memory only (`tellLevel`): a level is a window's, and the installed app's window and
a plain tab of the same browser share this origin's storage. Left over: where the browser
does NOT say it keeps the storage, the installed window is told "installed" and a plain tab
of the same browser shares its storage, a fold in the tab applies the tab's limits to both.

### How long, and how much: the person's two settings

Two settings, the account's own on this network in this browser (`SignedKeep`): `keepDays`
(a row sent more than that many days ago goes) and `quota` (bytes the account's rows may
use). 0 is no limit. Until the person sets them: no limit of age, and 256 MiB (`TAB_QUOTA`)
where not everything is kept, no limit of space where it is. The store takes only whole
numbers, 0 or more, for both (and for the time they are applied at), whatever a request
checked before it.

They are applied after every fold, to each account the fold wrote to (`settle`), in this
order:

1. THE AGE. Every row sent before the day the person set becomes its remembered line.
2. THE QUOTA, FIRST. While the count is over: the oldest whole row that has a large part (an
   argument above 16 KiB, actions past those the row names, or bytes that are no
   transaction) keeps its pruned form. No row goes for this. A whole row with no large part
   is not pruned: its pruned form would lose the bytes and save next to nothing.
3. THE QUOTA, THEN. While the count is still over: the oldest row becomes its remembered
   line.

Never a newer row before an older one of its kind, and never more than brings the count
under.

THE QUOTA BOUNDS THE ROWS, NOT WHAT IS REMEMBERED. The lines are counted apart and held
against no limit, because nothing removes them: were they held against the quota, then once
the lines alone passed it (43,690 transactions at 1 MiB) every new row would go at once and
the log would keep nothing from then on. With every row gone the count is under, always.

A row is counted as what it keeps of the transaction and 256 bytes for the rest
(`ROW_BYTES`): a whole row its bytes; a pruned one its small arguments and 32 for each hash.
A remembered line is 24 (`LINE_BYTES`). `space` says `bytes` (all of it), `rowBytes` (the
rows': what the quota is held against) and `lines`. These are figures to set a quota
against, not what the browser's own accounting would say.

`settle(..., dry)` works out the same figures and writes nothing (it opens the database for
reading only): `{ toPruned, toRemembered, bytes }`. It is what Home shows the person before
a limit is lowered (below, "For a page: the space, and the two settings").

The log outlives a sign-out. "Erase what this browser kept" removes all of it: the rows, the
leave, what is remembered, the count and the settings. Clearing one app's host state removes
that app's line and nothing else.

A row's `state` is one word for what the node said: `sent` (no answer recorded), `unknown`
(the node stopped waiting), `accepted`, `in-block`, `final`, `not-in`. `differs` is true where
the node answered with another id than the one that was sent.

## What a transaction was billed

A row in a block may say what the network billed for it:

| on the row | |
|---|---|
| `billed` | `{ cpuNs, netBytes, diskAdded, diskRemoved, cost }`: the time it ran (ns), its size (bytes), the billed bytes its writes added to the chain's state and those they removed, and what that cost in all, in the billing token's smallest unit (below nought: more was paid for disk given back than was charged). Each as digits: they are 64-bit numbers, and a row is JSON on its way to a page |
| `billShared` | `{ bills, sent }`: the paying account got that many bills in the block, and this browser sent that many of its transactions in it. They are not told apart, and the row has no figures |
| neither | no bill was heard for it in this browser |

**Where it comes from.** The billing service (`vserver`) emits one UI event to the PAYER of
each transaction, `Billed` (`packages/system/VirtualServer/INTERFACE.md`): 201 bytes, kept
nowhere on the chain unless the account asked for a history. Its own plugin subscribes to
that service's events for its user while it is loaded, and it is loaded before a transaction
is built (it is asked for the fuel). The events arrive on the host's one event socket.
`host/events.ts` hands each block's events of a subscription to `host/billed-tap.ts`, which
reads the bills among the billing service's and says them (`host/billed.ts`): an account's
bills of that block as their number, with the one bill's figures where it is one. Whoever
serves the host's frames (`host/remote.ts`) posts that to every frame on the host, as
`billed`, where the account is the host's user. A frame hands it to the log
(`signed-log.ts` `heardBilled`), which holds it in memory if the frame sent something in the
last ten minutes, and the fold ties it to the rows (`signed-rows.ts` `billsFor`). What a
frame is handed is checked as anything another context says: an account's name, a block's
number, a count from 1 to 65,535 (`MOST_BILLS`; a sum stays at it), and the one bill's five
figures as digits.

**Nobody new is told anything, and the node is asked nothing more.** No request is added, no
subscription, no query; the billing service and its plugin are as they were, and none of the
plugin's tables is read. What moves is inside this origin: from the user's host to the
user's frames. An app the person gave leave to read the log reads the figures on its rows.

**A bill names no transaction**, so it is tied by its block alone, and only where that leaves
no doubt:

- THE ROWS OF A BLOCK'S BILLS are those the node says are in that block (`in-block` or
  `final`) and whose payer is the billed account. The payer is the sender of the
  transaction's first action.
- ONE BILL AND ONE ROW: the row gets the figures.
- ANYTHING ELSE: each of those rows gets `billShared`. Nothing is guessed, by size, by order
  or by what is left over. A row that had figures loses them when a second row or a second
  bill of its block turns up.

The node sends a transaction's events as it is applied, a notice for each transaction, so a
block's bills come one by one and are added up; a bill said twice is then one of two, which
is told apart from nothing, and is never one of one by mistake.

**When a row in a block has no bill.** All of these read "Not heard on this device" in
Activity:

- the billing plugin was not loaded in the host that sent (a push by a sign-in page; a host
  whose subscription had dropped at that moment);
- the account turned its billing events off (`BILLING_QUIET`);
- ANOTHER ACCOUNT PAYS (the account of a role; a sponsor): the bill goes to that account;
- the frame that sent was closed, or reloaded, before the answer was folded: a bill is held
  in the frame's memory only, for ten minutes, for at most 32 blocks;
- the row is not among the account's newest 32 when the bill is tied;
- the transaction failed or expired: only a row in a block is tied.

**Not told apart, though only one transaction was sent from here**: another device of the
account sent one in the same block; or the same bill was heard twice. That happens when the
chain gave up a block and applied the transaction again in a block of the same number (the
bills of both are counted), and when one frame is on two hosts that both hear the user's
bills (the user's own and the same user's in a role, in a browser with no shared worker).

**What the tie rests on.** The payer gets one bill for each of its transactions in a block,
or none at all. Not seen from here: an account whose billing events were turned off or on
inside that very block, with another device's transaction beside this one. And the figures
are of the block the node named when it answered: where the chain switched forks afterwards,
they are of the block that was left, like the answer itself. The figures are the node's word
as the answer is; nothing checks them.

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

## For a page: reading

```ts
const { rows, more } = await clientPlugin().signedLog(account, { limit, before, ask, onAsking });
const { rows: [row] } = await clientPlugin().signedLog(account, { at, name });   // one row, with each action's arguments
const { rows: [all] } = await clientPlugin().signedLog(account, { at, name, whole: true });   // and the bytes that were sent
```

A row says how much of the transaction this device holds: `holds` is `"whole"`, `"pruned"`
or `"names"` (what it names and no arguments: a row from before the pruned form, or one
whose bytes were not kept or could not be read). A list hands no bytes, no arguments and no
hash. The one row asked for by `at` and `name` hands, for each action it names, `data` (hex)
where the arguments are at most 16 KiB, and `hash` (hex, their SHA-256) where they are
larger or were pruned. With `whole: true` it also hands `bytes`, the whole signed
transaction as hex, and nothing else: a large argument is in those bytes. That can be two
megabytes of text, so a page asks for it only to show it.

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

## For a page: the space, and the two settings

```ts
const space = await clientPlugin().signedSpace(account);
const then = await clientPlugin().signedKeep(account, { keepDays, quota }, { onAsking });
```

Both are the same `signed` request as a reading (`space: true`; `keep: { keepDays, quota }`),
from the same page, under THE SAME LEAVE, and refused in a reading's own words. The count is
of the person's whole record (how many transactions of every app, how old, how much), so an
app with no leave learns nothing from the first and changes nothing with the second. On a
page in Home an app that never asked is put to the person for the leave first, as for a
reading.

What comes back (`SignedLogSpace`):

| | |
|---|---|
| `bytes`, `rowBytes` | all that is counted, and of it the rows' (what the quota is held against) |
| `whole`, `pruned`, `remembered` | how many transactions are held whole, as less than whole, and only as their remembered line |
| `lines` | how many remembered lines there are (24 bytes each; no setting removes them) |
| `oldest` | when the oldest row was sent (ms); 0: there is no row |
| `keepDays`, `quota` | THE SETTINGS THAT HOLD: the person's, or those that hold where they set none. 0: no limit |
| `ceiling` | the most the space may be set to here: 1 GiB (`TAB_CEILING`) where not everything is kept, and "no limit" is above it. 0 where everything is kept: there is no such bound |
| `kept` | `true`: everything is kept here. `false`: the browser said it may clear this storage, or Home said this window is a browser tab. ABSENT: nobody said, which is not "no", and a page does not show "may be cleared" for it |

`signedKeep` resolves with the space as it then is. WHEN A CHANGE IS TAKEN AT ONCE AND WHEN
THE PERSON IS ASKED (`host/signed-keep.ts`):

- NEITHER LIMIT IS LOWERED (0, no limit, counts as the highest) and the space is within
  `ceiling`: taken at once, nobody is asked, and nothing is removed at that moment. Nothing
  goes for it, then or later, that the settings before it would not have removed.
- A LIMIT IS LOWERED: Home puts it to the person, ALWAYS, with what it removes today, which
  may be nothing (seven days set today removes tomorrow what is six days old now). The call
  WAITS, however long (`onAsking` is called when it starts to wait). On their yes the
  settings are written and applied.
- It rejects `refused`, with a sentence for the app to show, and nothing changed, where: the
  person said no; the question was up five minutes with no answer (`KEEP_UP_MS`) or its page
  closed; they said no within the last minute (`KEEP_AGAIN_MS`: nobody is asked); a question
  from that app about that account's settings is already up; the page is not in Home, so
  there is nobody to ask (a page at its own address raises a limit and lowers none); the
  space is above `ceiling`; the two numbers are not whole numbers, 0 or more. Otherwise as a
  reading: `no-leave`, `another-account`, `unavailable`.

**A page calls `signedKeep` only from the person's own choice, on a screen that shows the
settings.** The supervisor cannot see that. What bounds an app that does not is the list
above.

## For Home

Home's top page talks to the `/host.html` frame it holds, in the envelope of its `call`, as
for the outside hosts and the background switches (`host/signed-dock.ts`; the frame answers
ONLY the dock's top page, and tells only it).

**Carry** (`Home/ui/src/carry.ts`): `signed` in `CARRIED` and in `BACK`, and `"signed"` in
`CARRIES`. Until Home says it carries `signed`, a page in Home is told the supervisor has no
such call and asks nothing. Of a page's `signed` Home passes on the account and `before`,
`limit`, `at`, `name`, `ask`, `whole`, `space` and `keep` (of `keep` its two numbers, and
nothing else a page wrote beside them). The request is held to the page library's own shape
first (`isClientPluginRequest`, the checker this frame's entry uses): one with a mark of the
wrong shape is NOT CARRIED AT ALL, as Home's other malformed requests are not. It is never
sent on without the mark, which the frame would answer as a plain reading of rows. What the
frame answers goes back to the page as it came, the same object: a whole row's actions, the
bytes of each and the bytes that were sent are not read or made anew on the way.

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

**An answer, and a load of Home's page before the line is written.** The frame writes the
line only after steps of its own that each wait (who is signed in, its store, the write), and
it goes with Home's page. Where the tab is sent to another address, or loaded again, between
the press and the write, no line is written; the app's page reads again when it is next
open, the frame asks again, and the person would be asked what they have just answered. So
HOME KEEPS EACH ANSWER FROM THE PRESS UNTIL THE FRAME'S WORD ON IT
(`Home/ui/src/signed-kept.ts`, put between the hooks and the sheet in `signed.tsx`): in the
tab's session storage (a load leaves it; no other tab reads it), written in the press's own
task before anything is sent, for the account and the app, and for 30 seconds at most, which
is less than the minute this frame waits after a no. A `dock-signed-ask` about that app, for
that account, within that time IS ANSWERED AT ONCE with the answer that was pressed and the
`shown_ms` it was pressed at, on the new question's channel, and no sheet is drawn. The
frame's word on an answer ends what is kept of it, whatever the word; where the frame does
not take a kept answer, or says nothing, the question is put after all. NOTHING NEW IS ASKED
OF THIS FRAME: it sees its question answered, with a time in view that was true when the
person pressed (it holds that time to its least, 1200 ms, and to nothing of its own clock).

| action | Home sends (beside `type: "CLIENT_PLUGIN_REQUEST"`, `channel`, `action`) | answered |
|---|---|---|
| `signed-allow` | `{ id, app, asked: { app, shown_ms } }` | `{ id, ok: true }` |
| `signed-deny` | `{ id, app }` | `{ id, ok: true }` |
| `signed-leave` | on `dock/<app>`: `{ id }` | `{ id, ok: true, allowed, at? }`: that app's line (`at` absent: it never asked) |
| `signed-list` | on `dock`: `{ id, live? }` | `{ id, ok: true, apps: [{ app, allowed, at }] }`: every app with a line, of who is signed in, by name. With `live: true` the same message with the same `id` comes again after every change, until `signed-unwatch` or another live list |
| `signed-unwatch` | on `dock`: `{ id }` (the live list's `id`) | `{ id, ok: true }` |
| `signed-keep-yes` | on the channel of the page the question was put for: `{ id, ask, shown_ms }` | `{ id, ok: true }` |
| `signed-keep-no` | on that channel: `{ id, ask }` | `{ id, ok: true }` |

`signed-allow` and `signed-deny` are taken on one of three channels:

| channel | what it is | the rule |
|---|---|---|
| the channel of a page of that app which Home carries | the answer to the question | the line's `app` is that page's app |
| `dock/<app>` | Home's own channel for the app | the line's `app` is the channel's; leave is GIVEN only while Home carries a page of that app |
| `dock` | the switch in Settings | only for an app that HAS a line; no page need be open. `shown_ms` is how long the row was in view |

A refusal is `{ id, ok: false, why }` and nothing changed:

| `why` | the check |
|---|---|
| `not-the-dock` | the message's origin is `home.<network>` in this frame's scheme and port, AND its window is this frame's parent, AND that parent is the top window; and the channel is one the action is taken on (for `signed-keep-yes` and `signed-keep-no`: the channel of a page Home carries, and no other) |
| `not-signed-in` | who Home is entered as, read by the frame at each message and at each change it tells; never from a message |
| `not-this-app` | the line's `app` is not the channel's app; or leave was asked on `dock/<app>` with no page of the app carried |
| `not-a-line` | `app` is not an account's name; in an allow, `asked` does not name the same app with a number; in a `signed-keep-yes` or `signed-keep-no`, `ask` is not a number, or a yes says no `shown_ms` |
| `too-soon` | an allow, or a `signed-keep-yes`, with `shown_ms` under 1200 |
| `not-asked` | on `dock`: the app has no line. Settings turns the switch of an app that asked, and of no other. For `signed-keep-yes` and `signed-keep-no`: no question of that number is up on that channel for who is signed in |
| `unavailable` | the browser refused the storage |

**The question before a limit is lowered** (`host/signed-keep.ts`). When a page Home carries
asks for a change of the two settings that lowers a limit, the frame sends on THAT PAGE's
channel:

```ts
{ kind: "dock-signed-keep", session, ask, app, account, was, asked, removes }   // draw the question
{ kind: "dock-signed-keep-over", session, ask }   // nobody answered in five minutes: take it down
```

`was` and `asked` are `{ keepDays, quota }` (0: no limit): the settings that hold, and those
asked for. `removes` is `{ toPruned, toRemembered, bytes }`, what `asked` would remove today:
how many whole transactions would keep only their pruned form, how many records would be left
as their remembered line, and the bytes that frees. All three can be 0, and the question is
put all the same. `ask` is the question's number, counted apart from `dock-signed-ask`'s.
The words are Home's, and so is the app's name (from Home's own list): of what an app wrote,
the message holds only the two numbers of `asked`, which the frame checked are whole.

Home answers on the same channel with `signed-keep-yes` or `signed-keep-no` (the table
above). A sheet closed with nothing pressed is a `signed-keep-no`. AT A YES the frame works
the figures out again. If more would go than Home showed, nothing is written and a NEW
`dock-signed-keep` comes, with a new `ask` and the new figures: the person is asked again.
Otherwise the settings are written and applied, and the page's call is answered. After a no,
a change from that app for that account is refused for a minute, and nobody is asked. One
question at a time for an account and an app. `dock-signed-keep-over` comes only for a
question that timed out: not after Home's own answer, and not where the page's channel
closed (Home closed it).

What Home does with it (`Home/ui/src/carry.ts` `signedKeepHeard` and `signedKeepAnswer`, the
sheet `signed-keep.tsx`, its words and its line of questions `signed-keep-core.ts`):

- The question is taken only on the channel of a page of that same app. One that names
  another app, or comes on the terminal page's channel or on no page's, is dropped and said
  in Home's log.
- ONE SHEET AT A TIME. Another app's question waits its turn, first asked first, as Home's
  question about reading the log does; all of Home's sheets share one line of turns.
- Both answers take no press for 1.2 seconds from when the sheet is in view; the × and
  Escape close it at once. `shown_ms` is Home's own count from when the sheet was really in
  view (not covered by another of Home's windows, the document in front), started anew when
  it comes back into view.
- "Not now", the ×, Escape and a sheet closed with nothing chosen send `signed-keep-no`.
- A new `dock-signed-keep` on that channel for that account takes the place of the one that
  is up, with its figures. Where the person had said yes to that very change and the frame
  had taken the yes and not yet answered the page, the sheet says that the figures changed
  and that nothing has been removed.
- A YES THE FRAME TOOK LEAVES THE SHEET WHERE IT IS until the frame's next word on that
  channel: the question once more (the same sheet stays, only what it says changes, and both
  answers have their 1.2 seconds anew), or its answer to the page (the settings are written:
  the sheet goes then). Meanwhile the sheet takes no answer; the × and Escape take it down
  and send nothing, for the yes is given.
- A question of a frame that was replaced (another `session`) is over when the next frame
  asks. `dock-signed-keep-over`, a closed channel and a page that is gone take the sheet down.
- A REFUSED YES LEAVES A TRUE PICTURE. `too-soon`: the question stays, to be answered again.
  `not-asked`: the sheet says the history is kept as it was and that the question is no
  longer open, with one press, "Close", which sends nothing. `not-the-dock`,
  `not-signed-in`, `not-a-line`, `unavailable`, and no word from the frame in time: the sheet
  says the history is kept as it was and why, in Home's words, with "Close", which sends
  `signed-keep-no` (the app's page is still waiting for its answer).

**How Home's window runs.** Home's top page says it on `dock`, when the frame is up and again
at every change of it:

```ts
{ type: "CLIENT_PLUGIN_REQUEST", channel: "dock", action: "level", level }   // no id, and nobody answers
```

`level` is `"web"` (a tab of a browser), `"installed"` (the installed app), `"light"` or
`"full"` (a node of the person's own). Any of the last three makes this window keep
everything (above, "EVERYTHING IS KEPT"), and a page that asks for the space is told
`kept: true`. `"web"` is told as `kept: false`. A word that is none of the four leaves the
level untold, whatever was told before. The frame takes the word only from Home's top page
(the three checks of `not-the-dock`: the origin, this frame's parent, and that parent the
top window) and drops it from anybody else; it holds it in the window's memory
(`tellLevel`) and writes it nowhere, so Home says it in every new window. Home's side:
`Home/ui/src/carry.ts` `levelIs` (sent when the frame is up and at a change, not where the
level is what the frame was told) and `pwa-core.ts` `levelTold`.

THE SAME WORD GOES TO EVERY PAGE HOME CARRIES, in the dock's hello and at a change
(`{ dock: 1, type: "level", level }`), so that an app can say in a line of its own that what
it keeps here may be lost in a browser tab; and ONE CALL of the page library, `dock.improve()`,
asks Home to open its sheet "Improve your experience" over the app in front, where the ways
out are shown once for every app. The contract, with when the sheet is opened and what the
call resolves with: `DOCK-APPS.md`, section 15. This frame has no part in either.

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
- Without leave it learns nothing of the space the records use and changes no setting.
- With leave it can RAISE the two limits with nobody asked, in a tab up to `ceiling`: the
  records may then use more of the device, and nothing is removed by it. It cannot lower one
  without the person's yes on Home's own sheet, which shows what would go. It can have Home
  put that sheet up: one at a time for an account, and none for a minute after a no.
- It can crowd the log. With a quota, older rows are pruned and then go as it sends more,
  oldest first; it cannot pick which. What is remembered of each transaction stays: a line
  of 24 bytes for each one sent, which no setting bounds and which cannot crowd the rows
  out (the quota is held against the rows alone). What bounds how fast lines are made: a
  line is made only for a transaction this origin pushed, which takes the person's own
  action or the app's leave to send in the background (off until the person gives it, and
  limited in rate), and fuel under that app's budget.
- What it or a node writes into a row is shown as text by Activity, never as markup.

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
- Telling the person of a transaction applied as them that this browser did not send, and one
  device telling the person's others what it sent ("no surprises", the owner, 2026-12-19).
- A log in the command-line client.
- A push in a role is filed under the role's account, not the person's.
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
- A BILL FOR A TRANSACTION ANOTHER ACCOUNT PAYS FOR (a role's account, a sponsor), and a
  bill kept past the frame that heard it ("What a transaction was billed").
- OF HOME'S SHEET FOR A LOWERED LIMIT AND ITS CARRY OF `whole`, `space` AND `keep`, WHAT A
  RUNNING NODE HAS NOT SHOWN. Seen on a node, in Chromium and in Playwright's WebKit
  (`ui/e2e/signed-log.mjs`, "On a node" below): the bytes reach Activity inside Home; the
  space is this frame's count; a raise is taken at once; a lowering is put to the person in
  Home's page and waits; a limit that removes rows removes exactly the oldest; a no changes
  nothing and is quiet for its minute. NOT seen on a node, and held without a browser: the
  question closed with nothing pressed, no answer in its time, figures that change between
  the question and the yes, a row in its shorter form, a limit of age that removes something.
- IN WEBKIT THE LOG IS ONE FOR EACH ADDRESS IN THE ADDRESS BAR. That engine keeps a frame's
  IndexedDB apart for each top-level origin, on one site too (gofractally/psibase#2376), and
  the log is this origin's IndexedDB. So what this frame noted under an app's own tab is not
  in the log it reads under Home, and Activity in Home lists only what was sent inside Home;
  the space counted, the two settings and the remembered lines are each address's own as
  well. Seen on a node in Playwright's WebKit (a transfer sent from the wallet's own tab is
  not in Activity's list; one sent from the wallet inside Home is). Nothing is built against
  it and the person is told nothing of it yet. Whatever comes to flag a transaction "not
  sent from here" must not take one sent under another address of the same browser for a
  stranger's.
- HOME'S WORD ON HOW ITS WINDOW RUNS ("For Home") HAS NOT BEEN SEEN ON A RUNNING NODE: each
  side is tested by itself, with the other's message played by the test. The frame's entry
  (`host-entry.ts`), which lets the word in to the frame, is under no test. The frame does
  not ask the browser to keep its storage (`persist()`): that is Home's to ask.

## Tests

`src/host/`: `signed-log.test.ts` (the notes, the rows, the store), `signed-depths.test.ts`
(whole and pruned, and what a page is handed of each), `signed-space.test.ts` (the count,
the two settings and what they remove, what is remembered, the database's form),
`signed-erase.test.ts` (what a sign-out, one app's clearing and the erase each leave),
`signed-billed.test.ts` (which rows a block's bills are tied to, and the fold),
`billed-tap.test.ts` (the bill read from the node's event; the socket's one line),
`remote-billed.test.ts` (from the host to its frames),
`signed-long-names.test.ts`, `signed-sites.test.ts`
(every place that pushes), `signed-reader.test.ts` (whose log, the leave, the space, the
dock's seven actions), `signed-ask.test.ts` (when the person is asked, what ends a question),
`signed-keep.test.ts` (when a change of the settings is taken at once and when the person is
asked; the questions that are up), `frame-signed.test.ts`, `frame-signed-ask.test.ts` and
`frame-signed-keep.test.ts` (through the real frame), `frame-signed-level.test.ts` (Home's
word on how its window runs, through the real frame), `page-signed.test.ts` (the page
library's side; what its calls post is also in common-lib's
`test/client-plugin-frame.test.mjs`). `src/plugin/signed-push.test.ts` (a
plugin's push through the real request path). Activity: `packages/user/Activity/tests/`.
Home's side, in `packages/user/Home/ui/src/`: `carry-signed.test.ts` and
`carry-signed-keep.test.ts` (what is carried, the two questions and Home's answers, with the
frame's messages played by the test), `signed-keep-core.test.ts`, `signed-keep-view.test.ts`,
`signed-keep-wire.test.ts`, `carry-level.test.ts` (the word on how the window runs),
`signed-kept.test.ts` (an answer and a load of Home's page before the line is written, played
with a tab's storage and a frame for each load); each
with planted faults (`*.faults.mjs` beside them; `level.faults.mjs` plants this frame's half
of that word too).

ON A NODE: `ui/e2e/signed-log.mjs` against a running chain (`tools/page-load/boot-chain.sh`,
then `psibase install Activity`), in Chromium with a virtual passkey or, with
`WALK_BROWSER=webkit`, in Playwright's WebKit with a passkey of the walk's own. WebKit needs
the chain under a name it takes for one site (`<name>.lvh.me`, with `PSIBASE_CA` the
directory of that name's certificate authority); the file's head says what stands in for
Safari there, and that it is not Safari.

```
PSIBASE_HOST=<host> [PSIBASE_CA=<dir>] [WALK_BROWSER=webkit] PLAYWRIGHT_CORE=<dir with node_modules/playwright-core> node signed-log.mjs <https-port>
```

A new account sends a transfer from the wallet's page; the row's id is the id the node
answered and the SHA-256 the walk takes of the bytes as they left the browser; the row holds
those bytes and the node's level, outcome and block. Then: every push the browser made has a
row if a document of this origin sent it; a refused push is a row; the log outlives the tab;
no app reads it without leave; with leave the page library's call gives the rows; a
transaction from the App Store's page inside Home names the App Store, shown in Home; signed
out, nothing is read and the rows are kept. For the wallet's own tab the leave is written by
the walk in this origin's frame, standing in for Home, which asks only for a page it shows.

INSIDE HOME, with Home's own question answered by a press: the wallet in Home's dock sends
a transfer from its Send screen, and its row names the wallet, shown in Home; Activity lists
it and shows its arguments, its bill and the bytes that were sent; Activity's line and its
screen of what is kept say what the walk counts in the browser's database by a reader of
its own, which is this frame's running count; a raised limit is taken at once and Home asks
nothing; a lowered one comes up in Home's page with what would go today, and nothing
changes until the answer; a space that holds all but the oldest rows to the byte removes
exactly those, their remembered lines stay, and Activity lists what is left; "Not now"
changes nothing and the same change asked again at once is refused with nobody asked. Home
goes on showing Activity after a press on a line of its list (gofractally/psibase#2723).

It was seen to fail on a supervisor with no log and on one that does not note the node's
answer; and, each on a chain of its own, on one that takes a lowered limit unasked, one that
settles the space a row too far, one with no quiet minute after a no, one that puts a raise
to the person, and on a Home that carries "Keep less" to this frame as a no: each at the
step that says so.
