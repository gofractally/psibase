# DiskMarket: the interface

gofractally/psibase#2445. A market in the future price of disk: the actions,
events, queries and plugin methods of the service `diskmarket`, for whoever
builds a page on it. The specification is the design book's
`services/virtual-server.md`, "A market in the future price of disk". The
numbers here are provisional and every one is a parameter.

The service is its own account, `diskmarket` (an account name is at most 10 characters, so not `disk-market`). It takes one thing from
`vserver`: the index (`get_disk_index`), and at its start the billing token
(`get_billing_token`). It asks nothing new of `tokens`.

## Words

Text shown to people says what a claim does. The two short names are used
beside it, never alone.

| Short name | In words |
|---|---|
| LONG | A claim that gains when disk gets dearer. Worth the index, and never more than the cap |
| SHORT | A claim that gains when disk gets cheaper. Worth the cap less the index |
| Pair | One LONG and one SHORT, made for the cap and unmade for the cap |
| Cap (K) | The highest price of disk the market can express in this period |
| Index | The price of disk averaged over `vserver`'s trailing window |
| Pool | The market maker: it sells and buys LONG for the billing token |
| Share | A funder's part of the pool |
| Funds | Billing tokens the service holds for an account: `{diskmarket, account, 16}` in `tokens` |

## Units

| Figure | Unit |
|---|---|
| Tokens | The billing token's smallest unit (`u64`) in actions and events. In queries a decimal string in the token's precision, with a twin ending `Units` that is the whole number as digits |
| A price (index, spot, cap, the pool's price) | Tokens per MB: per 1,000,000 bytes, as `vserver` gives them |
| An amount of LONG or SHORT | Claim units (`u64`). 1,000,000 units are a claim on the price of 1 MB, so one unit is a claim on the price of one byte. In queries a decimal string with six places (`1.000000` is one MB) with a `Units` twin |
| Collateral of `n` units at cap `K` | `ceil(n x K / 1,000,000)` tokens |
| A share of the pool | Share units (`u64`). The first funder gets one per token |
| A rate | Parts per million, `ppm` |
| Time | Blocks. Events also carry the block's time in seconds |

## How tokens move

The service uses the token ledger as the exchange and the symbol service do:
no transfer path of its own.

| Address in `tokens` | What it is | Terms |
|---|---|---|
| `{diskmarket, account, 16}` | The account's funds here. The account deposits with its own `tokens.transfer` (the wallet's plugin: `deposit_into`) and takes them out the same way (`withdraw_from`). Every action takes what it costs from here and pays what it yields into here | Trustee and beneficiary withdraw, kept when empty (`0x23`), offered by the service |
| `{diskmarket, diskmarket, 17}` | Everything the market holds: the collateral of every pair, the pool's tokens, and settlement payments not yet collected | Trustee withdraws, kept when empty (`0x21`) |

At all times: tokens at `{diskmarket, diskmarket, 17}` =
`ceil(pairs x K / 1,000,000)` + the pool's tokens + settlement payments not
yet collected (`owed`).

## Actions

Every action of an account first settles the period if it is over, and first
brings that account's holdings through any settlement it has not been through.

