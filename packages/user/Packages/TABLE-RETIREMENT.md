# Table retirement

What `packages` lets a service's schema become when its package is installed again, how the rows of a table
that left the schema are collected, what that costs (measured), and what is proposed and still open.

## The rule (`Packages::setSchema`, src/Packages.cpp)

Only a schema incompatibility blocks an install, and only if the table is not empty.

| Change to a recorded table | Outcome |
|---|---|
| Members appended, optional; same indexes | Accepted, as before |
| Row type changed incompatibly, or indexes changed, table EMPTY | Accepted |
| The same, table has rows | Refused: `Incompatible update for table T: <path>: <reason>: table N (T) still has rows: delete them first`, or `Cannot change indexes for table T: table N (T) still has rows: delete them first` |
| Table left out of the new schema | Accepted, always. If it has rows it is recorded as RETIRING |
| A retiring table's number declared again, old rows remain | Refused: `Cannot declare table N again: retired table N (T) still has rows: delete them first` |
| The same, no rows remain | Accepted; the entry is forgotten |

Those two refusals are the only ones for tables. Declaring a retired number again over the old rows is refused
because the old rows would be read as rows of the new type.

**Empty** means: no key at all under the table's prefix in the `service` database. The prefix is the service's
account (8 bytes) and the table number (2 bytes) (`psibase::tablePrefix`); under it, index 0 holds the rows and
indexes 1.. hold the secondary keys. So a secondary key left behind without its row counts as a row, and a
table is never taken as empty while anything of it is stored.

**Other databases.** Only `service` can be read in a transaction. `writeOnly` cannot be read in a transaction
and `subjective` / `session` are each node's own, so nothing a transaction decides can depend on them. For a
table there: an incompatible change is refused (`... table N (T) is in the subjective database, whose rows cannot
be read in a transaction`); leaving it out is accepted and it is recorded as retiring, for good (nothing can show
that it is empty), so its number in that database cannot be declared again. The same number in another database
is another table.

**Events** (history, merkle): unchanged. An event cannot be removed and its type can only evolve. An emitted
event is not a row the service can delete: it stays in the chain's event log and in what indexes and proofs were
made from it, and is read with the recorded type for as long as it is kept. There is no "empty" to wait for.

**The record.** `RetiringTableTable` (appended to the tables of `packages`, which its own rule accepts): `service`,
`db`, `table`, `name`, `prefix`, `since` (block number). Read with:

- `Packages::retiring(service) -> [RetiringStatus { table, hasRows }]` (an action; `hasRows` is absent for a
  database that cannot be read);
- `packages+1`, GraphQL: `retiring(service: "...") { db table name prefix since hasRows }`.

An entry is forgotten when its table is found empty: by `setSchema` of the service, or by
`Packages::retired(service)`, which anyone may call and which returns how many tables are still retiring.

**How `packages` reads another service's rows.** It is not privileged, and `db` gave a service only its own
prefix. `db` now lets the account `packages` open any prefix of the `service` database, read only
(packages/system/Db/src/Db.cpp). So this change is two packages: Db and Packages. With the new Packages and the
old Db, a schema that removes or reshapes a table is refused by `db` (`packages cannot read from another service's
prefix`); every other install is unaffected, because the read is made only when a table is removed or reshaped
or a service has retiring tables.

## Collecting the rows

The rows are in the service's key space: only its own code can delete them. No row type is needed, a row is
deleted by its key. The crate `psibase-retire` (retire/, beside this note) has the one helper and both ways to
use it:

```rust
psibase_retire::sweep_retired(max_rows) -> u32   // asks packages for the list; deletes up to max_rows keys
psibase_retire::sweep_one(RETIRED)               // RETIRED: &[u16], compiled in; deletes one key
```

Every key under a retiring prefix is deleted, rows and secondary keys alike; `max_rows` counts keys.

**(2) `cleanup(max)`**: an action the service exposes, `fn cleanup(max: u32) -> u32 { sweep_retired(max) }`.
Anyone may call it. It is bounded by `max`, and does nothing and writes nothing when nothing is retiring. The
call that sees a table empty tells `packages` (`retired`), so the entry clears by itself.

**(1) Piggyback**: `psibase_retire::sweep_one(RETIRED);` as the first line of an action that writes. One key
per action.

- It is a line per action, not per service: the service macro and the C++ dispatcher are not changed (see
  the proposal below).
