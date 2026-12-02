# Page load: https://wwwfast.localhost:8627 (local node)

- node commit: `4f66bf883+frame`; script commit: `4f66bf883`; date: 2026-12-02T04:33:21.803Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 71% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 16.31 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 300 s). At their starts it was: desktop 7.65–23.76, median 11.96; 15 of 15 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 20–67%, median 60% (each load has both figures in the JSON)
- account: `plmx5mrq84` (signed up by this script: a new account); sign-in order of this target: provider-first; prepared-plugin cache of a cold context: seeded
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | **2.96 (2.95–2.96)** | 2.79 (2.79–2.80) | 2.77 (2.76–2.77) | 79 / 2874 / 11 | **1.40 (1.38–1.42)** | 1.23 (1.22–1.25) | 1.20 (1.19–1.22) | 22 / 15 / 6 |

### Pages that paint a static shell first

Seconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.

| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |
|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | **0.19 (0.18–0.21)** | 2.93 (2.92–2.94) | 2.96 (2.95–2.96) | 6 (6–6) / 239.9 / 2 (2–2) | 4 (4–4) | 2 (2–2) |
| Home page (www.<root>) | warm | **0.19 (0.18–0.19)** | 1.36 (1.36–1.39) | 1.40 (1.38–1.42) | 4 (4–4) / 2.7 / 2 (2–2) | 2 (2–2) | 2 (2–2) |

Home page (www.<root>), a cold load's requests before the first paint: www@www 15206 B; index-CBONWLXO.js@www 2346 B; home-B1LPkiP0.js@www 6474 B; common-lib.js@www 219951 B; supervisor@supervisor 1328 B; whoami@www 363 B

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Home page (www.<root>) | cold | 79 | 4 | 46 | 25 | 2 | 2 | 11 | 2 | 21 | 39 → 39 |
| Home page (www.<root>) | warm | 22 | 2 | 17 | 0 | 2 | 1 | 6 | 2 | 0 | 39 → 39 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**Home page (www.<root>)** (2 queries; sockets opened before content: wss://x-events/subscribe at 2772 ms, 2 frames out / 3 in)

```
@   170 ms   154 ms  answer       ? B  GET  Fetch from www        www/common/whoami                            
@  2301 ms   309 ms  answer      79 B  POST XHR   from supervisor accounts/graphql                             query { getAccounts(accountNames: ["plmx5mrq84"]) { accountNum, authService } }
```


### Flows

Seconds, median (min–max) of 3 runs, each in a new browser context, through the same delay as the pages. **Machine time**: the passkey is a virtual authenticator that answers at once and every button is pressed the moment it is usable; a person adds reading, typing and a touch at each passkey prompt. A step is the time from one top-level document being asked for to the next, and belongs to the origin of that document.

| Flow | Total | Worst | on the sign-in pages | on the provider's page | sign-up service's callback | on the vault's page | the app, to its content | then network idle | requests / waves | requests on the vault's page | passkey made / used |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Sign-up: starting click → home page's first chain content | **16.98 (16.88–17.35)** | 17.35 | 11.85 (11.79–12.13) | 0.10 (0.08–0.10) | 0.15 (0.15–0.15) | 0.96 (0.96–0.98) | 3.92 (3.89–3.98) | 25.45 (25.42–26.19) | 214 (213–215) / 69 | 9 | 1 / 0 |
| Log-in: "Log in" click → home page's first chain content | **13.71 (13.70–13.75)** | 13.75 | 9.23 (9.22–9.24) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 0.65 (0.65–0.66) | 3.82 (3.82–3.86) | 22.28 (22.17–22.41) | 199 / 60 | 7 | 0 / 1 |

Sign-in order found on this target: **provider-first**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): signup none (the click comes first); login 471 (470–474) ms.

**Sign-up: starting click → home page's first chain content** — the run nearest the median (16.98 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    656 ms  sign-in          supervisor/sign-in.html                                      4 / 2
@   656 ms     95 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   751 ms      1 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   752 ms    155 ms  sign-up service  x-signup/oauth/callback                                      1 / 1
@   907 ms   2016 ms  sign-in          supervisor/sign-in.html                                      11 / 8
@  2923 ms    959 ms  vault            vault/passkey.html                                           9 / 6
@  3882 ms   9180 ms  sign-in          supervisor/sign-in.html                                      102 / 34
@ 13062 ms    167 ms  app              network/common/accept-session                                1 / 1
@ 13229 ms   3751 ms  app              network/                                                     83 / 16
pressed: @683 provider's page: name typed, approved; @2734 name confirmed (#acct-create)
```

**Log-in: "Log in" click → home page's first chain content** — the run nearest the median (13.71 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    191 ms  sign-in          supervisor/sign-in.html                                      1 / 1
@   191 ms    650 ms  vault            vault/passkey.html                                           7 / 4
@   841 ms   9051 ms  sign-in          supervisor/sign-in.html                                      106 / 38
@  9892 ms    163 ms  app              network/common/accept-session                                1 / 1
@ 10055 ms   3656 ms  app              network/                                                     84 / 16
pressed: nothing after the first click
```

| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |
|---|---|---|---|---|---|---|---|---|
| Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent | 2.88 (2.88–3.21) | **5.22 (4.69–5.52)** | 5.52 | **3.46 (3.46–3.47) [2/3]** | 3.47 | 22 / 15 | 5 / 0 | 0 / 0 |

Frames in the tab before the first transfer: tokens2, supervisor; after it: tokens2, supervisor, vault.

**The first transfer** of the run nearest the median (5.22 s), wave by wave:

```
@    62 ms    1  gql:tokens2
@   232 ms    2  gql:vserver preflight:vserver
@   545 ms    1  gql:tokens2
@   701 ms    1  gql:vserver
@   860 ms    1  gql:accounts
@  1018 ms    2  gql:auth-sig preflight:auth-sig
@  1331 ms    2  head@transact preflight:transact
@  1648 ms    1  frame.html@vault
@  1805 ms    2  frame-i9nBpSH8.js@vault style-CA5xRoLn.css@vault
@  1959 ms    1  preload-helper-2LWRYvkK.@vault
@  2111 ms    1  worker-DNyt-Qvz.js@vault
@  2458 ms    1  gql:tokens2
@  2617 ms    1  gql:vserver
@  2770 ms    1  gql:tokens2
@  2926 ms    1  gql:vserver
@  3083 ms    1  gql:accounts
@  3260 ms    2  push_transaction@transact preflight:transact
```

**The second transfer** of the run nearest the median (3.47 s), wave by wave:

```
@    60 ms    2  gql:accounts preflight:accounts
@   375 ms    2  gql:tokens2 preflight:tokens2
@   691 ms    2  gql:vserver preflight:vserver
@  1001 ms    1  gql:tokens2
@  1157 ms    1  gql:vserver
@  1314 ms    1  gql:accounts
@  1472 ms    2  gql:auth-sig preflight:auth-sig
@  1784 ms    2  head@transact preflight:transact
@  2119 ms    2  push_transaction@transact preflight:transact
```

**Bitcoin wallet (btcwallet.<root>)**

