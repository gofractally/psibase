# Page load: https://psibase.localhost:8763 (local node)

- node commit: `head-legacy-page`; script commit: `unknown`; date: 2026-12-02T14:24:24.611Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 63% before the run and 63% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 14.11 (a batch waits while it is 3 or more)
- account: `plmx67vtb7` (signed up by this script: an empty account); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| ETH bridge | **3.75 (3.70–3.77)** | 0.33 (0.33–0.34) | 3.90 (3.86–3.93) | 89 / 3062 / 17 | **2.11 (2.10–2.13)** | 0.33 (0.32–0.34) | 2.26 (2.25–2.28) | 29 / 25 / 12 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| ETH bridge | cold | 89 (88–90) | 5 (5–6) | 50 | 28 | 4 (3–4) | 2 | 17 (16–17) | 4 (3–4) | 23 | 41 → 41 |
| ETH bridge | warm | 29 (28–29) | 5 | 19 | 0 | 4 (3–4) | 1 | 12 (11–12) | 4 (3–4) | 0 | 41 → 41 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**ETH bridge** (3 queries; sockets opened before content: none)

```
@  2788 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx67vtb7"]) { accountNum, authService } }
@  3437 ms   157 ms  answer      93 B  POST XHR   from supervisor accounts/graphql                             query { getAccount(accountName: "plmx67vtb7") { accountNum, authService, authSequence } }
@  3595 ms   153 ms  answer       ? B  GET  Fetch from ethbridge  ethbridge/snapshot                           
```


What "first chain content" is on each page:

- ETH bridge (`ethbridge.psibase.localhost:8763/`): the bridge's state (the Ethereum chain, the finalized slot)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**ETH bridge** — 3.75 s, 88 requests in 16 waves before the content (23 .wasm files in the whole load)

```
@     2 ms    1  ethbridge@ethbridge
@   163 ms    2  style.css@ethbridge app.js@ethbridge
@   325 ms    1  config.json@ethbridge
@   477 ms    1  common-lib.js@ethbridge
@   636 ms    1  supervisor@supervisor
@   794 ms    9  main-Bj_hjK5s.js@supervisor modulepreload-polyfill-B@supervisor preload-helper-CLcXU_4U.@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor guest-session-BDlNJ2LU.j@supervisor origin-CE3IzAve.js@supervisor supervisor-CydPoyKw.js@superv
@   956 ms    1  common-lib.js@supervisor
@  1118 ms    3  preflight:branding chainid@supervisor gql:branding
@  1425 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1770 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  2104 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2421 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2788 ms    2  gql:accounts preflight:accounts
@  3113 ms    3  gql:dyn-ld wasm:ethbridge preflight:ethbridge
@  3437 ms    1  gql:accounts
@  3595 ms    1  snapshot@ethbridge
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
