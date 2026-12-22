# Activity

What this browser sent to the network as you, newest first, and what the
network answered. The page of the account `activity`, at
`activity.<network>`, drawn in Home's frame.

It has no service and no plugin. The log is the supervisor's, kept in the
browser (`packages/user/Supervisor/ui/src/host/signed-rows.ts`), and the
supervisor hands it only to an app the person gave leave
(`host/signed-reader.ts`). This page asks for it with the page library's
`clientPlugin().signedLog(account, query)`.

## What is true today

- Every row is **the network's word**. Nothing on the page is proven: a
  proof that a block holds the transaction is not built yet, and the page
  says so wherever it repeats an answer.
- **Nobody can switch it on yet.** Home asks the person the first time
  Activity is opened, and has the switch under Settings, Apps; both are
  Home's own change, which has not landed
  (`packages/user/Supervisor/SIGNED-LOG.md`, "For Home"). Until then the
  page shows "Home does not pass the log to apps yet." For the same
  reason the package is in **no default set**: it is made, indexed and
  installed by name.
- The rows are of **this browser only**. Another browser or a phone keeps
  its own, and the command-line client keeps none.
- A transaction applied as you that this browser **did not send** is a
  row too ("Applied as you", marked "Not from here"), counted above the
  list and not in the four figures. Only its id and block are known. It
  is there for what was applied while a page of the network was open
  (`packages/user/Supervisor/SIGNED-LOG.md`, "No surprises").
- A transaction an app sent **in the background** (no page asked for it;
  the person's switch "Background transactions" let it) says so in the
  list and on its own screen, with the words the app gave for it.
- The four figures count **the rows that are loaded** (50 at a time), not
  the whole log.
- Not run on a chain yet. What was run is below.

## The files

| | |
|---|---|
| `site/index.html` | the document: three scripts, no inline script or style |
| `site/js/ways.js` | every decision and every sentence, with no window in it |
| `site/js/app.js` | the page: the list, one transaction, "How this works" |
| `site/js/data.js` | the two calls, answered by the supervisor |
| `data/mock.js` | the same two calls, answered from made-up rows (the preview) |
| `site-settings/_csp` | Home may frame it; it frames nothing and runs only its own files |
| `listing/` | the store's card; the package lists itself in both scripts |

Everything read from the log reaches the page as text
(`textContent`), never as markup: a node's error text and an app's name
are not this page's words. `tests/site.test.cjs` holds that.

## Looking at it with no network

    tools/preview.sh <folder>      # writes the page with made-up rows
    # serve <folder>; add ?state=empty | leave | ask | away | hostile

`ask` shows what the page says while Home has its question up. `hostile`
shows one row whose every word is markup: it must read as the text it is.

## Tests

    node --test tests/site.test.cjs tests/ways.test.cjs

The first holds the package together: the listing against both scripts,
the policy, the document against the files, the build's list of the
site's files (`CMakeLists.txt`, "Activity"), and that no script writes
markup, keeps anything or reads on a timer. The second holds the
sentences and the data layer, run against a library that records what
was asked of it.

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
