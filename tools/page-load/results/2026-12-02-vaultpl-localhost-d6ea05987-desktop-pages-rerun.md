# Page load: https://vaultpl.localhost:8626 (local node)

- node commit: `d6ea05987`; script commit: `da7179411`; date: 2026-12-02T02:19:47.694Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 85% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 7.14 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 150 s). At their starts it was: desktop 7.14–11.7, median 8.93; 0 of 9 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 66–81%, median 75% (each load has both figures in the JSON)
- account: `plmx5hzydr` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **3.41 (3.39–3.42)** | 3.25 (3.25–3.26) | 3.23 (3.21–3.23) | 80 / 2566 / 14 | **1.72 (1.71–1.72)** | 1.55 (1.55–1.55) | 1.53 (1.53–1.53) | 23 / 16 / 8 |
| Contacts / profile | **6.58 (6.55–6.75)** | 6.91 (6.88–7.10) | 6.90 (6.88–7.07) | 131 / 3550 / 26 | **3.69 (3.53–3.84)** | 3.87 (3.73–4.04) | 3.83 (3.68–3.99) | 75 / 30 / 15 |
| Mail | **6.36 (6.21–6.54)** | 3.50 (3.49–3.50) | 6.52 (6.37–6.70) | 126 / 3549 / 25 | **3.19 (3.05–3.34)** | 2.01 (1.86–2.15) | 3.19 (3.05–3.34) | 68 / 29 / 15 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.35 (0.34–0.35)** | 3.40 (3.38–3.40) | 3.41 (3.39–3.42) | 5 (5–5) / 23.8 / 3 (3–3) | 4 (4–4) | 1 (1–1) |
| Home page (www.<root>) | warm | **0.34 (0.33–0.34)** | 1.70 (1.70–1.71) | 1.72 (1.71–1.72) | 3 (3–3) / 1.5 / 3 (3–3) | 2 (2–2) | 1 (1–1) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 14101 B; boot.js@www 1195 B; index-CoSyHaFX.js@www 2235 B; whoami@www 363 B; home-CQhQOcGA.js@www 6509 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 80 | 5 | 46 | 25 | 2 | 2 | 14 | 2 | 21 | 39 → 39 |
| Home page (www.<root>) | warm | 23 | 3 | 17 | 0 | 2 | 1 | 8 | 2 | 0 | 39 → 39 |
| Contacts / profile | cold | 127 (126–127) | 7 (7–8) | 64 | 35 | 13 | 7 (7–8) | 26 | 11 | 31 | 39 → 39 |
| Contacts / profile | warm | 73 (71–75) | 4 (4–5) | 28 | 23 | 11 (11–13) | 6 (5–7) | 15 (15–16) | 8 (8–9) | 1 | 39 → 39 |
| Mail | cold | 125 (124–126) | 7 | 64 | 35 | 12 | 7 (6–8) | 25 | 10 | 31 | 39 → 39 |
| Mail | warm | 68 (68–70) | 4 | 28 | 23 (22–23) | 11 | 3 (2–4) | 15 | 8 | 1 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 3230 ms, 2 frames out / 3 in)

```
@   326 ms   153 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2758 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5hzydr"]) { accountNum, authService } }
```

**Contacts / profile** (13 queries; sockets opened before content: none)

```
@  2996 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5hzydr"]) { accountNum, authService } }
@  3311 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3485 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3485 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3485 ms   153 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5hzydr\") {\n displayName\n account\n bio\n }\n }\n "}
@  4464 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4787 ms   181 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5hzydr") { nodes { tokenId balance symbol precision account iconHash } } }
@  4975 ms   307 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5hzydr   
@  5282 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5hzydr") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5595 ms   153 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5hzydr"]) { accountNum, authService } }
@  5752 ms   315 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5hzydr     
@  6070 ms   159 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6232 ms   329 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5hzydr") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
```

**Mail** (12 queries; sockets opened before content: none)

