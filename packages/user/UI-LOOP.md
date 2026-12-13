# The UI loop: build, look, deploy, from inside the app's own folder

For an app's page (`packages/<user|system>/<App>/ui`). Three commands, all run in that folder:

| command | what it does | measured (Hosts / Resources, this Mac) |
|---|---|---|
| `yarn dev` | the page with **dummy data**, hot reload, no chain and no supervisor, inside a stand-in for the dock: `http://127.0.0.1:<devPort>/__loop` | answering 2.0 s after the command; an edit is on screen in about 0.1 s |
| `yarn build` | the checked build: `tsc`, `eslint`, `vite build`, the **live** data layer | 6.5 s (8.5 s the first time). `yarn vite build` alone: 3.6 s |
| `yarn deploy <chain url>` | builds, and puts only the page's changed files on a running chain | 11 to 13 s for a one-file change to a site kept in Files; 4.7 s to one still in Sites |

Node 22 (`/opt/homebrew/opt/node@22/bin` first in `PATH`), `YARN_ENABLE_NETWORK=0`. `yarn deploy` needs the
`psibase` tool: `PSIBASE=<path>` or on the `PATH`.

## The one convention: `src/data`

A page reaches everything outside itself through one module.

```
ui/
  package.json          "psibase": { "account": "hosts", "title": "Hosts", "devPort": 5302 }
                        "dev": "vite --mode dummy", "deploy": "node ../../../ui-loop/deploy.mjs"
  vite.config.mts       plugins: [ …, uiLoop(config, { appDirectory }) ]        (packages/ui-loop/vite.ts)
  src/data/api.ts       `interface Data`: every call, typed. This file is the contract with the back end.
  src/data/live.ts      `export const data: Data`: the supervisor, the app's plugin, pql
  src/data/dummy.ts     `export const data: Data`: made-up answers, with scenarios
  src/data/index.ts     `export { data } from "@data-impl"`   <- the build picks live.ts or dummy.ts
  src/data/impl.d.ts    declares "@data-impl" as a `Data`
  src/data/screens.json the screens worth looking at, and the scenarios of each
```

- Components import `data` (and types) from `@/data` and **nothing else that leaves the page**: no
  `@psibase/common-lib`, no `fetch`, outside `live.ts`.
- `vite --mode dummy` builds with `dummy.ts`; every other mode with `live.ts`. The other file is not in the build
  (checked: no fixture text in a live `dist`).
- A method that `live.ts` cannot answer yet is a **request to the back end**: its signature in `api.ts` is what is
  asked for. Until it is wired, `live.ts` rejects with words that say so.

### Dummy data and scenarios

`dummy.ts` is written with `shared-ui/lib/dummy.ts`:

```ts
import { act, answer, is } from "@shared/lib/dummy";
export const data: Data = {
    hosts: () => answer(() => (is("empty") ? [] : HOSTS)),   // slow: 2.5 s; error: rejects
    setMyHosts: async (list) => { await act("Your list was not changed."); mine = list; },
};
```

The scenario is `?scenario=<name>` in the page's address. The names every app answers: `typical`, `slow`, `error` (and `empty` where a screen can be);
an app adds its own (`quota-full`, `host-down`, `signed-out`, …) and lists them per screen in `screens.json`:

```json
{ "screens": [ { "id": "mine", "title": "My hosts", "path": "#/mine", "scenarios": ["typical", "empty", "full", "error"] } ] }
```

`path` is the screen's place in the page (`#/host/psiber?sheet=add`, or `/@app/path` for Home). `"ask": "<domain>"`
opens Home's own sheet ("Allow <app> to contact <domain>?") over the screen.

A page asks Home for that sheet through its data layer (`askHomeToAllow`); the dummy one calls
`shared-ui/lib/dummy-dock.ts`, and the stand-in draws the sheet where Home does, from under the bar.

### The stand-in dock (`/__loop`)

