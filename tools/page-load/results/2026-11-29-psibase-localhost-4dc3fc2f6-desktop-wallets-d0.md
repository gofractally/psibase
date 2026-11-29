# Page load: https://psibase.localhost:8563 (local node)

- node commit: `4dc3fc2f6`; script commit: `b4cc9a0ff`; date: 2026-11-29T17:47:18.103Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 82% before the run and 86% during it; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 2.98 (a batch waits while it is 3 or more)
- account: `plumdsxy` (signed in by importing its key file); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, the line as it is (no delay added), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home / dashboard | **0.30 (0.29–0.31)** | 0.30 (0.30–0.30) | 1.24 (1.24–1.25) | 163 / 5270 / 2 | **0.28 (0.28–0.31)** | 0.30 (0.29–0.31) | 1.20 (1.20–1.26) | 129 / 318 / 3 |
| Wallet (tokens) | **0.54 (0.52–0.57)** | 0.57 (0.57–0.61) | 0.67 (0.66–0.71) | 139 / 3360 / 2 | **0.51 (0.48–0.54)** | 0.54 (0.52–0.58) | 0.64 (0.62–0.69) | 98 / 75 / 3 |
| Wallet (tokens): activity of the selected token | **0.62 (0.61–0.64)** | 0.57 (0.55–0.58) | 0.65 (0.64–0.68) | 139 / 3360 / 2 | **0.59 (0.58–0.61)** | 0.54 (0.52–0.55) | 0.62 (0.61–0.65) | 99 / 75 / 3 |
| Tokens2 wallet | **0.28 (0.28–0.29)** | 0.31 (0.31–0.33) | 0.27 (0.27–0.28) | 96 / 2917 / 1 | **0.25 (0.24–0.25)** | 0.28 (0.28–0.29) | 0.24 (0.23–0.24) | 52 / 36 / 2 |
| Tokens2 history (first page of 25) | **0.31 (0.31–0.31)** | 0.30 (0.29–0.31) | 0.30 (0.29–0.30) | 98 / 2923 / 1 | **0.28 (0.27–0.28)** | 0.28 (0.27–0.29) | 0.27 (0.26–0.27) | 54 / 42 / 2 |
| tokens.<root>/ (the old service's own subdomain) | none on this page (see LCP) | **0.03 (0.02–0.03)** | — | 7 / 4 / 1 | none on this page (see LCP) | **0.03 (0.02–0.03)** | — | 7 / 2 / 1 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home / dashboard | cold | 93 (93–95) | 7 (7–8) | 50 | 29 | 4 (4–5) | 3 (3–4) | 2 | 1 | 38 | 40 → 40 |
| Home / dashboard | warm | 104 (101–111) | 4 | 70 | 24 (20–31) | 4 (4–5) | 2 (1–3) | 3 | 1 | 38 | 40 → 40 |
| Wallet (tokens) | cold | 129 (129–130) | 7 | 62 | 35 | 18 | 7 (7–8) | 2 | 1 | 30 | 40 → 40 |
| Wallet (tokens) | warm | 88 (85–96) | 4 | 55 | 9 (7–19) | 18 | 1 (0–4) | 3 | 1 | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | cold | 139 (134–140) | 12 (7–12) | 62 | 35 | 22 | 8 (8–9) | 2 | 1 | 30 | 40 → 40 |
| Wallet (tokens): activity of the selected token | warm | 94 (90–108) | 4 (4–9) | 55 | 9 (6–22) | 22 (21–22) | 3 (0–6) | 3 | 1 | 30 | 40 → 40 |
| Tokens2 wallet | cold | 96 (96–97) | 7 (7–8) | 51 | 29 | 5 | 4 | 1 | 1 | 24 | 40 → 40 |
| Tokens2 wallet | warm | 52 | 4 | 43 | 0 | 5 | 0 | 2 | 1 | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | cold | 98 | 7 | 51 | 29 | 7 | 4 | 1 | 1 | 24 | 40 → 40 |
| Tokens2 history (first page of 25) | warm | 54 | 4 | 43 | 0 | 7 | 0 | 2 | 1 | 24 | 40 → 40 |
| tokens.<root>/ (the old service's own subdomain) | cold | 7 (7–8) | 3 (3–4) | 0 | 0 | 2 | 2 | 1 | 1 | 0 | 40 → — |
| tokens.<root>/ (the old service's own subdomain) | warm | 7 | 3 | 0 | 0 | 2 | 2 | 1 | 1 | 0 | — → — |

Rows on screen when the page had gone quiet: Wallet (tokens): activity of the selected token: 200; Tokens2 history (first page of 25): 28

### One "Load more" on the loaded page

| Page | rows before → after | time to the new rows, s | requests | the requests (cold load 1) |
|---|---|---|---|---|
| Tokens2 history (first page of 25) | 28 → 53 | 0.09 (0.08–0.10) | 1 | POST tokens2/graphql (4358 B answer) |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home / dashboard** (4 queries; sockets opened before content: none)

```
@   236 ms     5 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@   246 ms    12 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@   272 ms    14 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@   272 ms    14 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (18 queries; sockets opened before content: none)

```
@   237 ms     6 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@   247 ms    13 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@   269 ms     5 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@   269 ms     5 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@   320 ms    13 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@   336 ms    24 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@   366 ms     5 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@   371 ms     8 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@   382 ms    10 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@   403 ms    23 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@   429 ms    17 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@   449 ms     9 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@   459 ms     9 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@   470 ms    22 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@   494 ms     8 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@   504 ms     2 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@   527 ms    10 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@   527 ms    10 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens): activity of the selected token** (22 queries; sockets opened before content: none)

```
@   233 ms     6 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@   243 ms    13 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@   264 ms     7 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@   264 ms     7 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@   317 ms    12 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@   332 ms    24 ms  answer     556 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plumdsxy") { nodes { tokenId balance symbol precision account iconHash } } }
@   362 ms     4 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plumdsxy     
@   366 ms     9 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plumdsxy") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@   378 ms     9 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plumdsxy       
@   397 ms    23 ms  answer    1214 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plumdsxy") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } bal
@   423 ms    17 ms  answer     582 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plumdsxy") { id symbol precision iconHash owner settings { untransferable } } }
@   443 ms     8 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "11") { id owner settings { untransferable unrecallable } } }
@   453 ms     8 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "12") { id owner settings { untransferable unrecallable } } }
@   462 ms    23 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "13") { id owner settings { untransferable unrecallable } } }
@   486 ms     8 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "14") { id owner settings { untransferable unrecallable } } }
@   496 ms     2 ms  answer     104 B  POST XHR   from supervisor tokens/graphql                               { token(tokenId: "15") { id owner settings { untransferable unrecallable } } }
@   518 ms    12 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@   519 ms    11 ms  answer      25 B  POST Fetch from network    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@   532 ms     7 ms  answer      57 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plumdsxy") { settings { autoDebit } } }
@   544 ms    23 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
@   580 ms    16 ms  answer   21910 B  POST XHR   from supervisor tokens/graphql                               { balChanges(tokenId: 11, account: "plumdsxy") { nodes { tokenId account counterParty action amount memo } } }
@   618 ms    27 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
```

**Tokens2 wallet** (5 queries; sockets opened before content: wss://x-events/subscribe at 235 ms, 2 frames out / 1 in)

```
@   192 ms     5 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@   202 ms    13 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@   221 ms     6 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@   221 ms     6 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@   267 ms     5 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
```

**Tokens2 history (first page of 25)** (7 queries; sockets opened before content: wss://x-events/subscribe at 232 ms, 2 frames out / 1 in)

```
@   191 ms     6 ms  answer      77 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plumdsxy"]) { accountNum, authService } }
@   202 ms    13 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@   221 ms     8 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@   221 ms     8 ms  answer      25 B  POST Fetch from tokens2    profiles/graphql                             {"query":"\n query {\n profile(account: \"plumdsxy\") {\n displayName\n account\n bio\n }\n }\n "}
@   264 ms     5 ms  answer    1502 B  POST XHR   from supervisor tokens2/graphql                              query { wallet(user: "plumdsxy", watch: []) { block sysToken userFlags tokens { id precision flags nft issued burned maxIssued pol
@   285 ms     6 ms  answer    4413 B  POST XHR   from supervisor tokens2/graphql                              query { history(user: "plumdsxy", last: 25) { edges { cursor node { block { blockTime } tokenId kind a b amount memo sub } } pageI
@   291 ms     3 ms  answer     741 B  POST XHR   from supervisor tokens2/graphql                              query { tokens(ids: [10,11,12,13,14]) { id precision flags nft issued burned maxIssued policy hooks iconHash } }
```


What "first chain content" is on each page:

- Home / dashboard (`network.psibase.localhost:8563/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.psibase.localhost:8563/tokens`): the account's balances (or their empty state)
- Wallet (tokens): activity of the selected token (`network.psibase.localhost:8563/tokens`): the selected token's activity table (all rows its query returns; there is no paging)
- Tokens2 wallet (`tokens2.psibase.localhost:8563/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.psibase.localhost:8563/history`): the first page of history rows (or the empty state)
- tokens.<root>/ (the old service's own subdomain) (`tokens.psibase.localhost:8563/`): LCP of whatever the service's subdomain serves (it has no wallet page)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Wallet (tokens): activity of the selected token** — 0.62 s, 140 requests in 2 waves before the content (30 .wasm files in the whole load)

```
@     1 ms    5  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network common-lib.js@network
@    91 ms  135  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
```

**Wallet (tokens)** — 0.54 s, 130 requests in 2 waves before the content (30 .wasm files in the whole load)

```
@     2 ms    5  tokens@network index-DUp5hQFc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network common-lib.js@network
@    92 ms  125  supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-B_TocjL2.
```

**Tokens2 history (first page of 25)** — 0.31 s, 98 requests in 1 waves before the content (24 .wasm files in the whole load)

```
@     2 ms   98  history@tokens2 index-BfwarxCB.js@tokens2 vendor-BvZOS5gS.js@tokens2 style-tlT7Rk1r.css@tokens2 common-lib.js@tokens2 supervisor@supervisor network_logo@branding main-DIbH313g.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
