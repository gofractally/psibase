# Page load: https://vaultperf.localhost:8641 (local node)

- node commit: `bb479dee7`; script commit: `bb479dee7`; date: 2026-12-02T09:15:57.341Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 76% before the run; Chromium 159.0.8154.6, headless
- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**
- 1-minute load average at the start of each profile: desktop 22.12 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 3 or more (up to 5 s). At their starts it was: desktop 16.34–134, median 27.72; 12 of 12 started at 3 or more after waiting. Share of the CPU idle while they ran: desktop 0–70%, median 26% (each load has both figures in the JSON)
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
| Sign-up: starting click → home page's first chain content | **15.16 (14.42–15.42)** | 15.42 | 10.66 (9.88–10.70) | 0.07 (0.07–0.09) | 0.15 (0.15–0.16) | 0.38 (0.37–0.38) | 3.94 (3.90–4.09) | 23.65 (23.12–23.93) | 213 (209–214) / 59 (58–59) | 6 | 1 / 0 |
| Log-in: "Log in" click → home page's first chain content | **12.86 (12.85–13.48)** | 13.48 | 8.67 (8.63–8.71) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 0.36 (0.36–0.37) | 3.82 (3.79–4.50) | 21.60 (21.57–21.63) [2/3] | 199 (198–199) / 54 (53–54) | 6 | 0 / 1 |

Sign-in order found on this target: **provider-first**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): signup none (the click comes first); login 473 (467–475) ms.

**Sign-up: starting click → home page's first chain content** — the run nearest the median (15.16 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    658 ms  sign-in          supervisor/sign-in.html                                      4 / 2
@   658 ms     73 ms  provider         http://127.0.0.1:9911/authorize                              2 / 1
@   731 ms      2 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   733 ms    154 ms  sign-up service  x-signup/oauth/callback                                      1 / 1
@   887 ms   2051 ms  sign-in          supervisor/sign-in.html                                      11 / 8
@  2938 ms    376 ms  vault            vault/passkey.html                                           6 / 2
@  3314 ms   7950 ms  sign-in          supervisor/sign-in.html                                      103 / 28
@ 11264 ms    162 ms  app              network/common/accept-session                                1 / 1
@ 11426 ms   3735 ms  app              network/                                                     84 / 16
pressed: @681 provider's page: name typed, approved; @2731 name confirmed (#acct-create)
```

**Log-in: "Log in" click → home page's first chain content** — the run nearest the median (12.86 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    192 ms  sign-in          supervisor/sign-in.html                                      1 / 1
@   192 ms    361 ms  vault            vault/passkey.html                                           6 / 2
@   553 ms   8521 ms  sign-in          supervisor/sign-in.html                                      107 / 34
@  9074 ms    165 ms  app              network/common/accept-session                                1 / 1
@  9239 ms   3625 ms  app              network/                                                     84 / 16
pressed: nothing after the first click
```

| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |
|---|---|---|---|---|---|---|---|---|
| Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent | 3.58 (3.39–4.21) | **5.01 (4.29–5.35)** | 5.35 | **4.50 (4.45–4.53)** | 4.53 | 15 / 15 | 3 / 0 | 0 / 0 |

Frames in the tab before the first transfer: tokens2, supervisor; after it: tokens2, supervisor, vault.

**The first transfer** of the run nearest the median (5.01 s), wave by wave:

```
@   250 ms    1  gql:tokens2
@   486 ms    2  gql:vserver preflight:vserver
@   850 ms    1  gql:tokens2
@  1025 ms    1  gql:vserver
@  1188 ms    1  gql:accounts
@  1351 ms    2  gql:auth-sig preflight:auth-sig
@  1676 ms    2  head@transact preflight:transact
@  2098 ms    1  frame.html@vault
@  2349 ms    1  frame-CObHlb0u.js@vault
@  2808 ms    1  worker-Ubbh7VkD.js@vault
@  3160 ms    2  push_transaction@transact preflight:transact
```

**The second transfer** of the run nearest the median (4.45 s), wave by wave:

```
@   191 ms    2  gql:accounts preflight:accounts
@   658 ms    2  gql:tokens2 preflight:tokens2
@  1031 ms    2  preflight:vserver gql:vserver
@  1389 ms    1  gql:tokens2
@  1528 ms    1  gql:vserver
@  1691 ms    1  gql:accounts
@  1853 ms    2  gql:auth-sig preflight:auth-sig
@  2179 ms    2  head@transact preflight:transact
@  2603 ms    2  push_transaction@transact preflight:transact
```

**Bitcoin wallet (btcwallet.<root>)**

| State of the vault | What is timed | Median (min–max) | Worst | of it on the vault's page |
|---|---|---|---|---|
| as sign-up left it (first visit) | no card was shown: the vault made at sign-up was unlocked and the wallet came up at once | | | |
| unlocked (within 12 hours of the passkey's last use) | navigation, HTTP cache empty → the wallet on screen | **2.75 (2.74–2.78)** | 2.78 | no visit; 3 requests to the vault's origin (its frame) |
| unlocked | … → its Wasm library (723 KB) in | 3.15 (3.11–3.19) | 3.19 | |
| unlocked | … → network idle | — | — | |
| locked (the 12 hours over) | navigation, HTTP cache empty → the card "Unlock your vault" | 2.75 (2.75–2.80) | 2.80 | |
| locked | click on "Unlock with your passkey" → the wallet on screen (passkey used 1×) | 2.98 (2.98–3.00) | 3.00 | 0.36 (0.36–0.36) |
| locked | the two together | **5.74 (5.73–5.81)** | 5.81 | |

Unlocked load: 56 (55–56) requests in 12 waves, 930 KB before the wallet was on screen; passkey used 0× during it.

The unlocked load nearest the median (2.75 s), wave by wave (frames in the tab afterwards: btcwallet, supervisor, vault):

```
@     3 ms    1  btcwallet@btcwallet
@   165 ms    3  index-BOYK75Qe.js@btcwallet vendor-3DZ3kALc.js@btcwallet style-Db1qhOKR.css@btcwallet
@   325 ms    1  common-lib.js@btcwallet
@   489 ms    2  supervisor@supervisor favicon.ico@btcwallet
@   647 ms   10  main-BdjMO3pv.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-CKcblQdy.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor common-lib.js@supervisor inde
@   957 ms    3  preflight:branding chainid@supervisor gql:branding
@  1263 ms   26  preflight:sites preflight:dyn-ld×12 plugin-hashes@sites gql:dyn-ld×12
@  1773 ms    2  gql:accounts preflight:accounts
@  2093 ms    3  chainid@btcwallet whoami@btcwallet frame.html@vault
@  2248 ms    2  pfmx5xacdx@btcwallet frame-CObHlb0u.js@vault
@  2416 ms    1  worker-Ubbh7VkD.js@vault
@  2739 ms    2  fee-estimates@blockstream fee-estimates@mempool
```

The same run's unlock, after the click, step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms     20 ms  app              btcwallet/                                                   0 / 0
@    20 ms    316 ms  sign-in          supervisor/sign-in.html                                      3 / 2
@   336 ms    358 ms  vault            vault/passkey.html                                           6 / 2
@   694 ms   2287 ms  app              btcwallet/                                                   42 / 10
pressed: nothing after the click
```

Requests to hosts outside the target during that unlocked load (blocked hosts fail at once, nothing is sent): GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED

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
