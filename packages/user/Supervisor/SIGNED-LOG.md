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

All of it is this origin's storage in the browser, and it is nowhere else. What an app's page
or Home has sent is written by this origin's FRAME under that page. How long a browser keeps a
frame's storage, and for which pages, is the browser's rule: for Safari, see the next section.

## On Safari

Safari keeps what a framed page stores apart for each TOP-LEVEL origin. Each statement here
says where it was seen. None of them was seen with the log itself: the walk ("Tests", below)
ran in Chromium.

- **One log for each top-level origin.** Every item `ui/src/host/storage-keys.ts` lists as
  kept, this log among them, is kept under one app's pages only (said there; checked on
  Safari itself, 26.3.1: gofractally/psibase#2376). Apps shown inside Home are all under
  Home's page, and have one log. A transaction sent from an app's page AT ITS OWN ADDRESS is
  a row of another store, which Activity in Home does not list. Leave to read is a line of
  the same store: given in Home, it is leave for the log kept under Home and for no other.
- **The record of asking bounds within one top-level origin.** It is in the row, and there a
  host is one for each user AND app page (`ui/src/host/remote.ts`; the same check). Each asks
  about the rows of its own store, in its own passes. That is more requests where a person
  has pages at several addresses, and never a wrong answer: every answer is checked against
  the row it is about.
