# Page load: https://headbase.localhost:8624 (local node)

- node commit: `6a0c5176d`; script commit: `da7179411`; date: 2026-12-02T02:21:42.316Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 80% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 10.08 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 150 s). At their starts it was: desktop 7.95–10.81, median 8.74; 0 of 8 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 50–79%, median 77.5% (each load has both figures in the JSON)
- account: `plmx5i2er3` (signed up by this script: a new account); sign-in order of this target: name-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 8 cold and 8 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Wallet (tokens) | **4.99 (4.95–5.73)** | 5.02 (4.97–5.76) | 7.19 (7.04–7.25) | 135 / 3608 / 20 | **3.20 (2.58–3.35)** | 3.22 (2.59–3.37) | 4.55 (4.38–4.68) | 79 / 32 / 13 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Wallet (tokens) | cold | 122 (120–127) | 7 (7–8) | 66 | 38 (37–39) | 7 (7–10) | 3 (3–5) | 20 (20–23) | 5 (5–8) | 32 | 40 → 40 |
| Wallet (tokens) | warm | 70 (48–72) | 4 | 29 | 24 (1–24) | 9 (7–9) | 5 (3–6) | 13 (12–13) | 6 (4–6) | 1 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Wallet (tokens)** (7 queries; sockets opened before content: none)

```
@  3001 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5i2er3"]) { accountNum, authService } }
@  3315 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3491 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3491 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3491 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5i2er3\") {\n displayName\n account\n bio\n }\n }\n "}
@  4472 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4793 ms   180 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5i2er3") { nodes { tokenId balance symbol precision account iconHash } } }
```


What "first chain content" is on each page:

- Wallet (tokens) (`network.headbase.localhost:8624/tokens`): the account's balances (or their empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens)** — 4.98 s, 121 requests in 20 waves before the content (32 .wasm files in the whole load)

```
@     3 ms    1  tokens@network
@   165 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   337 ms    1  common-lib.js@network
@   559 ms    3  supervisor@supervisor network_logo@network favicon.ico@network
@   717 ms    7  main-MehJUsU7.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   873 ms    1  common-lib.js@supervisor
@  1031 ms    3  preflight:branding chainid@supervisor gql:branding
@  1339 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 wasm:accounts×2 preflight:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1684 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig preflight:host×5 wasm:vserver preflight:perms preflight:auth-sig preflight:vserver
@  2012 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2326 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2682 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  3001 ms    2  gql:accounts preflight:accounts
@  3315 ms    1  gql:branding
@  3491 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3645 ms    1  plmx5i2er3@network
@  3807 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4139 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4472 ms    2  gql:tokens preflight:tokens
@  4793 ms    1  gql:tokens
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
