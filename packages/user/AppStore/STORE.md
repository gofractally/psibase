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
    }
}
```

| Member | Meaning |
|---|---|
| `name` | The app's name, as people are shown it. 1 to 40 bytes, one line |
| `summary` | One line about it. At most 100 bytes |
| `category` | One of: `games`, `productivity`, `money`, `social`, `tools`, `media`, `developer`, `network` |
| `links.source` | Where the source code is. `https` to an ordinary host name, at most 200 characters; anything else is not shown |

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
- **A row is shown only while it is true**: while the site it was listed
  with is the account's site. Every query checks that against the file
  store when it answers, so an app whose site was removed, or replaced by
  a deploy that was not listed, is not in the store from that block on.
  `appstore.refresh(app)`, which anyone may send, deletes such a row;
  `appstore.unlist()` is the app taking itself out.
- The name, summary and category are the developer's words, as the rest of
  the listing is. The chain reads no JSON and no file of the listing: the
  description, the pictures, the link and the terms are read from the
  folder by the store's query service, by the folder's id, when a page
  asks.

What it costs: one small action per deploy, paid by the app's account.
Using an app costs nothing here: the store is not called.

**Not yet:** `psibase files deploy` does not send `list` itself, so a
deploy and its listing are two transactions, and between them the app is
not shown (its old row is no longer true). Putting the action into the
deploy transaction is one line in `psibase::app_folder::deploy_actions`;
it is left to the deploy flow (#2482).

**An app installed as a package** has no app folder: its listing is a
folder that holds `profile.json` and `appstore/` only, uploaded to the
account's files and listed from there (`listings/README.md`). The row is
tied to the site the account has, like any other. This is a stopgap until
packages carry a listing, or the network's apps are deployed as folders.

## Adding an app

```
appstore.add(app)       appstore.remove(app)       sent by the account itself
```

- The table of added apps is `(account, app)`, a row for each. An app must
  be listed to be added. Each app has a count in a small row of its own,
  rewritten by `add` and `remove` and deleted at zero.
- Adding is public, as using an app is. It is what a dock is to be built
  from, and what will say who may review an app.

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
  `contacts`.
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

At `appstore.<network>`, to a session of that host or to a visitor where
the network lets visitors in:

- Queries, served as pql (`serve_pql`; the service holds no GraphQL server. GraphQL text POSTed to
  `/graphql` is compiled to pql by the network's proxy, which is how the page and the plugin ask):
  `categories`, `featured`, `apps(category, search, first, after)` (by name;
  `search` is the start of a name; at most 48 at a time), `app(account)`
  (the card, the developer's Profile name, control, the description, the
  screenshots there are, works-with, the source link, the terms' text, and whether the asker has the
  app), `myApps` (the asker's own apps: only to the asker), `myCards` (the same apps as cards, in the
  account's order, for a dock to draw; an app that is added but not listed is a card with an empty
  name; the client plugin's `my_apps`), `preAdded`. An account is text in every answer.
- `GET /listing/<app>/icon`, `/listing/<app>/banner` and `/listing/<app>/shot/<n>`: the pictures of
  a listing that is true, from the listed folder, by the fixed names above
  only. Sent as the picture the name says, with `nosniff` and a sandbox
  policy, so that one opened in a tab of its own runs nothing.

An app's files are otherwise served only at the app's own host; this door
is what lets a page of the store show a listing without a session there.
