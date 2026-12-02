# Page load: https://vaultpl.localhost:8626 (local node)

- node commit: `d6ea05987`; script commit: `da7179411`; date: 2026-12-02T02:02:06.403Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 85% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 8.07 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 30 s). At their starts it was: desktop 6.4–11.93, median 7.93; 0 of 12 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 78–82%, median 80% (each load has both figures in the JSON)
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
| Sign-up: starting click → home page's first chain content | **16.18 (16.18–16.18)** | 16.18 | 11.11 (11.11–11.12) | 0.08 (0.08–0.08) | 0.15 (0.15–0.15) | 0.96 (0.95–0.96) | 3.88 (3.87–3.88) | — | 214 (212–215) / 68 | 9 | 1 / 0 |
| Log-in: "Log in" click → home page's first chain content | **13.75 (13.73–13.77)** | 13.77 | 9.29 (9.28–9.31) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 0.65 (0.65–0.65) | 3.81 (3.81–3.82) | — | 199 / 60 | 7 | 0 / 1 |

Sign-in order found on this target: **provider-first**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): signup none (the click comes first); login 469 (464–477) ms.

**Sign-up: starting click → home page's first chain content** — the run nearest the median (16.18 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    657 ms  sign-in          supervisor/sign-in.html                                      4 / 2
@   657 ms     77 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   734 ms      2 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@   736 ms    153 ms  sign-up service  x-signup/oauth/callback                                      1 / 1
@   889 ms   2001 ms  sign-in          supervisor/sign-in.html                                      11 / 8
@  2890 ms    961 ms  vault            vault/passkey.html                                           9 / 6
@  3851 ms   8455 ms  sign-in          supervisor/sign-in.html                                      101 / 33
@ 12306 ms    160 ms  app              network/common/accept-session                                1 / 1
@ 12466 ms   3714 ms  app              network/                                                     86 / 16
pressed: @677 provider's page: name typed, approved; @2692 name confirmed (#acct-create)
```

**Log-in: "Log in" click → home page's first chain content** — the run nearest the median (13.75 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms    189 ms  sign-in          supervisor/sign-in.html                                      1 / 1
@   189 ms    645 ms  vault            vault/passkey.html                                           7 / 4
@   834 ms   9099 ms  sign-in          supervisor/sign-in.html                                      106 / 38
@  9933 ms    163 ms  app              network/common/accept-session                                1 / 1
@ 10096 ms   3652 ms  app              network/                                                     84 / 16
pressed: nothing after the first click
```

| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |
|---|---|---|---|---|---|---|---|---|
| Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent | 2.87 (2.87–3.19) | **5.63 (5.50–5.98)** | 5.98 | **3.63 (3.46–3.64)** | 3.64 | 25 / 15 | 5 / 0 | 0 / 0 |

Frames in the tab before the first transfer: tokens2, supervisor; after it: tokens2, supervisor, vault.

**The first transfer** of the run nearest the median (5.63 s), wave by wave:

```
@    67 ms    2  gql:accounts preflight:accounts
@   380 ms    2  gql:tokens2 preflight:tokens2
@   699 ms    2  gql:vserver preflight:vserver
@  1010 ms    1  gql:tokens2
@  1166 ms    1  gql:vserver
@  1323 ms    1  gql:accounts
@  1481 ms    2  gql:auth-sig preflight:auth-sig
@  1790 ms    2  head@transact preflight:transact
@  2106 ms    1  frame.html@vault
@  2261 ms    2  frame-i9nBpSH8.js@vault style-CA5xRoLn.css@vault
@  2414 ms    1  preload-helper-2LWRYvkK.@vault
@  2567 ms    1  worker-DNyt-Qvz.js@vault
@  2888 ms    1  gql:tokens2
@  3045 ms    1  gql:vserver
@  3200 ms    1  gql:tokens2
@  3355 ms    1  gql:vserver
@  3511 ms    1  gql:accounts
@  3693 ms    2  push_transaction@transact preflight:transact
```

**The second transfer** of the run nearest the median (3.46 s), wave by wave:

