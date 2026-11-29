# Page load: https://psibase.localhost:8563 (local node)

- node commit: `4dc3fc2f6`; script commit: `b4cc9a0ff`; date: 2026-11-29T17:43:11.769Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 88% before the run and 82% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 2.89 (a batch waits while it is 3 or more)
- account: `plumdsxy` (signed in by importing its key file); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +40 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home / dashboard | **1.33 (1.31–1.33)** | 1.25 (1.23–1.27) | 4.18 (4.11–4.21) | 164 / 5276 / 11 | **0.82 (0.79–0.89)** | 0.75 (0.67–0.78) | 2.81 (2.71–2.86) | 126 / 324 / 7 |
| Wallet (tokens) | **2.40 (2.35–2.42)** | 2.47 (2.42–2.49) | 2.72 (2.67–2.74) | 139 / 3365 / 22 | **1.39 (1.35–1.53)** | 1.46 (1.40–1.57) | 1.68 (1.64–1.81) | 114 / 79 / 11 |
| Wallet (tokens): activity of the selected token | **2.66 (2.66–2.70)** | 2.45 (2.40–2.50) | 2.70 (2.70–2.75) | 139 / 3365 / 24 | **1.63 (1.62–1.66)** | 1.47 (1.39–1.49) | 1.68 (1.67–1.71) | 95 / 79 / 15 |
| Tokens2 wallet | **1.55 (1.54–1.55)** | 1.57 (1.56–1.59) | 1.53 (1.53–1.54) | 96 / 2921 / 12 | **0.67 (0.66–0.67)** | 0.69 (0.68–0.71) | 0.65 (0.65–0.66) | 52 / 39 / 4 |
| Tokens2 history (first page of 25) | **1.65 (1.64–1.65)** | 1.66 (1.57–1.67) | 1.64 (1.63–1.65) | 98 / 2926 / 13 | **0.77 (0.76–0.78)** | 0.77 (0.68–0.78) | 0.76 (0.75–0.77) | 54 / 45 / 4 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home / dashboard | cold | 93 (90–93) | 7 (7–8) | 50 (48–50) | 29 (28–29) | 4 | 3 | 11 (10–11) | 3 (2–3) | 38 | 40 → 40 |
| Home / dashboard | warm | 101 (97–129) | 4 | 70 | 20 (16–47) | 5 | 3 (2–4) | 7 (6–8) | 2 (2–3) | 38 | 40 → 40 |
| Wallet (tokens) | cold | 129 (129–130) | 7 | 62 | 35 | 18 | 7 (7–8) | 22 (22–23) | 13 (12–13) | 30 | 40 → 40 |
| Wallet (tokens) | warm | 103 (84–107) | 4 | 55 | 28 (7–28) | 18 (16–18) | 0 (0–4) | 11 (10–13) | 8 (7–10) | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | cold | 139 (139–140) | 12 | 62 | 35 | 22 | 8 (8–9) | 24 | 15 | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | warm | 95 (93–109) | 9 (4–9) | 55 | 8 (6–27) | 22 | 1 (1–2) | 15 (13–15) | 12 (10–12) | 30 | 40 → 40 |
| Tokens2 wallet | cold | 96 (96–97) | 7 (7–8) | 51 | 29 | 5 | 4 | 12 | 3 | 24 | 40 → 40 |
| Tokens2 wallet | warm | 52 | 4 | 43 | 0 | 5 | 0 | 4 (3–4) | 2 (1–2) | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | cold | 98 | 7 | 51 | 29 | 7 | 4 | 13 (13–14) | 4 (4–5) | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | warm | 54 | 4 | 43 | 0 | 7 | 0 | 4 (3–5) | 2 (1–3) | 24 | 40 → 40 |

Rows on screen when the page had gone quiet: Wallet (tokens): activity of the selected token: 200; Tokens2 history (first page of 25): 28

### One "Load more" on the loaded page

| Page | rows before → after | time to the new rows, s | requests | the requests (cold load 1) |
|---|---|---|---|---|
| Tokens2 history (first page of 25) | 28 → 53 | 0.14 (0.12–0.14) | 1 | POST tokens2/graphql (4358 B answer) |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home / dashboard** (4 queries; sockets opened before content: none)

```
@  1064 ms    88 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1156 ms    54 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1224 ms    40 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1224 ms    86 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (18 queries; sockets opened before content: none)

```
@  1061 ms    89 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1155 ms    52 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1216 ms    41 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1216 ms    84 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1528 ms    98 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  1630 ms    64 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  1700 ms    87 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  1787 ms    92 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  1883 ms    92 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  1986 ms    65 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  2054 ms    58 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  2116 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  2167 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  2218 ms    64 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  2284 ms    50 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  2335 ms    44 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  2399 ms    65 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  2399 ms    66 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens): activity of the selected token** (22 queries; sockets opened before content: none)

```
@  1051 ms    89 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1145 ms    55 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1208 ms    41 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1208 ms    85 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1508 ms    98 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  1609 ms    67 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  1682 ms    86 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  1769 ms    91 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  1864 ms    92 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  1967 ms    65 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  2035 ms    58 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  2097 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  2148 ms    50 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  2199 ms    64 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  2265 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  2316 ms    42 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  2380 ms    65 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  2380 ms    65 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  2395 ms    49 ms  answer      57 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plumdsxy") { settings { autoDebit } } }
@  2449 ms   106 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
@  2569 ms    57 ms  answer   21910 B  POST XHR   from supervisor tokens/graphql                               { balChanges(tokenId: 11, account: "plumdsxy") { nodes { tokenId account counterParty action amount memo } } }
@  2649 ms    51 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
```

