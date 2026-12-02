# Page load: https://vaultperf.localhost:8641 (local node)

- node commit: `bb479dee7`; script commit: `bb479dee7`; date: 2026-12-02T09:01:43.369Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 23% before the run; Chromium 159.0.8154.6, headless
- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**
- 1-minute load average at the start of each profile: desktop 64.15 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 5 s). At their starts it was: desktop 14.65–151.83, median 79.98; 12 of 12 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 0–57%, median 12.5% (each load has both figures in the JSON)
- hosts made unresolvable in the browser (nothing was sent to them): mempool.space, blockstream.info
- 3 cold and 3 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.


### Flows

Seconds, median (min–max) of 3 runs, each in a new browser context, through the same delay as the pages. **Machine time**: the passkey is a virtual authenticator that answers at once and every button is pressed the moment it is usable; a person adds reading, typing and a touch at each passkey prompt. A step is the time from one top-level document being asked for to the next, and belongs to the origin of that document.

| Flow | Total | Worst | on the sign-in pages | on the provider's page | sign-up service's callback | on the vault's page | the app, to its content | then network idle | requests / waves | requests on the vault's page | passkey made / used |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Sign-up: starting click → home page's first chain content | **17.06 (16.56–17.11)** | 17.11 | 11.66 (11.31–11.86) | 0.09 (0.09–0.12) | 0.15 (0.15–0.16) | 0.98 (0.98–1.01) | 4.03 (4.02–4.13) | 27.27 (27.11–27.40) | 215 (214–217) / 67 (67–68) | 9 | 1 / 0 |
| Log-in: "Log in" click → home page's first chain content | **14.26 (13.90–14.27)** | 14.27 | 9.47 (9.29–9.52) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 0.68 (0.66–0.68) | 4.07 (3.94–4.11) | 24.23 (22.72–26.24) | 201 / 59 | 7 | 0 / 1 |

Sign-in order found on this target: **provider-first**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): signup none (the click comes first); login 466 (464–474) ms.

**Sign-up: starting click → home page's first chain content** — the run nearest the median (17.06 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    673 ms  sign-in          supervisor/sign-in.html                                      4 / 2
@   673 ms    114 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   787 ms      1 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   788 ms    155 ms  sign-up service  x-signup/oauth/callback                                      1 / 1
@   943 ms   2046 ms  sign-in          supervisor/sign-in.html                                      11 / 8
@  2989 ms   1009 ms  vault            vault/passkey.html                                           9 / 6
@  3998 ms   8938 ms  sign-in          supervisor/sign-in.html                                      103 / 32
@ 12936 ms    166 ms  app              network/common/accept-session                                1 / 1
@ 13102 ms   3961 ms  app              network/                                                     83 / 16
pressed: @701 provider's page: name typed, approved; @2770 name confirmed (#acct-create)
```

**Log-in: "Log in" click → home page's first chain content** — the run nearest the median (14.26 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    194 ms  sign-in          supervisor/sign-in.html                                      1 / 1
@   194 ms    680 ms  vault            vault/passkey.html                                           7 / 4
@   874 ms   9321 ms  sign-in          supervisor/sign-in.html                                      108 / 37
@ 10195 ms    175 ms  app              network/common/accept-session                                1 / 1
@ 10370 ms   3894 ms  app              network/                                                     84 / 16
pressed: nothing after the first click
```

| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |
|---|---|---|---|---|---|---|---|---|
| Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent | 2.91 (2.63–2.92) | **4.74 (4.66–5.17)** | 5.17 | **3.47 (3.46–3.47) [2/3]** | 3.47 | 22 / 15 | 5 / 0 | 0 / 0 |

Frames in the tab before the first transfer: tokens2, supervisor; after it: tokens2, supervisor, vault.

**The first transfer** of the run nearest the median (4.74 s), wave by wave:

```
@    54 ms    1  gql:tokens2
@   222 ms    2  gql:vserver preflight:vserver
@   536 ms    1  gql:tokens2
@   693 ms    1  gql:vserver
@   851 ms    1  gql:accounts
@  1009 ms    2  gql:auth-sig preflight:auth-sig
@  1322 ms    2  head@transact preflight:transact
@  1639 ms    1  frame.html@vault
@  1797 ms    2  frame-CqxC75rC.js@vault style-CA5xRoLn.css@vault
@  1952 ms    1  preload-helper-2LWRYvkK.@vault
@  2104 ms    1  worker-DNyt-Qvz.js@vault
@  2453 ms    1  gql:tokens2
@  2611 ms    1  gql:vserver
@  2767 ms    1  gql:tokens2
@  2923 ms    1  gql:vserver
@  3078 ms    1  gql:accounts
@  3257 ms    2  push_transaction@transact preflight:transact
```

**The second transfer** of the run nearest the median (3.47 s), wave by wave:

```
@    48 ms    2  gql:accounts preflight:accounts
@   379 ms    2  gql:tokens2 preflight:tokens2
@   689 ms    2  gql:vserver preflight:vserver
@  1001 ms    1  gql:tokens2
@  1158 ms    1  gql:vserver
@  1315 ms    1  gql:accounts
@  1488 ms    2  gql:auth-sig preflight:auth-sig
@  1797 ms    2  head@transact preflight:transact
@  2155 ms    2  push_transaction@transact preflight:transact
```

