# Page load: https://psibase.localhost:8754 (local node)

- node commit: `806d30335`; script commit: `806d30335`; date: 2026-12-02T16:19:42.891Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 12% before the run and 63% during it; Chromium 159.0.8154.6, headless
- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**
- 1-minute load average at the start of each profile: desktop 9.72 (a batch waits while it is 3 or more)
- account: `plmx6c03ko` (signed up by this script: an empty account); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | **0.96 (0.96–0.97)** | 0.98 (0.97–0.99) | 4.54 (4.53–4.57) | 109 / 3216 / 5 | **0.96 (0.95–0.96)** | 0.97 (0.97–0.98) | 2.61 (2.30–2.62) | 58 / 37 / 5 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | **0.36 (0.35–0.36)** | — | 0.96 (0.96–0.97) | 14 (14–14) / 287.6 / 3 (3–3) | 14 (14–14) | 0 (0–0) |
| Exchange (the open market) | warm | **0.35 (0.35–0.37)** | — | 0.96 (0.95–0.96) | 14 (14–14) / 10.7 / 3 (3–3) | 14 (14–14) | 0 (0–0) |

Exchange (the open market), a cold load's requests before the first paint: exchange@exchange 5091 B; style.css@exchange 9778 B; app.js@exchange 30798 B; amounts.js@exchange 2259 B; market-policy.js@exchange 1482 B; order-book.js@exchange 2076 B; market-chart.js@exchange 1724 B; candle-history.js@exchange 2276 B; common-lib.js@exchange 228662 B; native-wallet.js@exchange 2578 B; token-history.js@exchange 1684 B; portfolio.js@exchange 2066 B; page-view.js@exchange 1983 B; stop-orders.js@exchange 2074 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Exchange (the open market) | cold | 19 (18–19) | 14 (14–15) | 0 (0–1) | 0 | 4 | 0 | 5 (5–6) | 2 | 24 | 41 → 41 |
| Exchange (the open market) | warm | 18 (18–19) | 14 | 0 (0–1) | 0 | 4 | 0 | 5 (5–6) | 2 | 0 | 41 → 41 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Exchange (the open market)** (4 queries; sockets opened before content: none)

```
@   648 ms   152 ms  answer       ? B  GET  Fetch from exchange   exchange/markets?limit=100                   
@   801 ms   154 ms  answer       ? B  GET  Fetch from exchange   exchange/market?market=1                     
@   801 ms   154 ms  answer       ? B  GET  Fetch from exchange   exchange/book?market=1&bid=true&limit=200    
@   801 ms   154 ms  answer       ? B  GET  Fetch from exchange   exchange/book?market=1&bid=false&limit=200   
```


What "first chain content" is on each page:

- Exchange (the open market) (`exchange.psibase.localhost:8754/`): the open market's price

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Exchange (the open market)** — 0.96 s, 18 requests in 5 waves before the content (24 .wasm files in the whole load)

```
@     2 ms    1  exchange@exchange
@   161 ms    2  style.css@exchange app.js@exchange
@   338 ms   11  amounts.js@exchange market-policy.js@exchange order-book.js@exchange market-chart.js@exchange candle-history.js@exchange common-lib.js@exchange native-wallet.js@exchange token-history.js@exchange portfolio.js@exchange page-view.js@exchange stop-orders.js@excha
@   648 ms    1  markets@exchange
@   801 ms    3  market@exchange book@exchange×2
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