| Action | Who | Does |
|---|---|---|
| `start()` | Anyone | Starts the first period if the market has none and the network has a billing token: the service accepts the token and offers accounts their funds here, so that a first deposit can be made. Every other action does the same when it is the first; a deposit cannot be, so the plugin puts `start` before the first deposit. Does nothing once started |
| `make(units: u64) -> u64` | Any account | Makes `units` pairs: takes their collateral from the sender's funds, gives the sender that many LONG and SHORT. Answers the tokens taken |
| `unmake(units: u64) -> u64` | Any account | Unmakes `units` pairs the sender holds both halves of: pays their collateral into the sender's funds. Answers the tokens paid |
| `buy_long(units: u64, max_cost: u64) -> u64` | Any account | Buys `units` LONG from the pool. Answers the tokens taken, fee included. Fails if they are more than `max_cost` |
| `sell_long(units: u64, min_proceeds: u64) -> u64` | Any account | Sells `units` LONG to the pool. Answers the tokens paid, after the fee. Fails if they are less than `min_proceeds` |
| `buy_short(units: u64, max_cost: u64) -> u64` | Any account | Makes `units` pairs and sells their LONG to the pool: the sender keeps the SHORT. Answers the tokens taken: the collateral less what the LONG sold for |
| `sell_short(units: u64, min_proceeds: u64) -> u64` | Any account | Buys `units` LONG from the pool and unmakes them with the sender's SHORT. Answers the tokens paid: the collateral less what the LONG cost |
| `fund(amount: u64, min_shares: u64) -> u64` | Any account | Puts `amount` tokens of the sender's funds into the pool. The pool makes pairs from part of it at its own price, adds the LONG and the rest of the tokens to what it trades, keeps the SHORT. Answers the shares given |
| `withdraw(shares: u64) -> Withdrawn` | The share's holder | Takes that part of the pool out: its part of the pool's tokens, the collateral of the pairs its LONG and SHORT make (unmade), and what is left over of one of them in kind, as LONG or SHORT of the sender's |
| `subsidize(amount: u64) -> u64` | `vserver`'s fee receiver, nobody else | Puts `amount` tokens of the sender's funds into the pool as funding. The shares are kept in the subsidy's row, for the account the parameter `subsidy_holder` names. No action takes them out |
| `settle()` | Anyone | Settles the period if its last block has passed; fails if not |
| `roll(account)` | Anyone | Brings `account`'s LONG and SHORT through the settlements it has not been through (at most 32 a call) and pays what they paid into its funds |
| `set_params(params: Params)` | The service itself | Sets all the parameters. The fee and the pair fee apply at once; the period's length and the cap's factor from the next settlement |
| `get_market() -> Market`, `get_period() -> Period`, `get_params() -> Params`, `get_position(account) -> Position` | Any service | The rows, as stored. `get_position` answers the account itself and this service |

```rust
pub struct Withdrawn { pub tokens: u64, pub long: u64, pub short: u64 }
```

### The pool's arithmetic

`T` the pool's tokens, `L` its LONG, `S` its SHORT, `f` the fee in ppm. All
whole numbers; a division rounds against the trader.

| | |
|---|---|
| The pool's price of LONG, per MB | `T x 1,000,000 / L` |
| The price of SHORT that follows | `K` less that (never under 0) |
| Buying `n` LONG (`n < L`) | `net = ceil(T x n / (L - n))`, `fee = ceil(net x f / 1,000,000)`. The buyer pays `net + fee`. `T += net + fee`, `L -= n` |
| Selling `n` LONG | `net = floor(T x n / (L + n))`, `fee = ceil(net x f / 1,000,000)`. The seller is paid `net - fee`. `T -= net - fee`, `L += n` |
| Buying `n` SHORT | Collateral of `n` more pairs, less what selling `n` LONG pays |
| Selling `n` SHORT | Collateral of `n` fewer pairs, less what buying `n` LONG costs |
| The pool's value | `T + L x price + S x (K - price)`, which is `2T + S x K / 1,000,000 - S x T / L` |
| Funding `F` tokens | `u = floor(F x L x 1,000,000 / (K x L + T x 1,000,000))` pairs made, their collateral `c`; `L += u`, `S += u`, `T += F - c`. The price does not move. Shares: `floor(F x shares / value)`; `F` for the first funder. A pool with no LONG or no tokens uses the index for its price |
| Withdrawing `s` of `shares` | `t = floor(T x s / shares)`, `l`, `h` likewise of `L` and `S`. `m = min(l, h)` pairs are unmade. Paid: `t` + their collateral in tokens, `l - m` LONG and `h - m` SHORT in kind |
| The pool's position | `S - L`: short by what traders hold long, long by what they hold short |

### Settlement

