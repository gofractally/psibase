# Page load: https://psibase.localhost:8763 (local node)

- node commit: `78ac05f3a`; script commit: `unknown`; date: 2026-12-02T14:15:27.097Z
- machine: Apple M5 Max, 18 cores, 128 GB, Darwin 25.3.0; CPU idle 41% before the run and 62% during it; Chromium 159.0.8154.6, headless
- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**
- 1-minute load average at the start of each profile: desktop 8.31 (a batch waits while it is 3 or more)
- account: `plmx67kan0` (signed up by this script: an empty account); prepared-plugin cache of a cold context: seeded
- 5 cold and 5 warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation
- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)

## Profile: desktop, +150 ms per request (proxy), no CPU throttle

| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |
|---|---|---|---|---|---|---|---|---|
| ETH bridge | **1.91 (1.90–1.93)** | 0.33 (0.33–0.35) | — | 20 / 510 / 6 | **1.60 (1.59–1.61)** | 0.33 (0.32–0.33) | — | 8 / 5 / 6 |

### Requests before the content, by purpose

Median (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache `seeded`).

| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |
|---|---|---|---|---|---|---|---|---|---|---|---|
| ETH bridge | cold | 20 (20–21) | 4 (4–5) | 16 | 0 | 0 | 0 | 6 | 0 | 0 | 40 → 40 |
| ETH bridge | warm | 8 | 4 | 4 | 0 | 0 | 0 | 6 | 0 | 0 | 40 → 40 |

### Queries before the content, in the cold load nearest the median

`at` is ms from the start of navigation, `ms` how long it took, `answer` its decoded size.

**ETH bridge** (0 queries; sockets opened before content: none)

```
```


What "first chain content" is on each page:

- ETH bridge (`ethbridge.psibase.localhost:8763/`): the bridge's state (the Ethereum chain, the finalized slot)

### Three slowest cold loads, wave by wave

Each line is one wave: the time its first request started, how many requests, and what they were (`wasm:x` = a plugin or component file of service x, `gql:x` = a query to x, otherwise file@service). Taken from the cold load nearest the median.

**ETH bridge** — 1.91 s, 20 requests in 6 waves before the content (0 .wasm files in the whole load)

```
@     2 ms    1  ethbridge@ethbridge
@   162 ms    2  style.css@ethbridge app.js@ethbridge
@   323 ms    1  common-lib.js@ethbridge
@   483 ms    1  host.html@supervisor
@   641 ms   14  chainid@supervisor common-lib.js@supervisor host-frame-CJCaCQke.js@supervisor modulepreload-polyfill-B@supervisor preload-helper-CLcXU_4U.@supervisor guest-session-BDlNJ2LU.j@supervisor account-keys-D5smEdUg.js@supervisor device-CXqBznJf.js@supervisor failure-
@  1115 ms    1  worker-C9wc_Gpm.js@supervisor
```

## Not measured

- Wallet transfer confirmation prompt: needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions
- Exchange: not in the DevDefault package set
- Bitcoin bridge: not in the DevDefault package set
