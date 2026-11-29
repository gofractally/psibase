# Page load: https://psibase.localhost:8563 (local node)

- node commit: `4dc3fc2f6`; script commit: `b4cc9a0ff`; date: 2026-11-29T17:52:34.255Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 98% before the run and 91% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 1.52 (a batch waits while it is 3 or more)
- account: `plumdsxy` (signed in by importing its key file); prepared-plugin cache of a cold context: empty
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +40 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home / dashboard | **1.67 (1.60–1.73)** | 1.57 (1.53–1.60) | 4.54 (4.49–4.59) | 168 / 6735 / 12 | **0.82 (0.79–0.84)** | 0.72 (0.67–0.75) | 2.75 (2.49–2.80) | 129 / 324 / 7 |
| Wallet (tokens) | **2.70 (2.67–2.78)** | 2.75 (2.71–2.81) | 3.02 (2.99–3.10) | 143 / 4823 / 23 | **1.48 (1.31–1.61)** | 1.50 (1.34–1.68) | 1.76 (1.59–1.88) | 99 / 79 / 12 |
| Wallet (tokens): activity of the selected token | **2.97 (2.96–3.02)** | 2.76 (2.72–2.80) | 3.01 (3.00–3.06) | 143 / 4823 / 25 | **1.68 (1.59–1.80)** | 1.47 (1.42–1.63) | 1.73 (1.63–1.84) | 114 / 79 / 14 |
| Tokens2 wallet | **1.83 (1.82–1.88)** | 1.87 (1.85–1.90) | 1.82 (1.81–1.87) | 100 / 4379 / 13 | **0.65 (0.65–0.65)** | 0.67 (0.67–0.69) | 0.64 (0.64–0.65) | 52 / 39 / 3 |
| Tokens2 history (first page of 25) | **1.95 (1.93–2.00)** | 1.89 (1.85–2.02) | 1.94 (1.93–1.99) | 102 / 4385 / 14 | **0.76 (0.75–0.76)** | 0.76 (0.66–0.77) | 0.74 (0.74–0.75) | 54 / 45 / 3 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `empty`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home / dashboard | cold | 97 (94–98) | 7 (7–8) | 54 (52–54) | 29 (28–29) | 4 | 3 | 12 | 3 | 41 | 0 → 38 |
| Home / dashboard | warm | 104 (102–127) | 4 | 70 | 22 (20–46) | 5 | 2 (2–3) | 7 | 2 | 38 | 38 → 38 |
| Wallet (tokens) | cold | 133 (133–135) | 7 | 66 | 35 | 18 | 7 (7–9) | 23 (22–23) | 13 (12–13) | 33 | 0 → 30 |
| Wallet (tokens) | warm | 90 (84–112) | 4 | 55 | 9 (6–28) | 18 (17–18) | 3 (0–7) | 12 (10–13) | 9 (7–11) | 30 | 30 → 30 |
| Wallet (tokens): activity of the selected token | cold | 143 (143–144) | 12 | 66 | 35 | 22 | 8 (8–9) | 25 (24–25) | 15 (14–15) | 33 | 0 → 30 |
| Wallet (tokens): activity of the selected token | warm | 114 (95–118) | 9 | 55 | 26 (8–27) | 22 | 3 (1–5) | 14 (13–15) | 12 (10–13) | 30 | 30 → 30 |
| Tokens2 wallet | cold | 100 (100–101) | 7 (7–8) | 55 | 29 | 5 | 4 | 13 | 3 | 27 | 0 → 24 |
| Tokens2 wallet | warm | 52 | 4 | 43 | 0 | 5 | 0 | 3 | 1 | 24 | 24 → 24 |
| Tokens2 history (first page of 25) | cold | 102 | 7 | 55 | 29 | 7 | 4 | 14 (14–15) | 4 (4–5) | 27 | 0 → 24 |
| Tokens2 history (first page of 25) | warm | 54 | 4 | 43 | 0 | 7 | 0 | 3 (3–4) | 1 (1–2) | 24 | 24 → 24 |

Rows on screen when the page had gone quiet: Wallet (tokens): activity of the selected token: 200; Tokens2 history (first page of 25): 28

### One "Load more" on the loaded page

| Page | rows before → after | time to the new rows, s | requests | the requests (cold load 1) |
|---|---|---|---|---|
| Tokens2 history (first page of 25) | 28 → 53 | 0.14 (0.13–0.15) | 1 | POST tokens2/graphql (4358 B answer) |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home / dashboard** (4 queries; sockets opened before content: none)

```
@  1411 ms    88 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1504 ms    56 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1577 ms    40 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1577 ms    85 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (18 queries; sockets opened before content: none)

```
@  1331 ms    87 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1424 ms    55 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1488 ms    42 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1488 ms    84 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1844 ms    94 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  1941 ms    64 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  2011 ms    87 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  2098 ms    91 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  2192 ms    94 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  2296 ms    64 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  2363 ms    58 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  2424 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  2475 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  2525 ms    63 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  2590 ms    48 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  2640 ms    43 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  2703 ms    65 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  2703 ms    65 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens): activity of the selected token** (22 queries; sockets opened before content: none)

```
@  1331 ms    88 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1424 ms    55 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1488 ms    40 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  1488 ms    83 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1833 ms    93 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  1930 ms    64 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@  2000 ms    85 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@  2085 ms    91 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  2179 ms    93 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@  2282 ms    63 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@  2348 ms    59 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@  2410 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@  2460 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@  2511 ms    64 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@  2577 ms    49 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@  2628 ms    43 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@  2692 ms    64 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  2692 ms   184 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  2705 ms    50 ms  answer      57 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plumdsxy") { settings { autoDebit } } }
@  2761 ms   105 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
@  2885 ms    58 ms  answer   21910 B  POST XHR   from supervisor tokens/graphql                               { balChanges(tokenId: 11, account: "plumdsxy") { nodes { tokenId account counterParty action amount memo } } }
@  2965 ms    48 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
```

