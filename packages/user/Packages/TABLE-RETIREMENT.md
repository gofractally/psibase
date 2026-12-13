# Dropping and reusing tables

What `packages` lets a service's schema become when its package is installed again, how the rows of a table
that left the schema are deleted, what that costs (measured), and what is proposed and still open.

There is no registry of dropped tables. Only the service can read or delete the rows under its own table
numbers, so nothing has to be remembered about a number: it is enough that nothing is stored under it when a new
table starts on it.

## The rule (`Packages::setSchema`, src/Packages.cpp)

1. A table that the new schema leaves out is accepted, with rows or without. The rows stay where they are.
2. A table that the new schema declares is accepted if it continues the recorded table of that number: optional
   members appended, the same indexes. Rows do not matter.
3. Any other table that the new schema declares is accepted only if NOTHING IS STORED under its number: a number
   that the recorded schema does not have (new, or coming back after it was left out), another row type, other
   indexes.

| The new schema | Outcome |
|---|---|
| leaves a recorded table out | Accepted, always |
| appends optional members to a table's row; same indexes | Accepted, as before |
| declares a number the recorded schema does not have; nothing stored | Accepted |
| the same, something stored | Refused: `Cannot declare table T: table N still has rows: delete them first` |
| changes a table's row type incompatibly; nothing stored | Accepted |
| the same, something stored | Refused: `Incompatible update for table T: <path>: <reason>: table N (T) still has rows: delete them first` |
| changes a table's indexes; nothing stored | Accepted |
| the same, something stored | Refused: `Cannot change indexes for table T: table N (T) still has rows: delete them first` |