| State of the vault | What is timed | Median (min–max) | Worst | of it on the vault's page |
|---|---|---|---|---|
| as sign-up left it (first visit) | no card was shown: the vault made at sign-up was unlocked and the wallet came up at once | | | |
| unlocked (within 12 hours of the passkey's last use) | navigation, HTTP cache empty → the wallet on screen | **2.90 (2.90–2.94)** | 2.94 | no visit; 5 requests to the vault's origin (its frame) |
| unlocked | … → its Wasm library (723 KB) in | 3.30 (3.29–3.35) | 3.35 | |
| unlocked | … → network idle | — | — | |
| locked (the 12 hours over) | navigation, HTTP cache empty → the card "Unlock your vault" | 2.91 (2.90–2.91) | 2.91 | |
| locked | click on "Unlock with your passkey" → the wallet on screen (passkey used 1×) | 3.58 (3.57–3.59) | 3.59 | 0.80 (0.79–0.80) |
| locked | the two together | **6.49 (6.47–6.49)** | 6.49 | |

Unlocked load: 55 (55–56) requests in 14 waves, 848 KB before the wallet was on screen; passkey used 0× during it.

The unlocked load nearest the median (2.90 s), wave by wave (frames in the tab afterwards: btcwallet, supervisor, vault):

```
@     3 ms    1  btcwallet@btcwallet
@   164 ms    3  index-BOYK75Qe.js@btcwallet vendor-3DZ3kALc.js@btcwallet style-Db1qhOKR.css@btcwallet
@   324 ms    1  common-lib.js@btcwallet
@   489 ms    2  supervisor@supervisor favicon.ico@btcwallet
@   645 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   801 ms    1  common-lib.js@supervisor
@   957 ms    3  preflight:branding chainid@supervisor gql:branding
@  1264 ms   26  preflight:sites preflight:dyn-ld×12 plugin-hashes@sites gql:dyn-ld×12
@  1773 ms    2  gql:accounts preflight:accounts
@  2096 ms    3  chainid@btcwallet whoami@btcwallet frame.html@vault
@  2249 ms    3  pfmx5pt3t2@btcwallet frame-i9nBpSH8.js@vault style-CA5xRoLn.css@vault
@  2417 ms    1  preload-helper-2LWRYvkK.@vault
@  2574 ms    1  worker-DNyt-Qvz.js@vault
@  2894 ms    1  fee-estimates@blockstream
```

The same run's unlock, after the click, step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms     30 ms  app              btcwallet/                                                   0 / 0
@    30 ms    469 ms  sign-in          supervisor/sign-in.html                                      3 / 3
@   499 ms    801 ms  vault            vault/passkey.html                                           6 / 5
@  1300 ms   2279 ms  app              btcwallet/                                                   41 / 10
pressed: nothing after the click
```

Requests to hosts outside the target during that unlocked load (blocked hosts fail at once, nothing is sent): GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED

Runs that did not complete: transfer: second transfer not sent: ? network Wallet Activity Issue Settings Live pfmx5pclho 1 token Nothing is waiting for you YOUR TOKENS P PSI Token #1 99.0000 121.9977 held by vserver TOKENS YOU ISSUE Create a token Send They may ne

What each flow is:

- Sign-up: starting click → home page's first chain content: a new visitor (empty browser) on the first screen; name-first: the name is typed, then the clock starts at "Sign up"; provider-first: the clock starts at the provider's button, and the name is confirmed on the way. Ends at the home page's first chain content (the hero heading).
- Log-in: "Log in" click → home page's first chain content: an account made a moment before in the same tab (untimed), after which everything the browser holds of the network is deleted (cookies, storage of every origin, HTTP cache) and only the passkey is left, as on a new device the passkey has been synced to. The name is typed on the first screen; the clock starts at "Log in". Ends at the home page's first chain content.
- Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent: an account made a moment before in the same tab (untimed; it starts with 100 of the network's token) enters tokens2; the HTTP cache is emptied and tokens2.<root>/send loaded (first column) and left to go idle; 1 token to prod; the clock runs from the click on "Send" to the wallet moving to the token's screen, which it does when the plugin's call has returned (the transaction was accepted). Then back to the form and the same again at once.
- Bitcoin wallet (btcwallet.<root>): an account made a moment before in the same tab (untimed) enters the wallet. First visit: the card "Set up your wallet"; from the click on its button, through the vault's page, to the wallet's overview (Balance, Receive, Send) on screen. Then, the vault unlocked (it stays so for 12 hours): the HTTP cache is emptied and the wallet loaded, navigation → overview on screen, and when its Wasm library had arrived. Then, the vault locked as when the 12 hours have run out (its unlocked cache deleted from the vault's own IndexedDB): HTTP cache emptied, load → the card "Unlock your vault", and from the click on its button to the overview. The wallet's public Esplora servers are blocked, so no balance arrives.

What "first chain content" is on each page:

- Home page (www.<root>) (`www.wwwfast.localhost:8627/`): the Tokens card filled in by the tokens2 plugin (the account's balances)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**Home page (www.<root>)** — 2.96 s, 79 requests in 11 waves before the content (21 .wasm files in the whole load)

```
@     2 ms    1  www@www
@   169 ms    5  index-CBONWLXO.js@www home-B1LPkiP0.js@www common-lib.js@www supervisor@supervisor whoami@www
@   327 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   482 ms    1  common-lib.js@supervisor
@   642 ms    3  preflight:branding chainid@supervisor gql:branding
@   950 ms   24  preflight:dyn-ld×4 preflight:accounts×2 gql:dyn-ld×4 wasm:accounts×2 wasm:host×3 wasm:transact×2 wasm:clientdata preflight:host×3 preflight:transact×2 preflight:clientdata
@  1292 ms   19  gql:dyn-ld×3 wasm:host×5 wasm:perms wasm:auth-sig wasm:vserver preflight:host×5 preflight:perms preflight:auth-sig preflight:vserver
@  1621 ms    6  gql:dyn-ld×2 wasm:aes wasm:tokens2 preflight:aes preflight:tokens2
@  1936 ms    9  gql:dyn-ld×3 wasm:kdf wasm:sites wasm:nft preflight:kdf preflight:sites preflight:nft
@  2301 ms    2  gql:accounts preflight:accounts
@  2615 ms    2  index-CrePn-hH.js@supervisor account-number-3yxeT-Qy.@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
