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
| `set_inviter(account, inviter)` | `invite` alone | Records the inviter of a new account. Only for an account whose row names no inviter: set once. The inviter must be an account that exists, and not `vserver`. Makes the account's row, as the system's own, if it has none |
| `get_inviter(account) -> Option<AccountNumber>` | Anyone | The account's inviter, if any |
| `set_commission(rate_ppm: u32)` | The service itself | The commission rate, in parts per million: 100,000 from `init_billing` until set; 0: no commission. What is already due is not changed |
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
| A reserve | A number of its own, in a row of its own (`vserver.<account>.<reserve>.<tag>` is its escrow; the tag is the first 8 bytes of the sha-256 of the reserve's name, read as a little-endian 64-bit number, and 1 where that is 0, which means "no tag": `res_sub_tag`). Its row in the token service is a key of 40 bytes and a value of 40, billed 117 (`storage_cost(40, 40)`). Removed when empty. `del_res_sub` adds it to the main fuel |
| What backs it | `vserver`'s balance of the billing token = the sum of every account's fuel + every reserve's + the disk collateral + fees not yet paid over + commission due to inviters. Held after every step of the long random test |

## A commission to the inviter

The design book's `services/virtual-server.md`, "A commission to the inviter"
(VS-R37 to VS-R42).

| Rule | As built |
|---|---|
| The inviter | `inviter` in the account's row; the account numbered 0: none. `invite` sets it in `createAccount` (`set_inviter`) |
| Counting | At settlement, for each payer whose account has an inviter: `fees x rate / 1,000,000`, rounded down, is added to `commission` in the account's own row and taken off what the fee receiver is owed. No token moves, the token service is not entered, no row more is read. EACH TRANSACTION IS ROUNDED BY ITSELF: one that pays under `1,000,000 / rate` units in fees (under 10 at a tenth) adds nothing |
| The fees that count | The payer's bandwidth and CPU charges less what `BILLING_QUIET` let it off, the price of its record in the history, and the surge fee on the disk it took (`disk_surge` of its billing record) |
| What does not count | The curve's price for disk, and the fee on giving disk back (which comes out of the curve's collateral, not out of the payer's fuel) |
| A reserve | Has its account's inviter. The commission of a transaction billed to a reserve is counted in the account's row, which that settlement then writes |
| Paying | At a refill that takes something (`take_escrow`: the start of a transaction, settlement, `refresh_res`), of the account's fuel or of a reserve's: all that is due, and the figure is zero in the same write as the fuel. `commission - commission / 2` in one transfer from `vserver`'s balance to the inviter's fuel escrow; `commission / 2` in one transfer to the inviter's balance where `tokens.canReceive` says it lands, and otherwise to `vserver.<inviter>.<KIND_COMMISSION>` (`commission_address`) |
| The inviter's inviter | `inviter2` in the account's row, copied from the inviter's row by `set_inviter` (one row read) and never changed. At a refill the sum due is divided once: `due x rate / 1,000,000`, rounded down, to `inviter2`, the rest to `inviter`; each share is paid as above, and a share of zero is not paid. One level only. A refill is then at most four transfers and two reads of `tokens` more |
| The commission escrow | Kind `Kind::FIRST_FREE + 18` (34), offered at `init_billing`: the beneficiary withdraws, in part; kept at zero. The inviter takes from it with a `tokens` transfer of its own |
| Rows a payment makes | The inviter's fuel escrow and its commission escrow, the first time each is paid into: the system's own (inside an action the service measures its own write and takes it off the action's figure, `tx_cache/started.rs`; at settlement, told with `settlementStored`) |
| Not paid | When nothing waits in the payer's escrow (no refill), and by `del_res_sub`. An account that is never refilled again leaves what is due in `vserver`'s balance (VS-O40) |


## Settlement

`endTransaction(usage: TransactionUsage)`, sent by `transact` once per
transaction (the billing interface, `rust/psibase/src/services/billing.rs`).
The size of the transaction, told at its start (`startTransaction`), and the
time in `usage.cpuNs` are charged here, to the payer's fuel.
`usage.storedByAction` has one entry per root action, in order; what the
service stored itself inside an action is taken off that action's entry
first and added to the system's bytes. For each entry, with `a` bytes added,
`r` removed and `P` the payer's bytes paid for:

| Step | Movement |
|---|---|
| `c = min(r, P)` | The payer's own of the removed bytes |
| `r - c` above zero | To the pool of freed bytes, divided at once among all accounts in proportion to their bytes paid for. The curve is not touched, no tokens move, nothing enters the surge measure. (While no account has paid for any byte: returned to the market, the release to the fee receiver) |
| `a - c` above zero, the reservation covers it | Use from the reservation: no tokens. `P += a - c`; their share of the cost basis moves to the cost in use |
| `a - c` above zero, beyond the reservation | The reservation is used up, the rest is taken from the curve: curve price + surge fee. `P += a - c`; the cost in use grows by the basis used up and the curve's price |
| `a - c` below zero | Free: `c - a` bytes join the payer's reservation with their share of the payer's cost in use (its own average cost; the price now does not enter). No tokens. `P -= c - a` |
| `a - c` zero | Nothing |

Before any of this, when `transact` names the payer (`startTransaction`), what the
pool has accrued to the payer is redeemed: `x = min(E, P)` bytes become its
reserved bytes, as a free of `x` of its own bytes would: with their share of
its cost in use, and off its bytes paid for. No action asks for it, so it
never fails a transaction: where the books of disk could not carry it exactly
it is HELD BACK, nothing is redeemed and the claim stays (the query
`heldRedemption`, in the table of queries below).

The payer's fuel moves once, for the sum, and the payer's row is written once,
at settlement, with its fuel and its disk. `transact` takes one counter
reading per root action more than before and calls no service for it.

Removed: `notifyBlock(block_num)`. `transact` reports no block's start to a
billing service (gofractally/psibase#3478), and this service has no such
action: see "The figures of a block" under State.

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

### `Summary`: UI event, to everybody, once in a block a transaction is billed in

NOT EMITTED YET (`events::EMIT_BLOCK_SUMMARY` is false). With a UI event emitted
at a block's start, the C++ node does not deliver the UI events of the
transactions that follow in the block (`rust-node-live-ui-events`, its C++
producer phase: "2 of 3 events did not arrive" with this on, passes with it
off; the Rust node delivers all either way). The layout below is final and
tested; until the C++ node is fixed (gofractally/psibase#2451) a page reads
`diskState` again on its block floor.

Event bit 2 (`UI_EVENT_SUMMARY`) of `vserver`; audience: anybody. Not stored;
nothing on chain depends on it. Nobody reports a block's start to this
service (gofractally/psibase#3478): it is emitted where the figures are
brought up to a block, in the first transaction billed in it (see "The
figures of a block" under State), and not in a block without one. (What is
said above of the C++ node was measured with the event emitted at a block's
start, and has not been measured again.) 96 bytes of data, little-endian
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

### `block_summary`: history event, of a block whose number is a multiple of 10

`block_summary(block_num: u32, time_sec: u32, net_usage_ppm: u32, cpu_usage_ppm: u32,
disk_usage_ppm: u32, cpu_price: u64, net_price: u64, disk_used: u64, disk_reserved: u64, disk_pool: u64,
disk_unpaid: u64,
disk_capacity: u64, spot_price: u64, surge_fee: u64, surge_ppm: u64, disk_index: u64)`.
The figures of `Summary`, with the use of network and CPU in the block before.
No longer indexed on `time_sec`. Of every such block while a transaction is
billed in every block. Where blocks pass without one, the transaction that
ends the stretch emits one event, for the newest such block passed, with that
block's figures; the others passed have none.

Removed: the history event `disk_moved` and its `kind`s.

## Queries (`vserver`)

The service answers compiled queries (`POST /pql`) against the schema it
publishes (`GET /pql-schema`), and parses no query text. The same queries
as GraphQL text, for a reader with no host of its own (a script, curl), are
answered at `/graphql` by the network's http service, which compiles the
text and asks `/pql`.

| Query | Gives | Auth |
|---|---|---|
| `diskState` | `capacity used reserved poolBytes unpaid left` (bytes; `reserved` is the accounts' alone), `paid` (the sum of all accounts' bytes paid for), `collateral`, `spotPrice`, `surgeFee`, `surgePpm`, `index`, `indexWindowBlocks`, `cumulative`, `takenThisBlock`, `avgTaken`, `targetRate`, `block` | None |
| `diskAccount(account)` | `reserved`, `paid`, `accrued` (bytes of the pool accrued to it), `redeemable` (what its next transaction's start makes reserved: `min(accrued, paid)`), `costBasis`, `costInUse` (what its disk in use cost: the tokens its bytes paid for stand for), `avgCost` (per MB), `taken` (the average, decayed to now), `allowance`, `surgePpm` (the account's own surge on its next byte), `giveBackValue` (what giving it all back pays) | The account |
| `diskQuote(bytes, account)` | `reserve { curve networkSurge accountSurge total }`: buying `bytes` from the market. `useFromReservation`, `use { curve networkSurge accountSurge total }`: storing `bytes`. `giveBackBytes`, `giveBack`, `giveBackFee`: giving `bytes` back | The account, if one is named. Without one: no account surge, no reservation |
| `diskCost(bytes, account)` | `diskQuote.reserve.total` | As `diskQuote` |
| `diskParams` | `DiskParams` | None |
| `heldRedemption` | `account block`: the account and the block of the FIRST redemption the service held back, or nothing. Nothing is the ordinary answer. A redemption (what the pool accrued to an account becoming its reserved disk at the start of its next transaction) or the return of a claim beyond an account's bytes paid for is held back only where the books of disk do not agree; the claim then stays (`diskAccount`: `accrued`) and the account's transactions go on. The row is written once and no action removes it | None |
| `candles(interval, first, after)` | The bars of one resolution, NEWEST FIRST, as a connection (`edges { cursor node }`, `pageInfo { hasNextPage }`). `interval`: 7200, 28800, 86400 or 345600 seconds. `first`: at most 100 (100 unless said). The first bar of the newest page is the one open in the block the query runs in (cursor `open`, `complete: false`); then, where the stored open bar's time has ended and no transaction has been billed since, that bar, closed (cursor `closing`, `complete: true`, the figures the history then gets); the rest are closed bars from the node's history. `after`: a cursor, for older ones. Each node: `time` (the second the bucket starts at), `interval`, `complete`, `spotOpen spotHigh spotLow spotClose`, `surgeOpen surgeHigh surgeLow surgeClose` (per MB), `cpuOpen cpuHigh cpuLow cpuClose`, `netOpen netHigh netLow netClose` (the price of one billable unit: `cpuPricing { billableUnit }` ns, `networkPricing { billableUnit }` bits), and at the close `used reserved pool unpaid capacity` (bytes) and `index`. No bar is made up for a time in which no transaction was billed | None |
| `diskHistory(account, first, last, before, after)` | What each transaction did to the account's disk, oldest first, as a connection (at most 1000 a page): the kept billing records (`billed`) of transactions that stored, removed, reserved, gave back or redeemed. A transaction that wrote as many bytes as it removed has a row too (`diskAdded` = `diskRemoved`, every movement 0, the disk after unchanged). EMPTY FOR AN ACCOUNT THAT HAS NOT TURNED ITS HISTORY ON (`set_billing_events(1)`). Each node: `block`, `time`, `diskMoved`, `diskAdded diskRemoved`, `diskFromReserve diskFromMarket diskBought diskSold diskFreed diskPooled diskRedeemed` (bytes), `diskCurve diskSurge diskCost` (tokens; each with `...Units`), and the account's disk after: `reserved paid` (bytes), `costBasis costInUse` (each with `...Units`); and the rest of the record (`netBytes cpuMs netCost cpuCost cost costUnits credit creditUnits`) | The account |
| `billedHistory(account, ...)` | The same records, all of them, with the same fields, except `block`: its nodes come through the event query, whose `block` is an object of its own (`block { blockNum blockTime }`) | The account |
| `userResources(account)` | Unchanged: `credit` is the account's fuel, `escrow` what waits, `balance` their sum, each with `...Units`; `billingEvents` | The account |
| `blockUsageHistory(...)` | `block_summary` events, with the fields above | None |
| `diskPricing` | The curve's row: `remainingCapacity maxCapacity curveD maxReserve collateral reserved unpaid spotPrice utilizationPct` | None |

THE BARS. Four resolutions, chosen so
that each range a page shows is under 100 bars: 2 hours (a week: 84), 8 hours
(a month: 90), a day (a quarter: 90), 4 days (a year: 92). The open bar of
each is objective state, in one row, brought up to date by the first
transaction billed in a block; a bar
that closes is one history event and nothing of it stays in objective state.
A read is the open bar and the newest closed ones by their place in the
history: no scan and no grouping. A node keeps as many closed bars as it keeps
history. A bar takes one sample for each block a transaction was billed in.
A bar is not shown open after its time has ended: between its end and the
next billed transaction, which writes it to the history, a page has it as
closed under the cursor `closing`, after the bar that is open at the query's
block and before the history.

WHAT A PAGE DRAWS FROM. Current figures (an account's reserved bytes, bytes
paid for, cost basis, cost in use, accrued, redeemable): `diskAccount`, which
reads the account's row. The network's figures now: `diskState` (and the
`Summary` UI event each block once it is emitted). An account's disk as it changes while the page
is open: its `Billed` UI events (`reserved paid cost_basis cost_in_use` after
each transaction). An account's disk over time: `diskHistory`, only for an
account that turned its history on. There is no per-account series otherwise.

`serveSys` answers the queries above (`serve_pql`), then falls through to the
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
| Multiplier | The controller (an adjuster kept in the pricing row: `service/src/adjuster.rs`), floor 1,000,000. Each block the net bytes taken from the market (never under 0) enter an average over `surge_blocks_avg` blocks; the average, as parts per million of `surge_target_rate`, is given to the controller. Read at the start of a block; a block's rush shows from the block after next |
| Account average `A` | `A x (1 - 1/acct_window_blocks)^blocks` since it was last touched, plus the bytes taken |
| Account surge fee on `m` bytes costing `c` | `c x acct_factor x E / acct_allowance`, where `E` is the mean, over the `m` bytes, of how far `A` stood above the allowance as each was taken: `(e1^2 - e0^2) / (2m)` with `e = max(A - allowance, 0)` before and after |

## Parameters

`set_disk_params`, by the service's own authority. All provisional.

SOME ARE COUNTED IN BLOCKS AND SOME IN SECONDS, and the service assumes no pace: it works by
each block's own time. Where the reason below for a parameter counted in blocks is a time (a
minute, an hour, a day, six months), and where `surge_doubling_sec` is told in blocks' worth of
the target, THE REASON IS AT A BLOCK A SECOND. At another pace the parameters are what they
are, and those reasons move with it.

| Parameter | Default | Why |
|---|---|---|
| `give_back_fee_ppm` | 100,000 (10%) | The specification's tenth |
| `surge_target_rate` | 32,768 bytes a block | 2.8 GB a day, at which the default 499 GB of objective storage lasts six months |
| `surge_blocks_avg` | 60 | A minute. One large file is not one block's spike. AT MOST 255 (`surge_blocks_avg must be at most 255`): the bound on what bringing the figures up to a block costs rests on it |
| `surge_idle_ppm` | 500,000 | The fee falls while the network takes less than half the target |
| `surge_congested_ppm` | 1,000,000 | The fee rises while it takes more than the target |
| `surge_doubling_sec` | 14,400 | The controller moves in proportion to the excess: the multiplier doubles for each 14,400 blocks' worth of target, 472 MB, taken above it |
| `surge_halving_sec` | 3,600 | A rush is forgotten in a few hours. AT MOST 4,545 (`surge_halving_sec must be short enough that the surge falls from its highest to its lowest in at most 200000 steps`): the bound on what bringing the figures up to a block costs rests on it |
| `acct_window_blocks` | 3,600 | What an account took fades over about an hour |
| `acct_allowance` | 1,073,741,824 bytes (1 GiB) | 0.2% of the default capacity. An ordinary reservation on an idle chain pays nothing of its own: reserving 1, 4, 16, 64 MB or 1 GB at once costs the curve's price alone |
| `acct_factor_ppm` | 500,000 | At twice the allowance, a byte costs half as much again: 2 GB at once pays 11% more than the curve's price, 4 GB 51%, 16 GB 3.3 times more |
| `index_window_blocks` | 86,400 | A day: to move the index, disk has to be held for a day |

`surge_doubling_sec` and `surge_halving_sec` are each over 0 and at most 1,386,294 seconds (some
16 days). A rate is kept in whole parts per million a second: a longer time would make a rate of
0, with which the surge would never move that way, and `set_disk_params` refuses it, naming the
longest. (The same holds for the doubling and halving times of the prices of bandwidth and CPU,
`net_rates` and `cpu_rates`.)

A HALVING TIME HAS A SHORTER LIMIT (gofractally/psibase#3478): 4,545 seconds for
`surge_halving_sec` and 3,818 seconds for the halving time of `net_rates` and of `cpu_rates`,
where it was 1,386,294 for each. A value falls in a loop of one round a second, in the
transaction that brings the figures up to a block ("The figures of a block", below), and the
longest fall there is, from the largest 64-bit value down to the floor, may make no more than
200,000 rounds, for each of the three figures. A halving time at which it makes more is
refused, in the words above for the surge and `halving time must be short enough that the
price falls from its highest to its lowest in at most 200000 steps` for a price. (The surge's
floor is 1,000,000 and a price's is 1, so the surge is at its floor sooner and its limit is the
longer.) At the defaults the longest fall is 96,283 rounds for a price, halving in 1,800
seconds, and 158,241 for the surge, halving in 3,600. THIS LIMIT ON WHAT A NETWORK MAY CHOOSE
IS MADE BY THE LOOP and by nothing else. (What would lift it, and at what cost, is written and
not built: "NOT BUILT: a fall in one power", below.)

## State

| Row | Fields | Written |
|---|---|---|
| Account, one per account that has had fuel or a disk movement | `fuel`, `events` (its choice of billing events), `reserved`, `paid`, `cost_basis`, `cost_in_use`, `reading` (the pool's figure when `accrued` was brought up to date, 128 bits), `accrued`, `taken`, `last_block`, `inviter`, `commission` (due to the inviter), `inviter2` (the inviter's own inviter): 101 bytes of figures, 109 with the account; 257 billed bytes as a row (it was 256, the least row: `inviter2` takes it one byte over) | Read once at the start of every transaction the account pays for. Written once at its settlement (its fuel fell); also at a refill and inside `buy_disk` / `sell_disk` |
| Fuel of a named reserve, per reserve in use | `credit` | A transaction billed to the reserve |
| Disk, ONE row: the curve, the pool and the surge figures | The curve: `remaining_capacity`, `max_reserve`, `max_capacity`, `curve_d`, `collateral`, `reserved` (all accounts, and the pool), `unpaid`, `give_back_fee_ppm`. The pool: `bytes`, `sum_paid`, `figure` (128 bits). The surge: the block the figures are of and its time in microseconds, this block's net bytes from the market, the average, the multiplier, the running sum of the index, and the parameters of `DiskParams` | Read at the start of a transaction whose payer has bytes paid for (for the pool), and at settlement. Written at every settlement (the system's own bytes move the bytes left), so a movement of disk writes no row more; and by the first transaction billed in a block, which brings the figures of a block up to it |
| Index points, one row | 16 points of the running sum across the window | By the first transaction billed at or after a block a point is due in (every `index_window_blocks / 16` blocks), with the points of every block passed that the window still holds |
| Disk parameters, one row | `DiskParams` | `set_disk_params` |
| Open bars, one row | The open `Candle` of each of the four resolutions | By the first transaction billed in a block |

### The figures of a block

Some of what the service keeps are figures of a block: the use of bandwidth
and of CPU in the block, its average over the last blocks and the adjuster
of each price (the two rows of bandwidth and CPU); the bytes taken from the
market in the block, their average, the surge multiplier with its controller
and the index's running sum (the surge figures of the disk row); the index's
points; the open bars. A call `transact` made at every block's start moved
them, and a service that failed in that call stopped every block. Nobody
reports a block's start now (gofractally/psibase#3478). (That holds a
billing service that aborts in its calls or has no code. One that does not
return from a call is not held by it: gofractally/psibase#3507.)

THEY ARE KEPT WITH THE BLOCK AND THE TIME THEY ARE OF (in the surge figures:
the block, and its time in microseconds), and brought up to a later block as
the starts of the blocks passed would have left them. The first block passed
takes in the use counted since they were written; every block after it took
in a use of 0, because any use would have brought the figures up to its
block.

* THE FIRST CALL `transact` MAKES OF THE SERVICE IN A TRANSACTION STORES
  THEM (`startTransaction`; the two other calls of the interface begin with
  the same, and so does every other write of one of these rows).
* EVERY READ HAS THEM BROUGHT UP IN MEMORY, BY THE SAME ARITHMETIC, AND
  STORES NOTHING: the queries, `get_disk_index`, a quote, a price. So a
  query, and the transaction that follows it in the same block, are told the
  same figures. `diskState { block }` is the block the query runs in, and
  `takenThisBlock` what was taken in that block.
* `canPushTransaction(block)` answers by the row of bandwidth as it is
  stored; where its figures are of an earlier block than the one the queue
  names, nothing has been used in that block yet.

THE TIME OF A BLOCK PASSED is in no row, and the adjusters move by time. The
time passed, from the time the figures are of to the time of the block they
are brought up to, is spread evenly over the blocks passed, in whole
microseconds; what does not divide goes before the first of them. Two nodes
that bring the same figures up to the same block take the same steps at the
same times. (A block's time is whole seconds: for blocks a whole number of
seconds apart, at an even pace, the times are the blocks' own. Where the pace
was not even, an adjuster may take a window in a block earlier or later than
it would have; the time passed in all is the same.)

THE TIME A STEP IS HANDED. A block passed that is stepped by itself (below:
a single step, one that takes a use in) hands its adjuster NO MORE THAN ONE
WINDOW RUN OUT: the block's time, or the last second before a second window
has run out, whichever is earlier. THE LAST BLOCK PASSED IS HANDED ITS OWN
TIME, always, and so are the blocks taken at once. A window is a second, for
all three adjusters. So where the blocks passed came no more than a second
apart nothing is held back: at an even pace the figures are then exactly
what a step at every block's start left, at every block's own time. And so
they are when one block has passed, however long it took to come. The time
handed is by the adjuster's record and the blocks passed alone, so the write,
which brings the figures up in two parts at a tenth block, and a read, which
brings them up in one, come to the same figures: the test
`a_roll_taken_in_two_parts_at_any_block_is_the_roll_taken_whole` of
`service/src/tests/roll.rs` parts a roll at every block.

AFTER A STAND-STILL, or over blocks that came more slowly than that, the time
beyond one window a block is taken in AT THE END OF THE ROLL: by the blocks
taken at once, or, where every block passed is a single step, by the last of
them. The time given to falling is the time passed: a value whose use is
under its lower target at every step ends at the same figure however the time
is given out. What is not the same: the time held back falls or does not by
the use carried to the step that takes it in (the adjuster's rule for the
windows an operation takes in), not by the use of each block it was spread
over; and a rise made in a single step comes before that fall, not between
its parts. WHY: a step handed many windows can fall the whole way, a use
still averaged can drive the value up again in the same step, and the next
step falls again: a fall for every single step, in the transaction that
brings the figures up. A transaction that fails by its run limit moves no
figure, so the next would fail the same way. And where in a stand-still its
blocks came is not known: a use counted in one block is not a use through
the hours after it in which nothing was used.

WHAT IT COSTS. In `startTransaction`, the first call of every billed
transaction: two reads, of the node's status row and of the disk row; no
write and no call when the figures are of the block. THAT LOOK IS NOT MADE
ONCE A TRANSACTION: each of the calls `transact` makes of this service in a
billed transaction (`startTransaction`, `endTransaction`, and
`settlementStored` where it is made) makes it, and so does every read (`get`) and every
write (`save`, `put`) of a figure's row inside them, two rows read each time
(a read of the disk row has that row and reads the status row beside it; the
status row is decoded whole). The first billed transaction after a
block's start pays the roll and its writes (the two rows of bandwidth and
CPU, the disk row, the open bars; the index's points where one is due), which
`transact` tells as the system's (`systemStored` of `endTransaction`): nobody's charge.
THE TIME THE ROLL TAKES IS PART OF WHAT THE BLOCK'S FIRST PAYER IS BILLED:
it is run time of that payer's transaction, under `transact`'s default run
limit.

THE BOUND, whatever the number of blocks passed: a figure is stepped block by
block only while its average is above 0, and from then on all the blocks left
are taken at once. An average over `n` blocks that takes in a use of 0 falls
to `(n - 1) / n` of itself, rounded down; `n` is at most 255 (8 bits for
bandwidth and CPU, the refusal of `set_disk_params` for the surge), and from
the largest 64-bit average that is 10,027 steps. So bringing the figures up
takes AT MOST 10,028 SINGLE STEPS FOR EACH OF THE THREE FIGURES (bandwidth,
CPU, the surge), and one closed step in each of the two parts it is taken in
(below), and makes at most 32 points of the index. (At the defaults: 2,432
for the surge's 60 blocks, 196 for the 5 of bandwidth and CPU.)

THE ROUNDS OF A FALL. Inside a step an adjuster's fall over the windows that
ran out is its own loop, one round a window, ending at its floor, as in every
read of a price. ONE FALL IS AT MOST 200,000 ROUNDS, FOR EACH OF THE THREE
FIGURES, from any value there is: no setter takes a halving time at which the
largest value needs more to reach its floor ("A HALVING TIME HAS A SHORTER
LIMIT", above). A single step, handed one window at most, makes one round at
most; the blocks taken at once make one fall and at most a round more; and
where the last block passed is a single step it makes one fall, and nothing
is taken at once after it. So one roll makes at most 210,029 rounds (10,028,
200,000 and 1). BRINGING THE FIGURES UP TAKES THE ROLL IN TWO PARTS where a
block whose number is a multiple of ten passed before the last one (to that
block, for the history, and on), and each part may end in blocks taken at
once. The single steps of the two parts are those of the one roll and the
fall is one; each run of an adjuster after the run that ended the fall finds
the value at its floor and makes one round, and there are three such runs at
most. So bringing the figures up makes AT MOST 210,031 ROUNDS (10,028,
200,000 and 3) FOR EACH OF THE THREE FIGURES, whatever the time passed. The
loop is cut nowhere: the bound is on what may be set, and on the time a step
is handed.

WHAT A STRETCH OF BLOCKS WITH NO BILLED TRANSACTION LOSES. Not the figures,
where its blocks came no more than a window apart: they are what a step at
every block leaves (after a stand-still: THE TIME A STEP IS HANDED, above).
Two things that were written at
every block's start are written once for the stretch, by the transaction
that ends it:

* `block_summary` is emitted for the newest block passed whose number is a
  multiple of 10, with that block's figures. The other such blocks passed
  have no event.
* The bars take one sample, that of the block brought up to. A bar whose
  whole time passed inside the stretch does not exist, and a bar that was
  open when it began closes with what it had.

## NOT BUILT: a fall in one power

A choice written down with its cost, for whoever takes the adjusters up. NOTHING OF IT IS IN THE
SERVICE (gofractally/psibase#3478).

TODAY a fall over `n` windows is a loop of `n` rounds. Each round multiplies the value by
`F = 1 - rate / 1,000,000`, in 64-bit floats, and cuts it to a whole number; the loop ends at the
floor. Its cost grows with `n`. That is why a halving time has the limit it has ("Parameters",
above) and why a block passed is handed one window at most ("THE TIME A STEP IS HANDED").

WHAT IT WOULD BE. One operation for every `n`, 1 included: `max(floor, cut(value x F^n))`, with
`F^n` raised by squaring, in integers: at most 32 squarings and 32 multiplies of 64 by 64 bits
in 128, for any 32-bit `n`.

THE CONDITION IT IS SOUND ON. `F^n` is kept as a mantissa of 64 bits with a binary exponent, and
is rounded DOWN at every multiply. (Plain fixed point of 64 bits loses its digits as the power
shrinks, and "more windows, never a higher value" could then fail by a unit.) Kept so, the value
never rises (every factor is at most 1 and every rounding is down), nothing overflows, the floor
is reached by the `max`, and it is integers alone: the same on every node.

WHAT WOULD DIFFER from today's figures, which are cut to a whole number at EVERY window where
this cuts once an operation:

1. AN OPERATION OF ONE WINDOW is the same figure, but for a unit where the exact product and
   today's float product round apart (a value over 2^53 loses its low bits in a float). The
   lists of prices pinned block by block (`service/src/tests/adjuster_inside.rs`) would hold, or
   move by a unit.
2. AN OPERATION OF MANY WINDOWS differs in the last digits of a large value, and BY MUCH NEAR
   THE FLOOR. Today a value under `1,000,000 / rate` loses exactly 1 a window; in one power it
   goes on falling in proportion. At the default 385 parts per million, from 2,597 down to the
   floor of 1: 2,596 seconds today, about 18,600 then, some seven times as long.
3. "A FALL OVER `n` WINDOWS AT ONCE IS THE `n` FALLS TAKEN ONE BY ONE" is true today and would
   not be. Three things rest on it: the adjuster's own tests of windows taken together
   (`service/src/tests/adjuster.rs`); the blocks taken at once when the figures are brought up,
   with the two tests that hold them against the steps (`service/src/tests/roll.rs`); and a
   read of a price between two writes, which must be what the next write stores.

WHAT KEEPING (3) TRUE WOULD COST: an anchor in each record, the value as it stood when it last
rose or was set and what has passed since, the value being always `cut(anchor x F^windows)`
from there: 8 to 16 bytes more in each of the three rows (the two of bandwidth and CPU, and the
disk pricing row). It then holds by construction.

WHAT IT WOULD LIFT. The limit on a halving time would be 1,386,294 seconds again for all three
(3,818 and 4,545 today), and a block passed could be handed its whole time again: the bound of
200,000 rounds and the held time would both go.

THE RISE HAS THAT SHAPE ALREADY: one power by squaring, one multiply and one cut, saturating at
the largest value, in 64-bit floats. It could move to the same integer power; no bound needs it.
