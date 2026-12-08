# VirtualServer: the disk interface

gofractally/psibase#2445. What `vserver` offers for disk reservations, the surge
fee and the disk price index: actions, settlement, events, queries, types and
parameters. The specification is the design book's `services/virtual-server.md`;
this note is the interface as built, for whoever builds on it.

Declarations: `rust/psibase/src/services/virtual_server.rs` (Rust),
`service/cpp/include/services/system/VirtualServer.hpp` (C++).

## Units

| Figure | Unit |
|---|---|
| Disk | Billed bytes: a row is `row_overhead + max(key + value, min_object)` (`get_storage_cost`) |
| Tokens | The billing token's smallest unit (`u64`), or a decimal string in queries. Every decimal in a query has a twin ending `Units` with the whole number |
| A price of disk (spot price, surge fee, index) | Tokens per MB: per 1,000,000 bytes (`DISK_PRICE_BYTES`) |
| A rate in parts per million | `ppm` |

## Actions

| Action | Who | Does |
|---|---|---|
| `buy_disk(bytes: u64)` | Any account, for itself | Reserve. Takes `bytes` from the curve. The sender's reservation grows by `bytes` and its cost basis by the curve's price. The sender's fuel pays the curve's price and the surge fee. Fails if the fuel does not cover it |
| `sell_disk(bytes: u64)` | Any account, for itself | Give back. Returns `bytes` of the sender's reservation to the curve. The sender's fuel is credited the lesser of `bytes x cost basis / reserved x (1 - give_back_fee)` and what the curve releases. The rest of what the curve releases is the fee receiver's |
| `get_disk_account(user) -> DiskAccount` | `user` | The reservation and its cost basis, the bytes paid for and their cost in use, the bytes accrued from the pool, the account's own average of bytes taken |
| `get_disk_cost(bytes: u64) -> Quantity` | Anyone | The full price for the SENDER of taking `bytes` from the market now: curve + network surge + the sender's account surge. What `buy_disk(bytes)` charges |
| `disk_ref_quote(bytes: u64) -> Quantity` | Anyone | What `sell_disk(bytes)` would pay the SENDER now |
| `get_disk_index() -> DiskIndex` | Anyone, any service | The index, the spot price, the running sum and its block |
| `get_disk_params() -> DiskParams` | Anyone | The parameters |
| `set_disk_params(params: DiskParams)` | The service itself | Sets all of them |
| `get_storage_cost() -> StorageCost` | Anyone | `row_overhead`, `min_object` |

Removed: `set_storage_refund_fee`, `StorageCost.refund_fee_ppm`, the refund of
tokens on a net decrease.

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
its cost in use, and off its bytes paid for. No action asks for it. It writes only when `x > 0`.

The payer's credit moves once, for the sum. `transact` takes one counter
reading per root action more than before and calls no service for it.

## Types

```rust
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

pub struct StorageCost { pub row_overhead: u32, pub min_object: u32 }
```

A service that wants the average price over a span of its own keeps
`cumulative` and `block` at the span's start, and divides the wrapping
difference by the number of blocks.

## Events (history)

`disk_moved(account, kind: u8, bytes: u64, tokens: i64, curve: u64, net_surge: u64,
acct_surge: u64, basis_delta: i64, reserved: u64, paid: u64, cost_basis: u64, spot_price: u64,
block_num: u32, time_sec: u32)`

| `kind` | Name | `tokens` | `curve` | `basis_delta` |
|---|---|---|---|---|
| 1 `DISK_RESERVE` | Reserve | curve + both surge fees, paid | The curve's price | + the curve's price |
| 2 `DISK_USE_RESERVED` | Use from the reservation | 0 | 0 | - the used bytes' share of the basis (it joins the cost in use) |
| 3 `DISK_USE_MARKET` | Use from the market | curve + both surge fees, paid | The curve's price | 0 |
| 4 `DISK_FREE` | Free | 0 | 0 | + the freed bytes' share of the account's cost in use |
| 5 `DISK_GIVE_BACK` | Give back | negative: what the account was paid | What the curve released; less `-tokens` is the fee receiver's | - the returned bytes' share of the basis |
| 6 `DISK_POOLED` | Removed beyond the bytes paid for: deposited in the pool | 0 | 0 | 0 |
| 7 `DISK_REDEEMED` | Bytes of the pool accrued to the account, made its reserved bytes at the start of a transaction | 0 | 0 | + the bytes' share of the account's cost in use, as for a free |
| 8 `DISK_RETURNED` | Bytes that were no account's while no account had paid for any: returned to the market | 0 | What the curve released, all of it the fee receiver's | 0 |

`reserved`, `paid` and `cost_basis` are the account's after the movement; `spot_price`
is the curve's after it. A root action that uses more than the reservation
holds emits a 2 and then a 3.

`block_summary(block_num: u32, time_sec: u32, net_usage_ppm: u32, cpu_usage_ppm: u32,
disk_usage_ppm: u32, cpu_price: u64, net_price: u64, disk_used: u64, disk_reserved: u64, disk_pool: u64,
disk_unpaid: u64,
disk_capacity: u64, spot_price: u64, surge_fee: u64, surge_ppm: u64, disk_index: u64)`,
every 10 blocks.

