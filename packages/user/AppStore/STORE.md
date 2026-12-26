# The app store, and what an app folder holds for its listing

(gofractally/psibase#2485, first step. An app is a folder and deploying it
is one transaction: `../Ipfs/APP.md`.)

Every app with a site deployed can have a card in the store and a page of
its own there. There is no form to fill in: **the listing is part of the
folder the developer deploys**. Deploying a new folder and listing it
updates the card and the page.

## The listing, in the app's folder

```
todo-1/
  psibase.json                  the deploy manifest (APP.md): account, code, site, dependencies
  profile.json                  the app's profile: name, summary, category, link to the source
  terms-of-service.md           the app's terms of service, in markdown
  appstore/
    listing.md                  the description, in markdown
    CREDITS.md                  where outside artwork comes from, if any is used
    img/
      icon.svg                  the icon (ICONS.md)
      banner.svg                a wide picture, shown if the network features the app
      screenshot-1.webp …       screenshots, numbered from 1 without a gap
  server/ client/ cli/ site/    (as APP.md says)
```

| File | What it is | Bound |
|---|---|---|
| `profile.json` | `{ "name", "summary", "category", "links": { "source" } }` (below). Required to be listed | 16 KiB |
| `terms-of-service.md` | The app's terms of service, in markdown: the app's own words. The app's page then has "Terms of service", which opens them in the store, drawn by the same rules as the description. Absent: no such entry | 32 KiB |
| `appstore/listing.md` | The product description, in markdown (below) | 32 KiB |
| `appstore/img/icon.svg` | The icon: a full square of hand-written SVG, which the store cuts to its one shape (`ICONS.md`) | 3,072 bytes |
| `appstore/img/banner.svg` | A wide SVG, shown at the top of the front page when the network features the app | 6,144 bytes |
| `appstore/img/screenshot-<n>.webp`, `.png` or `.jpg` | Screenshots `1` to `6`: real captures. The first number that is missing ends them | 262,144 bytes each |
| `signer.wasm` | Only in the listing of a key type (a verify service, gofractally/psibase#2554): the module that makes its keys and signatures | 1 MiB (one chunk of the file store), stored and decompressed |

Everything but `profile.json` may be left out: the card then shows the
app's first letter for an icon, and the page has no section for what is
not there. A file over its bound is treated as absent, and so is an icon
or a banner that is not drawing only (`ICONS.md`). Other files and other members are passed
over, so the folder may say more than the store reads.

### `profile.json`

```json
{
    "name": "To do",
    "summary": "A list of things to do, private to each account.",
    "category": "productivity",
    "links": {
        "source": "https://github.com/gofractally/psibase/tree/main/examples/todo"
    },
    "minQuota": 3145728
}
```

| Member | Meaning |
|---|---|
| `name` | The app's name, as people are shown it. 1 to 40 bytes, one line |
| `summary` | One line about it. At most 100 bytes |
| `category` | One of: `games`, `productivity`, `money`, `social`, `tools`, `media`, `developer`, `network` |
| `links.source` | Where the source code is. `https` to an ordinary host name, at most 200 characters; anything else is not shown |
| `minQuota` | The bytes of a person's files the app needs to work, where the 262,144 every added app is given are not enough. A whole number, at most 1,099,511,627,776 (the file store's largest grant). Absent: what every app is given is enough. See "Adding an app" |

`minQuota` is CHECKED WHEN THE LISTING IS MADE by the command line
(`psibase files deploy` / `list` refuse a folder whose `profile.json` states
something that is not such a number, before anything is sent). It is not an
argument of `list`: like the rest of `profile.json` it is read from the listed
folder by the store's queries. So nobody trusts it afterwards either. A
`minQuota` the store cannot read (a fraction, a negative number, text) is a
FAULT of the listing, shown on the app's page in words, and the app cannot be
added; it is never read as "states nothing". One above the largest grant is
shown as what it is, and the app cannot be added.