```
@    52 ms    2  gql:accounts preflight:accounts
@   366 ms    2  gql:tokens2 preflight:tokens2
@   681 ms    2  gql:vserver preflight:vserver
@   992 ms    1  gql:tokens2
@  1147 ms    1  gql:vserver
@  1303 ms    1  gql:accounts
@  1458 ms    2  gql:auth-sig preflight:auth-sig
@  1769 ms    2  head@transact preflight:transact
@  2099 ms    2  push_transaction@transact preflight:transact
```

**Bitcoin wallet (btcwallet.<root>)**

| State of the vault | What is timed | Median (min–max) | Worst | of it on the vault's page |
|---|---|---|---|---|
| no keys for this app yet (first visit) | click on "Continue with your passkey" → the wallet on screen | — | — | — |
| unlocked (within 12 hours of the passkey's last use) | navigation, HTTP cache empty → the wallet on screen | **2.90 (2.89–2.90)** | 2.90 | no visit; 5 requests to the vault's origin (its frame) |
| unlocked | … → its Wasm library (723 KB) in | 3.28 (3.28–3.29) | 3.29 | |
| unlocked | … → network idle | — | — | |
| locked (the 12 hours over) | navigation, HTTP cache empty → the card "Unlock your vault" | 2.90 (2.89–2.90) | 2.90 | |
| locked | click on "Unlock with your passkey" → the wallet on screen (passkey used 1×) | 3.57 (3.57–3.58) | 3.58 | 0.80 (0.79–0.80) |
| locked | the two together | **6.47 (6.46–6.48)** | 6.48 | |

Unlocked load: 56 (55–56) requests in 14 waves, 541 KB before the wallet was on screen; passkey used 0× during it.

The unlocked load nearest the median (2.90 s), wave by wave (frames in the tab afterwards: btcwallet, supervisor, vault):

```
@     2 ms    1  btcwallet@btcwallet
@   167 ms    3  index-BOYK75Qe.js@btcwallet vendor-3DZ3kALc.js@btcwallet style-Db1qhOKR.css@btcwallet
@   329 ms    1  common-lib.js@btcwallet
@   494 ms    2  supervisor@supervisor favicon.ico@btcwallet
@   649 ms    7  main-CuMWVehQ.js@supervisor modulepreload-polyfill-B@supervisor vendor-CEx8xWzB.js@supervisor jsx-runtime-B3ozOfRH.js@supervisor vault-client-wkgzbI74.js@supervisor guest-session-RAg7D1Lv.j@supervisor style-DjZ08mUa.css@supervisor
@   805 ms    1  common-lib.js@supervisor
@   960 ms    3  preflight:branding chainid@supervisor gql:branding
@  1267 ms   26  preflight:sites preflight:dyn-ld×12 plugin-hashes@sites gql:dyn-ld×12
@  1774 ms    2  gql:accounts preflight:accounts
@  2095 ms    3  chainid@btcwallet whoami@btcwallet frame.html@vault
@  2250 ms    3  pfmx5hvcca@btcwallet frame-i9nBpSH8.js@vault style-CA5xRoLn.css@vault
@  2416 ms    1  preload-helper-2LWRYvkK.@vault
@  2570 ms    1  worker-DNyt-Qvz.js@vault
@  2889 ms    1  fee-estimates@blockstream
```

The same run's unlock, after the click, step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms     26 ms  app              btcwallet/                                                   0 / 0
@    26 ms    469 ms  sign-in          supervisor/sign-in.html                                      3 / 3
@   495 ms    794 ms  vault            vault/passkey.html                                           6 / 5
@  1289 ms   2282 ms  app              btcwallet/                                                   42 / 10
pressed: nothing after the click
```

Requests to hosts outside the target during that unlocked load (blocked hosts fail at once, nothing is sent): GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/blocks: net::ERR_NAME_NOT_RESOLVED; GET https://blockstream.info/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED; GET https://mempool.space/testnet4/api/fee-estimates: net::ERR_NAME_NOT_RESOLVED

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
