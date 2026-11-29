# Page load: https://psibase.localhost:8573 (local node)

- node commit: `1cf549bb1+www`; script commit: `1cf549bb1`; date: 2026-11-29T21:54:10.229Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 90% before the run and 86% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 4.1 (a batch waits while it is 3 or more)
- account: `plhqreft` (signed in by importing its key file); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +40 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **1.20 (1.18–1.21)** | 0.95 (0.94–0.96) | 1.16 (1.15–1.18) | 84 / 2710 / 9 | **0.55 (0.55–0.56)** | 0.49 (0.48–0.49) | 0.46 (0.46–0.47) | 44 / 34 / 3 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.07 (0.07–0.09)** | 0.98 (0.97–1.00) | 1.20 (1.18–1.21) | 2 (2–2) / 10.3 / 1 (1–1) | 2 (2–2) | 0 (0–0) |
| Home page (www.<root>) | warm | **0.07 (0.07–0.08)** | 0.52 (0.52–0.53) | 0.55 (0.55–0.56) | 1 (1–1) / 0.6 / 1 (1–1) | 1 (1–1) | 0 (0–0) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 5254 B; index-BWDpLD13.js@www 5285 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 84 | 3 | 50 | 28 | 1 | 2 | 9 | 1 | 23 | 40 → 40 |
| Home page (www.<root>) | warm | 44 | 2 | 41 | 0 | 1 | 0 | 3 | 1 | 23 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (1 queries; sockets opened before content: wss://x-events/subscribe at 927 ms, 2 frames out / 4 in)

```
@   790 ms    87 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plhqreft"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.psibase.localhost:8573/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 1.20 s, 84 requests in 9 waves before the content (23 .wasm files in the whole load)

```
@     1 ms   15  www@www index-BWDpLD13.js@www common-lib.js@www supervisor@supervisor main-B5KJ1Kml.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@
@   364 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   475 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   575 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@   664 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@   790 ms    2  gql:accounts preflight:accounts
@   881 ms    2  index-CrePn-hH.js@supervisor account-keys-NFICtHe-.js@supervisor
@   979 ms    3  gql:dyn-ld wasm:tokens2 preflight:tokens2
@  1067 ms    6  gql:dyn-ld×2 wasm:sites wasm:nft preflight:sites preflight:nft
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
