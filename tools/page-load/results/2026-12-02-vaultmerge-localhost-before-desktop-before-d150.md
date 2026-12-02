# Page load: https://vaultmerge.localhost:8622 (local node)

- node commit: `before`; script commit: `2a0050995`; date: 2026-12-02T03:35:13.119Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 59% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 11.89 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 30 s). At their starts it was: desktop 10.13–12.17, median 11.41; 3 of 3 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 58–67%, median 59% (each load has both figures in the JSON)
- account: `plmx5koyc6` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **3.43 (3.43–3.44)** | 3.28 (3.28–3.29) | 3.25 (3.25–3.25) | 80 / 2567 / 14 | **1.74 (1.74–1.74)** | 1.58 (1.56–1.58) | 1.55 (1.54–1.55) | 23 / 16 / 8 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.35 (0.34–0.36)** | 3.41 (3.41–3.42) | 3.43 (3.43–3.44) | 5 (5–5) / 23.8 / 3 (3–3) | 4 (4–4) | 1 (1–1) |
| Home page (www.<root>) | warm | **0.35 (0.34–0.35)** | 1.72 (1.71–1.72) | 1.74 (1.74–1.74) | 3 (3–3) / 1.6 / 3 (3–3) | 2 (2–2) | 1 (1–1) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 14104 B; boot.js@www 1198 B; index-CoSyHaFX.js@www 2238 B; whoami@www 363 B; home-CQhQOcGA.js@www 6512 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 80 | 5 | 46 | 25 | 2 | 2 | 14 | 2 | 21 | 39 → 39 |
| Home page (www.<root>) | warm | 23 | 3 | 17 | 0 | 2 | 1 | 8 | 2 | 0 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 3248 ms, 2 frames out / 3 in)

```
@   326 ms   152 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2779 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5koyc6"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.vaultmerge.localhost:8622/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 3.43 s, 80 requests in 14 waves before the content (21 .wasm files in the whole load)

```
@     2 ms    1  www@www
@   160 ms    2  boot.js@www index-CoSyHaFX.js@www
@   326 ms    2  whoami@www home-CQhQOcGA.js@www
@   479 ms    1  common-lib.js@www
@   638 ms    1  supervisor@supervisor
@   794 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   951 ms    1  common-lib.js@supervisor
@  1110 ms    3  preflight:branding chainid@supervisor gql:branding
@  1418 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1765 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  2098 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2413 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2779 ms    2  gql:accounts preflight:accounts
@  3092 ms    2  index-CrePn-hH.js@supervisor account-number-3yxeT-Qy.@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
