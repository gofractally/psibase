# Page load: https://vaultpl.localhost:8626 (local node)

- node commit: `d6ea05987`; script commit: `da7179411`; date: 2026-12-02T01:30:41.553Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 88% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 8.67 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 30 s). At their starts it was: desktop 6.14–51.21, median 10.18; 9 of 48 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 0–85%, median 74.5% (each load has both figures in the JSON)
- account: `plmx5g8t13` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Sign-in page | **0.79 (0.79–0.80)** | 0.81 (0.81–0.81) | 0.94 (0.94–0.95) | 10 / 127 / 6 | **0.64 (0.63–0.64)** | 0.66 (0.65–0.66) | 0.78 (0.78–0.78) | 5 / 3 / 5 |
| Signed-out app visit → sign-in | **0.94 (0.94–0.95)** | 0.96 (0.95–0.97) | 1.09 (1.09–1.09) | 11 / 127 / 7 | **0.79 (0.79–0.80)** | 0.81 (0.81–0.82) | 0.94 (0.93–0.96) | 6 / 3 / 6 |
| Home / dashboard | **3.63 (3.63–3.63)** | 3.50 (3.50–3.51) | 12.05 (11.90–12.06) | 171 / 5535 / 16 | **2.36 (2.35–2.36)** | 2.03 (2.02–2.03) | 7.36 (7.36–7.37) | 108 / 341 / 11 |
| Wallet (tokens) | **5.73 (5.72–5.74)** | 5.77 (5.75–5.77) | 7.20 (7.02–7.20) | 130 / 3550 / 23 | **3.17 (3.16–3.32)** | 3.19 (3.19–3.34) | 4.62 (4.47–4.63) | 78 / 31 / 13 |
| Tokens2 wallet | **3.93 (3.93–3.96)** | 3.97 (3.95–3.97) | 4.60 (4.57–4.63) | 91 / 2833 / 16 | **1.98 (1.97–2.16)** | 2.01 (1.99–2.19) | 2.49 (2.47–2.65) | 31 / 19 / 10 |
| Tokens2 history (first page of 25) | **—** | 3.95 (3.95–3.97) | 4.57 (4.57–4.61) | 91 / 2833 / 19 | **—** | 2.32 (2.32–2.33) | 2.94 (2.94–2.94) | 46 / 19 / 13 |
| Home page (www.<root>) | **3.47 (3.42–3.52)** | 3.30 (3.26–3.35) | 3.28 (3.23–3.33) | 80 / 2566 / 14 | **1.76 (1.73–1.89)** | 1.59 (1.57–1.71) | 1.56 (1.54–1.68) | 23 / 16 / 8 |
| tokens.<root>/ (the old service's own subdomain) | none on this page (see LCP) | **0.33 (0.33–0.33)** | 0.48 (0.47–0.48) | 5 / 5 / 3 | none on this page (see LCP) | **0.33 (0.32–0.33)** | 0.47 (0.47–0.47) | 5 / 3 / 3 |
| Bitcoin wallet (btcwallet.<root>) | **4.05 (4.04–4.06)** | 4.07 (4.05–4.07) | — | 87 / 2826 / 18 | **2.32 (2.32–2.37)** | 2.34 (2.34–2.40) | — | 40 / 16 / 9 |
| Contacts / profile | **6.57 (6.39–6.75)** | 6.91 (6.73–7.11) | 6.90 (6.72–7.08) | 130 / 3550 / 26 | **3.73 (3.67–3.77)** | 3.91 (3.85–3.99) | 3.87 (3.82–3.92) | 75 / 30 / 16 |
| Mail | **6.57 (6.57–6.60)** | 3.64 (3.62–3.64) | 6.76 (6.73–6.88) | 126 / 3549 / 25 | **3.29 (3.05–3.66)** | 2.13 (2.10–2.25) | 3.45 (3.21–3.82) | 70 / 29 / 15 |
| Name market | **6.72 (6.72–7.04)** | 6.73 (6.73–7.06) | 6.71 (6.70–7.04) | 127 / 3549 / 27 | **3.85 (3.84–4.46)** | 3.86 (3.85–4.48) | 3.84 (3.83–4.45) | 73 / 29 / 16 |
| Swap | **7.05 (7.03–7.19)** | 7.07 (7.05–7.21) | 7.03 (7.02–7.18) | 129 / 3550 / 29 | **4.63 (4.48–4.63)** | 4.64 (4.49–4.64) | 4.63 (4.48–4.63) | 78 / 31 / 19 |
| Explorer | **4.65 (4.65–4.66)** | 0.58 (0.58–0.59) | 5.85 (5.84–5.99) | 119 / 4903 / 17 | **2.55 (2.40–2.56)** | 0.43 (0.43–0.43) | 3.87 (3.71–3.88) | 64 / 208 / 9 |
| Workshop | **2.94 (2.94–2.95)** | 0.51 (0.51–0.52) | 3.41 (3.41–3.42) | 81 / 2785 / 13 | **1.38 (1.38–1.38)** | 0.37 (0.37–0.37) | 1.54 (1.54–1.55) | 23 / 16 / 7 |
| Docs | none on this page (see LCP) | **0.80 (0.78–0.80)** | 2.32 (2.31–2.42) | 33 / 962 / 7 | none on this page (see LCP) | **0.78 (0.78–0.78)** | 1.24 (1.23–1.24) | 30 / 19 / 5 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.34 (0.33–0.35)** | 3.45 (3.39–3.50) | 3.47 (3.42–3.52) | 5 (5–5) / 23.8 / 3 (3–3) | 4 (4–4) | 1 (1–1) |
| Home page (www.<root>) | warm | **0.35 (0.33–0.41)** | 1.73 (1.71–1.86) | 1.76 (1.73–1.89) | 3 (3–3) / 1.5 / 3 (3–3) | 2 (2–2) | 1 (1–1) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 14101 B; boot.js@www 1195 B; index-CoSyHaFX.js@www 2235 B; whoami@www 363 B; home-CQhQOcGA.js@www 6509 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Sign-in page | cold | 10 (10–11) | 0 | 10 (10–11) | 0 | 0 | 0 | 6 | 0 | 0 | 0 → 0 |
| Sign-in page | warm | 5 | 0 | 5 | 0 | 0 | 0 | 5 | 0 | 0 | 0 → 0 |
| Signed-out app visit → sign-in | cold | 11 | 1 | 10 | 0 | 0 | 0 | 7 | 0 | 0 | 0 → 0 |
| Signed-out app visit → sign-in | warm | 6 | 1 | 5 | 0 | 0 | 0 | 6 | 0 | 0 | 0 → 0 |
| Home / dashboard | cold | 89 (89–90) | 7 (7–8) | 48 | 27 | 5 | 2 | 16 | 3 | 39 | 40 → 40 |
| Home / dashboard | warm | 79 | 4 | 36 | 30 | 6 | 3 | 11 | 3 | 2 | 40 → 40 |
| Wallet (tokens) | cold | 121 | 7 | 64 | 35 | 10 | 5 | 23 | 8 | 31 | 40 → 40 |
| Wallet (tokens) | warm | 69 (69–70) | 4 | 28 | 23 | 9 | 5 (5–6) | 13 | 6 | 1 | 40 → 40 |
| Tokens2 wallet | cold | 87 (87–88) | 7 (7–8) | 48 | 26 | 4 | 2 | 16 | 3 | 22 | 40 → 40 |
| Tokens2 wallet | warm | 28 (28–41) | 4 | 18 | 0 (0–13) | 4 | 2 | 10 | 3 | 0 | 40 → 40 |
| Tokens2 history (first page of 25) | cold | 91 | 7 | 48 | 26 | 7 | 3 | 19 | 6 | 22 | 40 → 40 |
| Tokens2 history (first page of 25) | warm | 46 | 4 | 18 | 13 | 7 | 4 | 13 | 6 | 0 | 40 → 40 |
| Home page (www.<root>) | cold | 80 | 5 | 46 | 25 | 2 | 2 | 14 | 2 | 21 | 40 → 40 |
| Home page (www.<root>) | warm | 23 | 3 | 17 | 0 | 2 | 1 | 8 | 2 | 0 | 40 → 40 |
| tokens.<root>/ (the old service's own subdomain) | cold | 5 (5–6) | 3 (3–4) | 0 | 0 | 2 | 0 | 3 | 1 | 0 | 40 → — |
| tokens.<root>/ (the old service's own subdomain) | warm | 5 | 3 | 0 | 0 | 2 | 0 | 3 | 1 | 0 | — → — |
| Bitcoin wallet (btcwallet.<root>) | cold | 87 (87–88) | 11 (11–12) | 45 | 26 | 3 | 2 | 18 | 2 | 22 | 40 → 40 |
| Bitcoin wallet (btcwallet.<root>) | warm | 40 | 5 | 17 | 12 | 3 | 3 | 9 | 2 | 0 | 40 → 40 |
| Contacts / profile | cold | 126 (125–126) | 7 | 64 | 35 | 13 | 7 (6–7) | 26 | 11 | 31 | 40 → 40 |
| Contacts / profile | warm | 75 (72–75) | 5 (4–5) | 28 | 23 | 13 (11–13) | 6 | 16 | 9 | 1 | 40 → 40 |
| Mail | cold | 125 | 7 | 64 | 35 | 12 | 7 | 25 | 10 | 31 | 40 → 40 |
| Mail | warm | 69 (67–71) | 4 | 28 | 23 | 10 | 4 (2–6) | 15 | 8 | 1 | 40 → 40 |
| Name market | cold | 127 (127–129) | 7 | 64 | 35 | 14 (14–15) | 7 (7–8) | 27 (27–28) | 12 (12–13) | 31 | 40 → 40 |
| Name market | warm | 73 (73–77) | 4 | 28 | 23 | 12 (12–13) | 6 (6–9) | 16 (16–17) | 9 (9–10) | 1 | 40 → 40 |
| Swap | cold | 129 (129–130) | 7 | 64 | 35 | 16 | 7 (7–8) | 29 | 14 | 31 | 40 → 40 |
| Swap | warm | 78 (77–78) | 4 | 28 | 23 | 15 | 8 (7–8) | 19 | 12 | 1 | 40 → 40 |
| Explorer | cold | 108 (108–109) | 6 (6–7) | 62 | 34 | 3 | 3 | 17 | 3 | 30 | 40 → 40 |
| Explorer | warm | 56 (55–56) | 3 | 26 | 21 | 3 | 3 (2–3) | 9 | 3 | 0 | 40 → 40 |
| Workshop | cold | 80 (80–81) | 5 (5–6) | 46 | 26 | 1 | 2 | 13 | 1 | 22 | 40 → 40 |
| Workshop | warm | 22 | 2 | 18 | 0 | 1 | 1 | 7 | 1 | 0 | 40 → 40 |
| Docs | cold | 33 | 33 | 0 | 0 | 0 | 0 | 7 (6–7) | 0 | 0 | 40 → — |
| Docs | warm | 30 | 30 | 0 | 0 | 0 | 0 | 5 | 0 | 0 | — → — |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Sign-in page** (0 queries; sockets opened before content: none)

```
```

**Signed-out app visit → sign-in** (0 queries; sockets opened before content: none)

```
```

**Home / dashboard** (5 queries; sockets opened before content: none)

```
@  2970 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3284 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3467 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3467 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3467 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (10 queries; sockets opened before content: none)

```
@  2981 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3294 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3468 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3468 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3468 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
@  4443 ms   318 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4765 ms   179 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5g8t13") { nodes { tokenId balance symbol precision account iconHash } } }
@  4956 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5g8t13   
@  5265 ms   315 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5g8t13") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5580 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
```

**Tokens2 wallet** (4 queries; sockets opened before content: wss://x-events/subscribe at 3723 ms, 2 frames out / 1 in)

```
@  2912 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3225 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3395 ms   152 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  3395 ms   152 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/whoami                        
```

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 3282 ms, 2 frames out / 3 in)

```
@   324 ms   152 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2812 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
```

**Bitcoin wallet (btcwallet.<root>)** (3 queries; sockets opened before content: none)

```
@  2624 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  2948 ms   151 ms  answer       ? B  GET  Fetch from btcwallet  btcwallet/common/chainid                     
@  2948 ms   151 ms  answer       ? B  GET  Fetch from btcwallet  btcwallet/common/whoami                      
```

**Contacts / profile** (13 queries; sockets opened before content: none)

```
@  2968 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3281 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3454 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3455 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3455 ms   153 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
@  4429 ms   321 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4754 ms   184 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5g8t13") { nodes { tokenId balance symbol precision account iconHash } } }
@  4945 ms   317 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5g8t13   
@  5262 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5g8t13") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5575 ms   156 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  5735 ms   316 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5g8t13     
@  6054 ms   313 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6370 ms   185 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5g8t13") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
```

**Mail** (12 queries; sockets opened before content: none)

```
@  3101 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3419 ms   169 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3605 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3605 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3605 ms   155 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
@  4607 ms   331 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4943 ms   191 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5g8t13") { nodes { tokenId balance symbol precision account iconHash } } }
@  5144 ms   310 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5g8t13   
@  5454 ms   317 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5g8t13") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5772 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  5932 ms   319 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5g8t13     
@  6256 ms   315 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
```

**Name market** (14 queries; sockets opened before content: none)

```
@  2986 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3299 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3473 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3473 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3473 ms   151 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
@  4448 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4769 ms   180 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5g8t13") { nodes { tokenId balance symbol precision account iconHash } } }
@  4956 ms   308 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5g8t13   
@  5264 ms   312 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5g8t13") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5576 ms   153 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  5733 ms   315 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5g8t13     
@  6051 ms   160 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6213 ms   179 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5g8t13") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
@  6396 ms   314 ms  answer      47 B  POST XHR   from supervisor namemarket/graphql                           query { marketParams { length enabled } currentPrices { length price } }
```

**Swap** (16 queries; sockets opened before content: none)

```
@  2976 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3289 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3463 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3463 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3463 ms   154 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5g8t13\") {\n displayName\n account\n bio\n }\n }\n "}
@  4435 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4756 ms   178 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5g8t13") { nodes { tokenId balance symbol precision account iconHash } } }
@  4945 ms   308 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5g8t13   
@  5253 ms   313 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5g8t13") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5566 ms   152 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  5727 ms   315 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5g8t13     
@  6044 ms   163 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6210 ms   176 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5g8t13") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
@  6389 ms   161 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plmx5g8t13") { id symbol precision iconHash owner settings { untransferable } } }
@  6552 ms   161 ms  answer      58 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plmx5g8t13") { settings { autoDebit } } }
@  6726 ms   307 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
```

**Explorer** (3 queries; sockets opened before content: none)

```
@  2971 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
@  3285 ms   164 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  4118 ms   495 ms  answer  140235 B  POST XHR   from supervisor explorer/graphql                             { blocks(last: 300) { pageInfo { hasPreviousPage hasNextPage startCursor endCursor } edges { cursor node { id header { previous bl
```

**Workshop** (1 queries; sockets opened before content: none)

```
@  2617 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5g8t13"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Sign-in page (`supervisor.vaultpl.localhost:8626/sign-in.html?app=network&path=/`): form usable (name field shown and enabled)
- Signed-out app visit → sign-in (`network.vaultpl.localhost:8626/`): redirected, sign-in form usable
- Home / dashboard (`network.vaultpl.localhost:8626/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.vaultpl.localhost:8626/tokens`): the account's balances (or their empty state)
- Tokens2 wallet (`tokens2.vaultpl.localhost:8626/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.vaultpl.localhost:8626/history`): the first page of history rows (or the empty state)
- Home page (www.<root>) (`www.vaultpl.localhost:8626/`): the Tokens card filled in by the tokens2 plugin (the account's balances)
- tokens.<root>/ (the old service's own subdomain) (`tokens.vaultpl.localhost:8626/`): LCP of whatever the service's subdomain serves (it has no wallet page)
- Bitcoin wallet (btcwallet.<root>) (`btcwallet.vaultpl.localhost:8626/`): what the vault says of the account's keys: the card "Unlock your vault" in a browser that has not unlocked it (every cold load here), or the wallet itself
- Contacts / profile (`network.vaultpl.localhost:8626/contacts`): contact list (device data read through the supervisor; not chain data)
- Mail (`network.vaultpl.localhost:8626/chainmail`): conversation list (or its empty state)
- Name market (`network.vaultpl.localhost:8626/account-marketplace`): market state (or 'purchases are disabled')
- Swap (`network.vaultpl.localhost:8626/tokens/swap`): liquidity pools (or their empty state)
- Explorer (`explorer.vaultpl.localhost:8626/`): head block number
- Workshop (`workshop.vaultpl.localhost:8626/`): signed-in state from the supervisor (the app list is empty on a new account)
- Docs (`docs.vaultpl.localhost:8626/`): static page: LCP

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Swap** — 7.05 s, 129 requests in 29 waves before the content (31 .wasm files in the whole load)

```
@     3 ms    1  swap@network
@   161 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   330 ms    1  common-lib.js@network
@   551 ms    2  supervisor@supervisor network_logo@network
@   708 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   863 ms    1  common-lib.js@supervisor
@  1023 ms    3  preflight:branding chainid@supervisor gql:branding
@  1334 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1670 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1993 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2307 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2659 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2976 ms    2  gql:accounts preflight:accounts
@  3289 ms    1  gql:branding
@  3463 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3617 ms    1  plmx5g8t13@network
@  3778 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4102 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4435 ms    2  gql:tokens preflight:tokens
@  4756 ms    1  gql:tokens
@  4945 ms    2  messages@chainmail preflight:chainmail
@  5253 ms    2  gql:chainmail preflight:chainmail
@  5566 ms    1  gql:accounts
@  5727 ms    2  messages@chainmail preflight:chainmail
@  6044 ms    1  gql:branding
@  6210 ms    1  gql:tokens
@  6389 ms    1  gql:tokens
@  6552 ms    1  gql:tokens
@  6726 ms    2  gql:token-swap preflight:token-swap
```

**Name market** — 6.72 s, 127 requests in 27 waves before the content (31 .wasm files in the whole load)

```
@     3 ms    1  account-marketplace@network
@   162 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   331 ms    1  common-lib.js@network
@   551 ms    2  supervisor@supervisor network_logo@network
@   707 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   863 ms    1  common-lib.js@supervisor
@  1023 ms    3  preflight:branding chainid@supervisor gql:branding
@  1330 ms   24  preflight:dyn-ld×4 gql:dyn-ld×4 wasm:accounts×2 preflight:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1670 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1995 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2309 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2661 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2986 ms    2  gql:accounts preflight:accounts
@  3299 ms    1  gql:branding
@  3473 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3626 ms    1  plmx5g8t13@network
@  3787 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4115 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4448 ms    2  gql:tokens preflight:tokens
@  4769 ms    1  gql:tokens
@  4956 ms    2  messages@chainmail preflight:chainmail
@  5264 ms    2  gql:chainmail preflight:chainmail
@  5576 ms    1  gql:accounts
@  5733 ms    2  messages@chainmail preflight:chainmail
@  6051 ms    1  gql:branding
@  6213 ms    1  gql:tokens
@  6396 ms    2  gql:namemarket preflight:namemarket
```

**Mail** — 6.57 s, 125 requests in 25 waves before the content (31 .wasm files in the whole load)

```
@     3 ms    1  chainmail@network
@   165 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   341 ms    1  common-lib.js@network
@   594 ms    2  supervisor@supervisor network_logo@network
@   753 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   911 ms    1  common-lib.js@supervisor
@  1074 ms    3  preflight:branding chainid@supervisor gql:branding
@  1384 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1732 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  2066 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2399 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2776 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  3101 ms    2  gql:accounts preflight:accounts
@  3419 ms    1  gql:branding
@  3605 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3758 ms    1  plmx5g8t13@network
@  3923 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4257 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4607 ms    2  gql:tokens preflight:tokens
@  4943 ms    1  gql:tokens
@  5144 ms    2  messages@chainmail preflight:chainmail
@  5454 ms    2  gql:chainmail preflight:chainmail
@  5772 ms    1  gql:accounts
@  5932 ms    2  messages@chainmail preflight:chainmail
@  6256 ms    2  gql:branding preflight:branding
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