At the first action after the period's last block (`settle` is that action if
nobody else sends one). `I` is the index then, `K` the period's cap, `K'` the
next period's: `max(k_factor x I, k_min)`.

| | |
|---|---|
| A LONG is worth | `v = min(I, K)` per MB |
| A SHORT is worth | `K - v` |
| Kept into the next period | The part `r` of every holding, LONG and SHORT alike: `r = min(1, v / I, (K - v) / (K' - I))`. Whole units, rounded down |
| Paid in tokens | The rest of its worth: per MB of LONG `v - r x I`, per MB of SHORT `(K - v) - r x (K' - I)`. Rounded down, paid into the holder's funds when the holder next acts or anyone sends `roll` |
| The index fell | `r = 1`. LONG and SHORT keep their count. SHORT is paid `K - K'` per MB: its gain |
| The index rose, under the cap | `r = (K - I) / (K' - I)`: fewer of both. LONG is paid `I - r x I` per MB: its gain, and enough to buy back to the count it had at the index |
| The index at or over the cap | `r = 0`. LONG is paid `K` per MB, SHORT nothing, and none is held into the next period |
| The pool | Its own LONG and SHORT are settled the same way, at once. It then makes or unmakes pairs so that its price is the index |
| The next period | Ends `period_blocks` after this one was to end (a settlement that came late does not move the dates) |

Why holdings shrink when the index rose: a pair of the next period is held
against `K'` tokens, more than the `K` each was made for. Nobody adds
tokens at a settlement, so fewer pairs can be held, and the difference is
paid out to the side that gained.

## Types

```rust
pub struct Params {
    pub period_blocks: u32,     // 2,592,000: 30 days of one-second blocks
    pub k_factor_ppm: u64,      // 4,000,000: the cap is four times the index at the period's start
    pub k_min: u64,             // 4: the least cap, in tokens per MB
    pub fee_ppm: u32,           // 30,000: 3% of every trade with the pool, kept by the pool
    pub pair_fee_ppm: u32,      // 0: making and unmaking a pair is free
    pub vserver: AccountNumber, // `vserver`: who keeps the index, the billing token and the fee receiver
    pub subsidy_holder: AccountNumber, // `diskmarket`: whose the subsidy's shares are
}

pub struct Period {
    pub number: u32,       // 1 for the first; 0: the market has not started
    pub token: u32,        // the billing token
    pub start_block: u32,
    pub end_block: u32,    // the period's last block
    pub k: u64,            // the cap, per MB
    pub index_start: u64,  // the index when it began, per MB
}

pub struct Market {
    pub pairs: u64,        // pairs outstanding, in claim units
    pub pool_tokens: u64,
    pub pool_long: u64,
    pub pool_short: u64,
    pub shares: u64,       // all shares, the subsidy's among them
    pub subsidy_shares: u64,
    pub owed: u64,         // settlement payments not yet collected
    pub fees: u64,         // fees the pool has kept, since the start
}

pub struct Position {
    pub account: AccountNumber,
    pub long: u64,
    pub short: u64,
    pub shares: u64,
    pub period: u32,       // the period these are of
}

pub struct Settlement {     // one row per period settled, kept
    pub period: u32,
    pub block: u32,
    pub time: u32,          // the block's time, in seconds
    pub index: u64,
    pub k: u64,             // the cap of the period that ended
    pub k_next: u64,
}
```

## Events (history)

All amounts are whole numbers in the units above.

`moved(account, kind: u8, units: u64, tokens: u64, fee: u64, price: u64, long: u64, short: u64, shares: u64, period: u32, block: u32, time: u32)`:
one for every change to an account's holdings. Indexed by `account`. Read
through `history`, by the account.

| `kind` | Name | `units` | `tokens` | Notes |
|---|---|---|---|---|
| 1 | `make` | Pairs made | Paid | |
| 2 | `unmake` | Pairs unmade | Received | |
| 3 | `buyLong` | LONG bought | Paid, fee included | `fee` is the pool's |
| 4 | `sellLong` | LONG sold | Received, after the fee | |
| 5 | `buyShort` | SHORT bought | Paid | |
| 6 | `sellShort` | SHORT sold | Received | |
| 7 | `fund` | Shares given | Paid in | |
| 8 | `withdraw` | Shares given up | Received | Followed by a 9 or a 10 if anything came in kind |
| 9 | `longInKind` | LONG received from a withdrawal | Their worth at the pool's price | |
| 10 | `shortInKind` | SHORT received from a withdrawal | Their worth at the pool's price | |
| 11 | `settledLong` | LONG held before the settlement | Paid for them | `long` after is what is still held |
| 12 | `settledShort` | SHORT held before the settlement | Paid for them | |
| 13 | `subsidy` | Shares given | Paid in | `account` is the fee receiver; the shares are the subsidy's |

`price` is the pool's price of LONG per MB after the movement; `long`,
`short` and `shares` are the account's after it; `period` is the period it
happened in (for 11 and 12: the period that was settled).

`marked(block: u32, time: u32, period: u32, disk_index: u64, k: u64, price: u64, pairs: u64, pool_tokens: u64, pool_long: u64, pool_short: u64, shares: u64, fees: u64)`:
the market after every action that changed the pool, and after a settlement.
The chart's series.

`settled(period: u32, block: u32, time: u32, disk_index: u64, k: u64, k_next: u64, pairs_before: u64, pairs_after: u64, paid: u64, pool_tokens: u64, pool_long: u64, pool_short: u64)`:
a period ended. `paid` is what holders other than the pool are owed in tokens.

## Queries (GraphQL, `diskmarket`)

A decimal has a twin ending `Units`. `account` arguments are answered to that
account's own session on `diskmarket`'s host, and to nobody else; another
app reads them through the plugin.

| Query | Gives | Auth |
|---|---|---|
| `market` | `started`, `token { id precision symbol }`, `block`, `index`, `spot`, `indexWindowBlocks`, `cap`, `period`, `periodStart`, `periodEnd`, `blocksLeft`, `settlementDue`, `longPrice` (the pool's), `shortPrice` (the cap less it), `pairs`, `openLong` and `openShort` (held outside the pool), `poolTokens`, `poolLong`, `poolShort`, `poolValue`, `shares`, `shareValue` (of 1,000,000 share units), `subsidyShares`, `subsidyHolder`, `feesEarned`, `fees30d` (fees the pool kept in the last 30 days: `feesEarned` less what it stood at in the newest stored `marked` event that is 30 days old or older; all of it while the market is younger. No row is kept for it), `owed`, `feePpm`, `pairFeePpm` | None |
| `quote(side, buy, units)` | `side` is `long` or `short`; `units` is claim units as digits. `possible`, `reason` (in words, when not), `tokens` (what the account pays if buying, receives if selling), `fee`, `collateral` (SHORT only: the collateral made or released), `averagePrice` per MB, `priceBefore`, `priceAfter` (LONG, the pool's), `shortPriceBefore`, `shortPriceAfter`, `units` | None |
| `pairQuote(units)` | `tokens` to make that many pairs now, `fee` | None |
| `fundQuote(amount, account)` | `amount` is tokens as digits. `possible`, `reason`, `shares`, `pairsMade`, `sharesBefore`, `sharesAfter` (the account's), `allShares` and `allSharesAfter`, `partBeforePpm`, `partAfterPpm`, `valueBefore`, `valueAfter` | The account, if one is named. Without one the account's figures are 0 |
| `withdrawQuote(shares, account)` | `possible`, `reason`, `tokens`, `longInKind`, `shortInKind`, `inKindValue` (at the pool's price), `sharesAfter`, `partAfterPpm`, `valueAfter` | As `fundQuote` |
| `position(account)` | `funds` (what the service holds for it), `long { units averageCost cost value valueAtIndex gain gainNegative }`, `short { ... }` (`averageCost` per MB, `value` at the pool's price, `gain` is `value` less `cost` without its sign, which is `gainNegative`), `shares`, `partPpm`, `shareValue`, `shareCost`, `period`, `unsettled` (settlements it has not been through; the figures are shown as if it had), `settlementPayment` (tokens `roll` would pay now), `costKnown` (false when the account has more history than the query read) | The account |
| `series(seconds, first)` | The chart: the newest `first` points (at most 500), oldest first, one per `seconds` of time (the last `marked` event of each; 0: every event). `time`, `block`, `period`, `index`, `cap`, `longPrice`, `shortPrice`, `poolTokensUnits`, `poolLongUnits`, `poolShortUnits`, `poolValueUnits`, `pairsUnits`, `shares`, `feesUnits` | None |
| `history(account, first, after)` | The account's `moved` events, newest first, a connection of at most 100 a page. `id`, `kind` (the name), `units`, `tokens`, `fee`, `price`, `long`, `short`, `shares`, `period`, `block`, `time` | The account |
| `settlements(first)` | The newest settlements, newest first, at most 100: `period`, `block`, `time` (seconds: where the mark goes on a chart), `index`, `cap`, `capNext`, `longWorth`, `shortWorth`, `keptPpm`, `longPaid` and `shortPaid` per MB | None |
| `params` | `Params` | None |

Average cost is not stored on chain. The query folds the account's own
`moved` events (the newest 1,000) into it.

Not given: a funder's own fees over a span. A share of the pool times the
pool's fees over the span is right only if the share did not change in it, and
the true figure needs every stored `marked` event of the span read against the
funder's share at each. `shareValue` less `shareCost` is the funder's gain so
far, fees included.

A quote is of the market as stored. While `settlementDue` is true the next
action settles first, and its figures may differ.

## The client plugin (`diskmarket`'s `/client-plugin.wasm`)

Typed methods with values ready to show. Reads about the signed-in account
and every method that sends a transaction are for this app's own view and
for `vserver`'s plugin on a request `vserver`'s own view started (the status
page is `vserver`'s): sender `vserver`, origin `vserver`. Anybody else is
refused before the node is asked. The public reads (`market`, `quote`,
`series`, `settlements`) are any plugin's to call. Amounts are as a person
types them: claims in MB (`1.5`), tokens in the token's places.

| Method | Gives or does |
|---|---|
| `market() -> MarketView` | The market in figures ready to show: index, spot, the pool's price for a claim that gains when disk gets dearer (LONG) and for one that gains when it gets cheaper (SHORT), the cap, when the period ends (`ends_in`: "12 days"), the pool's size, fees earned in all and in 30 days (`fees_30d`) |
| `quote(side, buy, amount) -> QuoteView` | `side` is `long` or `short`; `amount` as typed, in MB. What it costs or pays, the fee, the price before and after, and the whole as a sentence |
| `fund_quote(amount) -> FundView`, `withdraw_quote(part) -> WithdrawView` | The funder's share before and after. `part`: percent of the account's share (`50`), or `all` |
| `position() -> PositionView` | The account's funds, claims at average cost and value now, and its share |
| `series(seconds, first) -> Vec<Point>` | The chart: decimals, and the same as whole numbers for plotting |
| `settlements(first) -> Vec<SettlementView>` | The newest settlements, each with its `time` (seconds) for a mark on the chart, what each claim was worth, the part held on, and a sentence |
| `history(page) -> Connection<Entry>` | The account's movements, each as a sentence |
| `trade(side, buy, amount, limit) -> Receipt` | Deposits what the trade needs and the account's funds lack (the wallet's `deposit_into`, same transaction; `start` before it where the market has not started), then the action. `limit`: the most to pay or the least to receive, as typed; empty for the quote's figure with 1% of room |
| `make(amount) -> Receipt`, `unmake(amount) -> Receipt` | A pair |
| `fund(amount) -> Receipt`, `withdraw(part) -> Receipt` | The pool. `part` as in `withdraw_quote` |
| `collect() -> Receipt` | `roll` for the account |
| `take_out(amount) -> Receipt` | The account's funds here back to its balance (the wallet's `withdraw_from`); empty for all |

The types are in `client-plugin/api/src/lib.rs` (`diskmarket-client-api`).

## Parameters

`set_params`, by the service's own authority. All provisional.

| Parameter | Default | Why |
|---|---|---|
| `period_blocks` | 2,592,000 | 30 days |
| `k_factor_ppm` | 4,000,000 | The cap is four times the index at the period's start: the market can express a fourfold rise |
| `k_min` | 4 | A cap is never 0 |
| `fee_ppm` | 30,000 | The specification's 3% |
| `pair_fee_ppm` | 0 | The specification's proposal: none |
| `vserver` | `vserver` | The index's keeper |
| `subsidy_holder` | `diskmarket` | Not decided by the owner. The shares cannot be withdrawn in this stage whoever is named |

Open, stated and not built: a cap on open interest.

## State

| Row | Fields | Written |
|---|---|---|
| Parameters, one row | `Params` | `set_params` |
| Period, one row | `Period` | A settlement |
| Market, one row | `Market` | Every action but `roll` |
| Position, per account with a holding | `Position` | That account's actions, `roll`. Removed when it holds nothing |
| Settlement, per period settled | `Settlement` | A settlement. Read by `roll` |
