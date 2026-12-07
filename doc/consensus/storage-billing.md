# Storage billing: what the node counts

gofractally/psibase#2437. The node counts, for each execution, the bytes its
writes add to and remove from the billed databases. Services read the counts
and decide what to charge; the node charges nothing and calls no service when
a row is written. This file is the definition both nodes implement. The
vectors are in `vectors/storage-billing.json`.

## The counters

An execution context is what the node makes to run one transaction, and
equally one callback, verification, query or trial run. Each has four
counters, unsigned 64-bit:

| Counter | Database |
|---|---|
| `objectiveAdded`, `objectiveRemoved` | `service` and `native`, counted together |
| `writeOnlyAdded`, `writeOnlyRemoved` | `writeOnly` |

- All four are zero when the context starts.
- They are changed by `kvPut` and `kvRemove` and by nothing else.
- They are never decreased. Nothing a service does undoes a count: not an
  abort, not a call that fails. (A failed transaction leaves no state, so its
  counts are seen by no one.)
- A write to any other database changes none of them.
- The node's own writes (the rows it writes when a block starts or ends, the
  rows of genesis) are not made through `kvPut` and are not counted.

`writeOnlyRemoved` is always zero today. It is in the result so that the
encoding does not change if removals there are ever counted.

## What a row costs

```
cost(key, value) = storageRowOverhead + max(key.len + value.len, storageMinObject)
```

computed in 64 bits.

- `key.len` is the length of the whole key the node stores the row under in
  its database: the prefix of the handle the service wrote through, followed
  by the key it passed. The handle's prefix includes the service's account
  where the node requires one. Nothing the store adds (the database's own
  tag) is counted.
- `value.len` is the length of the value passed.
- `storageRowOverhead` and `storageMinObject` are the two numbers of the
  chain's config row (below), as they were **when the execution context
  started**. A transaction that changes them is itself counted with the old
  numbers; the next execution uses the new ones.

## Which writes count

A write counts exactly when the node treats the database as chargeable for
the caller's run mode (C++ `getDbWrite(...).chargeable`, Rust
`get_db_write`): the `service`, `native` and `writeOnly` databases, written
in a transaction.

**`service` and `native`** (the node reads the row that is there):

| Write | Effect |
|---|---|
| `kvPut`, no row with that key | `objectiveAdded += cost(key, value)` |
| `kvPut`, a row exists | with `c0 = cost(key, old value)` and `c1 = cost(key, new value)`: `objectiveAdded += c1 - c0` if `c1 > c0`; `objectiveRemoved += c0 - c1` if `c1 < c0`; nothing if equal |
| `kvRemove`, a row exists | `objectiveRemoved += cost(key, old value)` |
| `kvRemove`, no row | nothing |

**`writeOnly`** (the node does not read rows there: a node may not have
them):

| Write | Effect |
|---|---|
| `kvPut` | `writeOnlyAdded += cost(key, value)`, whether or not a row with that key exists |
| `kvRemove` | nothing |

The count is made before the node's checks of a `native` row's content, and
before the row is written. A write that is then refused fails the
transaction.

## Reading them

```
kvGetStorageUsage() -> u32
```

A native function with no arguments. It makes the result 32 bytes and
returns 32; the bytes are read with `getResult`. They are the four counters
as they are at the call, each a little-endian u64, in this order:

```
objectiveAdded, objectiveRemoved, writeOnlyAdded, writeOnlyRemoved
```

(the pssz encoding of a struct of four u64 whose definition will not
change).

The caller must be a privileged service; otherwise the call fails with
`kvGetStorageUsage requires privileges`. A service may import the function
whether or not it is privileged: it is in the list of functions a service
may import, after `kvMax`.

The counters are those of the execution context the caller runs in, whatever
kind of execution it is. There is no separate rule for "outside a
transaction": a callback or a query has a context of its own, which started
at zero.

## The config row

`ConfigRow` has two more optional members at its end, after
`maxServicesPerTransaction`, in this order:

| Member | Type | When absent | Accepted |
|---|---|---|---|
| `storageRowOverhead` | optional u32 | 128 | 0 to 65536 |
| `storageMinObject` | optional u32 | 128 | 0 to 65536 |

A row that sets neither has the bytes it always had. The node checks the
range whenever the row is written, whoever writes it, after the limits on
calls, and refuses with `storageRowOverhead too big` or
`storageMinObject too big` (the first that applies, in that order).

## What is gone

- The node no longer calls `transact::kvNotify` when a service writes. A
  write makes no call: it adds no service to the transaction's count
  (`service-count.md`, the call of kind 3), uses no level of the call depth
  and none of the stack.
- `kvGetTransactionUsage` and the per-service deltas behind it.

There is no activation height. A chain whose blocks were made by a node that
called `kvNotify` cannot be replayed by a node that does not, and the
reverse.

## Vectors

`vectors/storage-billing.json`:

- `sequences`: writes made in one execution, on a chain with the two numbers
  given, after the writes of `setup` were made in an earlier execution, and
  the four counters at the end. They include a row removed and one of equal
  cost added under another key (added equals removed: net zero), a replaced
  row crossing `storageMinObject` in each direction, rows below it, the
  `writeOnly` rules, and numbers other than 128.
- `config`: the bytes of config rows with the two members, the numbers the
  node bills with, and whether the row is accepted.
- `usage`: the 32 bytes of a result.

Each node runs them: Rust in
`rust/node/psinode-native/tests/native_functions.rs`
(`storage_usage_is_as_the_vectors_say`) and
`rust/node/psinode-native/src/native_functions.rs`
(`the_storage_numbers_are_as_the_vectors_say`).
