# Dropping and reusing tables

What `packages` lets a service's schema become when its package is installed again, how the rows of a table
that left the schema are deleted, what that costs (measured), and what is proposed and still open.

There is no registry of dropped tables, no action and no query about them. Only the service can read or delete
the rows under its own table numbers. What `packages` keeps is what it recorded anyway: the last declaration of a
table number stands for as long as something may be stored under the number.

## The rule (`Packages::setSchema`, src/Packages.cpp)

1. A table that the new schema leaves out is accepted, with rows or without. The rows stay where they are, and
   the table's declaration (row type and indexes) is kept.
2. A table that the new schema declares is compared with the LAST DECLARATION of its number, whether the schema
   recorded before has the table or left it out. If it continues that declaration (the same row type or optional
   members appended, the same indexes) it is accepted. Rows do not matter. This is one test, the one a table
   that never left has always had.
3. Any other table that the new schema declares is accepted only if NOTHING IS STORED under its number: a number
   never declared, another row type, other indexes.

| The new schema | Outcome |
|---|---|
| leaves a recorded table out | Accepted, always; its declaration is kept while something is stored |
| declares a table (in the schema, or left out earlier) with the same or an evolved row type; same indexes | Accepted, rows or not |
| changes its row type incompatibly; nothing stored | Accepted |
| the same, something stored | Refused: `Incompatible update for table T: <path>: <reason>: table N (T) still has rows: delete them first` |
| changes its indexes; nothing stored | Accepted |
| the same, something stored | Refused: `Cannot change indexes for table T: table N (T) still has rows: delete them first` |
| declares a number never declared (or forgotten, below); nothing stored | Accepted |
| the same, something stored | Refused: `Cannot declare table T: table N still has rows: delete them first` |

