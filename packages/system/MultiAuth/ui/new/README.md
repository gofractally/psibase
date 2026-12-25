# Shared accounts: the app's first page

`/new.html` of auth-multi's site. The one place where a person makes an account and sees the accounts they
control, one that only they run included.

The page of ONE account (its people, what waits in it) is another page: the site's index (`../site`, drawn by
`packages/system/AuthSig/ui/site/main.js`). A row of the list here is a link there.

## What it is made of

The address decides the view (`src/app.ts`), and nothing else does:

| Address       | View                                                                  | Drawn by          |
| ------------- | --------------------------------------------------------------------- | ----------------- |
| (none), `#`   | the person's accounts, the invitations to them, the welcome           | `src/welcome.ts`  |
| `#new`        | the making form, "New account"                                        | `src/making.ts`   |
| `#new/<name>` | the form, filled in with the refused one of that name ("Edit")        | `src/making.ts`   |
| `#how`        | "How it works"                                                        | `src/welcome.ts`  |
| `#details`    | the long text behind it                                               | `src/welcome.ts`  |
| `#separate`   | "A separate account"                                                  | `src/separate.ts` |

The page is a view of the service's client plugin through one contract, `src/hooks.ts`. It makes no request of
its own, and it reads chain state by the plugin's live queries only.

- `src/hooks-live.ts`, `src/plugin-live.ts`: the contract answered by the client plugin. `src/live.ts` and
  `src/main.ts` put the page on them: that is `new.html`.
- `src/hooks-dummy.ts`: the contract answered from sample data in memory. `src/welcome-mock.ts` puts the same
  page on it: that is the mock, `welcome-mock.html`. Nothing live is wired in the mock.
- An account's image (its rim, and its robot inside) is the library's (`common-lib`), drawn by
  `src/account-image.ts`. The robots' parts are a file of the page's own, fetched when a view first draws an image.
- `src/plain-words.ts`: words that no view here says to a person. The unit tests and the picture walk hold the
  views, and the mock's own notes, to that one list.

A visitor who arrives signed out is sent into the sign-in round and brought back to the address they asked for.
The page draws nothing for nobody.

Home's account menu leads here: its one row that makes an account, "＋ New account", opens `/new.html#new`
(`packages/user/Home/ui/src/roles-hooks.ts`, `makeAccountWays`). The app's bare address (`/`, with no account in
it) leads to the list (`../site/page-config.js`, `list`).

## Building and checking

From this directory, with Node 22:

```
yarn tsc -b --noEmit        # types (src)
yarn lint
yarn test                   # the page's views on the dummy hooks, and the live hooks on a played library
yarn test:account-page      # the account's own page (../site and AuthSig's main.js), on stand-ins
yarn mock:welcome           # writes mock-dist/welcome-mock.html: one file, opens from disk
yarn vite build             # the real page, into dist/
```

Two walks, both in a headless browser:

- `e2e/welcome-shots.mjs`: pictures of the mock, each state at a desk's width (dark) and at a phone's (light).
  It presses what a person would and only what is in the window, and says the smallest control, anything wider
  than the window, and how many primary actions a screen has. No node.
- `../e2e/shared-account.mjs`: the real page on a node, as two people, from the network's front page and Home.
  Every press is counted: the transactions it pushed and the passkey prompts it cost.

Both run in Chromium and in Playwright's WebKit. Playwright's WebKit is not Safari.

## Not on a network yet

The page is built to have these. On a network today it draws none of them and says nothing of them. Where the
mock shows one, `&as=today` in the mock's address shows the page as a network can answer it today.

1. **A name's price, and what the person has to pay it with** (gofractally/psibase#2784). The live hooks have no
   `watchQuote` and no `watchFunds`: there is no price under the name, no "?" beside it, and "Create account" is
   never off for want of funds. Names keep the shortest length of the plugin's rule (8).
2. **An account of one's own, of its own kind.** One press makes it and the list says "Only you", but underneath
   it is a shared account with the person alone in it (`auth-multi::newAccount`). The way that was decided, in
   which one owner's account is of the simpler kind underneath and becomes a shared one by itself when somebody
   is added, is not built.
3. **What "A separate account" costs, and whom it is for.** The view leads to the first page of the app that
   makes invitations. That app tells no other page what the network takes there, so the view has no fee line;
   and it is not told that the account is for the person who came from here.
4. **A picture of one's own, and an image with no rim** (gofractally/psibase#3075). `images.paid` is a constant
   `false` in the live hooks, and the image's guide leaves out the examples that speak of either.
5. **Acting for an account of one's own with no second step** (gofractally/psibase#2626, #3056).

## Gaps

Neither is said on the page.

- **The list is not whole.** It has the shared accounts the person is in. An account the person owns in another
  way is in no live query, and so is in no row.
- **Somebody added as an owner who is no account is found out late.** The form takes any name that could be an
  account's. The network refuses the making, and the account's row then says "Not created" and why, with "Edit"
  and "Remove".

## Not decided

How a long account name is drawn; an owner whose authority needs several claims; whether the app gets another
name (the tab's title is "Shared accounts").

## Known limits

- **Back from the sign-in page, in a tab of its own, shows an empty page until a reload.** Apps open inside
  Home, where a person does not meet it.
- **The page takes no route from the dock.** Home's row, and a link to another page of the app, load the page
  anew in a new frame. What was typed into the form and not sent is not kept across that.
- **A refused account's row lasts as long as the page.** What the page was asked to make is kept in its memory:
  a page loaded anew has the accounts the network has, and no "Not created" row.
- **Whether a name is taken is the network's to say.** The page knows the person's own accounts and the plugin's
  rule of a name. A name that is somebody else's is refused at the press, in one refused transaction.
- **`src/page.css` still has rules of the older first page** that nothing draws any more.
