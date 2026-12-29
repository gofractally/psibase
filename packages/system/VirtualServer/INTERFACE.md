# VirtualServer: the disk interface

gofractally/psibase#2445. What `vserver` offers for fuel, disk reservations, the
surge fee, the disk price index and the bars of the network's resources:
actions, settlement, events, queries, types and parameters. The specification is the design book's `services/virtual-server.md`;
this note is the interface as built, for whoever builds on it.

Declarations: `rust/psibase/src/services/virtual_server.rs` (Rust),
`service/cpp/include/services/system/VirtualServer.hpp` (C++).

## Units

| Figure | Unit |
|---|---|
| Disk | Billed bytes: with `n = key + value`, a row is `n + 12 + n*n/256` up to 178 bytes and `n + 136` above (`psibase::storage_cost`; gofractally/psibase#2509). The curve is fixed in the node's code; `get_storage_cost` says its three numbers, which are informative: a client computes with `psibase::storage_cost` or asks the query `rowCost` |
| Tokens | The billing token's smallest unit (`u64`), or a decimal string in queries. Every decimal in a query has a twin ending `Units` with the whole number |
| A price of disk (spot price, surge fee, index) | Tokens per MB: per 1,000,000 bytes (`DISK_PRICE_BYTES`) |
| A rate in parts per million | `ppm` |

## Actions

| Action | Who | Does |
|---|---|---|
| `buy_disk(bytes: u64)` | Any account, for itself | Reserve. Takes `bytes` from the curve. The sender's reservation grows by `bytes` and its cost basis by the curve's price. The sender's fuel pays the curve's price and the surge fee, with the rest of what the transaction costs: if the fuel, refilled from its escrow, does not cover it, the transaction is refused when it is settled |
| `sell_disk(bytes: u64)` | Any account, for itself | Give back. Returns `bytes` of the sender's reservation to the curve. The sender's fuel is credited the lesser of `bytes x cost basis / reserved x (1 - give_back_fee)` and what the curve releases. The rest of what the curve releases is the fee receiver's |
| `get_disk_account(user) -> DiskAccount` | `user` | The reservation and its cost basis, the bytes paid for and their cost in use, the bytes accrued from the pool, the account's own average of bytes taken |
| `get_disk_cost(bytes: u64) -> Quantity` | Anyone | The full price for the SENDER of taking `bytes` from the market now: curve + network surge + the sender's account surge. What `buy_disk(bytes)` charges |
| `disk_ref_quote(bytes: u64) -> Quantity` | Anyone | What `sell_disk(bytes)` would pay the SENDER now |
| `get_disk_index() -> DiskIndex` | Anyone, any service | The index, the spot price, the running sum and its block |
| `get_disk_params() -> DiskParams` | Anyone | The parameters |
| `set_disk_params(params: DiskParams)` | The service itself | Sets all of them |
| `get_storage_cost() -> StorageCost` | Anyone | The curve's three numbers, to show: `base` 12, `divisor` 256, `cap` 136. Informative: they do not define the function, and nothing computes a cost from them |
| `get_resources(user) -> Fuel` | `user` | Two figures: the account's `fuel`, and what waits in its fuel `escrow` in `tokens` to be taken into it at the next refill. (It answered their sum as a `Quantity`) |
| `set_billing_params(history_price: Quantity, quiet_discount_ppm: u32)` | The service itself | What a kept record of billing costs, and the discount for an account that is sent none. (It had a first argument `floor`: gone, see Fuel) |
| `set_inviter(account, inviter, invite: u32)` | `invite` alone | Records the inviter of a new account and the id of the invite it was created through. Only for an account whose row names no inviter: set once. The inviter must be an account that exists, and not `vserver`; any other account may be one, a service's included. Makes the account's row, as the system's own, if it has none, and one row of the inviter's list (`Invited`), the system's own as well |
| `get_inviter(account) -> Option<AccountNumber>` | Anyone | The account's inviter, if any |
| `set_commission(rate_ppm: u32)` | The service itself | The commission rate, in parts per million: 100,000 from `init_billing` until set; 0: no commission. A count of fees that has begun keeps the rate it began at until the refill that pays it |
| `set_billing_events(events: u8)` | Any account, for itself | 0: a UI event for each transaction, nothing kept (the default). 1 (`BILLING_HISTORY`): the record is kept in the history as well. 2 (`BILLING_QUIET`): no event |

Removed: `StorageCost.row_overhead` and `StorageCost.min_object` (the figure is
the curve, with nothing a chain sets); `set_storage_refund_fee`, `StorageCost.refund_fee_ppm`, the refund of
tokens on a net decrease; the `floor` of `set_billing_params` and of
`getBillingConfig`.

## Fuel

Fuel is a number in the account's row, the row that holds its disk (State).
Charging a transaction changes the number and moves no token.

| Rule | As built |
|---|---|
| Paying for it | A `tokens` transfer of the billing token to `vserver.<account>.fuel` (`fuel_address`), by anyone. `vserver` is not called |
| Refill | All that waits in the escrow is taken into `vserver`'s own balance, in one transfer, and added to the fuel |
| When | At the start of a transaction, if the fuel affords less CPU than a block holds (fuel < the block's billable CPU units x the CPU price: 196 units of the token at the least price, so an account that has anything to speak of is not read). Where the transaction's size is charged, before its actions run, if the fuel does not cover that charge. At settlement, if the fuel does not cover what the transaction cost. On `refresh_res`, and when a reserve is closed. The escrow is read at no other time |
| Charges | CPU, disk from the market and `buy_disk` are added up; settlement asks for the sum once, refills if short, and refuses the transaction if still short |
| The size charge is asked for early | A payer that cannot pay for its transaction's bytes, refilled, is refused before any action runs. A DELIBERATE DIFFERENCE FROM THE DESIGN PAGE, which names no refill there: it is as head had it, so that a transaction that cannot pay for its own bytes is not executed. The read is not on the ordinary path: a payer whose fuel covers its transaction's bytes is not read |
| A reserve | A number of its own, in a row of its own (`vserver.<account>.<reserve>.<tag>` is its escrow). Removed when empty. `del_res_sub` adds it to the main fuel |
| What backs it | `vserver`'s balance of the billing token = the sum of every account's fuel + every reserve's + the disk collateral + fees not yet paid over + commission due to inviters. Held after every step of the long random test |

## A commission to the inviter

The design book's `services/virtual-server.md`, "A commission to the inviter"
and "Commission earned for each invite" (VS-R37 to VS-R47).

| Rule | As built |
|---|---|
| The inviter | `inviter` in the account's row; the account numbered 0: none. `invite` sets it in `createAccount` (`set_inviter`) |
| Counting | At settlement, for each payer whose account has an inviter: the fees are ADDED TO `fees` in the account's own row, the count of fees paid since its last refill. Nothing is rounded there. What is taken off what the fee receiver is owed is what the commission on the whole count grew by, `floor(count_after x rate / 1,000,000) - floor(count_before x rate / 1,000,000)`: summed over the count, exactly what the refill pays. No token moves, the token service is not entered, no row more is read |
| The fees that count | The payer's bandwidth and CPU charges less what `BILLING_QUIET` let it off, the price of its record in the history, and the surge fee on the disk it took (`disk_surge` of its billing record) |
| What does not count | The curve's price for disk, and the fee on giving disk back (which comes out of the curve's collateral, not out of the payer's fuel) |
| A reserve | Has its account's inviter. The commission of a transaction billed to a reserve is counted in the account's row, which that settlement then writes |
| Paying | At a refill that takes something (`take_escrow`: the start of a transaction, the charge for its size, settlement, `refresh_res`), of the account's fuel or of a reserve's: `commission = fees x rate / 1,000,000` of the whole count, in 128 bits, ROUNDED DOWN ONCE; the count is zero in the same write as the fuel, whether or not it earned a unit. `commission - commission / 2` in one transfer from `vserver`'s balance to the inviter's fuel escrow; `commission / 2` in one transfer to the inviter's balance where `tokens.canReceive` says it lands, and otherwise to `vserver.<inviter>.<KIND_COMMISSION>` (`commission_address`) |
| The inviter's inviter | `inviter2` in the account's row, copied from the inviter's row by `set_inviter` (one row read) and never changed. At a refill the commission is divided once: `commission x rate / 1,000,000` (the rate in force at the refill), rounded down, to `inviter2`, the rest to `inviter`; each share is paid as above, and a share of zero is not paid. One level only. A refill is then at most four transfers and two reads of `tokens` more |
| The commission escrow | Kind `KIND_FIRST_FREE + 18`, offered at `init_billing`: the beneficiary withdraws, in part; kept at zero. The inviter takes from it with a `tokens` transfer of its own |
| Rows a payment makes | The inviter's fuel escrow and its commission escrow, the first time each is paid into: the system's own (bracketed with `Transact::systemWrite` inside an action; at settlement, told with `sysStored`) |
| The rate of a count | `commission_ppm` in the account's row: the commission rate in force when the count began (its first fees after a refill, or ever). Settlement holds back and the refill pays at that one rate, so what `vserver` holds is what it owes whatever `set_commission` does in between. A new rate reaches an account at its next refill. NOT IN THE DESIGN PAGE, which names one figure, the count: without it a change of rate between a settlement and the refill leaves the fee receiver paid at one rate and the inviter at another |
| The total for each invited account (VS-R44, VS-R45) | `commission_paid` in the INVITED account's own row: the refill adds the inviter's own share of what it pays (not the share of `inviter2`), in the write that sets the count to zero. No row more is read or written; the inviter's row is not touched |
| The inviter's list (VS-R46) | Table `Invited`, keyed by (inviter, invite, account) and holding nothing else: written once by `set_inviter`, never again. The invite's id is in the account's row as well (`invite`), for the account's own read |
| Not paid | When nothing waits in the payer's escrow (no refill), and by `del_res_sub`. An account that is never refilled again leaves what is due in `vserver`'s balance (VS-O40) |


## Settlement

`finishTx(storage: Vec<StorageUsage>, system: StorageUsage)`, sent by `transact`
once per transaction. `storage` has one entry per root action, in order. For
each, with `a` bytes added, `r` removed and `P` the payer's bytes paid for:

| Step | Movement |
|---|---|
| `c = min(r, P)` | The payer's own of the removed bytes |
| `r - c` above zero | To the pool of freed bytes, divided at once among all accounts in proportion to their bytes paid for. The curve is not touched, no tokens move, nothing enters the surge measure. (While no account has paid for any byte: returned to the market, the release to the fee receiver) |
| `a - c` above zero, the reservation covers it | Use from the reservation: no tokens. `P += a - c`; their share of the cost basis moves to the cost in use |
| `a - c` above zero, beyond the reservation | The reservation is used up, the rest is taken from the curve: curve price + surge fee. `P += a - c`; the cost in use grows by the basis used up and the curve's price |
| `a - c` below zero | Free: `c - a` bytes join the payer's reservation with their share of the payer's cost in use (its own average cost; the price now does not enter). No tokens. `P -= c - a` |
| `a - c` zero | Nothing |

Before any of this, when `transact` names the payer (`setBillableAcc`), what the
pool has accrued to the payer is redeemed: `x = min(E, P)` bytes become its
reserved bytes, as a free of `x` of its own bytes would: with their share of
its cost in use, and off its bytes paid for. No action asks for it.

The payer's fuel moves once, for the sum, and the payer's row is written once,
at settlement, with its fuel and its disk. `transact` takes one counter
reading per root action more than before and calls no service for it.

## What a transaction costs in rows and events

Measured in the tester (the service's own reads and writes, from an
instrumented build; `tests/measure.rs` prints the events and the time).

| | Rows read | Rows written | Events |
|---|---|---|---|
| A transfer that changes rows in place | see the report of #2445 | | One UI event to the payer (`Billed`) |
| A transfer that makes a new row | | | The same one event |

No event is emitted for a disk movement. What a transaction did to its
payer's disk is in the one billing record of the transaction.

## Types

```rust
pub struct Fuel { pub fuel: u64, pub escrow: u64 }   // `get_resources`

pub struct DiskAccount {
    pub reserved: u64,    // billed bytes paid for and not used
    pub paid: u64,        // net bytes of stored rows the account itself paid for
    pub accrued: u64,     // bytes of the pool accrued to the account, not yet redeemed
    pub cost_basis: u64,  // tokens the reservation stands for
    pub cost_in_use: u64, // tokens the bytes paid for stand for: what the account's disk in use cost
    pub taken: u64,       // the account's average of bytes taken from the market, as of last_block
    pub last_block: u32,
}

pub struct DiskIndex {
    pub index: u64,          // spot price averaged over the trailing window, per MB
    pub spot: u64,           // spot price now, per MB
    pub cumulative: u64,     // sum over blocks of the spot price at each block's start, modulo 2^64
    pub block: u32,          // the last block in `cumulative`
    pub window_blocks: u32,
}

pub struct DiskParams { /* below */ }

pub struct StorageCost { pub base: u32, pub divisor: u32, pub cap: u32 }
```

A service that wants the average price over a span of its own keeps
`cumulative` and `block` at the span's start, and divides the wrapping
difference by the number of blocks.

## Events

NOTHING IS EMITTED FOR A DISK MOVEMENT. An ordinary transaction emits what it
emitted before disk reservations: one UI event to its payer, and one history
event if the payer asked for its billing to be kept. Both carry the same
record, which now says what the transaction did to the payer's disk.

### `Billed`: UI event, to the payer alone, once a transaction

Event bit 1 (`UI_EVENT_BILLED`) of `vserver`; audience: the payer. Not stored.
Not sent to an account that chose `BILLING_QUIET`. 201 bytes of data,
little-endian, in this order (`psibase::services::virtual_server::Billed`):

| Offset | Field | Type | Meaning |
|---|---|---|---|
| 0 | `account` | u64 | The payer |
| 8 | `reserve` | u8 | 1: charged to one of its named reserves |
| 9 | `net_bytes` | u64 | The transaction's size |
| 17 | `cpu_ns` | u64 | The time it ran |
| 25 | `disk_bytes` | i64 | `disk_added - disk_removed` |
| 33 | `net_cost` | u64 | |
| 41 | `cpu_cost` | u64 | |
| 49 | `disk_cost` | i64 | What bytes from the market cost (curve and surge) less what a give-back paid |
| 57 | `cost` | i64 | In all |
| 65 | `credit` | u64 | The fuel that remains |
| 73 | `disk_added` | u64 | Billed bytes its writes added |
| 81 | `disk_removed` | u64 | and removed |
| 89 | `write_only_bytes` | u64 | Recorded, not charged |
| 97 | `disk_from_reserve` | u64 | NEW. Bytes used from the reservation, at no cost |
| 105 | `disk_from_market` | u64 | NEW. Bytes used beyond it, bought from the market |
| 113 | `disk_bought` | u64 | NEW. Bytes reserved (`buy_disk`) |
| 121 | `disk_sold` | u64 | NEW. Bytes given back (`sell_disk`) |
| 129 | `disk_freed` | u64 | NEW. Bytes freed into the reservation |
| 137 | `disk_pooled` | u64 | NEW. Bytes removed beyond the bytes paid for: to the pool |
| 145 | `disk_redeemed` | u64 | NEW. Bytes of the pool made reserved bytes at the transaction's start |
| 153 | `disk_curve` | u64 | NEW. The curve's price of `disk_from_market + disk_bought` |
| 161 | `disk_surge` | u64 | NEW. The surge fee on them. (A give-back paid `disk_curve + disk_surge - disk_cost`) |
| 169 | `reserved` | u64 | NEW. The account's reserved bytes after the transaction |
| 177 | `paid` | u64 | NEW. Its bytes paid for after |
| 185 | `cost_basis` | u64 | NEW. The cost basis of the reservation after |
| 193 | `cost_in_use` | u64 | NEW. The cost in use after |

It was 97 bytes: the first 13 fields are where they were.

### `billed`: history event, only for an account that asked (`BILLING_HISTORY`)

`billed(account, reserve: u8, net_bytes, cpu_ns, disk_bytes, net_cost, cpu_cost,
disk_cost, cost, credit, disk_added, disk_removed, write_only_bytes, disk_moved: u8,
disk: DiskRecord)`: the first 13 fields of `Billed`; `disk_moved` is 1 when the
transaction wrote or removed any billed byte (also when it removed as many as
it wrote and nothing moved), or reserved, gave back or redeemed; `DiskRecord` is `from_reserve
from_market bought sold freed pooled redeemed curve surge reserved paid
cost_basis cost_in_use` (the `disk_*` figures of `Billed` and the disk after,
all `u64`), `block_num: u32`, `time_sec: u32`. (One argument holds them: a C++
declaration of an event takes 16 arguments at most.) Indexed on `account`.
This is the only record of an account's disk over time; `diskHistory` and
`billedHistory` read it and answer the figures as fields of their own.

### `Summary`: UI event, to everybody, once a block

NOT EMITTED YET (`events::EMIT_BLOCK_SUMMARY` is false). With a UI event emitted
at a block's start, the C++ node does not deliver the UI events of the
transactions that follow in the block (`rust-node-live-ui-events`, its C++
producer phase: "2 of 3 events did not arrive" with this on, passes with it
off; the Rust node delivers all either way). The layout below is final and
tested; until the C++ node is fixed (gofractally/psibase#2451) a page reads
`diskState` again on its block floor.

Event bit 2 (`UI_EVENT_SUMMARY`) of `vserver`; audience: anybody. Not stored;
nothing on chain depends on it. Emitted at the start of each block
(`notifyBlock`), never in a transaction. 96 bytes of data, little-endian
(`psibase::services::virtual_server::Summary`):

| Offset | Field | Type | Meaning |
|---|---|---|---|
| 0 | `block_num` | u32 | |
| 4 | `time_sec` | u32 | The block's time, seconds since 1970 |
| 8 | `spot_price` | u64 | The curve's price, per MB |
| 16 | `surge_fee` | u64 | The network surge fee, per MB |
| 24 | `surge_ppm` | u64 | The network surge as parts per million of the curve's price |
| 32 | `disk_used` | u64 | Bytes stored, the unpaid ones among them |
| 40 | `disk_reserved` | u64 | Bytes accounts hold reserved |
| 48 | `disk_pool` | u64 | Bytes in the pool |
| 56 | `disk_unpaid` | u64 | Bytes stored that nobody paid for |
| 64 | `disk_capacity` | u64 | All there is. Left = capacity - used - reserved - pool |
| 72 | `disk_index` | u64 | The index, per MB |
| 80 | `cpu_price` | u64 | The price of one billable unit of CPU, as the block before was charged |
| 88 | `net_price` | u64 | The same of network |

### `candle2h`, `candle8h`, `candle1d`, `candle4d`: history events, when a bar closes

One argument, `candle: Candle`: `interval`, `bucket` (the second it starts
at), `spot_open spot_high spot_low spot_close`, the same four of `surge`,
`cpu` and `net`, and `disk_used disk_reserved disk_pool disk_unpaid
disk_capacity disk_index` at the close. The bar that is open is a row (State).

### `block_summary`: history event, every 10 blocks

`block_summary(block_num: u32, time_sec: u32, net_usage_ppm: u32, cpu_usage_ppm: u32,
disk_usage_ppm: u32, cpu_price: u64, net_price: u64, disk_used: u64, disk_reserved: u64, disk_pool: u64,
disk_unpaid: u64,
disk_capacity: u64, spot_price: u64, surge_fee: u64, surge_ppm: u64, disk_index: u64)`.
The figures of `Summary`, with the use of network and CPU in the block before.
No longer indexed on `time_sec`.

Removed: the history event `disk_moved` and its `kind`s.

## Queries (GraphQL, `vserver`)

| Query | Gives | Auth |
|---|---|---|
| `diskState` | `capacity used reserved poolBytes unpaid left` (bytes; `reserved` is the accounts' alone), `paid` (the sum of all accounts' bytes paid for), `collateral`, `spotPrice`, `surgeFee`, `surgePpm`, `index`, `indexWindowBlocks`, `cumulative`, `takenThisBlock`, `avgTaken`, `targetRate`, `block` | None |
| `diskAccount(account)` | `reserved`, `paid`, `accrued` (bytes of the pool accrued to it), `redeemable` (what its next transaction's start makes reserved: `min(accrued, paid)`), `costBasis`, `costInUse` (what its disk in use cost: the tokens its bytes paid for stand for), `avgCost` (per MB), `taken` (the average, decayed to now), `allowance`, `surgePpm` (the account's own surge on its next byte), `giveBackValue` (what giving it all back pays) | The account |
| `invited(inviter, first, after)` | THE INVITER ALONE (`inviter` must have authorized the query). A connection of the accounts it invited, in the order of invite then account: `account`, `inviter`, `invite`, `commission` / `commissionUnits` (all the commission the account's fees have ever paid the inviter). `first` at most 100 (100 unless said); `after` the cursor of an earlier page's last row. A page reads its own rows of the list and the account row of each, and no others: it does not look past its last row, so `hasNextPage` says only that the page is full |
| `invitedBy(account)` | THE ACCOUNT ALONE (`account` must have authorized the query; not its inviter). The same fields from the account's own row; nothing for an account that was not created through an invite |
| `diskQuote(bytes, account)` | `reserve { curve networkSurge accountSurge total }`: buying `bytes` from the market. `useFromReservation`, `use { curve networkSurge accountSurge total }`: storing `bytes`. `giveBackBytes`, `giveBack`, `giveBackFee`: giving `bytes` back | The account, if one is named. Without one: no account surge, no reservation |
| `diskCost(bytes, account)` | `diskQuote.reserve.total` | As `diskQuote` |
| `diskParams` | `DiskParams` | None |
| `candles(interval, first, after)` | The bars of one resolution, NEWEST FIRST, as a connection (`edges { cursor node }`, `pageInfo { hasNextPage }`). `interval`: 7200, 28800, 86400 or 345600 seconds. `first`: at most 100 (100 unless said). The first bar of the newest page is the one still open (cursor `open`, `complete: false`); the rest are closed bars from the node's history. `after`: a cursor, for older ones. Each node: `time` (the second the bucket starts at), `interval`, `complete`, `spotOpen spotHigh spotLow spotClose`, `surgeOpen surgeHigh surgeLow surgeClose` (per MB), `cpuOpen cpuHigh cpuLow cpuClose`, `netOpen netHigh netLow netClose` (the price of one billable unit: `cpuPricing { billableUnit }` ns, `networkPricing { billableUnit }` bits), and at the close `used reserved pool unpaid capacity` (bytes) and `index`. No bar is made up for a time without blocks | None |
| `diskHistory(account, first, last, before, after)` | What each transaction did to the account's disk, oldest first, as a connection (at most 1000 a page): the kept billing records (`billed`) of transactions that stored, removed, reserved, gave back or redeemed. A transaction that wrote as many bytes as it removed has a row too (`diskAdded` = `diskRemoved`, every movement 0, the disk after unchanged). EMPTY FOR AN ACCOUNT THAT HAS NOT TURNED ITS HISTORY ON (`set_billing_events(1)`). Each node: `block`, `time`, `diskMoved`, `diskAdded diskRemoved`, `diskFromReserve diskFromMarket diskBought diskSold diskFreed diskPooled diskRedeemed` (bytes), `diskCurve diskSurge diskCost` (tokens; each with `...Units`), and the account's disk after: `reserved paid` (bytes), `costBasis costInUse` (each with `...Units`); and the rest of the record (`netBytes cpuMs netCost cpuCost cost costUnits credit creditUnits`) | The account |
| `billedHistory(account, ...)` | The same records, all of them, with the same fields, except `block` and `time`: its nodes come through the event query, whose `block` is an object of its own. Read `diskHistory` for those | The account |
| `userResources(account)` | Unchanged: `credit` is the account's fuel, `escrow` what waits, `balance` their sum, each with `...Units`; `billingEvents` | The account |
| `blockUsageHistory(...)` | `block_summary` events, with the fields above | None |
| `diskPricing` | The curve's row: `remainingCapacity maxCapacity curveD maxReserve collateral reserved unpaid spotPrice utilizationPct` | None |

THE BARS are kept as the exchange keeps its own. Four resolutions, chosen so
that each range a page shows is under 100 bars: 2 hours (a week: 84), 8 hours
(a month: 90), a day (a quarter: 90), 4 days (a year: 92). The open bar of
each is objective state, in one row, brought up to date once a block; a bar
that closes is one history event and nothing of it stays in objective state.
A read is the open bar and the newest closed ones by their place in the
history: no scan and no grouping. A node keeps as many closed bars as it keeps
history.

WHAT A PAGE DRAWS FROM. Current figures (an account's reserved bytes, bytes
paid for, cost basis, cost in use, accrued, redeemable): `diskAccount`, which
reads the account's row. The network's figures now: `diskState` (and the
`Summary` UI event each block once it is emitted). An account's disk as it changes while the page
is open: its `Billed` UI events (`reserved paid cost_basis cost_in_use` after
each transaction). An account's disk over time: `diskHistory`, only for an
account that turned its history on. There is no per-account series otherwise.

`serveSys` answers the queries above, then GraphiQL, then falls through to the
service's own site in Files (`serve_site(&request, "site")`), where `r-ipfs` is
installed.

Removed: `diskDays`, `resourceDays`, `diskAccountDays`; the old shape of
`diskHistory` (`kind bytes tokens tokensUnits curve netSurge acctSurge
basisDelta spotPrice`); `getBillingConfig { floor }`; `diskRefund`,
`storageCost { refundFeePpm }`, `storageCost { rowOverhead minObject }` (now `storageCost { base divisor cap }`), `diskPricing { feePpm feePct reserve relayShortfall relayExcess }`.

## Formulas

| Quantity | Formula |
|---|---|
| Curve | `X = collateral + x0`, `Y = left + y0`, `x0 = budget / D`, `y0 = capacity / D`. `k = X x Y` is taken from the state at each movement |
| Curve price of `n` bytes | `ceil(X x Y / (Y - n)) - X` |
| What the curve releases for `n` bytes | `X - ceil(X x Y / (Y + n))`, and never more than the collateral |
| Spot price per MB | `X x 1,000,000 / Y` |
| A byte nobody paid for | `left` moves, collateral does not |
| Use `r` bytes of a reservation `(R, C)` | `C -= ceil(r x C / R)`, `R -= r` |
| Use `n` bytes | `P += n`; `U +=` the basis that left the reservation and the curve's price of what was bought (never a surge fee) |
| Free `n` bytes (never more than `P`) | `s = floor(n x U / P)` (all of `U` for all of `P`); `R += n`, `P -= n`, `C += s`, `U -= s` |
| Pool `n` bytes | `B += n`; the figure rises by `n x 2^64 / sum of P`, rounded down |
| Accrue | `E += P x (figure - reading) / 2^64`, rounded down, before `P` changes. What the two roundings leave (under a byte for an account each time) stays in the pool, no account's |
| Redeem `x = min(E, P)` | A free of `x`, the bytes coming from the pool: `s = floor(x x U / P)`; `R += x`, `C += s`, `U -= s`, `P -= x`, `E -= x`, `B -= x` |
| `E` above `P` | `E - P` is divided again among the other accounts (or returned to the market if none has paid for a byte) |
| Give back `n` of `(R, C)` | share `= ceil(n x C / R)`; paid `= min(share x (1 - give_back_fee), released)`; fee receiver `= released - paid` |
| Network surge fee on `m` bytes costing `c` on the curve | `c x (multiplier - 1,000,000) / 1,000,000` |
| Multiplier | The `diff-adj` controller, floor 1,000,000. Each block the net bytes taken from the market (never under 0) enter an average over `surge_blocks_avg` blocks; the average, as parts per million of `surge_target_rate`, is given to the controller. Read at the start of a block; a block's rush shows from the block after next |
| Account average `A` | `A x (1 - 1/acct_window_blocks)^blocks` since it was last touched, plus the bytes taken |
| Account surge fee on `m` bytes costing `c` | `c x acct_factor x E / acct_allowance`, where `E` is the mean, over the `m` bytes, of how far `A` stood above the allowance as each was taken: `(e1^2 - e0^2) / (2m)` with `e = max(A - allowance, 0)` before and after |

## Parameters

`set_disk_params`, by the service's own authority. All provisional.

| Parameter | Default | Why |
|---|---|---|
| `give_back_fee_ppm` | 100,000 (10%) | The specification's tenth |
| `surge_target_rate` | 32,768 bytes a block | 2.8 GB a day, at which the default 499 GB of objective storage lasts six months |
| `surge_blocks_avg` | 60 | A minute. One large file is not one block's spike |
| `surge_idle_ppm` | 500,000 | The fee falls while the network takes less than half the target |
| `surge_congested_ppm` | 1,000,000 | The fee rises while it takes more than the target |
| `surge_doubling_sec` | 14,400 | The controller moves in proportion to the excess: the multiplier doubles for each 14,400 blocks' worth of target, 472 MB, taken above it |
| `surge_halving_sec` | 3,600 | A rush is forgotten in a few hours |
| `acct_window_blocks` | 3,600 | What an account took fades over about an hour |
| `acct_allowance` | 1,073,741,824 bytes (1 GiB) | 0.2% of the default capacity. An ordinary reservation on an idle chain pays nothing of its own: reserving 1, 4, 16, 64 MB or 1 GB at once costs the curve's price alone |
| `acct_factor_ppm` | 500,000 | At twice the allowance, a byte costs half as much again: 2 GB at once pays 11% more than the curve's price, 4 GB 51%, 16 GB 3.3 times more |
| `index_window_blocks` | 86,400 | A day: to move the index, disk has to be held for a day |

## State

| Row | Fields | Written |
|---|---|---|
| Account, one per account that has had fuel or a disk movement | `fuel`, `events` (its choice of billing events), `reserved`, `paid`, `cost_basis`, `cost_in_use`, `reading` (the pool's figure when `accrued` was brought up to date, 128 bits), `accrued`, `taken`, `last_block`, `inviter`, `fees` (paid since its last refill, while it has an inviter), `inviter2` (the inviter's own inviter), `commission_ppm` (the rate of that count), `invite`, `commission_paid` (ever, to the inviter): a value of 126 bytes with the account and a key of 19; 239 billed bytes as a row (145 + 12 + 145 x 145 / 256) | Read once at the start of every transaction the account pays for. Written once at its settlement (its fuel fell); also at a refill and inside `buy_disk` / `sell_disk` |
| An inviter's list, one row per invited account | `inviter`, `invite`, `account`: the key, and nothing else. 74 billed bytes (a key of 32 and a value of 20) | Written once, by `set_inviter`, as the system's own. Read by `invited`, a page at a time |
| Fuel of a named reserve, per reserve in use | `credit` | A transaction billed to the reserve |
| Disk, ONE row: the curve, the pool and the surge figures | The curve: `remaining_capacity`, `max_reserve`, `max_capacity`, `curve_d`, `collateral`, `reserved` (all accounts, and the pool), `unpaid`, `give_back_fee_ppm`. The pool: `bytes`, `sum_paid`, `figure` (128 bits). The surge: the block, this block's net bytes from the market, the average, the multiplier, the running sum of the index, and the parameters of `DiskParams` | Read at the start of a transaction whose payer has bytes paid for (for the pool), and at settlement. Written at every settlement (the system's own bytes move the bytes left), so a movement of disk writes no row more; and once a block |
| Index points, one row | 16 points of the running sum across the window | Every `index_window_blocks / 16` blocks |
| Disk parameters, one row | `DiskParams` | `set_disk_params` |
| Open bars, one row | The open `Candle` of each of the four resolutions | Once a block |
