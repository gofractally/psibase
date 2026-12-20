# Page-load measurement (gofractally/psibase#2315)

The target is **every page loads in 2 seconds or less**, cold. This directory
holds the script that produces the numbers quoted on the issue, so that a
number in a commit message can be reproduced by anyone.

It lives in `tools/page-load/` rather than beside the Supervisor's e2e scripts
because it measures every app, not the Supervisor, and it carries its own
`package.json` (the e2e scripts have none and were run from a scratch
directory).

## Run it

```sh
cd tools/page-load
npm install                      # playwright-core only
npx playwright-core install chromium   # once per machine, if Chromium is missing

# a throwaway chain from an existing build (no build is started)
# (a host name of its own for each test network, so that a browser's passkeys
# and cookies for one are never offered to another)
PSIBASE_HOST=mynet.localhost ./boot-chain.sh ~/psibase-pssz-build 8553   # prints the chain dir and the PID

node page-load.mjs --target https://mynet.localhost:8553 --commit <commit the node was built from> --profile both

kill <pid printed by boot-chain.sh>              # stop the node when done
```

Output: a markdown table on stdout, and `results/<date>-<host>-<commit>-<profiles>.md`
and `.json` (every single load, its waves and its request counts). The files
of the first baseline are committed in `results/`.

| Option | Default | Meaning |
|---|---|---|
| `--target URL` | required | root of the deployment; apps are at `<app>.<host>` |
| `--commit X` | `unknown` | label only: the commit the node and its packages were built from |
| `--profile` | `desktop` | `desktop`, `mobile` or `both` |
| `--repeats N` | 5 (3 for a remote target) | cold loads and warm loads per page |
| `--delay MS` | 150 (0 for a remote target) | fixed delay added to every request, desktop profile |
| `--delay-method` | `proxy` | `proxy`, or `route` (the earlier profile scripts' way, see below) |
| `--pages a,b` | all | only these page ids |
| `--account`, `--key-file` | — | remote target: an existing account and its key file |
| `--out DIR`, `--tag T` | `results/` | where the files go; a suffix for their names |
| `--timeout S` | 90 | how long to wait for a page's content before recording a failure |
| `--force` | off | run although the machine is busy |
| `--prepared` | `seeded` | what a cold context holds of the supervisor's prepared-plugin cache (IndexedDB `psibase-plugin-cache` on the supervisor's origin): `seeded` = what sign-in left (as always before), `empty` = nothing, as on a device that never ran a plugin |
| `--max-load N`, `--max-wait S` | 3, 300 | every repeat of a page and every run of a flow starts only when the 1-minute load average is under N (it waits up to S seconds each time, then goes on). The load average at its start and the share of the CPU idle while it ran are kept with each load, and summed up in the report |
| `--shots DIR` | — | a screenshot of each page's first cold load, to check the content marker by eye |
| `--tls-cert`, `--tls-key` | `~/.psibase-dev-ca/<target's host>.pem`, `.key` | the certificate the delay proxy serves: the node's own (boot-chain.sh makes one per host name) |
| `--flows a,b` | all on a local chain where the script signs its own account up; otherwise none | `signup`, `login`, `transfer`, `btcwallet`, `all` or `none` (see "Flows"). `--pages none` runs the flows alone |
| `--transfer-to NAME` | `prod` | who the `transfer` flow pays |
| `--block-hosts a,b` | `mempool.space,blockstream.info` | hosts made unresolvable in the browser, so that no load reaches a public server (the Bitcoin wallet's Esplora servers) |
| `--warm-gap MS` | 6000 | the pause between the end of a cold load and its warm load. Chromium keeps a CORS preflight for 5 s when the node names no `Access-Control-Max-Age`: a warm load taken sooner is spared preflights that a returning visitor pays (the old wallet, which has left the build: 32 requests at once, 48 after 6 s). `0` = at once, as before this option existed |

Host names all come from `--target`: give each test network a name of its own
(`PSIBASE_HOST=mynet.localhost ./boot-chain.sh …`, then
`--target https://mynet.localhost:<port>`), and the certificate, the apps'
subdomains and the result file's name follow.

### Against a real deployment

```sh
node page-load.mjs --target https://psiber.net \
     --account probetest1 --key-file /path/to/probetest1.key.pem --commit <deployed commit>
```

Read-only: it signs in with the key file and navigates; it sends no
transaction. The network's home is `www`. Without `--account`/`--key-file`
only the two signed-out pages are measured. No delay is added (the line has its own), three repeats by default.
These are **real-network figures: they vary with the line and the hour**, and
are a second column, never the reference.

## What is measured

Each page is loaded `N` times **cold** and `N` times **warm**; every cell is the
**median (min–max)**. Times are seconds from the start of the navigation.

- **Cold** — a brand-new browser context: empty HTTP cache, empty memory and
  compiled-code caches, no service worker, no Cache Storage. For a signed-in
  page it is seeded with only what sign-in produced: the session cookies, and
  the supervisor origin's localStorage and IndexedDB (account list, passkey
  session, device key, the supervisor's encrypted per-plugin data) — **minus**
  `psibase.plugin-graph.v1`, the record of which plugins each app used last
  time, which exists only after an earlier visit and drives the plugin
  prefetch. Nothing fetched or compiled during sign-in is carried over, so this
  is slightly colder than a person who signed in a minute ago (their HTTP cache
  already holds the supervisor's files and the plugins sign-in used).
- **Warm** — the same page again in the same context, in a new tab, as soon as
  the cold load has gone idle. HTTP cache, storage and the plugin record are
  whatever the cold load left.
- **Signed out** (sign-in page, redirect): cold is an empty context.

Columns:

| Column | Meaning |
|---|---|
| **first chain content** | the primary number (#2315): navigation start → the page's first content that came from the chain is on screen. Each page's condition is in the `PAGES` table in `page-load.mjs`, with a comment saying why it only becomes true after a query has answered. It is checked inside the page in the animation frame after every DOM change. No app is modified. |
| LCP | Largest Contentful Paint of the final document, on the same clock. On these pages it is often static chrome painted before any data, which is why it is not the primary number. For a page with nothing from the chain (Docs) it is the primary number. |
| network idle | the moment the last request finished, once nothing has been in flight for 500 ms, looked for from the content marker onwards. "—" if the page never goes quiet within 15 s (polling). |
| requests | requests that reached the network up to network idle, **including CORS preflights** and revalidations (a file the browser holds but asks the node about again is a round trip, and is counted; the protocol reports it as a 200, so they are not counted separately); taken from the DevTools protocol (Playwright's own request events omit preflights). Answers from the browser cache are not counted. |
| KB | bytes received over the network for those requests (headers and compressed bodies). |
| waves | sequential round trips before the content: request starts more than 60 ms apart begin a new wave (the rule `profile-waves.mjs` used). With a fixed delay per request, content cannot appear before `waves × delay`. |
| proxy's waves (`proxyWaves`, JSON and the progress line only) | the same count taken where the delaying proxy sees requests ARRIVE, with `--delay-method proxy`. The page's own `waves` column comes from the page's DevTools session, which does not report what a SHARED WORKER asks: on a page served by the host of client plugins (`clientPlugin()`), `supervisor.wasm`, the client plugin, their preflights, a plugin's queries and the event socket are all asked by the worker, so `waves` undercounts such a page by about half and `proxyWaves` is the number of round trips to quote. Per load the JSON also holds `proxyRequestsBeforeContent`, `proxyWaveList` (each wave: ms after navigation, what was asked) and `proxyList` (every request to network idle). `node waves.mjs <results.json> [page id]` prints the lists. |

The JSON also has, per load: preflights, cache hits, `.wasm` files,
requests before the content, every wave with what was in it, and
`requestsSeenByProxy` (the delay proxy's own count, a cross-check of
`requests`).

## Network conditions

- **desktop** — 1280×1000, no CPU throttling, a **fixed delay (150 ms) added to
  every request that reaches the network**. This is the repeatable reference.
- **mobile** — "Slow 4G" exactly as Lighthouse 13.6 and Chrome DevTools define
  it (`mobileSlow4G` in devtools-frontend
  `front_end/models/trace/lantern/simulation/Constants.ts`, checked
  2026-11-28): 150 ms RTT and 1.6 Mbit/s, applied at the request level as
  562.5 ms per request, 1474.56 kbit/s down, 675 kbit/s up, through CDP
  `Network.emulateNetworkConditions`; CPU slowed 4× (`Emulation.setCPUThrottlingRate`);
  Lighthouse's mobile screen (412×823 at 1.75). No extra delay is added.

How the fixed delay is applied: a small TLS pass-through inside the script
holds each request for the delay and forwards it to the node untouched; the
browser is pointed at it with `--host-resolver-rules`, so URLs, cookies and
Host headers are the node's own. It needs the certificate the node serves
(`--tls-cert`, `--tls-key`; default the developer CA in `~/.psibase-dev-ca`).

The earlier profile scripts added the delay with Playwright's `context.route`.
While a route is installed Playwright **switches the browser's HTTP cache off**
(a "repeat load" re-downloads everything) and **answers CORS preflights itself**
(they cost nothing, where a browser pays a round trip for each). Numbers taken
that way are therefore lower than a browser would see and blind to caching:
on the baseline build the dashboard's (the Homepage app's, which has
since left the build) cold first content is 3.21 s with
`route` and 4.54 s through the proxy. `--delay-method route` keeps that method
available only for comparing with figures taken that way.

### The mobile profile needs a longer node timeout

With psinode's default configuration (`http-timeout = 4s`) the node closes a
response that is still being sent after roughly ten seconds. At Slow 4G the
supervisor's 1 MB component file takes longer than that while it shares the
line with the other downloads, the browser reports
`ERR_CONTENT_LENGTH_MISMATCH`, and a cold signed-in page never loads.
(`curl --limit-rate 60k` on that file shows the same cut without a browser.)
To get mobile numbers at all, boot the chain with

```sh
PSINODE_ARGS="--http-timeout 120" ./boot-chain.sh ~/psibase-pssz-build 8553
```

and say so beside the figures. The desktop profile is not affected.

### Keeping the numbers repeatable

- The script refuses to start when less than half the CPU is idle (`--force`
  overrides, and the output then says the machine was busy). Under another
  job's load the same page took twice as long, erratically; on a quiet machine
  five cold loads of the old Homepage dashboard fell within 60 ms of each other.
- Every load records `undelayed`: requests that finished sooner than the
  profile's per-request latency. It should be empty or nearly so. Known
  entries: Docs fetches MathJax from cdnjs.cloudflare.com, which the local
  delay does not reach; under the mobile profile about 8 of 150 requests per
  load (queries that follow a preflight) are reported in 2–3 ms.
- `requestsSeenByProxy` should equal `requests` (it does to within one or two
  cancelled fetches).
- Run one profile at a time and nothing else heavy beside it. Stop the script
  with `kill <pid>`; it closes its browser.

## The two sign-in orders

The script signs its test account up through the sign-in page, and that page
comes in two orders. The script reads which one the target has from the first
screen (`#start-providers` exists or not) and writes it with the results
("sign-in order"):

- **name-first** — type a name, "Sign up" (`#btn-create`); the passkey is made
  at once on the supervisor's origin; then a provider (`#acct-providers`).
- **provider-first** (the vault, #2334) — the provider's button is on the first
  screen (`#start-providers`); then the name (`#acct-create`); then a top-level
  hop to `vault.<root>/passkey.html`, where the passkey is made, and back.
  `#btn-create` only logs in there, and is disabled until the name typed is an
  account.

A provider with a page of its own (the local stand-in for GitHub: `#login`,
`#approve`) is answered with the account's name; the development provider has
no page. The stand-in listens on `127.0.0.1`, which the delay does not reach.
What the pages measure is the same in both orders.

## Flows

After the pages the script times things that are more than one page load
(`FLOWS` in `page-load.mjs`), each `N` times in a new browser context and
through the same delay:

| Flow | From | To |
|---|---|---|
| `signup` | the click that starts a sign-up on the first screen of an empty browser (name-first: "Sign up", the name already typed; provider-first: the provider's button) | the home page's first chain content |
| `login` | the click on "Log in", the name already typed, in a browser that holds nothing of the account but its passkey | the home page's first chain content |
| `transfer` | the click on "Send" in the tokens wallet (`tokens.<root>/send`, loaded with an empty HTTP cache and gone idle; 1 of the network's token to `--transfer-to`) | the wallet moving to the token's screen, which it does when the plugin's call has returned; then the same again at once (the second transfer) |
| `btcwallet` | the Bitcoin wallet, only where the package is installed: (1) the vault unlocked, HTTP cache empty: navigation; (2) the vault locked: navigation, then the click on "Unlock with your passkey" | (1) the wallet's overview on screen, and its Wasm library in; (2) the card "Unlock your vault", then the overview |

Each is split by where the time went: every top-level document the tab asks
for starts a step, and a step belongs to the origin of that document — the
sign-in pages, the provider's page, the sign-up service's callback, **the
vault's page**, the app. The report also has the requests of each step, the
requests made to the vault's origin from anywhere (its page or its hidden
frame), how often the passkey was made or used (the DevTools protocol's
`WebAuthn.credentialAdded` / `credentialAsserted`), and the waves of the run
nearest the median.

**A flow that needs the account's keys makes its own account first, in the tab
it then measures in** (untimed). It cannot run in a context seeded from saved
storage, as the page loads do, because what unlocks the keys does not survive
the copy: the browser will not export the `CryptoKey` objects kept in IndexedDB
(the vault's 12-hour unlocked cache, the supervisor's device key), and a
passkey copied to another tab's virtual authenticator has lost its PRF secret,
so the page asks for the passkey's fallback password. For the same reason a
cold page load of an app that needs keys (the Bitcoin wallet in `PAGES`) shows
the vault as locked. In these flows "cold" therefore means: the HTTP cache
emptied (`Network.clearBrowserCache`), storage as sign-up left it. `login`
deletes everything the browser holds of the network (cookies, the storage of
every origin, the HTTP cache) after its sign-up, so only the passkey is left,
as on a new device the passkey has been synced to. `btcwallet` locks the vault
by deleting its unlocked cache from the vault's own IndexedDB
(`psibase-vault`), which is what the end of the 12 hours does.

**These are machine times.** The passkey is a virtual authenticator that
answers at once, and the script presses each button the moment it is usable.
A person adds the time to read, to type, and to touch the reader at every
passkey prompt; a flow with one more prompt costs a person one more touch,
which these figures do not show. A transfer's time also contains the wait for
the block that takes it (blocks are a second apart), so two runs can differ by
up to a second for that alone.

## Adding a page

Add an entry to `PAGES` in `page-load.mjs`:

```js
{
    id: "my-page", title: "My page", signedIn: true,
    app: "my-app",                 // subdomain ("www" is the network's home)
    path: () => "/",
    // why this is only true once chain data is on screen:
    marker: { selector: "…", text: "regex", absent: "regex", visible: true },
    what: "what the reader should understand the first content to be",
},
```

`marker` is true when `selector` exists (default `body`; `visible`/`enabled`
are optional checks on it), its text matches `text`, and the page's text does
not match `absent`. Choose something the app renders only after its query has
answered — a value, a row, or the empty state that replaces a skeleton — and
make it match both the empty and the populated state. If nothing on the page
comes from the chain, set `marker: null` and LCP is used. `optional: true`
skips the row on a target that has no such app (its subdomain answers 404);
`setup` is run once at sign-in for what the app needs done once per device. A new subdomain is
entered automatically at sign-in. Run `--pages my-page --repeats 1` and check
that the time is neither the shell's nor a timeout.

## Quoting numbers in commit messages

From #2315: every commit that changes a page's load time references the issue
and states **page, condition, before → after**, for example

```
Home page (www), cold, desktop +150 ms: 4.9 s → 2.1 s first chain content

Refs gofractally/psibase#2315
```

Use the median of this script's "first chain content" (or LCP for a page that
has none), name the profile and cold or warm, and take before and after on the
same machine in the same session. A page meets the target when its **cold**
number is ≤ 2 s. Post the full table as a comment on the issue, with the
commit that was measured.

## The wallet on an account with data

A new account's wallet is empty, so its load time says little. Three more
scripts measure the wallet on an account that holds something:

```sh
# 1. data: one account with 5 tokens (0, 2, 4, 6, 8 decimals), 1000 transfers
#    (500 sent, 500 received, 5 counterparties) and 3 + 3 waiting transfers, in
#    `tokens`. Its header says exactly what it creates. It writes the
#    account's key to /tmp/page-load-seed-<port>/.
node seed-wallet.mjs --build ~/psibase-tokens-build --chain /tmp/tokens-chain --target https://psibase.localhost:8563

# 2. timed loads (four runs: +150 ms, +40 ms, no delay, +40 ms with an empty
#    prepared-plugin cache), signed in as that account by importing its key
./run-wallet-comparison.sh <commit> /tmp/page-load-seed-8563/seed.json

# 3. after load: the data set as queried, requests per minute while idle,
#    requests for one transfer, and what an open History page asks when a
#    transfer arrives
node wallet-activity.mjs --seed /tmp/page-load-seed-8563/seed.json --commit <commit>
```

Pages of `PAGES` for this: `tokens`, `tokens-history` (first page of 25
and one "Load more") and `www`.

The seeded account's name is a prefix and random letters, so it may be a
**hashed** name (one whose compressed form does not fit the account's number).
The chain prints such an account as `#` and thirteen letters, in a trace and in
the token service's answers, never as the name. `seed-home.mjs`,
`seed-wallet.mjs` and `wallet-activity.mjs` therefore compare what the chain
printed with the text of the name's number (`names.mjs`); what they report is
the name as it was typed. `names.mjs` uses the tree's own coder, a `.ts` file
that node runs as it is: these three scripts need Node 22.18 or later. Its
tests need no chain and no `npm install`:

```sh
npm test        # node --test names.test.mjs
```

Besides the baseline's columns each run reports, per page: the requests
before the content **by purpose** (the page's own files; supervisor and plugin
loading; queries; the preflights of each), how many waves held a query, every
query before the content with its start, duration and answer size, the
WebSockets opened before the content, and the state of the prepared-plugin
cache before and after each load.

### The old wallet (an app that has left the build)

The results of 2026-11-28 and 2026-11-29 in `results/` also hold the old
wallet: the Homepage app's `/tokens` page on the old `tokens` service (rows
`home`, `wallet`, `wallet-activity`, `tokens-root`, and the "old" half of
`wallet-activity`'s report), and the Homepage app's other pages (`contacts`,
`mail`, `name-market`, `swap`). Those apps have left the build and the scripts
no longer measure them; the figures stay as the record of what they were
compared with. In the results up to 2026-12-06 the sign-in page's destination,
the signed-out redirect and the `signup` and `login` flows were measured at the
Homepage app (the host named after the network); they are now measured at
`www` (the flows end when its status strip says the live view is connected)
and, for the redirect, at `tokens`, since `www` is public.

## Pages that paint a static shell first

A row of `PAGES` may carry `marks` (a name and a selector each) besides its
`marker`. For such a page the report has a further table: the first paint of
the shell (the document's first contentful paint), each mark (for the home
page `www`: `live`, the status strip saying the supervisor's socket is open),
the content marker, and the requests that had started before the first paint,
split into the page's own files and everything else (the supervisor's frame
and scripts, plugins, queries). `needs` lists other apps the account must have
entered on the device before the page can show its content (for `www`:
`tokens`, whose plugin draws the Tokens card).

```sh
node seed-wallet.mjs --target https://psibase.localhost:8573 --chain /tmp/tokens-chain-b --transfers 60
node page-load.mjs --target https://psibase.localhost:8573 --pages www --repeats 5 --delay 40 \
    --account <user> --key-file /tmp/page-load-seed-8573/<user>.pem --commit <commit> --tag www-d40
```
