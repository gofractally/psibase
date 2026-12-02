# Page load: https://psibase.localhost:8753 (local node)

- node commit: `16947f3e3`; script commit: `16947f3e3`; date: 2026-12-02T20:08:57.899Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 56% before the run and 50% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 20.73 (a batch waits while it is 100 or more)
- account: `plmx6k6x05` (signed up by this script: an empty account); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | **1.77 (1.76–1.78)** | 0.36 (0.36–0.36) | — | 23 / 225 / 5 | **1.46 (1.46–1.46)** | 0.36 (0.36–0.36) | — | 11 / 8 / 5 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | **0.36 (0.36–0.36)** | — | 1.77 (1.76–1.78) | 8 (8–8) / 113.4 / 3 (3–3) | 7 (7–7) | 1 (1–1) |
| Exchange (the open market) | warm | **0.36 (0.36–0.36)** | — | 1.46 (1.46–1.46) | 8 (8–8) / 6.2 / 3 (3–3) | 7 (7–7) | 1 (1–1) |

Exchange (the open market), a cold load's requests before the first paint: exchange@exchange 5504 B; style.css@exchange 9803 B; common-lib.js@exchange 65790 B; app.js@exchange 26621 B; amounts.js@exchange 1948 B; charts.js@exchange 2153 B; links.js@exchange 2807 B; host.html@supervisor 1448 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | 23 | 7 | 16 | 0 | 0 | 0 | 5 | 0 | 0 | 40 → 40 |
| Exchange (the open market) | warm | 11 | 7 | 4 | 0 | 0 | 0 | 5 | 0 | 0 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Exchange (the open market)** (0 queries; sockets opened before content: none)

```
```


What "first chain content" is on each page:

- Exchange (the open market) (`exchange.psibase.localhost:8753/`): the open market's price

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Exchange (the open market)** — 1.77 s, 23 requests in 5 waves before the content (0 .wasm files in the whole load)

```
@     2 ms    1  exchange@exchange
@   164 ms    6  style.css@exchange common-lib.js@exchange app.js@exchange amounts.js@exchange charts.js@exchange links.js@exchange
@   343 ms    1  host.html@supervisor
@   500 ms   14  chainid@supervisor common-lib.js@supervisor host-frame-CdDqaNi_.js@supervisor modulepreload-polyfill-B@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-BDlNJ2LU.j@supervisor account-keys-D5smEdUg.js@supervisor device-CXqBznJf.js@supervisor failure-
@   968 ms    1  worker-1naO54Ww.js@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