```
@  2981 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5hzydr"]) { accountNum, authService } }
@  3293 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3470 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3470 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3470 ms   151 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5hzydr\") {\n displayName\n account\n bio\n }\n }\n "}
@  4443 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4764 ms   180 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5hzydr") { nodes { tokenId balance symbol precision account iconHash } } }
@  4950 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5hzydr   
@  5259 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5hzydr") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5572 ms   152 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5hzydr"]) { accountNum, authService } }
@  5729 ms   315 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5hzydr     
@  6046 ms   313 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
```


What "first chain content" is on each page:

- Home page (www.<root>) (`www.vaultpl.localhost:8626/`): the Tokens card filled in by the tokens2 plugin (the account's balances)
- Contacts / profile (`network.vaultpl.localhost:8626/contacts`): contact list (device data read through the supervisor; not chain data)
- Mail (`network.vaultpl.localhost:8626/chainmail`): conversation list (or its empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Contacts / profile** — 6.58 s, 126 requests in 26 waves before the content (31 .wasm files in the whole load)

```
@     2 ms    1  contacts@network
@   158 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   329 ms    1  common-lib.js@network
@   550 ms    2  supervisor@supervisor network_logo@network
@   708 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   863 ms    1  common-lib.js@supervisor
@  1022 ms    3  preflight:branding chainid@supervisor gql:branding
@  1329 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1668 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1996 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2313 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2678 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2996 ms    2  gql:accounts preflight:accounts
@  3311 ms    1  gql:branding
@  3485 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3638 ms    1  plmx5hzydr@network
@  3799 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4129 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4464 ms    2  gql:tokens preflight:tokens
@  4787 ms    1  gql:tokens
@  4975 ms    2  messages@chainmail preflight:chainmail
@  5282 ms    2  gql:chainmail preflight:chainmail
@  5595 ms    1  gql:accounts
@  5752 ms    2  messages@chainmail preflight:chainmail
@  6070 ms    1  gql:branding
@  6232 ms    2  gql:tokens preflight:tokens
```

**Mail** — 6.36 s, 125 requests in 25 waves before the content (31 .wasm files in the whole load)

```
@     2 ms    1  chainmail@network
@   159 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   327 ms    1  common-lib.js@network
@   548 ms    2  supervisor@supervisor network_logo@network
@   705 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   861 ms    1  common-lib.js@supervisor
@  1020 ms    3  preflight:branding chainid@supervisor gql:branding
@  1329 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1668 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1992 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2306 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2662 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2981 ms    2  gql:accounts preflight:accounts
@  3293 ms    1  gql:branding
@  3470 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3623 ms    1  plmx5hzydr@network
@  3784 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4109 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4443 ms    2  gql:tokens preflight:tokens
@  4764 ms    1  gql:tokens
@  4950 ms    2  messages@chainmail preflight:chainmail
@  5259 ms    2  gql:chainmail preflight:chainmail
@  5572 ms    1  gql:accounts
@  5729 ms    2  messages@chainmail preflight:chainmail
@  6046 ms    2  gql:branding preflight:branding
```

**Home page (www.<root>)** — 3.41 s, 80 requests in 14 waves before the content (21 .wasm files in the whole load)

```
@     1 ms    1  www@www
@   163 ms    2  boot.js@www index-CoSyHaFX.js@www
@   326 ms    2  whoami@www home-CQhQOcGA.js@www
@   480 ms    1  common-lib.js@www
@   637 ms    1  supervisor@supervisor
@   795 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   952 ms    1  common-lib.js@supervisor
@  1111 ms    3  preflight:branding chainid@supervisor gql:branding
@  1420 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1756 ms   19  gql:dyn-ld×3 preflight:host×5 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:perms preflight:auth-sig preflight:vserver
@  2084 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2398 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2758 ms    2  gql:accounts preflight:accounts
@  3074 ms    2  index-CrePn-hH.js@supervisor account-number-3yxeT-Qy.@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
