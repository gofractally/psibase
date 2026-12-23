# Activity

What this browser sent to the network as you, newest first, and what the
network answered. The page of the account `activity`, at
`activity.<network>`, drawn in Home's frame.

It has no service and no plugin. The log is the supervisor's, kept in the
browser (`packages/user/Supervisor/ui/src/host/signed-rows.ts`), and the
supervisor hands it only to an app the person gave leave
(`host/signed-reader.ts`). This page asks for it with the page library's
`clientPlugin().signedLog(account, query)`, for how much of it this
device holds with `signedSpace(account)`, and for a change of the two
settings with `signedKeep(account, keep)`.

## What is true today

- Every row is **the network's word**. Nothing on the page is proven: a
  proof that a block holds the transaction is not built yet, and the page
  says so wherever it repeats an answer.
- **Home asks first.** The first time Activity is opened Home asks the
  person whether it may read what they sent, and Home's settings have the
  switch (`packages/user/Supervisor/SIGNED-LOG.md`, "For Home"). Under a
  Home or a supervisor without that, the page shows "Home does not pass
  the log to apps yet." The package is in **every default set that has
  Home** (DevDefault, ProdDefault, PrivDefault): the Accounts page leads a
  person here from their own profile ("Your activity").
- **Under Home, three things do not arrive yet.** Home passes a reading
  on, but not the request for one row's bytes, for the space, or for a
  change of the settings (`SIGNED-LOG.md`, "Carry"; Home's to mend). Until
  it does, a transaction's screen has no "The bytes that were sent", the
  line "kept on this device" under the list is left out, and its screen
  says the settings could not be reached.
- The rows are of **this browser only**. Another browser or a phone keeps
  its own, and the command-line client keeps none.
- A transaction an app sent **in the background** (no page asked for it;
  the person's switch "Background transactions" let it) says so in the
  list and on its own screen, with the words the app gave for it.
- The four figures count **the rows that are loaded** (50 at a time), not
  the whole log.
- **"Kept on this device"** (the line under the list; seen on made-up
  rows only, for the reason above) says how much space
  the records use, how many are whole, pruned, or a hash and a date only,
  and has the two settings: for how long a transaction is kept and how
  much space the records may use. A change that lowers neither is taken
  at once. One that **lowers a limit is put to the person by Home**, which
  shows what would be removed. Home's question is Home's own change and
  has not landed: once Home passes the request on, and until it draws
  the question, a lowering waits five minutes and is then refused, and
  the page says the records are kept as they were.
- A row says **what of it is kept**: the whole transaction, a pruned form
  (each large part as its size and its SHA-256), or what it names only.
- A transaction's screen says **what each action's arguments say**: one
  JSON object, read from the bytes that were sent with the schema the
  action's service publishes (`packages`: `/schema?service=`). That is
  the schema the network gave TODAY, or the one this browser KEPT from
  an earlier day, and the screen says which, and since when for a kept
  one (see "What the page keeps"). Neither is the schema of the day the
  transaction was sent. Where the service
  publishes none, has no such action, or the bytes do not fit, the bytes
  are shown as they are, with the reason. A large part is not read. A
  byte string among the arguments is its length and its first 16 bytes,
  and the bytes as sent are not drawn beside a reading. The reader is
  Config's (`packages/shared-ui/lib/action-arguments.ts`).
  **Walked on a scratch chain, inside Home, in Chromium**
  (`packages/user/Supervisor/ui/e2e/signed-log.mjs`, steps 9 and 10): a
  transfer's three actions, each read with the schema the node served.
- A transaction's screen says **what it was billed**, where this browser
  heard the network's bill for it and is certain whose it is: the CPU
  time, the bytes it added to the network's records and those it removed,
  its size, and what that cost in fuel (counted in the fuel token's
  smallest unit). The network tells the paying account once, as the block
  is made, and its bill names no transaction: where the block held more
  than one bill, or more than one transaction of the account from this
  browser, the screen says they were not told apart and shows no figures;
  where none was heard it says "Not heard on this device."
  (`packages/user/Supervisor/SIGNED-LOG.md`, "What a transaction was
  billed", lists when that is.) A transaction with no block has no such
  section.
- **In a browser tab** the screen says "your history may be lost" and how
  to keep it. It says so only where Home's greeting says the network runs
  in a tab (`level: "web"`), and Home does not say yet: until it does,
  nothing is shown. The button "Ways to keep it" is there only where the
  page library has `dock.improve`, which is Home's to add as well.
- Run on a scratch chain inside Home, in Chromium only
  (`packages/user/Supervisor/ui/e2e/signed-log.mjs`): Home asks; with
  leave a real transfer's screen shows each action's arguments as JSON
  and what it was billed. What else was run is below.

## The files

| | |
|---|---|
| `site/index.html` | the document: three scripts, no inline script or style |
| `site/js/ways.js` | every decision and every sentence, with no window in it |
| `site/js/app.js` | the page: the list, one transaction, what is kept on this device, "How this works" |
| `site/js/data.js` | the page's eight calls (`who`, `rows`, `row`, `read`, `space`, `keep`, `level`, `improve`), answered by the supervisor, by Home and, for `read`, by the node |
| `ui/` | the ONE BUILT FILE: `ui/src/arguments.ts` is built by Vite into `ui/dist/arguments.js` (134 kB, 44 kB compressed) and served as `/js/arguments.js`. It is the shared reader with what it reads bytes with (PSIO's TypeScript). The data layer loads it when a transaction's screen is first opened |
| `data/mock.js` | the same eight, answered from made-up rows (the preview, which needs no build) |
| `site-settings/_csp` | Home may frame it; it frames nothing and runs only its own files |
| `listing/` | the store's card; the package lists itself in both scripts |

Everything read from the log reaches the page as text
(`textContent`), never as markup: a node's error text and an app's name
are not this page's words. `tests/site.test.cjs` holds that.

## What the page asks of the network

One thing, and only once a transaction's own screen is open: the schema
of a service that transaction calls, from the page's own address
(`/proxy/packages/schema?service=<name>`), at most once for a service
while the page is open, and not at all where this browser kept one that
reads the action (next section). **The node is thereby told which
services' schemas this browser asked for, and when.** Nothing of the
log goes with it. The reader itself is a file of the page's own site.
`tests/site.test.cjs` holds that the page's scripts ask for nothing
else.

## What the page keeps

One thing (gofractally/psibase#3176): **each schema the network gave,
with when it was given**, in the page's own storage at its own address
(`localStorage`, the name `schema:<service>`). So it is kept for this
network alone, in this browser, for whoever uses it; a schema is public
and says nothing of the person. Nothing of the log is kept by the page:
the log is the supervisor's.

A schema rarely changes, so the kept one is read by first:

- **It reads the action:** the arguments are shown by it, the line under
  them says "as the schema kept in this browser reads them" and when it
  was kept, and the network is not asked.
- **It does not** (no such action in it, the bytes do not fit, or what is
  under the name is not a kept schema): the network is asked, what it
  gives is kept in its place, and every action of that service is read
  by that one while the page is open.
- **"Ask for today's"**, beside a reading by a kept schema, asks the
  network on the person's own press, keeps what it gives in place of the
  other, and draws the transaction again. Where the network cannot be
  asked, the kept reading stays and the reason is said under it.

What is NOT kept: the answer that a service publishes no schema (it is
asked again when the page is next opened), and a schema that could not
be asked for. A kept schema is not removed when its service later
publishes none: "Ask for today's" then says so for as long as the page
is open, and a page opened later reads by the kept one again. Where the
browser gives the page no storage, or has no room, nothing is kept and
every schema is asked for as before; nothing fails. The time is this
device's clock and is only a label: nothing is decided by it, and no
kept schema runs out by age. Nothing tells the page that a service
published a new schema (the network sends no event for it): until the
kept one fails to read an action, or the person asks, the names shown
are the kept one's.

## Looking at it with no network

    tools/preview.sh <folder>      # writes the page with made-up rows
    # serve <folder>; add ?state=empty | leave | ask | away | hostile
    #                              | installed | nolevel | nokeep | nonode

`ask` shows what the page says while Home has its question up. `hostile`
shows one row whose every word is markup: it must read as the text it is.
With no state the preview is a browser tab: the warning is shown, and a
lowered limit is answered "yes" after a moment. `installed` is the
installed app (everything is kept, no warning, no limit on space),
`nolevel` a Home that does not say how it runs (nothing is said of it),
and `nokeep` a person who answers "no" to a lowered limit. In every
state two services' schemas are "kept in this browser" (`tokens`, `ex`):
their readings say so and offer "Ask for today's"; with `nonode` the
network cannot be asked.

## Tests

    node --test tests/site.test.cjs tests/ways.test.cjs

The first holds the package together: the listing against both scripts,
the policy, the document against the files, the build's list of the
site's files and its one built file (`CMakeLists.txt`, "Activity";
`web-apps.cmake`), and that no script writes markup, reads on a timer,
asks the network for more than a schema, or keeps anything but the
schemas (in one place, by the data layer). The second
holds the sentences and the data layer, run against a library that
records what was asked of it and a stand-in for the built reader. The
reader's own tests are in Config's page
(`packages/user/Config/ui/src/lib/action-arguments.test.ts`): the shared
folder has no test runner.

The built file: `yarn build` in `ui/` (Node 22).

## What a row is

`SignedLogRow` in
`packages/user/CommonApi/common/packages/common-lib/src/messaging/client-plugin.ts`.
`state` is one of `sent`, `unknown`, `accepted`, `in-block`, `final`,
`not-in`; `differs` is true where the network answered with another id
than the one that was sent, and the page says that before anything else.

## The one press that is said as a press

A reading is put to the person by Home once, the first time. After a
"no" the page offers "Ask me again", and only the reading that button
starts is marked `ask: true`. The first reading, "Read again" and coming
back to the page are not.

## The one press that changes what is kept

`signedKeep` is asked from one place: the press on "Save" under the two
settings, with what the two lists show at that moment. Opening the
screen, choosing in a list and reading the space change nothing. The
lists offer no more space than the supervisor says it allows here
(`ceiling`), and a setting already in force that is not one of the
page's choices is shown as what it is. `tests/ways.test.cjs` holds each.
