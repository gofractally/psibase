# Page load: https://headbase.localhost:8624 (local node)

- node commit: `6a0c5176d`; script commit: `da7179411`; date: 2026-12-02T01:13:40.667Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 78% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 12.6 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 30 s). At their starts it was: desktop 6.12–11.92, median 9.5; 0 of 45 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 65–86%, median 82% (each load has both figures in the JSON)
- account: `plmx5fmxdw` (signed up by this script: a new account); sign-in order of this target: name-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Sign-in page | **0.79 (0.79–0.80)** | 0.79 (0.79–0.81) | 0.83 (0.83–0.85) | 10 / 127 / 5 | **0.64 (0.63–0.64)** | 0.66 (0.65–0.66) | 0.68 (0.68–0.68) | 4 / 2 / 4 |
| Signed-out app visit → sign-in | **0.94 (0.94–0.95)** | 0.95 (0.94–0.97) | 0.98 (0.98–0.99) | 11 / 127 / 6 | **0.78 (0.78–0.80)** | 0.80 (0.79–0.81) | 0.83 (0.83–0.84) | 5 / 3 / 5 |
| Home / dashboard | **3.65 (3.63–3.69)** | 3.50 (3.50–3.56) | 11.97 (11.89–12.03) | 174 / 5587 / 16 | **2.42 (2.40–2.54)** | 2.07 (2.05–2.21) | 7.44 (7.40–7.50) | 110 / 340 / 11 |
| Wallet (tokens) | **5.73 (5.72–5.86)** | 5.77 (5.75–5.89) | 7.21 (7.04–7.33) | 135 / 3608 / 23 | **2.42 (2.42–3.19)** | 2.45 (2.44–3.21) | 4.51 (4.51–4.53) | 57 / 32 / 12 |
| Tokens2 wallet | **3.92 (3.91–4.23)** | 3.95 (3.94–4.25) | 4.55 (4.55–4.55) | 95 / 2908 / 16 | **2.02 (2.01–2.02)** | 2.04 (2.03–2.04) | 2.50 (2.50–2.51) | 32 / 20 / 10 |
| Tokens2 history (first page of 25) | **—** | 4.24 (3.97–4.25) | 4.55 (4.53–4.58) | 95 / 2908 / 19 | **—** | 2.38 (2.36–2.38) | 2.98 (2.98–2.99) | 48 / 20 / 13 |
| Home page (www.<root>) | **3.40 (3.40–3.41)** | 3.23 (3.23–3.24) | 3.21 (3.21–3.22) | 84 / 2642 / 14 | **1.83 (1.83–1.84)** | 1.67 (1.67–1.69) | 1.65 (1.65–1.65) | 24 / 17 / 8 |
| tokens.<root>/ (the old service's own subdomain) | none on this page (see LCP) | **0.33 (0.33–0.33)** | 0.47 (0.47–0.48) | 5 / 5 / 3 | none on this page (see LCP) | **0.33 (0.33–0.33)** | 0.47 (0.47–0.47) | 5 / 3 / 3 |
| Bitcoin wallet (btcwallet.<root>) | not measured: this target has no btcwallet app | | | | | | | |
| Contacts / profile | **6.54 (6.40–6.55)** | 6.74 (6.73–6.88) | 6.73 (6.70–6.87) | 133 / 3608 / 26 | **3.71 (3.54–3.72)** | 3.91 (3.76–3.92) | 3.85 (3.69–3.87) | 77 / 30 / 16 |
| Mail | **6.23 (6.21–6.36)** | 3.49 (3.49–3.50) | 6.39 (6.37–6.52) | 129 / 3607 / 25 | **3.08 (2.92–3.38)** | 2.19 (2.04–2.36) | 3.39 (3.23–3.54) | 72 / 30 / 14 |
| Name market | **7.03 (6.70–7.03)** | 7.04 (6.72–7.05) | 7.02 (6.68–7.02) | 133 / 3608 / 28 | **3.90 (3.87–4.02)** | 3.92 (3.89–4.04) | 3.90 (3.87–4.02) | 75 / 30 / 16 |
| Swap | **7.06 (7.03–7.07)** | 7.08 (7.05–7.09) | 7.05 (7.02–7.06) | 133 / 3608 / 29 | **4.68 (4.51–4.70)** | 4.70 (4.53–4.71) | 4.68 (4.50–4.68) | 80 / 32 / 19 |
| Explorer | **4.64 (4.64–4.64)** | 0.58 (0.58–0.59) | 5.84 (5.83–5.99) | 124 / 4956 / 17 | **2.58 (2.42–2.58)** | 0.42 (0.42–0.43) | 3.89 (3.74–3.90) | 66 / 207 / 9 |
| Workshop | **2.93 (2.93–2.94)** | 0.51 (0.51–0.51) | 3.40 (3.40–3.41) | 85 / 2843 / 13 | **1.49 (1.48–1.49)** | 0.36 (0.36–0.36) | 1.65 (1.65–1.65) | 24 / 17 / 7 |
| Docs | none on this page (see LCP) | **0.78 (0.78–0.79)** | 1.75 (1.71–3.50) | 33 / 962 / 7 | none on this page (see LCP) | **0.78 (0.78–0.78)** | 1.24 (1.23–1.24) | 30 / 19 / 5 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.33 (0.33–0.33)** | 3.38 (3.38–3.39) | 3.40 (3.40–3.41) | 5 (5–5) / 23.8 / 3 (3–3) | 4 (4–4) | 1 (1–1) |
| Home page (www.<root>) | warm | **0.34 (0.34–0.34)** | 1.82 (1.81–1.82) | 1.83 (1.83–1.84) | 3 (3–3) / 1.5 / 3 (3–3) | 2 (2–2) | 1 (1–1) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 14055 B; boot.js@www 1196 B; index-DBZUKX4H.js@www 2226 B; whoami@www 363 B; home-D13mSKS2.js@www 6512 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Sign-in page | cold | 10 (10–11) | 0 | 10 (10–11) | 0 | 0 | 0 | 5 | 0 | 0 | 0 → 0 |
| Sign-in page | warm | 4 | 0 | 4 | 0 | 0 | 0 | 4 | 0 | 0 | 0 → 0 |
| Signed-out app visit → sign-in | cold | 11 | 1 | 10 | 0 | 0 | 0 | 6 | 0 | 0 | 0 → 0 |
| Signed-out app visit → sign-in | warm | 5 | 1 | 4 | 0 | 0 | 0 | 5 | 0 | 0 | 0 → 0 |
| Home / dashboard | cold | 93 (93–94) | 7 (7–8) | 50 | 29 | 5 | 2 | 16 | 3 | 40 | 40 → 40 |
| Home / dashboard | warm | 81 (81–82) | 4 | 37 | 31 | 6 | 3 (3–4) | 11 | 3 | 2 | 40 → 40 |
| Wallet (tokens) | cold | 127 (126–127) | 7 | 66 | 39 (37–39) | 10 | 5 (5–6) | 23 | 8 | 32 | 40 → 40 |
| Wallet (tokens) | warm | 49 (44–66) | 4 | 29 | 1 (1–24) | 7 (7–9) | 3 (2–6) | 12 (12–13) | 4 (4–6) | 1 | 40 → 40 |
| Tokens2 wallet | cold | 92 (91–93) | 7 (7–8) | 50 | 28 | 4 (4–5) | 2 (2–3) | 16 (16–17) | 3 (3–4) | 23 | 40 → 40 |
| Tokens2 wallet | warm | 29 | 4 | 19 | 0 | 4 | 2 | 10 | 3 | 0 | 40 → 40 |
| Tokens2 history (first page of 25) | cold | 95 | 7 | 50 | 28 | 7 | 3 | 19 | 6 | 23 | 40 → 40 |
| Tokens2 history (first page of 25) | warm | 48 | 4 | 19 | 14 | 7 | 4 | 13 | 6 | 0 | 40 → 40 |
| Home page (www.<root>) | cold | 84 | 5 | 48 | 27 | 2 | 2 | 14 | 2 | 22 | 40 → 40 |
| Home page (www.<root>) | warm | 24 | 3 | 18 | 0 | 2 | 1 | 8 | 2 | 0 | 40 → 40 |
| tokens.<root>/ (the old service's own subdomain) | cold | 5 (5–6) | 3 (3–4) | 0 | 0 | 2 | 0 | 3 | 1 | 0 | 40 → — |
| tokens.<root>/ (the old service's own subdomain) | warm | 5 | 3 | 0 | 0 | 2 | 0 | 3 | 1 | 0 | — → — |
| Contacts / profile | cold | 130 (129–130) | 7 | 66 | 37 | 13 (13–14) | 6 (6–7) | 26 (26–27) | 11 (11–12) | 32 | 40 → 40 |
| Contacts / profile | warm | 77 (76–77) | 5 | 29 | 24 | 13 | 6 (5–6) | 16 | 9 | 1 | 40 → 40 |
| Mail | cold | 128 (128–129) | 7 | 66 | 37 | 12 | 6 (6–7) | 25 | 10 | 32 | 40 → 40 |
| Mail | warm | 70 (68–72) | 4 | 29 | 24 (23–24) | 10 | 3 (2–5) | 14 | 7 | 1 | 40 → 40 |
| Name market | cold | 133 (131–133) | 7 | 66 | 37 | 15 (14–15) | 8 (7–8) | 28 (27–28) | 13 (12–13) | 32 | 40 → 40 |
| Name market | warm | 75 (75–76) | 4 | 29 | 24 | 12 (12–13) | 6 | 16 (16–17) | 9 (9–10) | 1 | 40 → 40 |
| Swap | cold | 133 (133–135) | 7 | 66 | 37 (37–39) | 16 | 7 | 29 | 14 | 32 | 40 → 40 |
| Swap | warm | 80 (57–80) | 4 | 29 | 24 (1–24) | 15 | 8 | 19 | 12 | 1 | 40 → 40 |
| Explorer | cold | 112 (112–113) | 6 (6–7) | 64 | 36 | 3 | 3 | 17 | 3 | 31 | 40 → 40 |
| Explorer | warm | 58 (57–58) | 3 | 27 | 22 | 3 | 3 (2–3) | 9 | 3 | 0 | 40 → 40 |
| Workshop | cold | 84 (84–85) | 5 (5–6) | 48 | 28 | 1 | 2 | 13 | 1 | 23 | 40 → 40 |
| Workshop | warm | 23 | 2 | 19 | 0 | 1 | 1 | 7 | 1 | 0 | 40 → 40 |
| Docs | cold | 33 | 33 | 0 | 0 | 0 | 0 | 7 | 0 | 0 | 40 → — |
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
@  2983 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3298 ms   164 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3480 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3480 ms   150 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3480 ms   153 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
```

**Wallet (tokens)** (10 queries; sockets opened before content: none)

```
@  2985 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3299 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3473 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3473 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3473 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
@  4446 ms   318 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4768 ms   177 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5fmxdw") { nodes { tokenId balance symbol precision account iconHash } } }
@  4958 ms   310 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5fmxdw   
@  5268 ms   312 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5fmxdw") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5580 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
```

**Tokens2 wallet** (4 queries; sockets opened before content: wss://x-events/subscribe at 3735 ms, 2 frames out / 1 in)

```
@  2922 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3237 ms   163 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3404 ms   152 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/chainid                       
@  3404 ms   152 ms  answer       ? B  GET  Fetch from tokens2    tokens2/common/whoami                        
```

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 3213 ms, 2 frames out / 3 in)

```
@   322 ms   151 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2741 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
```

**Contacts / profile** (14 queries; sockets opened before content: none)

```
@  2965 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3280 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3454 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3454 ms   152 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3454 ms   152 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
@  4428 ms   316 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4747 ms   176 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5fmxdw") { nodes { tokenId balance symbol precision account iconHash } } }
@  4929 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5fmxdw   
@  5238 ms   311 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5fmxdw") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5550 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  5707 ms   313 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5fmxdw     
@  6023 ms   175 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6200 ms   160 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5fmxdw") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
@  6384 ms   156 ms  answer      93 B  POST XHR   from supervisor accounts/graphql                             query { getAccount(accountName: "plmx5fmxdw") { accountNum, authService, authSequence } }
```

**Mail** (12 queries; sockets opened before content: none)

```
@  2983 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3297 ms   166 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3474 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3474 ms   151 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3474 ms   153 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
@  4454 ms   318 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4775 ms   177 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5fmxdw") { nodes { tokenId balance symbol precision account iconHash } } }
@  4958 ms   308 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5fmxdw   
@  5267 ms   315 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5fmxdw") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5582 ms   155 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  5741 ms   314 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5fmxdw     
@  6057 ms   176 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
```

**Name market** (15 queries; sockets opened before content: none)

```
@  2976 ms   311 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3292 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3466 ms   153 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3466 ms   153 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3466 ms   155 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
@  4445 ms   317 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4766 ms   176 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5fmxdw") { nodes { tokenId balance symbol precision account iconHash } } }
@  4948 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5fmxdw   
@  5257 ms   317 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5fmxdw") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5574 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  5731 ms   316 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5fmxdw     
@  6050 ms   173 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6226 ms   315 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5fmxdw") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
@  6546 ms   315 ms  answer      47 B  POST XHR   from supervisor namemarket/graphql                           query { marketParams { length enabled } currentPrices { length price } }
@  6864 ms   153 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
```

**Swap** (16 queries; sockets opened before content: none)

```
@  2967 ms   308 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3280 ms   165 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  3453 ms   153 ms  answer       ? B  GET  Fetch from network    network/common/chainid                       
@  3453 ms   153 ms  answer       ? B  GET  Fetch from network    network/common/whoami                        
@  3453 ms   153 ms  answer      25 B  POST Fetch from network    network/proxy/profiles/graphql               {"query":"\n query {\n profile(account: \"plmx5fmxdw\") {\n displayName\n account\n bio\n }\n }\n "}
@  4432 ms   318 ms  answer      24 B  POST XHR   from supervisor tokens/graphql                               query { config { sysTid } }
@  4754 ms   179 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               query { userBalances(user: "plmx5fmxdw") { nodes { tokenId balance symbol precision account iconHash } } }
@  4944 ms   309 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?receiver=plmx5fmxdw   
@  5253 ms   315 ms  answer      38 B  POST XHR   from supervisor chainmail/graphql                            query { getSavedMsgs(receiver:"plmx5fmxdw") { nodes { msgId, receiver, sender, subject, body, datetime } } }
@  5568 ms   154 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  5731 ms   318 ms  answer       ? B  GET  XHR   from supervisor chainmail/api/messages?sender=plmx5fmxdw     
@  6051 ms   175 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  6229 ms   159 ms  answer      37 B  POST XHR   from supervisor tokens/graphql                               { userPending(user: "plmx5fmxdw") { nodes { sharedBal { token { id symbol precision iconHash owner settings { untransferable } } b
@  6391 ms   161 ms  answer      38 B  POST XHR   from supervisor tokens/graphql                               { userTokensWithActivity(user: "plmx5fmxdw") { id symbol precision iconHash owner settings { untransferable } } }
@  6554 ms   176 ms  answer      58 B  POST XHR   from supervisor tokens/graphql                               { userSettings(user: "plmx5fmxdw") { settings { autoDebit } } }
@  6743 ms   306 ms  answer      34 B  POST XHR   from supervisor token-swap/graphql                            { allPools { nodes { liquidityToken liquidityTokenSupply adminNft reserveA { poolId tokenId feePpm balance symbol iconHash } 
```

**Explorer** (3 queries; sockets opened before content: none)

```
@  2971 ms   307 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
@  3283 ms   164 ms  answer      34 B  POST XHR   from supervisor branding/graphql                             query { networkName }
@  4114 ms   493 ms  answer  140235 B  POST XHR   from supervisor explorer/graphql                             { blocks(last: 300) { pageInfo { hasPreviousPage hasNextPage startCursor endCursor } edges { cursor node { id header { previous bl
```

**Workshop** (1 queries; sockets opened before content: none)

```
@  2611 ms   310 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5fmxdw"]) { accountNum, authService } }
```


What "first chain content" is on each page:

- Sign-in page (`supervisor.headbase.localhost:8624/sign-in.html?app=network&path=/`): form usable (name field shown and enabled)
- Signed-out app visit → sign-in (`network.headbase.localhost:8624/`): redirected, sign-in form usable
- Home / dashboard (`network.headbase.localhost:8624/`): the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle
- Wallet (tokens) (`network.headbase.localhost:8624/tokens`): the account's balances (or their empty state)
- Tokens2 wallet (`tokens2.headbase.localhost:8624/`): the account's balances (a row per token, or the empty state)
- Tokens2 history (first page of 25) (`tokens2.headbase.localhost:8624/history`): the first page of history rows (or the empty state)
- Home page (www.<root>) (`www.headbase.localhost:8624/`): the Tokens card filled in by the tokens2 plugin (the account's balances)
- tokens.<root>/ (the old service's own subdomain) (`tokens.headbase.localhost:8624/`): LCP of whatever the service's subdomain serves (it has no wallet page)
- Contacts / profile (`network.headbase.localhost:8624/contacts`): contact list (device data read through the supervisor; not chain data)
- Mail (`network.headbase.localhost:8624/chainmail`): conversation list (or its empty state)
- Name market (`network.headbase.localhost:8624/account-marketplace`): market state (or 'purchases are disabled')
- Swap (`network.headbase.localhost:8624/tokens/swap`): liquidity pools (or their empty state)
- Explorer (`explorer.headbase.localhost:8624/`): head block number
- Workshop (`workshop.headbase.localhost:8624/`): signed-in state from the supervisor (the app list is empty on a new account)
- Docs (`docs.headbase.localhost:8624/`): static page: LCP

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Swap** — 7.06 s, 133 requests in 29 waves before the content (32 .wasm files in the whole load)

```
@     2 ms    1  swap@network
@   160 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   328 ms    1  common-lib.js@network
@   546 ms    2  supervisor@supervisor network_logo@network
@   702 ms    7  main-MehJUsU7.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   858 ms    1  common-lib.js@supervisor
@  1017 ms    3  preflight:branding chainid@supervisor gql:branding
@  1326 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1661 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1984 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2298 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2649 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2967 ms    2  gql:accounts preflight:accounts
@  3280 ms    1  gql:branding
@  3453 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3608 ms    1  plmx5fmxdw@network
@  3771 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4099 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4432 ms    2  gql:tokens preflight:tokens
@  4754 ms    1  gql:tokens
@  4944 ms    2  messages@chainmail preflight:chainmail
@  5253 ms    2  gql:chainmail preflight:chainmail
@  5568 ms    1  gql:accounts
@  5731 ms    2  messages@chainmail preflight:chainmail
@  6051 ms    1  gql:branding
@  6229 ms    1  gql:tokens
@  6391 ms    1  gql:tokens
@  6554 ms    1  gql:tokens
@  6743 ms    2  gql:token-swap preflight:token-swap
```

**Name market** — 7.03 s, 133 requests in 28 waves before the content (32 .wasm files in the whole load)

```
@     2 ms    1  account-marketplace@network
@   158 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   326 ms    1  common-lib.js@network
@   543 ms    2  supervisor@supervisor network_logo@network
@   699 ms    7  main-MehJUsU7.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   855 ms    1  common-lib.js@supervisor
@  1015 ms    3  preflight:branding chainid@supervisor gql:branding
@  1323 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1664 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1988 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2303 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2657 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2976 ms    2  gql:accounts preflight:accounts
@  3292 ms    1  gql:branding
@  3466 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3620 ms    1  plmx5fmxdw@network
@  3786 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4112 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4445 ms    2  gql:tokens preflight:tokens
@  4766 ms    1  gql:tokens
@  4948 ms    2  messages@chainmail preflight:chainmail
@  5257 ms    2  gql:chainmail preflight:chainmail
@  5574 ms    1  gql:accounts
@  5731 ms    2  messages@chainmail preflight:chainmail
@  6050 ms    1  gql:branding
@  6226 ms    2  gql:tokens preflight:tokens
@  6546 ms    2  gql:namemarket preflight:namemarket
@  6864 ms    1  gql:tokens
```

**Contacts / profile** — 6.54 s, 130 requests in 27 waves before the content (32 .wasm files in the whole load)

```
@     3 ms    1  contacts@network
@   160 ms    3  index-Cpn5hwsc.js@network vendor-oFIhCgHA.js@network style-AgyV-iFx.css@network
@   328 ms    1  common-lib.js@network
@   547 ms    2  supervisor@supervisor network_logo@network
@   703 ms    7  main-MehJUsU7.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   858 ms    1  common-lib.js@supervisor
@  1015 ms    3  preflight:branding chainid@supervisor gql:branding
@  1322 ms   28  preflight:dyn-ld×5 preflight:accounts×2 gql:dyn-ld×5 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata wasm:webcrypto preflight:host×3 preflight:transact×2 preflight:clientdata preflight:webcrypto
@  1658 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1984 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  2295 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2647 ms    3  gql:dyn-ld wasm:branding preflight:branding
@  2965 ms    2  gql:accounts preflight:accounts
@  3280 ms    1  gql:branding
@  3454 ms    6  chainid@network whoami@network gql:network gql:dyn-ld wasm:network preflight:network
@  3608 ms    1  plmx5fmxdw@network
@  3772 ms   18  gql:dyn-ld×6 wasm:profiles wasm:namemarket wasm:tokens wasm:chainmail wasm:invite wasm:token-swap preflight:profiles preflight:namemarket preflight:tokens preflight:chainmail preflight:invite preflight:token-swap
@  4096 ms    6  gql:dyn-ld×2 wasm:credential wasm:base64 preflight:credential preflight:base64
@  4428 ms    2  gql:tokens preflight:tokens
@  4747 ms    1  gql:tokens
@  4929 ms    2  messages@chainmail preflight:chainmail
@  5238 ms    2  gql:chainmail preflight:chainmail
@  5550 ms    1  gql:accounts
@  5707 ms    2  messages@chainmail preflight:chainmail
@  6023 ms    1  gql:branding
@  6200 ms    1  gql:tokens
@  6384 ms    1  gql:accounts
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
