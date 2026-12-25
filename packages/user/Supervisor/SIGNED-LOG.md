# The log of what was sent: every transaction this browser pushes is written down, and an app reads it only by the person's leave

The Supervisor writes down every transaction it pushes as a person before the request leaves,
and adds what the node answered. The record is the person's, kept in the browser. An app
(Activity is the first) shows it to them, and reads it only after they said so in Home.

**Every answer in a row is the node's word.** Where a node gives, with its answer, a proof
that the block holds the transaction, this device checks it (`host/inclusion-proof.ts`) and
the row holds it where it checked. It is the sender's own assurance that the block of that id
holds their transaction, and it never leaves this frame: a reader of the log is told what is
proven (which block, and when), never given the proof.

## What is kept

| | |
|---|---|
| a note | written to this origin's `localStorage` (`psibase-client-host-signed-pending:<name>`) by `noteSending`, synchronously, BEFORE the POST: the bytes (up to 16 KiB), the time, the host it goes to, and whose page sent it |
| a row | in IndexedDB `psibase-client-host-signed`, store `sent`, at `[chain, account, time, name]`: what `host/signed-rows.ts` reads from the bytes (the id, each action's sender, service, method and size, the block it named, its expiration or sequence, how many claims and signatures) and what the node answered (status, level, outcome, block, the id it named, its error text, the action a refusal named); and, where the node gave a proof that its block holds the transaction, the proof once it checked here, or why it did not hold, or that it could not be checked here, and the blocks of earlier proofs that a later one replaced; and when a node was last asked about the row and how often to no end (below: "The record of asking"). A trace is never kept |
| a line | store `readers`, at `[chain, account, app]`: `{ allowed, at }`. An app that asked has one |

The newest 5,000 rows of an account are kept. The log outlives a sign-out; "Erase what this
browser kept" removes it; clearing one app's host state removes that app's line.

A row's `state` is one word for what the node said: `sent` (no answer recorded), `unknown`
(the node stopped waiting), `accepted`, `in-block`, `final`, `not-in`. `differs` is true where
the node answered with another id than the one that was sent.

## Asking a node for a proof

`host/signed-proofs.ts`. A node gives the proof with its answer to a push. For a sender who
was away when that answer came, whose block is not final yet, or whose block the chain gave
up, the node is asked at `POST /tx_proof` on the `transact` host
(`packages/system/Transact/PUSH-LEVELS.md`, "Asking for the proof"): packed, by the
transaction's id, as the session of who is signed in.

**What is sent for a row** (`requestFor`): the id; with it the block's number and `have`, that
block's id, where the row has a proof; the number alone where it has only the node's word for
a block. Nothing is sent for a row with no id, for one the node refused outright, for one
whose transaction the account is not a sender of (the node answers only a sender), and for
one whose proven block the node called final: that row is never asked about again.

**What an answer makes of a row** (`afterAnswer`):

| answer | the row |
|---|---|
| `proof` | checked here against the row's id and the block the answer names. It holds: it is the row's proof (the block of the proof it had goes to `withdrawn`), with `final` where the node says so. It does not hold: the row says so, with the step, and a proof it had stays |
| `unchanged` | of the block whose id was sent: `final` where the node says so, and nothing else |
| `no_proof` or `over_limit` naming another block at the height of the row's proof | that proof is withdrawn, and the row says that where the transaction is now is not known (`unplaced`) |
| any other `no_proof` or `over_limit`, `unknown`, `not_held`, a refused session, a failed request, bytes that are no answer | nothing changes |

No answer ever records that a transaction is in no block.

**The record of asking.** A row keeps `asked: { at, times }`: when the last request about it
that a node ANSWERED was sent (bytes came back, readable or not), and how many answers in a
row changed nothing of it. Every answered request writes it: an answer that changed the row
sets `times` to 0, one that did not adds 1. A request that is not answered writes nothing.
Written twice, the later `at` stays (of the same time, the larger `times`). It bounds how
often a row is asked about and says nothing of the transaction; it never leaves the frame (it
is not among the members a reader is given).

**When** (there is no timer, and nothing schedules a pass). A pass (`askProofs`) asks about
rows of the account that something is sent for, newest first, at most 8, one request at a
time, and stops at the first request that is not answered. One pass at a time for a page;
what comes while one runs is one more after it.

- A pass that follows the fold after a push's answer asks about the rows no node was asked
  about yet and those whose wait is over: none after an answer that changed the row, 1 second
  after one answer that changed nothing, twice as long after each further one, a day at most
  (`waitAfter`). The wait is a floor between askings that something else starts: nothing
  happens when it is over. So eight rows that no node can say anything new of do not hold the
  eight places: they drop out for growing times, and older rows are asked about.
- `forkNoticed(block)` asks about the rows said to be in that block or above that were not
  asked about since the notice was heard: each ONCE for the notice, whatever its wait, eight a
  pass, in as many passes as they need (a pass that asked about eight is followed by another
  for the same notice; one that asked about fewer ends it). Of several notices before a pass
  the lowest block and the latest hearing count. A pass that stopped keeps its notice for the
  next thing that happens.

**Not connected yet:** what sends a request as the person's session, and the host's call of
`forkNoticed` when the node says the chain switched forks. Until a page gives its passes a
transport (`setProofsPage`), nothing is asked in a running browser.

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
const { rows: [row] } = await clientPlugin().signedLog(account, { at, name });   // one row, with its bytes (hex)
```

Rows come newest first, at most `limit` (and 200). To read on, ask from the last row's `at`
+ 1 and leave out the rows you have: two rows can be of one millisecond.

A row leaves as the members `host/signed-reader.ts` names (`SignedWire`), and no other. Its
`answer` is the node's word. Of a proof it says only what is proven: `proven` is
`{ is: "proven", block, at }` (this device checked that the block of that number and id holds
the transaction, and when) or `{ is: "refused", step, why, at }` (what the node gave did not
hold); `unchecked` is a proof that came and could not be checked here; `withdrawn` is the
blocks of earlier proofs that are the row's proof no longer; `unplaced` says that where the
transaction is now is not known (the row had a proof of block `was`, and a node that was asked
named another block at that height, `named`). `final` inside `proven` is the node's word that
the proven block is irreversible: it is not proven. The proof itself is handed to no page.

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

**The press is Home's word**, as for the outside hosts and for the same reason
(OUTSIDE-HOSTS.md, "What it takes on the dock's word"): the supervisor's frame cannot see a
press made in the page above it.

## For a developer or a test now

In the `/host.html` frame's own context (the browser's console with that frame chosen, or a
test's script evaluated in it):

```ts
await signedLog.rows(user, { before?, limit? })    // the rows as a page gets them, with their bytes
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
  the person used, each action, the bytes, and of a proof which block is proven and when.
  Never the proof.
- It cannot keep its own push out of the log or write a row.
- It can crowd the log: older rows go past 5,000. It cannot pick which.
- What it or a node writes into a row is shown as text by Activity, never as markup.

## Not built

- Sending the request for a proof, and hearing the node's fork notice for it ("Asking a node
  for a proof", above: all but those two is built). In a running browser a row still holds
  only a proof the node gave with its answer. A reading of the log starts no pass. A page
  that shows what is proven: Activity still says every answer is the network's word.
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
- Fuel per transaction in a row (a row is additive: it has room).

## Tests

`src/host/`: `signed-log.test.ts` (the notes, the rows, the store), `signed-sites.test.ts`
(every place that pushes), `inclusion-proof.test.ts` (the check of a proof),
`signed-proof.test.ts` (a proof in a row), `signed-proofs.test.ts` (what is asked of a node,
what its answer makes of a row, which rows and when), `signed-reader.test.ts` (whose log, the leave,
what leaves of a row, the dock's five actions), `signed-ask.test.ts` (when the person is asked, what ends a question),
`frame-signed.test.ts` and `frame-signed-ask.test.ts` (through the real frame),
`page-signed.test.ts` (the page library's side). `src/plugin/signed-push.test.ts` (a
plugin's push through the real request path). Activity: `packages/user/Activity/tests/`.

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

THE PROOF, in the same walk (written; NOT YET RUN on a node, and so not yet seen to fail):
the node's answer to the transfer carries its proof, the walk's OWN reader of it
(`ui/e2e/proof-reader.mjs`: Node's SHA-256 and the rule as the vector file states it, nothing
of `src/`) comes to the block the node named, and the row says proven in that block; a second
transfer whose proof the walk changes by one bit on the way to the browser is a row that says
the proof did not hold, at which step, nothing proven, with the node's word beside it; a new
tab reads the first row as proven in the same block, checked at the same time; and an app
with leave is told what is proven while nothing it is given, at any depth, holds the proof
(the page itself looks through the answer for the header, `proofHash`, the path and what was
billed, in every form, and for anything as long as the packed proof). The walk's reader and
its search are held without a browser by `node --test ui/e2e/proof-reader.test.mjs`: every
case of `doc/consensus/vectors/inclusion-proof.json`, proving and refused. The walk does not
ask a node for a proof (`/tx_proof`), and shows neither a fork nor the node's word "final".