**Tokens2 wallet** (5 queries; sockets opened before content: wss://x-events/subscribe at 1215 ms, 2 frames out / 1 in)

```
@  1011 ms    86 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1103 ms    54 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1164 ms    42 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  1164 ms    85 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1456 ms    89 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
```

**Tokens2 history (first page of 25)** (7 queries; sockets opened before content: wss://x-events/subscribe at 1205 ms, 2 frames out / 1 in)

```
@   999 ms    88 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1093 ms    53 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1154 ms    41 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  1154 ms    84 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1445 ms    87 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
@  1546 ms    48 ms  answer    4413 B  POST XHR   from supervisor tokens2/graphql                              query { history(user: "plumdsxy", last: 25) { edges { cursor node { block { blockTime } tokenId kind a b amount memo sub } } pageI
@  1594 ms    44 ms  answer     741 B  POST XHR   from supervisor tokens2/graphql                              query { tokens(ids: [10,11,12,13,14]) { id precision flags nft issued burned maxIssued policy hooks iconHash } }
```


What "first chain content" is on each page:

- Home / dashboard (`network.psibase.localhost:8563/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.psibase.localhost:8563/tokens`): the account's balances (or their empty state)
- Wallet (tokens): activity of the selected token (`network.psibase.localhost:8563/tokens`): the selected token's activity table (all rows its query returns; there is no paging)
- Tokens2 wallet (`tokens2.psibase.localhost:8563/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.psibase.localhost:8563/history`): the first page of history rows (or the empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens): activity of the selected token** — 2.66 s, 139 requests in 24 waves before the content (30 .wasm files in the whole load)

```
@     2 ms    5  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network common-lib.js@network
@   216 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   441 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   550 ms   19  preflight:host×5 gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:perms preflight:auth-sig preflight:vserver
@   651 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@   741 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@   862 ms    3  gql:dyn-ld wasm:branding preflight:branding
@   948 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  1051 ms    2  gql:accounts preflight:accounts
@  1145 ms    1  gql:branding
@  1207 ms   22  preflight:profiles×2 chainid@network gql:profiles gql:dyn-ld×6 wasm:network preflight:network plumdsxy@profiles wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:namemarket preflight:chainmail preflight:invite preflight:token-s
@  1400 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  1508 ms    2  gql:tokens preflight:tokens
@  1609 ms    1  gql:tokens
@  1682 ms    2  messages@chainmail preflight:chainmail
@  1769 ms    2  gql:chainmail preflight:chainmail
@  1864 ms    2  messages@chainmail preflight:chainmail
@  1967 ms    1  gql:tokens
@  2035 ms    1  gql:tokens
@  2097 ms    3  gql:tokens×3
@  2265 ms    2  gql:tokens×2
@  2380 ms    5  chainid@network gql:profiles gql:tokens gql:token-swap preflight:token-swap
@  2569 ms    1  gql:tokens
@  2649 ms    6  chainid@network plumdsxyc2@profiles plumdsxyc1@profiles plumdsxyc4@profiles plumdsxyc3@profiles plumdsxyc5@profiles
```

**Wallet (tokens)** — 2.40 s, 129 requests in 23 waves before the content (30 .wasm files in the whole load)

```
@     2 ms    4  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   111 ms    1  common-lib.js@network
@   217 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   439 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:accounts×2 preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   547 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   645 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@   736 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@   867 ms    3  gql:dyn-ld wasm:branding preflight:branding
@   952 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  1061 ms    2  gql:accounts preflight:accounts
@  1155 ms    8  gql:branding preflight:profiles chainid@network gql:profiles gql:dyn-ld wasm:network preflight:network plumdsxy@profiles
@  1323 ms   15  gql:dyn-ld×5 wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:chainmail preflight:invite preflight:token-swap
@  1418 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  1528 ms    2  gql:tokens preflight:tokens
@  1630 ms    1  gql:tokens
@  1700 ms    2  messages@chainmail preflight:chainmail
@  1787 ms    2  gql:chainmail preflight:chainmail
@  1883 ms    2  messages@chainmail preflight:chainmail
@  1986 ms    1  gql:tokens
@  2054 ms    1  gql:tokens
@  2116 ms    3  gql:tokens×3
@  2284 ms    2  gql:tokens×2
@  2399 ms    2  chainid@network gql:profiles
```

**Tokens2 history (first page of 25)** — 1.65 s, 98 requests in 13 waves before the content (24 .wasm files in the whole load)

```
@     3 ms    5  history@tokens2 index-BfwarxCB.js@tokens2 vendor-BvZOS5gS.js@tokens2 style-tlT7Rk1r.css@tokens2 common-lib.js@tokens2
@   170 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   390 ms   28  preflight:dyn-ld×5 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 preflight:accounts×2 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   500 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   598 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@   687 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@   808 ms    3  gql:dyn-ld wasm:branding preflight:branding
@   894 ms    3  gql:dyn-ld wasm:sites preflight:sites
@   999 ms    2  gql:accounts preflight:accounts
@  1093 ms    9  gql:branding preflight:profiles chainid@tokens2 gql:profiles account-keys-NFICtHe-.js@supervisor plumdsxy@profiles gql:dyn-ld wasm:tokens2 preflight:tokens2
@  1344 ms    3  gql:dyn-ld wasm:nft preflight:nft
@  1445 ms    2  gql:tokens2 preflight:tokens2
@  1546 ms    2  gql:tokens2×2
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
