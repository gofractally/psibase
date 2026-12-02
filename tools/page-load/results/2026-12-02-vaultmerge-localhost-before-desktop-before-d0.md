# Page load: https://vaultmerge.localhost:8622 (local node)

- node commit: `before`; script commit: `2a0050995`; date: 2026-12-02T03:40:12.260Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 77% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 11.1 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 30 s). At their starts it was: desktop 9.7–10.65, median 10.08; 3 of 3 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 61–69%, median 63% (each load has both figures in the JSON)
- account: `plmx5kvd2p` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, the line as it is (no delay added), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **0.27 (0.27–0.28)** | 0.26 (0.26–0.26) | 0.23 (0.23–0.23) | 80 / 2564 / 1 | **0.23 (0.21–0.24)** | 0.21 (0.19–0.23) | 0.17 (0.17–0.19) | 23 / 15 / 2 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.04 (0.04–0.05)** | 0.26 (0.26–0.26) | 0.27 (0.27–0.28) | 5 (5–5) / 23.5 / 1 (1–1) | 4 (4–4) | 1 (1–1) |
| Home page (www.<root>) | warm | **0.03 (0.03–0.04)** | 0.19 (0.19–0.21) | 0.23 (0.21–0.24) | 3 (3–3) / 1.4 / 1 (1–1) | 2 (2–2) | 1 (1–1) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 14043 B; boot.js@www 1137 B; index-CoSyHaFX.js@www 2177 B; whoami@www 302 B; home-CQhQOcGA.js@www 6451 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 80 | 5 | 46 | 25 | 2 | 2 | 1 | 1 | 21 | 39 → 39 |
| Home page (www.<root>) | warm | 23 | 3 | 17 | 0 | 2 | 1 | 2 | 2 | 0 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 231 ms, 2 frames out / 3 in)

```
@    22 ms     1 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@   217 ms     4 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5kvd2p"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.vaultmerge.localhost:8622/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 0.27 s, 80 requests in 1 waves before the content (21 .wasm files in the whole load)

```
@     3 ms   80  www@www boot.js@www index-CoSyHaFX.js@www whoami@www home-CQhQOcGA.js@www common-lib.js@www supervisor@supervisor main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgz
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
