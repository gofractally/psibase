# Page load: https://psibase.localhost:8563 (local node)

- node commit: `4dc3fc2f6`; script commit: `4dc3fc2f6`; date: 2026-11-29T17:36:20.769Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 94% before the run and 82% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 2.46 (a batch waits while it is 3 or more)
- account: `plumdsxy` (signed in by importing its key file); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home / dashboard | **4.06 (4.06–4.07)** | 3.77 (3.77–3.78) | 13.39 (13.25–13.56) | 181 / 5324 / 17 | **2.56 (2.36–2.68)** | 2.23 (2.03–2.35) | 8.29 (8.14–8.91) | 184 / 371 / 10 |
| Wallet (tokens) | **7.86 (7.83–8.02)** | 7.90 (7.85–8.04) | 8.88 (8.84–9.03) | 143 / 3367 / 34 | **4.86 (4.82–5.17)** | 5.05 (5.00–5.21) | 5.74 (5.68–6.05) | 145 / 80 / 22 |
| Wallet (tokens): activity of the selected token | **8.81 (8.68–8.99)** | 7.99 (7.86–8.13) | 8.96 (8.84–9.14) | 144 / 3367 / 37 | **5.70 (5.57–6.14)** | 5.04 (5.01–5.43) | 5.85 (5.73–6.33) | 146 / 80 / 24 |
| Tokens2 wallet | **4.97 (4.96–5.12)** | 5.00 (5.00–5.15) | 4.96 (4.95–5.10) | 96 / 2921 / 20 | **2.28 (2.28–2.29)** | 2.32 (2.31–2.32) | 2.27 (2.27–2.28) | 77 / 39 / 10 |
| Tokens2 history (first page of 25) | **5.31 (5.28–5.32)** | 5.31 (5.00–5.33) | 5.29 (5.27–5.30) | 98 / 2926 / 22 | **2.77 (2.76–2.87)** | 2.55 (2.44–2.79) | 2.76 (2.75–2.85) | 94 / 45 / 12 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home / dashboard | cold | 90 (90–91) | 7 (7–8) | 48 | 28 | 4 | 3 | 17 | 3 | 38 | 40 → 40 |
| Home / dashboard | warm | 147 (120–147) | 4 | 70 | 63 (36–65) | 5 | 5 (3–5) | 10 | 3 | 38 | 40 → 40 |
| Wallet (tokens) | cold | 132 (132–133) | 7 | 62 | 35 | 20 | 8 (8–9) | 34 | 18 | 30 | 40 → 40 |
| Wallet (tokens) | warm | 135 (135–137) | 4 | 55 | 51 | 19 | 6 (6–8) | 22 | 16 | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | cold | 138 (137–139) | 7 | 62 | 35 | 24 | 10 (9–11) | 37 | 21 | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | warm | 140 (139–140) | 4 | 55 | 51 | 22 | 8 (7–8) | 24 | 18 | 30 | 40 → 40 |
| Tokens2 wallet | cold | 96 (96–97) | 7 (7–8) | 51 | 29 | 5 | 4 | 20 | 4 | 24 | 40 → 40 |
| Tokens2 wallet | warm | 77 (77–85) | 4 | 43 | 24 (24–32) | 5 | 1 | 10 | 4 | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | cold | 98 | 7 | 51 | 29 | 7 | 4 | 22 | 6 | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | warm | 94 (93–94) | 4 | 43 | 37 (36–37) | 7 | 3 | 12 | 6 | 24 | 40 → 40 |

Rows on screen when the page had gone quiet: Wallet (tokens): activity of the selected token: 200; Tokens2 history (first page of 25): 28

### One "Load more" on the loaded page

| Page | rows before → after | time to the new rows, s | requests | the requests (cold load 1) |
|---|---|---|---|---|
| Tokens2 history (first page of 25) | 28 → 53 | 0.39 (0.38–0.41) | 2 | POST accounts/graphql (77 B answer); POST tokens2/graphql (4358 B answer) |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home / dashboard** (4 queries; sockets opened before content: none)

