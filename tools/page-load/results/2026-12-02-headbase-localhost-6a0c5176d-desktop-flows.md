# Page load: https://headbase.localhost:8624 (local node)

- node commit: `6a0c5176d`; script commit: `da7179411`; date: 2026-12-02T01:54:42.442Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 67% before the run; Chromium 159.0.8154.6, headless
- 1-minute load average at the start of each profile: desktop 8.61 
- every repeat of a page and every run of a flow waits while the 1-minute load average is 12 or more (up to 30 s). At their starts it was: desktop 5.94–14.08, median 8.54; 1 of 10 started at 12 or more after waiting. Share of the CPU idle while they ran: desktop 53–77%, median 65% (each load has both figures in the JSON)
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
| Sign-up: starting click → home page's first chain content | **15.52 (14.99–15.62)** | 15.62 | 11.40 (10.84–11.49) | 0.08 (0.07–0.08) | 0.15 (0.15–0.16) | 0.00 (0.00–0.00) | 3.89 (3.89–3.92) | 24.07 (23.42–24.18) | 217 (214–218) / 62 (62–63) | 0 | 1 / 0 |
| Log-in: "Log in" click → home page's first chain content | **11.57 (11.55–11.70)** | 11.70 | 7.82 (7.80–7.90) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) | 3.74 (3.74–3.80) | 20.04 (20.02–20.05) | 191 / 48 | 0 | 0 / 1 |

Sign-in order found on this target: **name-first**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): signup 473 (471–477) ms; login 468 (463–471) ms.

**Sign-up: starting click → home page's first chain content** — the run nearest the median (15.52 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms   1137 ms  sign-in          supervisor/sign-in.html                                      8 / 5
@  1137 ms   1758 ms  sign-in          supervisor/sign-in.html                                      12 / 9
@  2895 ms     74 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@  2969 ms      1 ms  provider         http://127.0.0.1:9911/authorize                              1 / 1
@  2970 ms    153 ms  sign-up service  x-signup/oauth/callback                                      1 / 1
@  3123 ms   8505 ms  sign-in          supervisor/sign-in.html                                      104 / 30
@ 11628 ms    162 ms  app              network/common/accept-session                                1 / 1
@ 11790 ms   3726 ms  app              network/                                                     90 / 16
pressed: @2550 provider chosen (#acct-providers); @2915 provider's page: name typed, approved
```

**Log-in: "Log in" click → home page's first chain content** — the run nearest the median (11.57 s), step by step (start ms, duration ms, origin, document, requests / waves):

```
@     0 ms   7823 ms  sign-in          supervisor/sign-in.html                                      102 / 31
@  7823 ms    161 ms  app              network/common/accept-session                                1 / 1
@  7984 ms   3582 ms  app              network/                                                     88 / 16
pressed: nothing after the first click
```

| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |
|---|---|---|---|---|---|---|---|---|
| Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent | 2.91 (2.90–3.22) | **3.42 (3.18–3.49)** | 3.49 | **4.63 (3.63–4.64)** | 4.64 | 12 / 17 (14–17) | 0 / 0 | 0 / 0 |

Frames in the tab before the first transfer: tokens2, supervisor; after it: tokens2, supervisor.

**The first transfer** of the run nearest the median (3.42 s), wave by wave:

```
@    58 ms    1  gql:tokens2
@   224 ms    2  gql:vserver preflight:vserver
@   536 ms    1  gql:tokens2
@   692 ms    1  gql:vserver
@   849 ms    1  gql:accounts
@  1007 ms    2  gql:auth-sig preflight:auth-sig
@  1319 ms    2  head@transact preflight:transact
@  1637 ms    2  push_transaction@transact preflight:transact
```

**The second transfer** of the run nearest the median (4.64 s), wave by wave:

```
@    46 ms    1  gql:accounts
@   202 ms    2  gql:tokens2 preflight:tokens2
@   511 ms    1  gql:vserver
@   667 ms    2  gql:vserver preflight:vserver
@   974 ms    1  gql:tokens2
@  1129 ms    1  gql:vserver
@  1284 ms    1  gql:vserver
@  1440 ms    1  gql:accounts
@  1594 ms    2  gql:auth-sig preflight:auth-sig
@  1902 ms    2  head@transact preflight:transact
@  2209 ms    1  gql:accounts
@  2367 ms    2  push_transaction@transact preflight:transact
```

What each flow is:

- Sign-up: starting click → home page's first chain content: a new visitor (empty browser) on the first screen; name-first: the name is typed, then the clock starts at "Sign up"; provider-first: the clock starts at the provider's button, and the name is confirmed on the way. Ends at the home page's first chain content (the hero heading).
- Log-in: "Log in" click → home page's first chain content: an account made a moment before in the same tab (untimed), after which everything the browser holds of the network is deleted (cookies, storage of every origin, HTTP cache) and only the passkey is left, as on a new device the passkey has been synced to. The name is typed on the first screen; the clock starts at "Log in". Ends at the home page's first chain content.
- Transfer in the tokens2 wallet: "Send" click → the wallet shows it sent: an account made a moment before in the same tab (untimed; it starts with 100 of the network's token) enters tokens2; the HTTP cache is emptied and tokens2.<root>/send loaded (first column) and left to go idle; 1 token to prod; the clock runs from the click on "Send" to the wallet moving to the token's screen, which it does when the plugin's call has returned (the transaction was accepted). Then back to the form and the same again at once.
- Bitcoin wallet (btcwallet.<root>): not measured: this target has no btcwallet app

What "first chain content" is on each page:


### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