"Works with" on the app's page is read from `dependencies` of the manifest
(the accounts, and each one's `reason`): at most 16.

Every file name above is said once in the code that reads it:
`query-service/src/listing.rs` (the store) and `rust/psibase/src/app_profile.rs`
(the command line).

### `appstore/listing.md` and `terms-of-service.md`

Plain markdown, shown as text and formatting only:

- headings (`#`, `##`, `###`), paragraphs, lists (`-`, `*`, `1.`), fenced
  code, `code`, `**strong**`, `*emphasis*`, and `[links](https://…)`;
- **raw HTML is shown as the text it is**; there are no pictures (an
  image is shown as its source text), no tables, nothing that can run or
  frame;
- a link is a link only if it is `https` to an ordinary host name. It
  opens in a tab of its own, and the page shows the host it goes to beside
  it. Any other link is shown as its text.

The store's page never makes HTML from a listing: the reader
(`ui/src/lib/markdown.ts`) turns the text into a tree of plain values, and
the page draws that tree as elements whose content is text.

## Getting listed, and staying listed

```
appstore.list(folder: String, name: String, line: String, category: String)
```

sent **by the app's own account**, after the deploy:

```sh
psibase files upload ./todo-1 -S todo -a <node>
psibase files deploy ./todo-1 -S todo -a <node>
psibase files list   ./todo-1 -S todo -a <node>     # reads profile.json, sends appstore.list
```

- **Refused unless the account has a site.** A deploy makes the whole app
  folder the account's `/site` (APP.md), so `folder` is `/site`: the
  listing is exactly what is deployed, and its id is the id of the whole
  folder, the one the site's change event carries.
- The row keeps the name, the summary, the category, the folder's path and
  id, the site's id, when the app was first listed (`published`: kept for
  as long as the row is) and when the listed folder last changed
  (`updated`).
- **A row is shown only while it is true**: while the account has a site
  AND the folder it listed is still where it was and what it was (one
  rule, `appstore::listing_true`). Every query checks that against the
  file store when it answers. A deployed app folder is listed as `/site`
  itself, so an app whose site was removed, or replaced by a deploy that
  was not listed, is not in the store from that block on. A listing kept
  in a folder of its own (an app installed as a package, below) stays
  true when the package is installed again and the site changes: nothing
  of the listing changed.
  `appstore.refresh(app)`, which anyone may send, deletes a row that is
  not true; `appstore.unlist()` is the app taking itself out.
  The store's page of an app it does not list (`/app/<account>`, from a
  link or because the dock opens the store where it was) is not shown:
  the store goes to its front page and says once, above the list, which
  account was asked for. A read that failed is not that answer and stays
  where it is, with its reason.
- The name, summary and category are the developer's words, as the rest of
  the listing is. The chain reads no JSON and no file of the listing: the
  description, the pictures, the link and the terms are read from the
  folder by the store's query service, by the folder's id, when a page
  asks.

What it costs: one small action per deploy, paid by the app's account.
Using an app costs nothing here: the store is not called.

**A deploy of a listed app carries its listing.** `psibase files deploy`
asks whether the account is listed from its site and, where the folder
has a `profile.json` the store takes, sends `list` in the deploy's own
transaction: the app is never out of the store, and its card has the new
release's words. A folder with no such `profile.json` is deployed all the
same, the app is then not in the store, and the command says so. `files
list` is the first listing only.