```
@  3262 ms   309 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  3575 ms   163 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3753 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3753 ms   305 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (20 queries; sockets opened before content: none)

```
@  3286 ms   310 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  3601 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3775 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3775 ms   309 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  4741 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  5062 ms   181 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  5249 ms   310 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  5559 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5872 ms   153 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  6029 ms   314 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  6346 ms   312 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6661 ms   176 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  6840 ms   170 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  7014 ms   162 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  7177 ms   161 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  7340 ms   174 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  7516 ms   160 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  7682 ms   151 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  7855 ms   332 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  7855 ms   332 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens): activity of the selected token** (24 queries; sockets opened before content: none)

```
@  3262 ms   307 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  3574 ms   163 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3745 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3745 ms   306 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  4708 ms   316 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  5027 ms   177 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  5210 ms   307 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  5517 ms   311 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5828 ms   305 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  6136 ms   314 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  6453 ms   310 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6766 ms   173 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  6943 ms   169 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  7115 ms   160 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  7277 ms   160 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  7439 ms   173 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  7614 ms   159 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  7777 ms   152 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  7950 ms   175 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  7950 ms   659 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  7963 ms   160 ms  answer      57 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plumdsxy") { settings { autoDebit } } }
@  8129 ms   326 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
@  8455 ms   153 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  8621 ms   169 ms  answer   21910 B  POST XHR   from supervisor tokens/graphql                               { balChanges(tokenId: 11, account: "plumdsxy") { nodes { tokenId account counterParty action amount memo } } }
```