**Bitcoin wallet (btcwallet.<root>)**

| State of the vault | What is timed | Median (min–max) | Worst | of it on the vault's page |
|---|---|---|---|---|
| as sign-up left it (first visit) | no card was shown: the vault made at sign-up was unlocked and the wallet came up at once | | | |
| unlocked (within 12 hours of the passkey's last use) | navigation, HTTP cache empty → the wallet on screen | **2.92 (2.89–3.00)** | 3.00 | no visit; 5 requests to the vault's origin (its frame) |
| unlocked | … → its Wasm library (723 KB) in | 3.30 (3.29–3.42) | 3.42 | |
| unlocked | … → network idle | — | — | |
| locked (the 12 hours over) | navigation, HTTP cache empty → the card "Unlock your vault" | 2.93 (2.92–2.94) | 2.94 | |
| locked | click on "Unlock with your passkey" → the wallet on screen (passkey used 1×) | 3.47 (3.43–3.48) | 3.48 | 0.80 (0.80–0.83) |
| locked | the two together | **6.39 (6.36–6.41)** | 6.41 | |

Unlocked load: 57 (57–58) requests in 13 waves, 933 KB before the wallet was on screen; passkey used 0× during it.

The unlocked load nearest the median (2.92 s), wave by wave (frames in the tab afterwards: btcwallet, supervisor, vault):

```
@     2 ms    1  btcwallet@btcwallet
@   169 ms    3  index-BOYK75Qe.js@btcwallet vendor-3DZ3kALc.js@btcwallet style-Db1qhOKR.css@btcwallet
@   330 ms    1  common-lib.js@btcwallet
@   495 ms    2  supervisor@supervisor favicon.ico@btcwallet
@   651 ms   10  main-BaIZkMbZ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor common-lib.js@supervisor inde
@   963 ms    3  preflight:branding chainid@supervisor gql:branding
@  1271 ms   26  preflight:sites preflight:dyn-ld×12 plugin-hashes@sites gql:dyn-ld×12
@  1790 ms    2  gql:accounts preflight:accounts
@  2110 ms    3  chainid@btcwallet whoami@btcwallet frame.html@vault
@  2263 ms    3  pfmx5wsthd@btcwallet frame-CqxC75rC.js@vault style-CA5xRoLn.css@vault
@  2432 ms    1  preload-helper-2LWRYvkK.@vault
@  2585 ms    1  worker-DNyt-Qvz.js@vault
@  2904 ms    2  fee-estimates@blockstream fee-estimates@mempool
```

The same run's unlock, after the click, step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms     32 ms  app              btcwallet/                                                   0 / 0
@    32 ms    318 ms  sign-in          supervisor/sign-in.html                                      3 / 2
@   350 ms    799 ms  vault            vault/passkey.html                                           6 / 5
@  1149 ms   2326 ms  app              btcwallet/                                                   41 / 10
pressed: nothing after the click
```

Requests to hosts outside the target during that unlocked load (blocked hosts fail at once, nothing is sent): GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED

Runs that did not complete: transfer: second transfer not sent: ? network Wallet Activity Issue Settings Live pfmx5wj98t 1 token Nothing is waiting for you YOUR TOKENS P PSI Token #1 99.0000 122.0227 held by vserver TOKENS YOU ISSUE Create a token Send They may ne

What each flow is:

- Sign-up: starting click → home page's first chain content: a new visitor (empty browser) on the first screen; name-first: the name is typed, then the clock starts at "Sign up"; provider-first: the clock starts at the provider's button, and the name is confirmed on the way. Ends at the home page's first chain content (the hero heading).
- Log-in: "Log in" click → home page's first chain content: an account made a moment before in the same tab (untimed), after which everything the browser holds of the network is deleted (cookies, storage of every origin, HTTP cache) and only the passkey is left, as on a new device the passkey has been synced to. The name is typed on the first screen; the clock starts at "Log in". Ends at the home page's first chain content.
- Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent: an account made a moment before in the same tab (untimed; it starts with 100 of the network's token) enters tokens2; the HTTP cache is emptied and tokens2.<root>/send loaded (first column) and left to go idle; 1 token to prod; the clock runs from the click on "Send" to the wallet moving to the token's screen, which it does when the plugin's call has returned (the transaction was accepted). Then back to the form and the same again at once.
- Bitcoin wallet (btcwallet.<root>): an account made a moment before in the same tab (untimed) enters the wallet. First visit: the card "Set up your wallet"; from the click on its button, through the vault's page, to the wallet's overview (Balance, Receive, Send) on screen. Then, the vault unlocked (it stays so for 12 hours): the HTTP cache is emptied and the wallet loaded, navigation → overview on screen, and when its Wasm library had arrived. Then, the vault locked as when the 12 hours have run out (its unlocked cache deleted from the vault's own IndexedDB): HTTP cache emptied, load → the card "Unlock your vault", and from the click on its button to the overview. The wallet's public Esplora servers are blocked, so no balance arrives.

What "first chain content" is on each page:


### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