- **A framed page's storage did not outlive Safari's end**, in a tab of Safari in the iPhone
  simulator: what a framed page had stored in IndexedDB and in `localStorage` was gone after
  Safari was ended and started again, while cookies and what top-level pages had stored were
  still there (gofractally/psibase#3208). The log kept under another page is such storage and
  has no other home. So of a tab of Safari it cannot be said that the log, or what is proven,
  outlives Safari's end.
- **The installed app is NOT measured.** Whether the network installed on a phone's home
  screen keeps a framed page's storage past its own end has not been measured, on a device or
  in a simulator.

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

- A pass that no notice starts asks about the rows no node was asked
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

### What is asked, by whom, and what starts it

**The host sends the request itself** (`host/signed-transport.ts`, `host/signed-page.ts`), in
the two contexts that hold the person's session. No page and no plugin is given a way to send
it, to name a transaction to ask about, or to start a pass.

| context | asks as | with |
|---|---|---|
| a `/host.html` document (`frame.ts`) | the account a page of the frame was last entered as, for as long as an open page of the frame is still entered as it; after a sign-out, nobody | that account's token, read from the key store when each request is sent, as the frame reads it for the account's other requests (`tokenOf`) |
| a host's worker (`worker.ts`) | the user the worker was made for; a guest's worker asks nothing | the user's token as the worker has it when each request is sent |

It is the signed-in ACCOUNT's token: never a guest's and never a role's.

One request is a `POST` to `/tx_proof` on the `transact` host: the packed query as the body,
`Content-Type` and `Accept` `application/octet-stream`, the token as `Authorization: Bearer`,
no cookie (`credentials: "omit"`), `cache: "no-store"`. With no token NOTHING IS SENT and the
session counts as refused. A `401` or `403` is a refused session. Any other status but `200`,
a request that failed, and an answer longer than 64 KiB (the reading stops there) are a failed
request. Either ends the pass.

**What starts a pass.** These four, and nothing else:

| what happens | where it is heard | the pass |
|---|---|---|
| a push's answer was folded into the rows | the seam (`signed-log.ts`), in the document that pushed | one with no notice |
| a page is entered as an account OTHER than the one this document's last such pass was started for: the first entering, and each change of who is in front | `frame.ts` `enter` | one with no notice. Further pages entered as the same account start none (Home opens many), and a sign-out starts none. So a person who comes back has their rows asked about |
| the node says the chain switched forks, and names the last block that did not change | the host's event socket (`events.ts` `reset`, to `host.ts`) | `forkNoticed(block)` |
| the host's event socket was lost and speaks again: a notice may have been missed | `host.ts`, where the socket turns live after it was stale or not live | `forkNoticed(0)`: every row said to be in a block |

A reading of the log starts none. Nothing a page or a plugin sends starts one. NO TIMER starts
one: a row's wait only leaves it out of the passes that one of the four starts. A worker hears
the last two alone (it does not push, and nobody is entered there); a document that has its
host in itself hears all four, in one set of passes.

A pass under way stops before its next request when who it asks as is no longer who it began
as (a sign-out, another account in front): nobody's rows are asked about with another's
session.

### Who is served what

| who | what |
|---|---|
| the account that sent a transaction, signed in on this browser | its rows are asked about with its own session, and say what is proven: the sender's own assurance that the block of that id holds their transaction |
| the same person for a row they sent while acting as ANOTHER account | that row is never asked about: the node answers only that account's own session, and nothing is sent for it (`requestFor`). Its proof comes with the push's answer or not at all |
| another account in front on the same browser | its own rows, with its own token |
| a guest; nobody signed in | nothing is asked |
| an app with leave to read the log | what each row says is proven (`proven`, `unchecked`, `withdrawn`, `unplaced`) at the time it reads. Never the proof, never the record of asking; and its reading asks no node |
| an app without leave; a page at its own address | nothing |
| anybody else | nothing. The proof is handed to no page, no plugin and no file |

### What is not handled

Stated limits; nothing is built for them.

- With the device's clock set back, a row is left out of the passes until the clock is again
  past the time it was last asked about plus its wait; and after a reload a notice heard at an
  earlier clock time than a row's last asking does not ask about that row.
- A row's count of answers that changed nothing is set back only by an answer to a request.
  A row that a push's own answer changed later keeps its wait.
- A second notice heard before the clock moved on from the first one's requests asks about
  that pass's rows once more than it needs to.
- Where the event socket is made again for a new token (`events.ts` `reconnect`), nothing says
  it was lost: a notice missed in that gap is not made up for.
- A host hears a notice only while its event socket is open, and a socket is opened by the
  first thing that needs it (a plugin's subscription, the head): a host no plugin of which
  subscribed hears none.
- A notice asks about the rows that name a block. A row with no answer at all is asked about
  only by a pass that no notice starts.
- Two contexts (a document and its host's worker, two tabs) can each ask about a row at the
  same moment, each once: the record of asking is in the one store, so the next pass of either
  sees the other's. (On Safari that store is one for each top-level origin: "On Safari",
  above.)
- A refused session ends the pass and is told to nobody: the host's other requests say it.
- Sent to a running node, the request was seen from a document only (twice, each answered:
  "Tests", below). What a worker sends, the fork notice and an event socket that speaks again
  were not seen on a node: they are held to the node side's vectors
  (`packages/system/Transact/test/tx-proof-vectors.json`) and to a node that a test stands in
  for.

## The seam: every place that pushes

`host/signed-log.ts`. One call before the request and one with the answer:

```ts
const sent = noteSending(bytes, { path, app?, shell?, person?, as?, background?, words? }, to);
// ... the POST ...
noteAnswered(sent, status, body);   // or noteResponse(sent, response)
```

`app` is the app whose page the transaction is for. A page shown inside Home is its own
app's: its row names that app, and `shell: "home"` says where it was shown.
The signer says which (`supervisor.ts` `sendingFor`, from the check it made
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

`noteSending` does one more thing, because it is the one place every push passes: in a frame
that stands under Home it says to Home's page, at the top, that a transaction is handed to
the network (`host/sent-word.ts`; what Home does with it: `DOCK-APPS.md`, section 15). The
word holds its type, and `background: true` for a background send: nothing of the
transaction, no app, no account. It is said once the bytes are known to be there and before
the note is made, in a try of its own: a log that cannot be written does not keep the word
back, and a word that cannot be posted stops neither the note nor the push. It is said for
every `path`, the one action sent unsigned in a role (`pre-approved`) too: that goes out as
the account acted as. A caller does nothing for it.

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
account), `refused` (in a role; a malformed request), `unavailable`.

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
- It cannot make the host ask a node for a proof, name a transaction to ask about, or have
  the person's session used for it: the host sends that request itself, for the rows its own
  rule chose, and a reading of the log starts no pass (`frame-signed-proofs.test.ts`).
- It cannot keep its own push out of the log or write a row.
- It can crowd the log: older rows go past 5,000. It cannot pick which.
- What it or a node writes into a row is shown as text by Activity, never as markup.

## Not built

- A run against a node of the fork notice, and of a worker's request for a proof ("Asking a
  node for a proof", above: built, and held by tests in which a function stands in for the
  node; a document's request was seen on a node, "Tests", below). What that section lists
  under "What is not handled".
- A page that shows what is proven: Activity still says every answer is the network's word.
- THE NEW ACCOUNT'S FIRST TRANSACTION. In a sign-up the invite's own page sends two
  transactions by itself, from its own origin (the invite service's own page, its `accept.ts`): the
  one that makes the account, signed with the invite's key, and the account's first, which
  takes the invite's gift and which the vault signed with the account's own key. Neither
  passes this origin, so neither has a row. The second is the person's own and belongs in the
  log; the walk says so on every run. (A way: the vault's window hands its bytes and the
  node's answer on with the rest of what it carries to Home.)
- Any other page that signs and sends by itself: it holds its own key and does not pass this
  origin. (The page library gives no signer; its `rpc.ts` only pushes bytes already signed.)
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
what its answer makes of a row, which rows and when, that nothing schedules a pass, and the
host's event socket to the passes), `signed-transport.test.ts` (the request as it is sent, and
each way it fails), `signed-page.test.ts` (who a document and a worker ask as, the token, what
an entering starts, a pass that stops), `signed-kept-replies.test.ts` (the client held to what
a Rust node and a C++ node sent and answered; it runs only where `PROOF_KEPT_REPLIES` names
the folder of those kept files, which are one run's and are not in the repository, and is
otherwise one test, skipped), `signed-reader.test.ts` (whose log, the leave,
what leaves of a row, the dock's five actions), `signed-ask.test.ts` (when the person is asked, what ends a question),
`frame-signed.test.ts`, `frame-signed-ask.test.ts` and `frame-signed-proofs.test.ts` (through
the real frame; the last: the frame's own asking, and that an allowed app's readings ask no
node), `events-own.test.ts` (the socket's reset notice with its block),
`page-signed.test.ts` (the page library's side). `src/plugin/signed-push.test.ts` (a
plugin's push through the real request path). Activity: `packages/user/Activity/tests/`.

`inclusion-proof.test.ts`, `signed-proof.test.ts`, `signed-proofs.test.ts` and
`ui/e2e/proof-reader.test.mjs` read the node side's worked examples,
`doc/consensus/vectors/inclusion-proof.json` (the third also
`packages/system/Transact/test/tx-proof-vectors.json`): they run only where those files are.

ON A NODE: `ui/e2e/signed-log.mjs`, Chromium with a virtual passkey against a running chain
(`tools/page-load/boot-chain.sh`, then `psibase install Activity`):

```
PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<the certificate of the chain's CA> PLAYWRIGHT_CORE=<dir with node_modules/playwright-core> node signed-log.mjs <https-port>
```

It has 17 steps; the head of the file says each. A new account sends a transfer from the
wallet's page; the row's id is the id the node answered and the SHA-256 the walk takes of the
bytes as they left the browser; the row holds those bytes and the node's level, outcome and
block. Then: every push the browser made has a row if a document of this origin sent it; a
refused push is a row; the log outlives the tab; no app reads it without leave; with leave the
page library's call gives the rows (for that page, which is at its own address, the leave is
written by the walk in this origin's frame, standing in for Home); Activity, shown inside
Home, is the reason for Home's own question, "Not now" is pressed and Activity shows nothing
of the log; after Home's own switch in Settings is pressed, Activity lists what was sent; a
transaction from the App Store's page inside Home names the App Store, shown in Home; signed
out, nothing is read and the rows are kept. It was seen to fail on a supervisor with no log
and on one that does not note the node's answer.

THE PROOF, in the same walk, by its step:

- **4.** The node's answer to the transfer carries its proof, the walk's OWN reader of it
  (`ui/e2e/proof-reader.mjs`: Node's SHA-256 and the rule as the vector file states it,
  nothing of `src/`) comes to the block the node named, and the row says proven in that block.
- **5.** A second transfer whose proof the walk changes by one bit on the way to the browser
  is a row that says the proof did not hold, at which step, nothing proven, with the node's
  word beside it.
- **9.** A new tab, the first one closed, reads the first row as proven in the same block,
  checked at the same time.
- **10.** The browser's own requests to `/tx_proof` are heard as they leave and as they are
  answered. The walk routes nothing for them and asks no node itself. Held: the transfer's row
  comes to say that its block is final, which the answer to its push (waited for until the
  block) does not say and the node's answer to such a request does; and one about the transfer
  was answered 200 before the row first said so.
- **13.** An app with leave is told what is proven while nothing it is given, at any depth,
  holds the proof (the page itself looks through the answer for the header, `proofHash`, the
  path and what was billed, in every form, and for anything as long as the packed proof).

The walk's reader and its search are held without a browser by
`node --test ui/e2e/proof-reader.test.mjs`: every case of
`doc/consensus/vectors/inclusion-proof.json`, proving and refused.

**What was run on a node.** The whole walk, 17 steps, 17 passed: in headless Chromium, on a
fresh chain of one producer, of the Rust node built from the node side's branch merged with
this one. The page the node served was this branch's: its `host.html`, read from the node,
had the SHA-256 of the one built from this tree.

On the wire, step 10 heard two requests to `/tx_proof`. Both left a document of the
supervisor's, both were a `POST` of `application/octet-stream` with an `Authorization` header,
and both were answered 200:

- 71 bytes (id + block + have) about the transfer, naming the block the push's answer named;
  answered with 63 bytes. Its row said final only after this answer.
- 38 bytes (id + block) about the second transfer, the one whose proof the walk had changed
  and the row had refused; answered with 372 bytes.

Which answer each was is not read by the walk. The browser's own question before a request to
another origin (`OPTIONS`) is not shown by the browser's events.

Six faults were planted, one at a time: one line of `src/` changed, the page built and put on
a fresh chain as the supervisor's site, the walk run, the line put back. Each was red at its
own check, with every step before it green:

| the line changed | red at |
|---|---|
| `inclusion-proof.ts`: the comparison with the header's `trxHash` turned round (every good proof refused) | 4 |
| `inclusion-proof.ts`: that comparison made to refuse nothing | 5 |
| `signed-log.ts`: what is proven said with the time of the reading in place of the time of the check | 9 |
| `signed-reader.ts`: the packed proof handed to the page under `proven` | 13 |
| `signed-transport.ts`: nothing sent where there is a token | 10, its first check |
| `signed-rows.ts`: the fold writes the push's own proof as final | 10, its second check |

The one check of step 15 (Home's landing page stands) has not been seen red.

**What was not run on a node.**

- Safari's engine (WebKit) and Firefox: the walk is Chromium's. What Safari does with the
  store is under "On Safari", above.
- The C++ node under a browser. The client is held to that node's kept replies
  (`signed-kept-replies.test.ts`), and no more.
- A fork: no chain switched forks. The fork notice is given to the host by a test's stand-in
  for the event socket.
- A chain of several producers, where the node's word "final" comes later than the block.
- The installed app (the network on a phone's home screen), on any device or simulator.
- A request sent by a host's worker: both requests heard were a document's.

## For the pull request: what an app with leave is given, before and after

**Before.** A row left the frame as every member the store had for it, except its bytes and
its format number, with `state` and `differs` added: the door spread the stored row. A row
held only the node's word then, so nothing more left. But whatever a row gained later would
have left unasked: with the proof kept in the row, that door would have handed an app the
packed proof, the reason a proof was refused, and the record of when a node was asked.

**After.** A row leaves as the members `SignedWire` names (`host/signed-reader.ts`), each
copied by its name, down to the members of what a row holds, and nothing else:

- as before: `name`, `at`, `path`, `app`, `shell`, `account`, `as`, `to`, `id`, `actions`,
  `actionCount`, `tapos`, `claims`, `proofs` (how many signatures), `size`, `unread`,
  `background`, `words`, `answer` (the node's word), `state`, `differs`; and `bytes`, as hex,
  on the one row asked for by its time and name;
- new, and each only where the row has it: `proven` (`{ is: "proven", block, at, final? }`:
  this device checked that the block of that number and id holds the transaction, and when;
  `final` is the node's word about that block and is not proven; or
  `{ is: "refused", step, why, at }`: what the node gave did not hold), `unchecked` (a proof
  came and could not be checked here), `withdrawn` (the blocks of earlier proofs that are the
  row's proof no longer), `unplaced` (the row had a proof, and a node named another block at
  that height: where the transaction is now is not known);
- never: the proof, in any form (its header, its path, the packed record); the record of
  asking (`asked`); any member a row gains that the door does not name.

What is proven is the sender's own assurance that the block of that id holds their
transaction. An app with leave is told it as the row says it when the app reads. Its reading
asks no node: the host asks by its own rule (after a push's answer, when a page is entered as
an account, at the node's fork notice, when the event socket speaks again), with the account's
own session, and no message of a page starts that or names a transaction for it.

The page library's row type (`SignedLogRow`, `common-lib`) gained `proven`, `unchecked`,
`withdrawn` and `unplaced`. Nothing was taken from it.

**To run the tests of this branch.** `inclusion-proof.test.ts`, `signed-proof.test.ts`,
`signed-proofs.test.ts` and `ui/e2e/proof-reader.test.mjs` read
`doc/consensus/vectors/inclusion-proof.json` (the third also
`packages/system/Transact/test/tx-proof-vectors.json`). Both files come with the node side's
branch and are not in this one: until that branch is merged, those four do not run from this
branch alone. What was run against a node, and what was not, is under "Tests", above ("ON A
NODE").