(In the first refusal `T` is the new table's name: nothing is recorded about what is stored. In the others it is
the recorded table's.) Gaps in the table numbers are fine.

**Nothing stored** means: no key at all under the table's prefix in the `service` database. The prefix is the
service's account (8 bytes) and the table number (2 bytes) (`psibase::tablePrefix`); under it, index 0 holds the
rows and indexes 1.. hold the secondary keys. So a secondary key left behind without its row counts as a row.

**A number that was left out comes back only empty**, also with the row type it had: nothing is recorded for it,
so the rows under it are not known to be of that type. A release that leaves a table out by mistake is therefore
not undone by declaring the table again; the rows are still the service's, and its code can read them by key and
write them to a table under another number.

**Events** (history, merkle): unchanged. An event cannot be removed and its type can only evolve. An emitted
event is not a row the service can delete: there is no "empty" to wait for.

**How `packages` reads another service's rows.** It is not privileged, and `db` gave a service only its own
prefix. `db` lets the account `packages` open any prefix of the `service` database, read only
(packages/system/Db/src/Db.cpp). So this change is two packages, Db first, then Packages. With the new Packages
and the old Db, an install that adds a table or reshapes one is refused by `db` (`packages cannot read from
another service's prefix`).

### Two things accepted unseen (exceptions to rule 3, both needed for a chain to boot)

Both were tried without the exception (logs `packages-test-literal.log`, `packages-test-literal2.log`):

- **A service's first schema.** When nothing is recorded for the service, nothing is compared and nothing is
  read: the schema is accepted whatever is stored. Without this a chain does not boot (`Failed to boot: ...
  Cannot declare table TransactStatusTable: table 0 still has rows`): the services of the first block have rows
  before any schema is recorded, and `packages` records the other services' schemas in the very table its own
  schema declares. It is also what a service met on an old chain needs if it was deployed (`setCode`) and used
  before it ever recorded a schema: its first `setSchema` says what its rows are, as it always did. A recorded
  schema cannot be removed, so this is no way around the rule. From the first schema on, the rule holds.
- **A number new to a database no transaction can read.** `writeOnly` is not read in a transaction and
  `subjective` / `session` are each node's own. For a table there, a change of row type or indexes is refused
  (`...: table N (T) is in the subjective database, whose rows cannot be read in a transaction`), and leaving it
  out is accepted. Declaring a number that the recorded schema does not have there is accepted without a look.
  Refusing it would mean that no service could ever add such a table (without the exception the boot stops at
  `Cannot declare table PendingRequestTable: table 0 is in the session database, ...`, and with only the first
  exception every later upgrade that adds one would be refused). What is given up: a number left out of such a
  database and declared again later with another type is not caught; what a node still holds under it is read
  with the new type.

Both are for the owner to confirm. Each is one condition in `setSchema` (`if (auto existing = ...)`, and
`if (prev)` before the refusal for an unreadable database).

## Deleting the rows

The rows are in the service's key space: only its own code can delete them. No row type is needed, a row is
deleted by its key. There is no platform action and no platform policy for this: each service exposes its own
action, names it and guards it as it sees fit (anyone, its own account, a role of the app). The crate
`psibase-retire` (retire/, beside this note) is a library for the body of that action:

```rust
pub fn table_prefix(table: u16) -> Vec<u8>
pub fn sweep_prefix(prefix: &[u8], max: u32) -> (u32, bool)   // (deleted, seen empty)
pub fn sweep_tables(tables: &[u16], max_rows: u32) -> u32     // deleted
pub fn sweep_one(tables: &[u16])                              // one key; nothing at all for an empty list
```

Every key under the given table numbers of the calling service is deleted, rows and secondary keys alike;
`max_rows` counts keys. The crate asks nobody which tables and tells nobody what it did: when nothing is left
under a number, the next `setSchema` that declares it finds that out by itself.

```rust
/// The table numbers this service declared once and left
const RETIRED_TABLES: &[u16] = &[3];

#[action]
fn cleanup(max: u32) -> u32 {
    // this service's own check, if it wants one
    psibase_retire::sweep_tables(RETIRED_TABLES, max)
}
```

A number must never be given while the schema declares its table: the rows of a live table would be deleted.
For a Rust service the service macro guards that (rust/psibase_macros, `service_tables_macro.rs`): a
`const RETIRED_TABLES: &[u16] = &[..];` in the tables module is the service's own note of the numbers it left.
The macro lets exactly those numbers be gaps, refuses a table declared with one of them, and still refuses any
other gap, so a table removed or misnumbered by accident does not compile. It is no registry: nothing of it
reaches the chain, and a number is taken off the list in the release that declares it again.

`sweep_one` deletes one key from inside an action that writes anyway (it opens the prefix for writing, which a
query may not do). It is a function of the library like the others, not something the platform does for a
service.

## Measurements

Throwaway node (psinode of the private tools, DevDefault booted from the borrowed packages, then this Db and
Packages installed over them), test service `retiretest` (packages/user/RetireTest: four releases of one
service). Rows of the dropped table: 40-byte data with one secondary index, 185 billed bytes a row (two keys).
Fuel in units of the billing token (4 decimals). Logs: `retire-prove.log`, `retire-measure.log`.

These were measured on the EARLIER build of this change, in which `cleanup` asked `packages` for the list of
tables and told it when one was empty (the two extra calls of the `cleanup` lines below). `sweep_tables` makes
neither call now; the `cleanup` times were not measured again. `touchSweep` is `sweep_one`, unchanged. The
rule as it is now was proved end to end on the same node (`retire-prove2.log`: 32 of 32 checks).

**Cost of an action with and without `sweep_one`** (an update in place of one row; 10 runs each, twice):

| Action | Fuel billed | Time of the action in the trace (median, ns) | Calls to other services |
|---|---|---|---|
| `touch` (no `sweep_one`) | 69 | 20,771 / 23,750 | 1 |
| `touchSweep` (one key deleted) | 69 | 24,666 / 25,938 | 2 |
| `touch`, table empty | 69 | 20,646 | 1 |
| `touchSweep`, table empty (one seek) | 69 | 24,666 | 2 |
| `cleanup(1)` | 69 | 41,209 | 4 |
| `cleanup(10)` | 69 | 62,250 | 4 |
| `cleanup(5)`, nothing to delete | 69 | 29,000 | 2 |

`sweep_one` adds about 2 to 4 microseconds and one call (`db.open` for the dropped table's prefix), whether or not it
finds a key. It does not show in the bill: every one of these transactions was billed the same 69 units.

**Is the bounty positive?** It depends on who calls, because of how freed bytes are settled today (vserver,
`finishTx`: of `r` bytes removed, the payer gets `min(r, P)` where `P` is the bytes the payer itself has paid
for; they become its reserved bytes and `P` drops by as much. The rest goes to a pool shared by all accounts in
proportion to their bytes paid for).

| Caller | Call | Fuel | What it received |
|---|---|---|---|
| An account that paid for 38 bytes in all | `touchSweep`, 3 actions (3 keys) | 0 more than without | 38 bytes reserved once (its own 38 paid bytes), then nothing |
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

## Proposal (not built): typed gradual migration

For a change of row type or indexes of a table that has rows, which stays refused. It needs nothing new from
`packages`: the author leaves the old table out (its number goes on `RETIRED_TABLES`), declares the new table
under a new number, and supplies `migrate_one(old row bytes) -> new rows`. Reads of the new table that miss fall
back to the old prefix, migrate that row and delete it (in writing actions; a query reads through without
writing); the service's cleanup moves `max` more a call instead of only deleting. When nothing is left under
the old number it is free again. An index change is the same with an identity `migrate_one`. What is missing
is a typed read of the old prefix: the service macro could keep the old row type for a number on
`RETIRED_TABLES` and generate the fallback.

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
  installer's grouping, as it was before this change.

## Who is credited when rows are deleted (the billing finding)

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
that has paid for nothing and deletes somebody else's dropped rows gets nothing for them beyond its share of the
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
the pool nothing. Deleting dropped rows becomes worth a stranger's transaction once
`share × bytes per call × price per byte` exceeds the cost of the call (69 units here; about 1.1 units a byte and
about 90 bytes a key were measured, so with ten keys a call any share above roughly 7% pays).

## Open

- The two things accepted unseen (above) are exceptions to the rule as the owner stated it.
- A table left out of `writeOnly`, `subjective` or `session` and declared again with another type is not caught.
- A number that was left out comes back only empty, even with the row type it had (above).
- Deleting somebody else's dropped rows does not pay under current billing (above): a billing decision, outside
  this change.
- The C++ SDK has no counterpart of `psibase-retire` or of the macro's `RETIRED_TABLES`
  (`DbTables<Db, A, void, C>` already leaves a hole for a number).
