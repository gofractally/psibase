# Page load: https://psibase.localhost:8753 (local node)

- node commit: `e7155193b`; script commit: `806d30335`; date: 2026-12-02T16:25:43.813Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 62% before the run and 68% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 19.06 (a batch waits while it is 3 or more)
- account: `plmx6c7u01` (signed up by this script: an empty account); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | **2.23 (2.23–2.23)** | 0.35 (0.35–0.36) | — | 25 / 543 / 6 | **1.91 (1.91–1.93)** | 0.35 (0.35–0.36) | — | 13 / 9 / 6 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | **0.35 (0.35–0.36)** | — | 2.23 (2.23–2.23) | 9 (9–9) / 272.2 / 3 (3–3) | 9 (9–9) | 0 (0–0) |
| Exchange (the open market) | warm | **0.35 (0.35–0.36)** | — | 1.91 (1.91–1.93) | 9 (9–9) / 6.9 / 3 (3–3) | 9 (9–9) | 0 (0–0) |

Exchange (the open market), a cold load's requests before the first paint: exchange@exchange 5174 B; style.css@exchange 9779 B; app.js@exchange 26461 B; common-lib.js@exchange 228663 B; amounts.js@exchange 1924 B; market-chart.js@exchange 1195 B; candle-history.js@exchange 1934 B; page-view.js@exchange 1416 B; wallet-link.js@exchange 2225 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | 25 | 9 | 16 | 0 | 0 | 0 | 6 | 0 | 0 | 40 → 40 |
| Exchange (the open market) | warm | 13 | 9 | 4 | 0 | 0 | 0 | 6 | 0 | 0 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Exchange (the open market)** (0 queries; sockets opened before content: none)

```
```


What "first chain content" is on each page:

- Exchange (the open market) (`exchange.psibase.localhost:8753/`): the open market's price

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Exchange (the open market)** — 2.23 s, 25 requests in 6 waves before the content (0 .wasm files in the whole load)

```
@     2 ms    1  exchange@exchange
@   163 ms    2  style.css@exchange app.js@exchange
@   338 ms    6  common-lib.js@exchange amounts.js@exchange market-chart.js@exchange candle-history.js@exchange page-view.js@exchange wallet-link.js@exchange
@   499 ms    1  host.html@supervisor
@   656 ms   14  chainid@supervisor common-lib.js@supervisor host-frame-DIc8KJr8.js@supervisor modulepreload-polyfill-B@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-BDlNJ2LU.j@supervisor account-keys-D5smEdUg.js@supervisor device-CXqBznJf.js@supervisor failure-
@  1124 ms    1  worker-Rc_CMaQ3.js@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