- It must be placed only in actions that write. It opens the retired prefix `ReadWrite` (through `db`, which
  grants a write handle only under the caller's own account); a query may not write, so the line in a query
  would abort it. Nothing in the crate can tell the two apart today: the author does.
- It asks `packages` nothing. The table numbers are a constant of the release that drops the tables, so the
  marker is set by the same package that changes the schema: code and schema cannot disagree for longer than
  the install itself.
- Zero reads when nothing is retiring means `RETIRED` is empty: then `sweep_one` is an inlined test of a
  constant and compiles to nothing. After the table is collected and before the next release, an action still
  pays one seek that finds nothing (measured below). The marker is cleared by the next release: remove the
  number once `retiring` shows nothing. Removing it early is safe (the rows stay for `cleanup`). Listing a
  number whose table the schema still declares is NOT safe: live rows would be deleted. `sweep_retired` cannot
  make that mistake, since its list is what `packages` recorded.

## Measurements

Throwaway node (psinode of the private tools, DevDefault booted from the borrowed packages, then this Db and this
Packages installed over them), test service `retiretest` (packages/user/RetireTest: four releases of one
service). Rows of the retired table: 40-byte data with one secondary index, 185 billed bytes a row (two keys).
Fuel in units of the billing token (4 decimals). Logs: `retire-prove.log`, `retire-measure.log`.

**Cost of an action with and without the piggyback** (an update in place of one row; 10 runs each, twice):

| Action | Fuel billed | Time of the action in the trace (median, ns) | Calls to other services |
|---|---|---|---|
| `touch` (no piggyback) | 69 | 20,771 / 23,750 | 1 |
| `touchSweep` (one key deleted) | 69 | 24,666 / 25,938 | 2 |
| `touch`, table empty | 69 | 20,646 | 1 |
| `touchSweep`, table empty (one seek) | 69 | 24,666 | 2 |
| `cleanup(1)` | 69 | 41,209 | 4 |
| `cleanup(10)` | 69 | 62,250 | 4 |
| `cleanup(5)`, nothing retiring | 69 | 29,000 | 2 |

The piggyback adds about 2 to 4 microseconds and one call (`db.open` for the retired prefix), whether or not it
finds a key. It does not show in the bill: every one of these transactions was billed the same 69 units.

**Is the bounty positive?** It depends on who calls, because of how freed bytes are settled today (vserver,
`finishTx`: of `r` bytes removed, the payer gets `min(r, P)` where `P` is the bytes the payer itself has paid
for; they become its reserved bytes and `P` drops by as much. The rest goes to a pool shared by all accounts in
proportion to their bytes paid for).

| Caller | Call | Fuel | What it received |
|---|---|---|---|
| An account that paid for 38 bytes in all | piggyback, 3 actions (3 keys) | 0 more than without | 38 bytes reserved once (its own 38 paid bytes), then nothing |
| The same | `cleanup(5)` (5 keys) | -69 | 0 |
| The account that had paid for the rows (3,700 bytes) | `cleanup(10)` | -69 | 966 bytes reserved |
| The same | `cleanup(100)` (the last 22 keys) | -69 | 2,098 bytes reserved |
| The same | `sell_disk(3064)` | | +3,381 units of fuel: 1.10 a byte |

So: for the account that paid for the rows, positive from the first key (a key here is worth about 100 units,
a call costs 69). For anyone else, negative: a stranger pays 69 a call and is credited nothing beyond the bytes
it has itself paid for, and what it does receive is its own paid bytes turned into reserved ones, not a gain.
The bytes it frees go to the pool: of the 636 bytes that the stranger's eight deletions took out of the reach
of the account that had paid for them, that account accrued 6 from the pool and 38 went to the stranger. Under current billing `cleanup` is not a bounty for the public; it
is a way for those who paid to take their bytes back. A public bounty needs the settlement to credit the deleter.

## Proposals (not built)

**Generating the hook.** Rust: the service macro knows the table numbers. A retired slot is declared instead of
deleted, e.g. `#[retired_table(index = 3)]`, which (a) refuses at compile time a table declared with that
index, (b) generates `cleanup(max)`, and (c) with `#[psibase::service(sweep = true)]` makes the dispatcher call
`sweep_one` before every action not marked as read-only. The macro sees every action, so the author marks the read-only ones once
instead of placing a line in each writing one. C++: `DbTables<Db, A, void, C>` already leaves
a hole for a table number (`makeTable` skips `void`), so `void` slots are the compiled-in list; `PSIBASE_DISPATCH`
can generate `cleanup` and the sweep before an action the same way. With no retired slot, neither generates
anything: zero cost. When this exists, `psibase-retire` moves into `rust/psibase` and the C++ SDK gets the same
helper.

**Typed gradual migration.** For a change of row type or indexes of a table that has rows, which stays refused
today. The author keeps the old table as a retired slot WITH its old row type, declares the new table under a new
number, and supplies `migrate_one(old) -> new rows`. The schema records the pair (old number, new number), and
`packages` accepts it as it accepts a retirement. Reads of the new table that miss fall back to the old one,
migrate that row and delete it (lazy, on access, in writing actions; a query reads through without writing).
The same sweep moves one more row per action, or `max` per `cleanup`, by calling `migrate_one` instead of only
deleting. When the old prefix is empty the entry clears as a retiring one does. Index changes are the same
thing with an identity `migrate_one`. This needs the hook above, since the row type is involved.

## What a refused `setSchema` leaves of an install

Read from the installer (`rust/psibase/src/package.rs`), not run as a test of its own; the one refused install
seen on a running chain (Chat, whose room tables had changed) behaved as read.

- An account's part of an install is ONE group of actions: the account's creation, its code (`setCode`, or
  `setCodeStaged` on a running chain), its flags and `packages::setSchema`
  (`install_account_group`, package.rs:970-1027). A group is put into one transaction whole
  (`impl ActionGroup for Vec<Action>`, package.rs:1346; `TransactionBuilder::push` starts a new transaction
  BEFORE a group that would not fit, it never divides one). So when `setSchema` aborts, the service's new code is
  not set: code and recorded schema cannot come apart.
- A package that keeps a site in Files, installed on a running chain, is one group altogether
  (`package_actions`, package.rs:1516-1552, `one_group`): the removal of what the old version had, every
  account's code, flags and schema, the switch of the site, the postinstall actions and the record of the
  install. A refused `setSchema` there leaves the old version entire: old code, old pages, old record.
- What does remain after a refusal is inert: the chunks of the new site already uploaded to Files (content
  addressed; a later install finds them and uploads nothing) and the code staged with `stageCode`, which takes
  effect only when the service's own `setCodeStaged` names it. Nobody is told to remove either.
- A package WITHOUT a site in Files (or installed without an uploader) is several transactions: one per
  account, then each other action on its own. A refusal for the second service of such a package leaves the
  first service already on its new code and schema, and the package's record at the old version. That is the
  installer's grouping, as it was before this change; the new rule only makes the refusal rarer.

## Who is credited when rows are deleted (the billing finding, with the rule as it stands)

`packages/system/VirtualServer/service/src/tables/disk.rs`, `Disk::settle_root_action` (line 695), called for
each root action with the bytes it added and removed and the transaction's payer:

1. `own = min(removed, paid)` where `paid` is the bytes the PAYER has itself paid for (line 699). Those bytes are
   the payer's: they cancel what the action adds, and what is left over is freed into the payer's reservation
   (`free`, line 808), which the payer may give back for tokens.
2. `removed - own` go to THE POOL (`to_pool`, line 729) and are divided among all accounts in proportion to their
   bytes paid for. No tokens move.
3. `free_beneficiary` (line 488) is "the one place that decides" who a free credits: the payer, and the comment
   gives the reason for the cap: the node does not record who paid for a row.

So the one who deletes IS the one credited, but only up to what that account has itself paid for. An account
that has paid for nothing and sweeps somebody else's retired rows gets nothing for them beyond its share of the
pool (measured above: 69 units spent, 0 returned), and an account that has paid for much is credited for rows it
never paid for, up to its own total.

The owner's stated rule is "the deleter gets the credit, and everyone else gets a share". The smallest change
that says that (PROPOSAL; `vserver` is not changed here):

    let own    = removed.min(paid);                    // as today
    let beyond = removed - own;
    let bounty = beyond * DELETER_SHARE_PPM / 1_000_000;   // one new constant in the billing config
    free(payer, own + bounty - added …)                // the deleter's, whoever paid
    to_pool(payer, beyond - bounty)                    // everyone's share, as today

One constant and three lines in `settle_root_action`; `to_pool` and the curve are untouched. What the comment
at line 683 warns of remains true and is the thing to decide with the number: bytes credited beyond what the
payer paid for are disk gained outside the market, so a service could write rows at its users' cost and have a
favoured account delete them. With the share at 0 this is today's rule; at 1,000,000 the deleter takes all and
the pool nothing. A sweep of retired rows becomes worth a stranger's transaction once
`share × bytes per call × price per byte` exceeds the cost of the call (69 units here; about 1.1 units a byte and
about 90 bytes a key were measured, so with ten keys a call any share above roughly 7% pays).

## Open

- The owner has not chosen between (1) the piggyback and (2) `cleanup`. Both are behind one helper; a service
  can have either or both.
- The bounty is not positive for a stranger under current billing (above). Whether freed storage should credit
  the deleter is a billing decision, outside this change.
- Tables of `writeOnly`, `subjective` and `session` retire for good: their numbers cannot be reused.
- An install is several transactions. What a refused `setSchema` leaves of the rest of the package (the new
  code) was not examined here.
- `rust/psibase`'s `services::packages` does not have `retiring` / `retired`: the crate declares them itself.