**Tokens2 wallet** (5 queries; sockets opened before content: wss://x-events/subscribe at 3862 ms, 2 frames out / 1 in)

```
@  3217 ms   308 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  3530 ms   164 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3700 ms   151 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  3700 ms   306 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  4653 ms   307 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
```

**Tokens2 history (first page of 25)** (7 queries; sockets opened before content: wss://x-events/subscribe at 3863 ms, 2 frames out / 1 in)

```
@  3219 ms   309 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  3533 ms   163 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3703 ms   153 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  3703 ms   305 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  4654 ms   308 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
@  4976 ms   156 ms  answer    4413 B  POST XHR   from supervisor tokens2/graphql                              query { history(user: "plumdsxy", last: 25) { edges { cursor node { block { blockTime } tokenId kind a b amount memo sub } } pageI
@  5132 ms   158 ms  answer     741 B  POST XHR   from supervisor tokens2/graphql                              query { tokens(ids: [10,11,12,13,14]) { id precision flags nft issued burned maxIssued policy hooks iconHash } }
```


What "first chain content" is on each page:

- Home / dashboard (`network.psibase.localhost:8563/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.psibase.localhost:8563/tokens`): the account's balances (or their empty state)
- Wallet (tokens): activity of the selected token (`network.psibase.localhost:8563/tokens`): the selected token's activity table (all rows its query returns; there is no paging)
- Tokens2 wallet (`tokens2.psibase.localhost:8563/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.psibase.localhost:8563/history`): the first page of history rows (or the empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens): activity of the selected token** — 8.81 s, 139 requests in 37 waves before the content (30 .wasm files in the whole load)

```
@     1 ms    1  tokens@network
@   161 ms    3  index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   327 ms    1  common-lib.js@network
@   544 ms    2  supervisor@supervisor network_logo@branding
@   700 ms    7  main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.css@supervisor
@   854 ms    1  common-lib.js@supervisor
@  1011 ms    3  preflight:branding chainid@supervisor gql:branding
@  1316 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 preflight:accounts×2 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1654 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1976 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@  2288 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  2630 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2937 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  3262 ms    2  gql:accounts preflight:accounts
@  3574 ms    1  gql:branding
@  3745 ms    6  preflight:profiles chainid@network gql:profiles gql:dyn-ld wasm:network preflight:network
@  3898 ms    1  plumdsxy@profiles
@  4059 ms   15  gql:dyn-ld×5 wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:chainmail preflight:invite preflight:token-swap
@  4376 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4708 ms    2  gql:tokens preflight:tokens
@  5027 ms    1  gql:tokens
@  5210 ms    2  messages@chainmail preflight:chainmail
@  5517 ms    2  gql:chainmail preflight:chainmail
@  5828 ms    2  gql:accounts preflight:accounts
@  6136 ms    2  messages@chainmail preflight:chainmail
@  6453 ms    2  gql:branding preflight:branding
@  6766 ms    1  gql:tokens
@  6943 ms    1  gql:tokens
@  7115 ms    1  gql:tokens
@  7277 ms    1  gql:tokens
@  7439 ms    1  gql:tokens
@  7614 ms    1  gql:tokens
@  7777 ms    1  gql:tokens
@  7946 ms    4  preflight:profiles chainid@network gql:profiles gql:tokens
@  8129 ms    2  gql:token-swap preflight:token-swap
@  8455 ms    1  gql:accounts
@  8621 ms    1  gql:tokens
```

**Wallet (tokens)** — 7.86 s, 132 requests in 34 waves before the content (30 .wasm files in the whole load)

```
@     2 ms    1  tokens@network
@   160 ms    3  index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   331 ms    1  common-lib.js@network
@   558 ms    2  supervisor@supervisor network_logo@branding
@   715 ms    7  main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.css@supervisor
@   871 ms    1  common-lib.js@supervisor
@  1029 ms    3  preflight:branding chainid@supervisor gql:branding
@  1335 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:accounts×2 wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1672 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1997 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@  2307 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  2653 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2959 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  3286 ms    2  gql:accounts preflight:accounts
@  3601 ms    1  gql:branding
@  3774 ms    6  preflight:profiles chainid@network gql:profiles gql:dyn-ld wasm:network preflight:network
@  3928 ms    1  plumdsxy@profiles
@  4089 ms   15  gql:dyn-ld×5 wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:chainmail preflight:invite preflight:token-swap
@  4406 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4741 ms    2  gql:tokens preflight:tokens
@  5062 ms    1  gql:tokens
@  5249 ms    2  messages@chainmail preflight:chainmail
@  5559 ms    2  gql:chainmail preflight:chainmail
@  5872 ms    1  gql:accounts
@  6029 ms    2  messages@chainmail preflight:chainmail
@  6346 ms    2  preflight:branding gql:branding
@  6661 ms    1  gql:tokens
@  6840 ms    1  gql:tokens
@  7014 ms    1  gql:tokens
@  7177 ms    1  gql:tokens
@  7340 ms    1  gql:tokens
@  7516 ms    1  gql:tokens
@  7682 ms    1  gql:tokens
@  7855 ms    2  chainid@network gql:profiles
```

**Tokens2 history (first page of 25)** — 5.31 s, 98 requests in 22 waves before the content (24 .wasm files in the whole load)

```
@     1 ms    1  history@tokens2
@   159 ms    3  index-BfwarxCB.js@tokens2 vendor-BvZOS5gS.js@tokens2 style-tlT7Rk1r.css@tokens2
@   319 ms    1  common-lib.js@tokens2
@   498 ms    2  supervisor@supervisor network_logo@branding
@   653 ms    7  main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.css@supervisor
@   808 ms    1  common-lib.js@supervisor
@   966 ms    3  preflight:branding chainid@supervisor gql:branding
@  1272 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 preflight:accounts×2 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1606 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1928 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@  2240 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  2581 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2892 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  3219 ms    2  gql:accounts preflight:accounts
@  3533 ms    1  gql:branding
@  3702 ms    4  preflight:profiles chainid@tokens2 gql:profiles account-keys-NFICtHe-.js@supervisor
@  3856 ms    1  plumdsxy@profiles
@  4023 ms    3  gql:dyn-ld wasm:tokens2 preflight:tokens2
@  4332 ms    3  gql:dyn-ld wasm:nft preflight:nft
@  4654 ms    2  gql:tokens2 preflight:tokens2
@  4976 ms    1  gql:tokens2
@  5132 ms    1  gql:tokens2
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