**A package that lists itself** carries the listing in its site
(`profile.json` and `appstore/` among the site's files) and names
`appstore.listIfReady` (the arguments of `list`, sent by the app's own
account, with `folder = "/site"`) in BOTH its postinstall and its
postboot:

```
postinstall = [{ sender = "todo", service = "appstore", method = "listIfReady", data = { folder = "/site", name = "To do", line = "A list", category = "productivity" } }]
postboot    = [{ sender = "todo", service = "appstore", method = "listIfReady", data = { folder = "/site", name = "To do", line = "A list", category = "productivity" } }]
```

`listIfReady` is `list`, except that it answers false and lists nothing,
with no error, where the sender has no site or the folder is not there
yet. `psibase install` names a package's site before its postinstall, so
there the postinstall lists (and an upgrade's brings the row up to date
with the new site). A boot and a test chain store every site after every
postinstall and then run the postboot, so there the postinstall answers
false and the postboot lists. `list` itself stays strict: a developer
who sends it is told why nothing was listed. Words that could never be
listed (the name, the line, the category) are refused by both. The
package names `AppStore` as a dependency.

The listing is the site here too, so the row is true until the package is
installed again with other pages, and that install's postinstall lists
the new site.

Each of the network's own apps keeps its listing in its package
(`<package>/listing`: `profile.json` and `appstore/`), carried into its
site, and lists itself this way: Cli, Contacts, Favor, Forum,
Invite. Three cannot name AppStore, and for them the call is in the
AppStore package's own scripts, sent as `tokens`, `ipfs` and `vserver`
beside the store's own (`service/Cargo.toml`); each still carries its
listing in its own site. Each is a package that AppStore itself depends
on (the dependency would run both ways): Tokens, Ipfs, VirtualServer.

A script names the sender of each of its actions, and nothing ties a
sender to the package (the build checks only that the service named is an
account name): a boot sends the actions as whoever they name, and an
install is signed by an account that may act for them (the producers'
`root`, which owns every package's accounts).

**What that asks of the three.** `tokens`, `ipfs` and `vserver` are
listed by AppStore's own scripts, not by their own, so nothing lists
one of them again when its package ALONE is installed again. Listed by
`/site`, the app was then out of the store (and off Home) until AppStore
was installed again: every new build changes the site, and a row counts
only while the folder it named is what it was. So each of the three keeps
its listing in a folder of its own inside its site, `/site/listing`
(`profile.json` and `appstore/` under it), and AppStore's scripts list
that folder: the row stays true while the listing itself is unchanged,
whatever else of the site changed.

What is left: a CHANGED listing of one of the three (another icon, other
words in `listing.md`) is not shown until AppStore is installed again or
the app's account sends `list`; until then the app is out of the store.
The six that list themselves do not have this: their own postinstall
lists the new site in the same install.

A key type lists itself the same way, from a package of its own beside
its verify service's: VerifyP384Listing gives `verify-384` a site that is
the listing, with `signer.wasm` at its top, and
names VerifyP384, Ipfs and AppStore. VerifyP384 names none of them, so a
chain may have the verifier with no store. `verify-384` serves no pages:
its site is read through the store's door only.

Profiles has a listing folder and is NOT listed:
its pages are kept in `sites`, and the store lists an app whose site is
in Files.

## Adding an app

```
appstore.add(app)       appstore.remove(app)       sent by the account itself
```

- The table of added apps is `(account, app)`, a row for each. An app must
  be listed to be added. Each app has a count in a small row of its own,
  rewritten by `add` and `remove` and deleted at zero.
- Adding is public, as using an app is. It is what a dock is built
  from, and what says who may review an app.

### Adding an app, and its place in the account's files (gofractally/psibase#2624)

WHOSE: every sentence below is of THE ACCOUNT THE PLUGIN IS TOLD
(`psibase_client_plugin::host::user()`). While a person acts as another
account (one they entered in the dock), the store's page in the dock and
the dock's own channel to the store's plugin are both told THAT account
(`Supervisor/ui/src/host/acting.ts`, `toldAs`), and nothing tells the plugin
or the page that it is not the person's own. So adding works the same, for
the account in use, and the page and the plugin always NAME the account
("Adds to @larimerllc's apps.", "Added to @larimerllc's apps."); they never
say "your" of it.

**An app whose listing states no need** (`minQuota` absent or 0): Add sends
NOTHING and asks NOTHING. The store's plugin keeps the add on the device, in
one row for the account (`client-plugin/src/kept.rs`, by the account's
number, at most 16), and answers the account's apps and the app's page with
it at once (a live query that is open is told without a read). The app gets
its place in the account's files, 262,144 bytes, by itself the first time it
uses them (the file store's `grantFirst`; Ipfs/README.md, "An app's folder").

**What carries a kept add to the chain**: a transaction of THAT account that
the store's plugin builds, or is asked into.

| Carries it | How |
|---|---|
| any transaction of the store's own, made as that account: an add with a need, a remove, a review, removing a review | the kept adds are its first actions |
| an app's write into ITS OWN transaction through the Files plugin (`ipfs.apps` `app_write_into`) | Files' plugin asks the store's plugin in (`appstore.files` `pending_into`), which adds each as the store's `add` with its word that the account allowed it |
| a seventeenth add while sixteen are kept | it is sent now, with them |

| Does NOT carry it | Why |
|---|---|
| any other transaction the account makes (a payment, a post, a file stored by hand) | no host asks a plugin for what it has pending when a transaction goes out. The broker has that for ONE named app, the resource service (`top_up`, for fuel). A general one would be a host change, not made here |
| an app's plain write through the Files plugin (`app_write`) | it is signed in a pinned shape under the file store, which admits the file store's own actions only |
| a transaction of ANOTHER account at the same client (the person's own, while they act as another; or the other way round) | a kept add is the account's it was made as |

Before a ride the chain is asked, by key, whether the account's add is there
already (`added(account, app)`): one that is has landed, and its row is
dropped, so that no transaction carries an add the chain would refuse. An add
that rode in another app's transaction is not carried again for a minute.
`remove` of an app whose add never rode drops the row: nothing is sent.

**The account's apps, both halves, are the told account's**: `my_apps` (which
the dock's list is) and `mine` on an app's page are read by account
(`cardsOf`, `added`), with that account's kept adds on top, so while a person
acts as another account they see THAT account's apps and none of their own.
(`myApps` and `myCards`, which answer for the session that asks, are no
longer what the plugin reads.) One thing is not the told account's: which
pre-added apps it took out of its dock, which only the account's own session
is answered; acting as it, every pre-added app shows.

**A no-need app removed and added again**: the removal's `revoke` says the
account ended the app's grant, so its next first write is asked about in
Files; the first grant is given once.

**An app that never writes files, added by somebody who does nothing else in
the store, stays on that device** until one of the two paths below carries
it: it is on no other device, in no count and in nobody else's view of that
account.

**What another device sees**: nothing of a kept add until it reaches the
chain. If the device's store is cleared before it rode, the add is gone and
the account adds again. Counts ("Added by 3"), the other queries of the
store and who may review are the chain's: a kept add is in none of them.

**In a send made as another account** every action is a line of the dock's
sheet for it (the dock asks the service's own plugin for the line, and writes
`appstore: add` where that plugin gives none, as the store's does today): a
kept add that rides is named there, as its own line, without the app's name.

**An app whose listing states a need** (`minQuota` > 0): ONE transaction of
the kept adds, `appstore.add(app)` and `ipfs.grant(app, quota)`, where
`quota` is the larger of 262,144 bytes and the need, applied together or not
at all (the pattern of Supervisor/SHARED-TRANSACTION.md):

1. The store's plugin reads what the listing states, opens a transaction,
   adds its own actions, and hands the Files app's plugin the handle, the app
   and the stated number (`ipfs.apps` `app_grant_into`).
2. Files' plugin decides the number and asks ONE question, in Files' own
   page: "Add @album? It may keep up to 3.0 MB in your files." with "Add
   app" and "Don't add". On a yes it adds `grant` with its word
   (`Allowed::Once`, used up by that one add).
3. The store's plugin submits. Nobody is asked again.

What `add` answers, which is how a caller (this app's page, the dock's
`intent(<store>, "add", { account })`) tells the ends apart:

| Answer | Meaning |
|---|---|
| `"Added to @alice's apps."` | no stated need: kept, at once, no transaction |
| `"Added to @alice's apps. Album may keep up to 3.0 MB in @alice's files."` | a stated need: added, with its grant |
| failure `needs-user: ipfs add-<app>: …` | a stated need, and Files' question waits; nothing was sent. Where the host can show the question (an app's page in the dock) it does, holds the call and delivers it again after the answer. On the dock's OWN channel to this plugin the host shows nothing and the call ends at once with this: the caller calls `add` again after the answer |
| failure `declined: You did not let Album keep files for you, so it was not added.` | the person said no; nothing was added. Heard once |
| failure with no kind (the plugin's sentence) | the app cannot be added (its listing states more than any app may be given, or cannot be read), or the account has it already |

BEFORE the press the app's page says whose apps ("Adds to @alice's apps.")
and what the app may keep (`AppPage.storageSays`, `fits`): "Chat may keep up
to 256 KB in your files once you use it."; "Album needs up to 3.0 MB of your
files to work. You are asked before it is added."; or, with Add app off,
"Hog asks for 1.5 TB of your files. That is more than any app may be given
(1.0 TB), so it cannot be added." FREE SPACE IS NOT MEASURED: the file store
keeps no total for an account, so the only bound is its largest grant.

`remove(app)` of an app whose add is on the chain: one transaction,
`appstore.remove` and, where the app has a grant, `ipfs.revoke` (added by
Files' plugin, `app_revoke_into`; nobody is asked). The files in `apps/<app>`
stay the account's until they are deleted in Files.

A PRE-ADDED app is never kept: one an account took out is taken back by a
transaction (its `add` un-hides it on the chain). It is not "added" for
Files' first-use rule either: its first write asks, unless the network set a
default for it (`ipfs.setDefault`: `profiles` today).

### Pre-added apps

A short list (at most 24) that everybody has without a row each:
`appstore.setPreAdded(apps)`, sent by the store's own account. That
account is made by the package install and owned by the network's `root`
account, so on a live network the list changes by a transaction `root`
approves (a staged transaction the producers accept).

- A pre-added app is in every account's dock and is not counted: its card
  says "On every dock".
- `remove` of a pre-added app writes one row that hides it for that
  account; `add` deletes that row. Nothing else is written.
- The package's list: `tokens`, `ipfs`, `appstore`, `profiles`, `vserver`,
  `contacts`, `favor`, `invite`. Installing the package sends `appstore.initPreAdded(apps)`,
  which keeps that list ONLY where no list was ever set: installing the
  package again (an upgrade) leaves the network's own list as it is.

### Installing the store again

An upgrade of the package replaces the code, the pages and nothing else:
the listings, what accounts added, the hidden rows, the reviews, the
pre-added list and the featured list are rows of the service and are not
touched (`service/src/tests.rs`,
`installing_the_store_again_keeps_…`). No table of the store has changed
its layout since the first version: what is new is in tables of its own.

## Ratings and reviews

```
appstore.review(app, stars, text)       appstore.removeReview(app)       sent by the account itself
```

A review is other people's words: a rating of 1 to 5 stars, and text if
the person has something to say.

- **Who.** Only an account that HAS the app now: it added it, or the app
  is pre-added and the account did not remove it. Anyone else is told
  "Add this app to review it".
- **One for each (account, app).** `review` sent again REPLACES it (stars,
  text and time), so a person can change their mind.
- **Only the author removes it** (`removeReview`). There is no action by
  which the app's account or the store's removes or changes a review.
- **Removing the app from a dock leaves the review.** It is still shown.
  Its author cannot change it until they add the app again; they can
  still remove it.
- **The text is plain text**, at most 1,000 characters
  (`MAX_REVIEW_CHARS`), possibly empty, possibly of several lines. No
  control character but the line break, and no character that overrides
  or isolates the direction of text (`review_char_ok`). It is shown as
  text only: no markdown, no link, and `@name` in it is the letters it
  is.

What is kept:

| Table | Row | Written by |
|---|---|---|
| `RatingTable` | for each app: five counters, how many reviews gave 1, 2, 3, 4 and 5 stars. Deleted when no review is left | `review`, `removeReview` |
| `ReviewTable` | for each (app, account): stars, time, text. Also found by (app, time), for "newest first" | `review`, `removeReview` |

The count of reviews and the sum of their stars are COMPUTED from the five
counters whenever they are asked (`Rating::reviews`, `sum`, `tenths`):
nothing is kept beside them that could drift from them, and the average
is exact integer arithmetic, rounded to the nearest tenth once, when it
is shown. A replaced review takes one from its old counter and adds one
to its new; a counter that would go below zero aborts the transaction as
a fault of the store.

`reviewed` and `reviewRemoved` are history events, public, with the
stars, the stars replaced, and the app's count and sum after it; they do
not carry the text.

### Where the text is kept, and what it costs

The text is in the review's row, in objective state, paid for by the
reviewer. The alternative was to keep it only in a history event and have
the query read it from history. It is in the row because history is
prunable and each node's own: a review whose words are only there would
lose them on a node that pruned, and two nodes would show different
pages. A review's words are the thing shown, for as long as the review
stands; they go when their author removes or replaces them.

Measured on a test chain with billing on (2026-12-11, the boot's default
prices; fuel units, 10,000 to a token; one fresh account for each line;
`ui/e2e/reviews.mjs` is the walk, the figures are from pushing the
actions and reading `vserver.get_resources` before and after):

| Text | Post (a new review) | Replace (same length) | Remove |
|---|---|---|---|
| none | 1,044 | 81 | 73 |
| 100 letters | 1,179 | 181 | 73 |
| 500 letters | 2,080 | 581 | 73 |
| 1,000 letters (1,000 bytes) | 3,206 | 1,081 | 73 |
| 1,000 accented letters (2,000 bytes) | 5,459 | 2,081 | 73 |
| 1,000 emoji (4,000 bytes) | 9,964 | 4,089 | 73 |

So a rating with no words is about a tenth of a token, 1,000 letters
about a third, and the most a review can cost (1,000 characters of four
bytes each) about one token. About 1 unit a byte of that is the
transaction carrying the text, which would be paid wherever the text were
kept; about 1.2 units a byte is the row. The bound is in CHARACTERS, as
people count, so the row is at most 4,000 bytes of text.

- A pre-added app does not have to be listed: the dock draws it by its account (and a name of its
  own, if it has one) until its listing is true.

## The store's own site

Kept in Files (`site-store = "files"`), not in Sites: `site-settings/_spa` and `_csp` (framed by the
dock only; frames the supervisor and the vault). The page draws no header of its own, takes the
account from the dock, and follows the person's appearance (`/common/preferences.js`).

### Featured apps

`appstore.setFeatured(apps)`, by the store's own account: at most 4 apps
shown wide at the top of the front page (the first two that are listed),
each with its banner.

## How an app is controlled

Shown small and never as a warning, and computed by the store's query
service from the chain, never taken from the developer:

| The app's account | Shown |
|---|---|
| uses `auth-sig`, and its owner key and its active key are the same key | nothing |
| uses `auth-none` (a check that always fails: nobody can sign as it) | a robot |
| uses `auth-sig`, and its owner key and its active key differ | a lock |
| uses `auth-delg` (the auth-delegate service) | "other": the page names the account that owns it |
| anything else (`auth-any`, `auth-dyn`, `auth-recover`, an auth service of somebody's own, `auth-sig` with no keys stored) | "other": the page names the auth service |

The (i) beside the mark on the app's page says it in a sentence.

## What the query service gives out

At `appstore.<network>`, to a session of that host and to a visitor (the
store is a public app: "A visitor", below):

- Queries, served as pql (`serve_pql`; the service holds no GraphQL server. GraphQL text POSTed to
  `/graphql` is compiled to pql by the network's proxy, which is how the page and the plugin ask):
  `categories`, `featured`, `apps(category, search, first, after)` (by name;
  `search` is the start of a name; at most 48 at a time), `app(account)`
  (the card, the developer's Profile name, control, the description, the
  screenshots there are, works-with, the source link, the terms' text, and whether the asker has the
  app, the app's rating and the asker's own review; `minQuota`, the bytes of a person's files its
  `profile.json` states it needs, 0 for nothing, and `quotaFault`, why that could not be read, ""
  where it could), `cardsOf(account, first, after)` (THE APPS OF AN ACCOUNT as cards, in a dock's order: the pre-added ones,
  then the ones it added, by app; paged over the added ones, at most 48 at a time, the same table read by its
  key's prefix. To anybody, of any account: an add is public. Which pre-added apps an account took out is
  its own, and they are left out only where the asker is the account itself. It is what the store's plugin
  answers `my_apps` from, for the account it is told), `added(account, app)` (whether that account's add of that app is on the chain: one keyed
  row, answered to anybody of any account, as an add is public; false for a pre-added app. It is what the
  store's plugin asks for the account it is told, which while a person acts as another account is not the
  account whose session asks), `rating(app)` (the count, the average in
  tenths and as "4.6", the five bars), `reviews(app, first, after)` (newest first, at most 20 at a
  time; each with its author's Profile name if it has one; public), `myReview(app)`; a card carries
  `reviews` and `rating` (tenths), so a list shows "★ 4.6 (212)" with no further request.
  `myApps` (the asker's own apps: only to the asker), `myCards` (the same apps as cards, in the
  account's order, for a dock to draw; an app that is added but not listed is a card with an empty
  name; the client plugin's `my_apps`), `preAdded`. An account is text in every answer.
- `GET /listing/<app>/icon`, `/listing/<app>/banner` and `/listing/<app>/shot/<n>`: the pictures of
  a listing that is true, from the listed folder, by the fixed names above
  only. Sent as the picture the name says, with `nosniff` and a sandbox
  policy, so that one opened in a tab of its own runs nothing.
- `GET /listing/<app>/signer`: a key type's `signer.wasm` (`application/wasm`), by the same door
  and the same rules: of a listing that is true, the one fixed name at the top of the listed folder
  and nothing the address names, the same headers, the file's id as the `ETag` (304 to who has it).
  A file stored compressed is sent decompressed, and only for a 200: who has the file already is
  answered 304 from its id alone. 404 where the folder has no such file or it is over its bound.
  The store serves the module only; a loader checks a module against answers it was built or
  installed with. The module is
  not readable by another origin's script yet: the door sends no CORS header, so a page of another
  host can load it and cannot read it.

An app's files are otherwise served only at the app's own host; this door
is what lets a page of the store show a listing without a session there.

## A visitor

The owner's rule: the store is browsable by somebody who is not signed in;
an app that is not willing to pay for hosting itself demands sign-in. So
the store is a PUBLIC APP: the package's install sends
`http.setPublic(true)` as `appstore` (`service/Cargo.toml`), as Www, Home,
Invite, Vault and Cli do for themselves.

**What that opens.** On a node that answers only requests somebody answers
for (the identity gate), the http service sends a page load with no
account session to the sign-in page and refuses every other request with
401. For a public app it does neither: EVERY request to
`appstore.<network>` is answered, whoever asks, and the service is told
that nobody is asking. It is the whole host or none of it: the http
service has no "public for these paths". It opens nothing of any other
app: an app's own host still asks for sign-in unless that app made itself
public.

**So what is a person's is refused here, by the store's own queries**, and
not by the node:

| asked with no session | answered |
|---|---|
| the page and its files, `/pql-schema` | yes |
| `categories`, `featured`, `apps`, `app(account)`, `rating`, `reviews`, `preAdded` | yes: the same to everybody |
| `/listing/<app>/icon`, `/banner`, `/shot/<n>`, `/signer` | yes |
| `myApps`, `myCards` (the asker's apps) | an error, in words: "sign in to see your apps" |
| `myAppsStamp(account)` (when a named account's list last changed) | an error, in words |
| `app(account) { mine myReview }`, `myReview(app)` | `false` and none, whoever has the app or reviewed it |
| `add`, `remove`, `review` | they are transactions: an account signs them |

`myAppsStamp(account)` (the number of the block in which a NAMED
account's list last changed; it says when, never what) was answered to
anybody, with or without a session. It is now answered to anybody WHO IS
SIGNED IN and refused to nobody ("sign in to ask when an account's apps
changed"): with the store public, "anybody" would have been the world.

**Who pays.** A request nobody is signed in for is the app's own: the
node counts each one against the account of the host it was sent to
(the node's usage metering, gofractally/psibase#2270 and #2328), so the
account `appstore` is who a visitor's page loads, queries and listing
pictures are counted against (the pictures are read from each listed
app's folder, and are still the store's requests). The visitor's address
and the node's id for the browser are counted too, which is what a limit
on anonymous use goes by. NO INSTALL STEP FUNDS A PUBLIC APP: neither
Www's, Home's, Invite's, Vault's nor Cli's package gives its account
anything, and none was added here. Measured on a new chain with the gate
on: the store answered a visitor's queries while `appstore` had no fuel
at all, as `www` and `home` answer theirs. So the store needs no funding
at boot to stay open today. If the count against an app's account comes
to be paid from its balance, `appstore` needs one as `www` and `home`
will, or the store goes dark for visitors while it still answers people
who are signed in.

**Tested.** On a simulated chain with the gate on
(`a_visitor_browses_the_store_on_a_node_that_gates_and_is_told_nothing_of_a_person`):
the install made the store public and no other app; a visitor gets the
page, the schema, the list, an app's page and its icon, while another
app's host sends the same visitor to sign in; the asker's apps are
refused and an app's page says nothing of a person who has it and
reviewed it; her own session is answered. In a browser with no cookie, on
a node with the gate on (`ui/e2e/visitor.mjs`): the store's front page,
a category, an app's page with its icon, nothing refused and no session
made on the way, and the personal queries refused. Both were run with two
faults planted, one at a time: the install action taken out (the chain
test fails where it asks whether the store is public; the walk's first
step ends at the sign-in page), and the refusal taken out of `mine`
(the chain test and the walk's last step fail: nobody is answered the
pre-added list). The refusal of `myAppsStamp` taken out fails the
chain test of that query, where nobody asks it.

**Not done here.** Home shows somebody who is not signed in its welcome
and no app, so a visitor reaches the store at its own address only; a way
to it from Home's first screen is Home's to add. The network's own apps are listed by their packages as a
chain boots ("A package that lists itself"); an app deployed as a folder
is listed when its account sends `list`, which takes fuel in that account.

## What an open page is told (UI events and live queries)

(gofractally/psibase#2583.) A page of the store reads nothing on a clock and
nothing again after a command. Each of its views is a LIVE QUERY of the
store's client plugin (`client-plugin/src/live.rs`; the schema it publishes
is `client-plugin/api/schema.bin`, as text `schema.graphql`): answered at
once, and again when what it shows changes. The plugin knows of a change
from the service's UI EVENTS (`appstore::ui::AppStoreUi`), which the node
sends to the connections of the accounts each names and keeps nothing of.
None is emitted by an ordinary transaction: using an app never calls the
store.

| What a page shows | The action that changes it | The event | To whom | What a page does with it |
|---|---|---|---|---|
| Whether the account has an app; its own apps (the dock) | `add`, `remove` | `Mine { account, app, on, added }` (bit 0) | The account | Sets `mine`, the count on every card held, and the account's own apps, with no read (one read of the list where no card of the app is held, or the app is pre-added) |
| How many accounts added an app | `add`, `remove` | the same event's `added` | The account that added or removed, and nobody else | The account's own page follows; another account's page shows the count as of when it read it |
| An app's rating; the account's own review | `review`, `removeReview` | `Reviewed { account, app, stars, time, bars }` (bit 1; `stars` 0: removed) | The reviewer and the app's own account | Replaces the rating with `bars`, with no read; reads the review's words (which the event does not carry) where it shows them; takes a removed review out with no read |
| The catalogue: a card, an app's page | `list`, `listIfReady` (only where the row changed), `unlist`, `refresh` | `Listing { app, listed }` (bit 2) | Everybody | Reads again what shows that app, and the lists; drops it otherwise |
| The featured apps | `setFeatured` | `FeaturedSet { apps }` (bit 3) | Everybody | Reads the featured cards again |
| The pre-added apps (the start of every account's apps) | `setPreAdded`, `initPreAdded` (only where the list changed) | `PreAddedSet { apps }` (bit 4) | Everybody | Reads again what it shows |

The three public events are of the catalogue, which anybody reads by the
store's queries (`apps`, `app`, `featured`, `preAdded`): a listing changes
once for each deploy of a listed app, and the two lists when the store's
own account sets them. Who added which app, and who reviewed what when, are
said only to the accounts concerned.

What no event says: a listing that stopped being true because the app's site
was replaced by a deploy that was not listed (the file store says that to
the app's own account only); another account's add (the count on a card);
another account's review on a page that is neither the reviewer's nor the
app's. Those show when the page's query is opened anew. Nothing here changes
by time alone.

A visitor (nobody signed in) is served the catalogue when a view asks for
it, and follows no event.