A box at a phone's width (390 x 844) or a desk's (1280 x 800), the dock's bar across its top (only what the dock
knows), the page in a frame under it. Outside the box, a panel: screen, scenario, width, Dark / Auto / Light. The
appearance is set the way the dock sets it (the `psibase-preferences` cookie, read by the library's own
`/common/preferences.js`, which the server builds from source), so a page that honours it here honours it in
Home. The address holds the whole choice (`/__loop?screen=mine&scenario=full&width=narrow&look=dark`), so a link
is a screen. `&bare=1` leaves the panel out (for pictures).

For Home, which **is** the dock, `uiLoop(config, { appDirectory, dock: false })`: no bar is drawn over it.

### A page that was written before this

Files, Resources and Home have live pages that talk to their plugin directly. Their **new** screens are on the
data layer; the old page is not touched. Such a page names a review module:

```ts
uiLoop(config, { appDirectory, review: "/src/review.tsx" })
```

The dummy server draws that module in place of the page's own entry (`index.html` only; nothing of it is in a
live build). When a screen's back end exists, the screen moves into the live page and out of the review module;
when the whole page is on the data layer the `review` option goes.

## Deploy

`yarn deploy <chain url> [--no-build] [-- <psibase options, e.g. --sign key.pem>]`

1. `vite build` (not `yarn build`: no type check, no lint).
2. The app's site is the folder `site` of its account's files in Files. `dist` is compressed (Brotli 11, as a
   package's files are; kept by content under `.vite-cache/br`, so an unchanged file is not compressed again) and
   uploaded with `psibase files upload` as a folder nothing names yet (`/ui-next`): only the chunks the chain does
   not have are sent.
3. One transaction points each top-level name of the page (`index.html`, `assets`) in `/site` at the new content
   and drops `/ui-next`. The rest of `/site` (the client plugin, `_csp`) is not read, sent or changed.

The account is the app's own; it sends and pays, so it needs fuel. A development chain needs no key.

Where the 11 s go: build 3.6 s; four transactions (chunks, folder, name, set), each of which the `psibase` tool
waits about 2 s for (it waits for the block to be final). The page's files themselves are 150 KB.

**Temporary, marked in `deploy.mjs`:** an app whose package does not yet say `site-store = "files"` (Files itself,
Home, in this tree) has its site in the deprecated Sites service; for those the script runs `psibase upload -r`
(every file, 1.1 s). That block is to be deleted when the branch that moves every site into Files is in the tree.

## Pictures and the review index

```sh
PLAYWRIGHT_CORE=<folder holding playwright-core> node packages/ui-loop/shots.mjs <out folder> <app ui folder>…
```

Headless Chromium. Every screen x scenario x width, in Dark, and the first scenario in Light too; `index.html`
in the out folder lists them, each linking to the same screen in the running stand-in. The dummy servers must be
running.

## A new app's page

Copy `packages/user/Hosts/ui` (the one page wholly on the data layer). Then, **once, outside the app's folder**:
add `packages/user/<App>/ui` to `workspaces` in the root `package.json` and run `yarn install` (it rewrites
`yarn.lock` and `.pnp.cjs`; offline, 1 s). Putting the built page in the app's package (`data = [{ src =
"../ui/dist", … }]`, `site-store = "files"`) is the package's own `service/Cargo.toml`.

## What still reaches outside the app's folder

- **A new dependency**: `package.json` of the app, then `yarn install`, which rewrites the root `yarn.lock` and
  `.pnp.cjs` (and needs the package in the offline cache).
- **A new app**: the workspace line above.
- **`yarn build` never skips** in a tree where the shared library has not been built
  (`packages/user/CommonApi/common/packages/common-lib/dist` missing): the skip check counts it as a missing
  output. The build itself does not need it.
- **Home** type-checks and builds only with `external/psio` present (not a submodule: cloned beside the tree).
- **A full package** (`cargo-psibase package`, then `psibase install`) is needed only when the service, the
  plugin or the package's own files change: never for a page.