| Field | Meaning |
|---|---|
| `time_sec` | The block's time, seconds since 1970 |
| `cpu_price`, `net_price` | The price of one billable unit of CPU time and of network, in tokens |
| `disk_used` | Bytes stored, the unpaid ones among them |
| `disk_reserved` | Bytes accounts hold reserved and unused. The accounts' alone, as `reserved` is in `diskState` and `diskDays` |
| `disk_pool` | Bytes in the pool of freed bytes |
| `disk_unpaid` | Bytes stored that nobody paid for |
| `disk_capacity` | All there is. Left = capacity - used - reserved - pool |
| `spot_price` | The curve's price, per MB |
| `surge_fee` | The network surge fee, per MB: `spot_price x surge_ppm / 1,000,000` |
| `surge_ppm` | The network surge as parts per million of the curve's price |
| `disk_index` | The index, per MB |

The UI event `Billed` is unchanged in layout. Its `disk_cost` is what bytes
from the market cost (curve and surge) less what give-backs paid.

## Queries (GraphQL, `vserver`)

| Query | Gives | Auth |
|---|---|---|
| `diskState` | `capacity used reserved poolBytes unpaid left` (bytes; `reserved` is the accounts' alone), `paid` (the sum of all accounts' bytes paid for), `collateral`, `spotPrice`, `surgeFee`, `surgePpm`, `index`, `indexWindowBlocks`, `cumulative`, `takenThisBlock`, `avgTaken`, `targetRate`, `block` | None |
| `diskAccount(account)` | `reserved`, `paid`, `accrued` (bytes of the pool accrued to it), `redeemable` (what its next transaction's start makes reserved: `min(accrued, paid)`), `costBasis`, `costInUse` (what its disk in use cost: the tokens its bytes paid for stand for), `avgCost` (per MB), `taken` (the average, decayed to now), `allowance`, `surgePpm` (the account's own surge on its next byte), `giveBackValue` (what giving it all back pays) | The account |
| `diskQuote(bytes, account)` | `reserve { curve networkSurge accountSurge total }`: buying `bytes` from the market. `useFromReservation`, `use { curve networkSurge accountSurge total }`: storing `bytes`. `giveBackBytes`, `giveBack`, `giveBackFee`: giving `bytes` back | The account, if one is named. Without one: no account surge, no reservation |
| `diskCost(bytes, account)` | `diskQuote.reserve.total` | As `diskQuote` |
| `diskParams` | `DiskParams` | None |
| `diskDays(days)` | Per UTC day, oldest first, at most 366: `day` (days since 1970), `spotOpen spotHigh spotLow spotClose`, `surgeOpen surgeHigh surgeLow surgeClose` (per MB), `used reserved pool unpaid capacity` and `index` at the day's close. From `block_summary` events | None |
| `resourceDays(days)` | `cpuUnitNs`, `netUnitBits` (the billable units now), and `days`: per UTC day, oldest first, at most 366, `day`, `cpuOpen cpuHigh cpuLow cpuClose`, `netOpen netHigh netLow netClose`: the price of one billable unit, in the billing token. From `block_summary` events | None |
| `diskAccountDays(account, days)` | Per UTC day, oldest first, at most 366: `day`, and the account's `reserved`, `paid` and `costBasis` at the day's close (as its last movement up to then left them). From `disk_moved` events | The account |
| `diskHistory(account, first, last, before, after)` | The account's `disk_moved` events, oldest first, as a connection (`edges { cursor node }`, `pageInfo`; at most 1000 a page). Each node has the event's fields (`account kind bytes tokens tokensUnits curve netSurge acctSurge basisDelta reserved paid costBasis spotPrice`) and `block` (the block it happened in) and `time` (that block's time, seconds since 1970, a number). `kind` is `reserve`, `useReserved`, `useMarket`, `free`, `giveBack`, `pooled`, `redeemed` or `returned` | The account |
| `blockUsageHistory(...)` | `block_summary` events, with the fields above | None |
| `diskPricing` | The curve's row: `remainingCapacity maxCapacity curveD maxReserve collateral reserved unpaid spotPrice utilizationPct` | None |

The per-day queries read events through the event query service: nothing is
kept per day in objective state. They cover the days whose events the node
asked still has, and a day's high and low are of the summaries of every 10
blocks. `block_summary` is indexed on `time_sec` and `disk_moved` on `account`.

`serveSys` answers the queries above, then GraphiQL, then falls through to the
service's own site in Files (`serve_site(&request, "site")`), where `r-ipfs` is
installed.

Removed: `diskRefund`, `storageCost { refundFeePpm }`, `diskPricing { feePpm feePct reserve relayShortfall relayExcess }`.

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
| Disk account, per account | `reserved`, `paid`, `cost_basis`, `cost_in_use`, `reading` (the pool's figure when `accrued` was brought up to date, 128 bits), `accrued`, `taken`, `last_block`: 68 bytes of figures, 76 with the account | A root action of that payer with a net, `buy_disk`, `sell_disk`, a redemption |
| The pool, one row | `bytes`, `sum_paid`, `figure` (128 bits): 32 bytes | Read at the start of every transaction whose payer has bytes paid for. Written when bytes are pooled or redeemed and when any account's bytes paid for change |
| Capacity pricing | `remaining_capacity`, `max_reserve`, `max_capacity`, `curve_d`, `collateral`, `reserved` (all accounts, and the pool), `unpaid` | Any movement but a redemption |
| Disk surge, one row | The block, this block's net bytes from the market, the average, the multiplier, the running sum of the index | Bytes taken from or returned to the market; once a block |
| Index points, one row | 16 points of the running sum across the window | Every `index_window_blocks / 16` blocks |
| Disk parameters, one row | `DiskParams` | `set_disk_params` |
