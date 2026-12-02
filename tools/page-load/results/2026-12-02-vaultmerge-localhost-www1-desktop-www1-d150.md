# Page load: https://vaultmerge.localhost:8622 (local node)

- node commit: `www1`; script commit: `2a0050995`; date: 2026-12-02T03:42:55.071Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 81% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 9.11 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 10 s). At their starts it was: desktop 9.08–9.77, median 9.43; 2 of 2 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 73–73%, median 73% (each load has both figures in the JSON)
- account: `plmx5kyup1` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 2 cold and 2 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **3.11 (3.10–3.12)** | 2.95 (2.95–2.95) | 2.92 (2.91–2.93) | 80 / 2567 / 12 | **1.54 (1.53–1.54)** | 1.37 (1.37–1.37) | 1.34 (1.34–1.34) | 23 / 15 / 7 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.19 (0.18–0.20)** | 3.09 (3.08–3.10) | 3.11 (3.10–3.12) | 6 (6–6) / 85.0 / 2 (2–2) | 4 (4–4) | 2 (2–2) |
| Home page (www.<root>) | warm | **0.19 (0.19–0.19)** | 1.51 (1.51–1.52) | 1.54 (1.53–1.54) | 4 (4–4) / 1.8 / 2 (2–2) | 2 (2–2) | 2 (2–2) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 15129 B; index-rbf7jeWl.js@www 2324 B; home-C-u4iYSw.js@www 6476 B; common-lib.js@www 62700 B; whoami@www 363 B; supervisor@supervisor 0 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 80 | 4 | 47 | 25 | 2 | 2 | 12 | 2 | 21 | 39 → 39 |
| Home page (www.<root>) | warm | 23 | 2 | 18 | 0 | 2 | 1 | 7 | 2 | 0 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 2929 ms, 2 frames out / 3 in)

```
@   170 ms   154 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2458 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5kyup1"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.vaultmerge.localhost:8622/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 3.12 s, 80 requests in 12 waves before the content (21 .wasm files in the whole load)

```
@     3 ms    1  www@www
@   165 ms    5  index-rbf7jeWl.js@www home-C-u4iYSw.js@www common-lib.js@www whoami@www supervisor@supervisor
@   328 ms    1  supervisor@supervisor
@   485 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   640 ms    1  common-lib.js@supervisor
@   799 ms    3  preflight:branding chainid@supervisor gql:branding
@  1107 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1450 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1780 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2096 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2458 ms    2  gql:accounts preflight:accounts
@  2772 ms    2  index-CrePn-hH.js@supervisor account-number-3yxeT-Qy.@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
