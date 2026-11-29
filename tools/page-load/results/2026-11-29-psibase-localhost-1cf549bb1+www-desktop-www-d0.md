# Page load: https://psibase.localhost:8573 (local node)

- node commit: `1cf549bb1+www`; script commit: `1cf549bb1`; date: 2026-11-29T21:59:43.192Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 92% before the run and 86% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 2.86 (a batch waits while it is 3 or more)
- account: `plhqreft` (signed in by importing its key file); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, the line as it is (no delay added), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **0.24 (0.24–0.28)** | 0.19 (0.18–0.23) | 0.20 (0.20–0.24) | 84 / 2706 / 1 | **0.21 (0.20–0.23)** | 0.20 (0.19–0.20) | 0.17 (0.16–0.18) | 44 / 32 / 2 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.04 (0.03–0.04)** | 0.19 (0.19–0.22) | 0.24 (0.24–0.28) | 2 (2–2) / 10.2 / 1 (1–1) | 2 (2–2) | 0 (0–0) |
| Home page (www.<root>) | warm | **0.03 (0.03–0.04)** | 0.19 (0.17–0.20) | 0.21 (0.20–0.23) | 1 (1–1) / 0.5 / 1 (1–1) | 1 (1–1) | 0 (0–0) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 5193 B; index-BWDpLD13.js@www 5224 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 84 | 3 | 50 | 28 | 1 | 2 | 1 | 1 | 23 | 40 → 40 |
| Home page (www.<root>) | warm | 44 | 2 | 41 | 0 | 1 | 0 | 2 | 1 | 23 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (1 queries; sockets opened before content: wss://x-events/subscribe at 175 ms, 2 frames out / 3 in)

```
@   163 ms     4 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plhqreft"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.psibase.localhost:8573/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 0.24 s, 84 requests in 1 waves before the content (23 .wasm files in the whole load)

```
@     2 ms   84  www@www index-BWDpLD13.js@www common-lib.js@www supervisor@supervisor main-B5KJ1Kml.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