**Tokens2 wallet** (5 queries; sockets opened before content: wss://x-events/subscribe at 1491 ms, 2 frames out / 1 in)

```
@  1285 ms    90 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1380 ms    54 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1440 ms    41 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  1440 ms    83 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1737 ms    87 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
```

**Tokens2 history (first page of 25)** (7 queries; sockets opened before content: wss://x-events/subscribe at 1496 ms, 2 frames out / 1 in)

```
@  1292 ms    89 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@  1386 ms    54 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  1445 ms    40 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  1445 ms    84 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@  1742 ms    87 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
@  1847 ms    45 ms  answer    4413 B  POST XHR   from supervisor tokens2/graphql                              query { history(user: "plumdsxy", last: 25) { edges { cursor node { block { blockTime } tokenId kind a b amount memo sub } } pageI
@  1893 ms    43 ms  answer     741 B  POST XHR   from supervisor tokens2/graphql                              query { tokens(ids: [10,11,12,13,14]) { id precision flags nft issued burned maxIssued policy hooks iconHash } }
```


What "first chain content" is on each page:

- Home / dashboard (`network.psibase.localhost:8563/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.psibase.localhost:8563/tokens`): the account's balances (or their empty state)
- Wallet (tokens): activity of the selected token (`network.psibase.localhost:8563/tokens`): the selected token's activity table (all rows its query returns; there is no paging)
- Tokens2 wallet (`tokens2.psibase.localhost:8563/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.psibase.localhost:8563/history`): the first page of history rows (or the empty state)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens): activity of the selected token** — 2.97 s, 144 requests in 24 waves before the content (33 .wasm files in the whole load)

```
@     1 ms    5  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network common-lib.js@network
@   211 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   431 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   527 ms    4  wasm:supervisor×3 browser-BF36yHEn.js@supervisor
@   773 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   900 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@  1004 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  1129 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  1214 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  1331 ms    2  gql:accounts preflight:accounts
@  1424 ms    1  gql:branding
@  1487 ms   22  preflight:profiles×2 chainid@network gql:profiles gql:dyn-ld×6 wasm:network preflight:network plumdsxy@profiles wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:namemarket preflight:chainmail preflight:invite preflight:token-s
@  1712 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  1833 ms    2  gql:tokens preflight:tokens
@  1930 ms    1  gql:tokens
@  2000 ms    2  messages@chainmail preflight:chainmail
@  2085 ms    2  gql:chainmail preflight:chainmail
@  2179 ms    2  messages@chainmail preflight:chainmail
@  2282 ms    1  gql:tokens
@  2348 ms    1  gql:tokens
@  2410 ms    3  gql:tokens×3
@  2577 ms    8  gql:tokens×3 preflight:profiles chainid@network gql:profiles gql:token-swap preflight:token-swap
@  2885 ms    1  gql:tokens
@  2965 ms    6  chainid@network plumdsxyc2@profiles plumdsxyc1@profiles plumdsxyc4@profiles plumdsxyc3@profiles plumdsxyc5@profiles
```

**Wallet (tokens)** — 2.70 s, 133 requests in 23 waves before the content (33 .wasm files in the whole load)

```
@     1 ms    5  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network common-lib.js@network
@   211 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   432 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   526 ms    4  wasm:supervisor×3 browser-BF36yHEn.js@supervisor
@   772 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   897 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@  1001 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  1126 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  1214 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  1331 ms    2  gql:accounts preflight:accounts
@  1424 ms    1  gql:branding
@  1487 ms   22  preflight:profiles×2 chainid@network gql:profiles gql:dyn-ld×6 wasm:network preflight:network plumdsxy@profiles wasm:profiles wasm:namemarket wasm:chainmail wasm:invite wasm:token-swap preflight:namemarket preflight:chainmail preflight:invite preflight:token-s
@  1724 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  1844 ms    2  gql:tokens preflight:tokens
@  1941 ms    1  gql:tokens
@  2011 ms    2  messages@chainmail preflight:chainmail
@  2098 ms    2  gql:chainmail preflight:chainmail
@  2192 ms    2  messages@chainmail preflight:chainmail
@  2296 ms    1  gql:tokens
@  2363 ms    1  gql:tokens
@  2424 ms    3  gql:tokens×3
@  2590 ms    2  gql:tokens×2
@  2703 ms    2  chainid@network gql:profiles
```

**Tokens2 history (first page of 25)** — 1.95 s, 102 requests in 14 waves before the content (27 .wasm files in the whole load)

```
@     2 ms    5  history@tokens2 index-BfwarxCB.js@tokens2 vendor-BvZOS5gS.js@tokens2 style-tlT7Rk1r.css@tokens2 common-lib.js@tokens2
@   168 ms   13  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
@   392 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@   485 ms    4  wasm:supervisor×3 browser-BF36yHEn.js@supervisor
@   733 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@   875 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens preflight:aes preflight:tokens
@   965 ms    3  gql:dyn-ld wasm:kdf preflight:kdf
@  1088 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  1174 ms    3  gql:dyn-ld wasm:sites preflight:sites
@  1292 ms    2  gql:accounts preflight:accounts
@  1386 ms    9  gql:branding preflight:profiles chainid@tokens2 gql:profiles account-keys-NFICtHe-.js@supervisor plumdsxy@profiles gql:dyn-ld wasm:tokens2 preflight:tokens2
@  1635 ms    3  gql:dyn-ld wasm:nft preflight:nft
@  1742 ms    2  gql:tokens2 preflight:tokens2
@  1847 ms    2  gql:tokens2×2
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
