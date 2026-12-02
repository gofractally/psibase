# Page load: https://vaultpl.localhost:8626 (local node)

- node commit: `d6ea05987`; script commit: `da7179411`; date: 2026-12-02T02:23:45.198Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 84% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 11.26 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 150 s). At their starts it was: desktop 8.66–11.26, median 10.39; 0 of 8 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 45–80%, median 69% (each load has both figures in the JSON)
- account: `plmx5i51ly` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 8 cold and 8 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Wallet (tokens) | **5.73 (4.96–5.86)** | 5.76 (4.98–5.88) | 7.07 (7.01–7.31) | 130 / 3550 / 23 | **3.32 (2.39–3.50)** | 3.34 (2.41–3.54) | 4.63 (4.47–4.82) | 78 / 31 / 13 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Wallet (tokens) | cold | 121 (116–122) | 7 (7–8) | 64 | 35 | 10 (7–10) | 5 (3–6) | 23 (20–23) | 8 (5–8) | 31 | 39 → 39 |
| Wallet (tokens) | warm | 70 (64–71) | 4 | 28 | 23 | 9 (7–9) | 6 (2–7) | 13 (12–13) | 6 (4–6) | 1 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Wallet (tokens)** (10 queries; sockets opened before content: none)

```
@  2977 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5i51ly"]) { accountNum, authService } }
@  3290 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3464 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3464 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3464 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5i51ly\") {\n displayName\n account\n bio\n }\n }\n "}
@  4435 ms   318 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4757 ms   180 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5i51ly") { nodes { tokenId balance symbol precision account iconHash } } }
@  4950 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5i51ly   
@  5259 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5i51ly") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5572 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5i51ly"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Wallet (tokens) (`network.vaultpl.localhost:8626/tokens`): the account's balances (or their empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens)** — 5.73 s, 122 requests in 23 waves before the content (31 .wasm files in the whole load)

```
@     2 ms    1  tokens@network
@   164 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   334 ms    1  common-lib.js@network
@   554 ms    3  supervisor@supervisor network_logo@network favicon.ico@network
@   712 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   868 ms    1  common-lib.js@supervisor
@  1027 ms    3  preflight:branding chainid@supervisor gql:branding
@  1335 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1671 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1994 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2308 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2659 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2977 ms    2  gql:accounts preflight:accounts
@  3290 ms    1  gql:branding
@  3464 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3616 ms    1  plmx5i51ly@network
@  3776 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4100 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4435 ms    2  gql:tokens preflight:tokens
@  4757 ms    1  gql:tokens
@  4950 ms    2  messages@chainmail preflight:chainmail
@  5259 ms    2  gql:chainmail preflight:chainmail
@  5572 ms    1  gql:accounts
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