(`T` is the name in the last declaration; in the last refusal, where there is none, the new table's.) Gaps in
the table numbers are fine.

So a table left out BY MISTAKE is brought back by the next release declaring it again: over its rows, with the
type it had or one that evolves from it. And a number takes a different table only once the service has
deleted what is stored under it.

**Nothing stored** means: no key at all under the table's prefix in the `service` database. The prefix is the
service's account (8 bytes) and the table number (2 bytes) (`psibase::tablePrefix`); under it, index 0 holds the
rows and indexes 1.. hold the secondary keys. So a secondary key left behind without its row counts as a row.

**The kept declaration.** `InstalledSchema`, the row that holds a service's recorded schema, has one more
member, appended and optional: `dropped`, a list of `DroppedTables { types, database }`: the tables left out, as
`TableInfo` exactly as the schema had them, per database, with the type document they resolve in (one copy per
`setSchema` that left tables out; the service's account pays for it like for its schema). No table was added
to `packages` and nothing else reads or writes it. Each `setSchema` of the service rewrites it:

- a table of the recorded schema that the new one leaves out is added, unless nothing is stored under it;
- a kept table whose number the new schema declares is removed: the new declaration is the record from then on
  (also when it is a new type on an emptied number: the old type is gone for good);
- a kept table under whose number nothing is stored any more is removed. From then on the number is as one
  never declared.

Nobody who reads a service's schema sees a dropped table as a table: `getSchema`, `packages+1`'s `/schema` and
the testers (libraries/psibase/tester/src/tester.cpp, rust/psibase/src/tester.rs) all take the row's `schema`
member, which holds only what the service declares now. The Rust twin of the row
(rust/psibase/src/services/packages.rs) has the member too.

A table that was left out under a build of `packages` that kept nothing has no kept declaration: it comes back
only empty (`Cannot declare table ...`).

**Events** (history, merkle): unchanged. An event cannot be removed and its type can only evolve. An emitted
event is not a row the service can delete: there is no "empty" to wait for.

**How `packages` reads another service's rows.** It is not privileged, and `db` gave a service only its own
prefix. `db` lets the account `packages` open any prefix of the `service` database, read only
(packages/system/Db/src/Db.cpp). So this change is two packages, Db first, then Packages. With the new Packages
and the old Db, an install that adds, drops or reshapes a table is refused by `db` (`packages cannot read from
another service's prefix`).

## Tables outside the chain's state: what the rule can and cannot see

`writeOnly` is not read in a transaction. `subjective` and `session` are each node's own: what is stored there
differs from node to node, and `session` is emptied when a node restarts. So for a table there "nothing is
stored" is not a fact of the chain at all, and no transaction may depend on it. What a transaction does have is
the record. The rule for these three databases uses only that:

- a number that has a declaration (in the schema, or kept from a schema that left it out) is accepted only with
  a type that continues it. Another row type or other indexes are refused, in the same release or any later
  one: `...: table N (T) is in the subjective database, whose rows cannot be read in a transaction`;
- its declaration is kept for good when it is left out: nothing can show that the number is empty;
- to really change such a table, the app declares the new shape under a NEW number and leaves the old one out;
- a number NEVER declared there is accepted without a look (the second exception below).

What stays unseen: a service that has no recorded declaration for a number and yet wrote under it (code that
writes raw keys, or a table dropped under a build that kept nothing). Nothing recorded can catch that.

## Two things accepted unseen (exceptions to rule 3, both needed for a chain to boot; not yet ruled on)

Both were tried without the exception (logs `packages-test-literal.log`, `packages-test-literal2.log`):

- **A service's first schema.** When nothing is recorded for the service, nothing is compared and nothing is
  read: the schema is accepted whatever is stored. Without this a chain does not boot (`Failed to boot: ...
  Cannot declare table TransactStatusTable: table 0 still has rows`): the services of the first block have rows
  before any schema is recorded, and `packages` records the other services' schemas in the very table its own
  schema declares. It is also what a service met on an old chain needs if it was deployed (`setCode`) and used
  before it ever recorded a schema: its first `setSchema` says what its rows are, as it always did. A recorded
  schema cannot be removed, so this is no way around the rule. From the first schema on, the rule holds.
- **A number never declared in a database no transaction can read** (above). Refusing it would mean that no
  service could ever add such a table: without the exception the boot stops at `Cannot declare table
  PendingRequestTable: table 0 is in the session database, ...`, and with only the first exception every later
  upgrade that adds one would be refused.

Each is one condition in `setSchema` (`if (auto existing = ...)`, and `if (prev)` before the refusal for an
unreadable database).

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
reaches the chain, and a number is taken off the list in the release that declares it again (to bring the
table back over its rows, or to start another on the emptied number).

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
rule as it is now was proved end to end on throwaway nodes (`retire-prove3-upgrade.log`: 29 of 29 checks;
`retire-prove3-seven.log`: 16 of 16).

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

## Where it was run

- Throwaway nodes only for the cases of the rule (refused with rows, accepted when empty, a dropped table back
  over its rows with its own or an evolved type): node :8480 (29 of 29, upgraded from the build proposed before
  this one) and node :8482 (16 of 16), which is A CHAIN BOOTED FROM THE VERY BUILD THE SCRATCH CHAIN :8380 RAN (the
  seven-table one, with a real row in its registry) and then upgraded.
- On the scratch chain :8380 itself (real accounts, 2026-12-12): this Packages was installed over the seven-table
  build and accepted; Chat's registry entry had been emptied by its `cleanup` before, so nothing was left under
  the old table 6; Chat's recorded schema reads as before (tables 1 to 8). THE CASES ABOVE WERE NOT REPEATED
  THERE, by decision: it would put a test service (RetireTest) and its accounts on that chain, and the node booted
  from its build shows the same upgrade.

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

- The two things accepted unseen (above) are exceptions to the rule as the owner stated it, not yet ruled on.
- A kept declaration in `writeOnly`, `subjective` or `session` is never forgotten, and each `setSchema` that
  leaves tables out keeps a copy of the type document they resolve in. Nothing trims either.
- A table left out under a build that kept nothing comes back only empty.
- Deleting somebody else's dropped rows does not pay under current billing (above): a billing decision, outside
  this change.
- The C++ SDK has no counterpart of `psibase-retire` or of the macro's `RETIRED_TABLES`
  (`DbTables<Db, A, void, C>` already leaves a hole for a number).
