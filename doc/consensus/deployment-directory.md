# Deployment directory

Every block header carries `deploymentRoot`, 32 bytes: the root of a tree with one leaf for
each account that has deployed something. A leaf is made from two rows the node holds for the
account: its code row (its program) and its row of code entries (what else it has published;
kind 1 names the folder of its pages and plugins). A client that trusts a header can check,
with a short proof, what an account has at that block.

This file is the rule. It is written so that a second implementation reaches, in every block,
the same root, the same rows and the same state delta.

## How to read this file

A rule is followed by where the Rust node holds it: a label and lines, such as `node:530-535`.
The lines are those of the commit this text was written against.

| Label | File |
|---|---|
| `lib` | `rust/psibase/src/deployments.rs` |
| `tables` | `rust/psibase/src/native_tables.rs` |
| `node` | `rust/node/psinode-native/src/deployments.rs` |
| `db` | `rust/node/psinode-native/src/db.rs` |
| `block` | `rust/node/psinode-native/src/block_context.rs` |
| `checks` | `rust/node/psinode-native/src/native_functions.rs` |
| `forks` | `rust/node/psinode-native/src/fork_db.rs` |
| `deltas` | `rust/node/psinode-native/src/state_deltas.rs` |
| `headers` | `rust/node/psinode-native/src/header_validation.rs` |
| `record` | `rust/node/psinode-native/src/state_delta.rs` |
| `run` | `rust/node/psinode/src/run.rs` |
| `http` | `rust/node/psinode-http/src/deployment.rs` |
| `wire` | `rust/node/psinode-http/src/deployment_wire.rs` |
| `test` | `rust/node/psinode-native/tests/deployment_root.rs` |

One rule has no line beside it: that a row of account 0 is refused (3.4). Its code is not in
that commit. It is in the work of gofractally/psibase#3374.

The vectors are `vectors/deployment-tree.json` (leaves and trees) and
`vectors/block-header-v2.json` (headers). In this file a row or a key is written in hex, a
byte at a time; a hash is 32 bytes and SHA-256 is the only hash.

## 1. What is consensus

- The header member (section 2).
- The row of code entries: its table, its key, its bytes and the check at every write
  (section 3).
- What a leaf covers, and its bytes (section 4).
- The tree: its hashes and the rows of native table 33 (section 5).
- Which rows of the tree the end of a block puts and removes, and in what order of accounts
  (section 6).

Not consensus: the actions that write the row of code entries (section 9), and the proof
address, the proof's type and the feed (section 10).

## 2. The header member

1. Every block's header has `deploymentRoot`, 32 bytes: the root of the tree as the block
   leaves it. This holds from a chain's first block (`headers:36-57`, `block:790-803`,
   `test:1526-1593`).
2. A header without the member is refused wherever a node takes a header:
   - a block's header, before the block is held and again where the block is executed
     (`forks:461-463`, `block:876-880`);
   - a light record's header (`rust/node/psinode-native/src/fork_db_light_records.rs:164-165`);
   - a header that comes before a snapshot, and each header of a snapshot's file
     (`rust/node/psinode-native/src/fork_db_snapshot.rs:559-561`,
     `rust/node/psinode/src/load_snapshot.rs:596-599`);
   - the head of a state that is taken: a store that is opened, a snapshot, a state that is
     signed (`forks:178-191`, `forks:1899`);
   - the head a state delta or a set of them makes, and the header that names the delta
     (`deltas:856-863`, `deltas:1046-1051`, `deltas:1077`).
3. There is no switch. No setting of a node and no row of a chain's state turns the rule on
   or off: the check reads the header and nothing else (`headers:53-57`, `block:790-793`).
   The variable `PSIBASE_DEPLOYMENT_PROOFS` of 10.1 decides only whether a node serves
   proofs.
4. The member is the last of `BlockHeader` and the fifth optional place of its packed type
   (`rust/psibase/src/block.rs:800-807`, `rust/psibase/src/block_id.rs:298-304`). It stays
   optional in the type; the rule is that every block has it. With it the fixed part of a
   header is 172 bytes, and the root is the header's last 32 bytes
   (`rust/psibase/src/block_id.rs:875-877`; [header-v2.md](header-v2.md), section 1,
   rule 5).
5. The root is in the bytes a block's id is the hash of, so the producer's signature covers
   it (`rust/psibase/src/block_id.rs:306-312`; [header-v2.md](header-v2.md), section 2).
6. A node never copies the root of a block it is sent. It makes the root from its own state
   (section 6), puts it in the header, and makes the id from that header
   (`block:1504-1517`). A block whose id is not the id the node made is refused as invalid
   (`forks:1203`, `forks:2935-2939`).
7. In `vectors/block-header-v2.json` the four `deploymentCases` have the form a block's
   header has: `deploymentRoot-neither`, `deploymentRoot-authCode`,
   `deploymentRoot-previousDelta` and `deploymentRoot-all`. Each is marked `"use": "rule"`.
   The seven `cases` have no member. They stay as cases of the codec, and each is marked
   `"use": "codec"`: a header no block may carry
   (`rust/node/psinode-net/tests/block_header_v2.rs:6-14`, lines 424-433 of the same file).

## 3. The two rows a leaf is made from

Both rows are in the `native` database. A key there is the table number in two bytes, most
significant first, the index in one byte, then the key's members (`tables:2234-2236`).

### 3.1 The code row (table 2)

- Key, 11 bytes: `00 02`, `00`, then the account number in 8 bytes, most significant first
  (`tables:2240-2242`).
- Row: the PSSZ of `CodeRow { codeNum, flags, codeHash, vmType, vmVersion }`
  (`tables:720-727`).
- A leaf takes `codeHash`, `vmType` and `vmVersion`. It takes nothing of `flags`
  (`lib:73-76`).

### 3.2 The row of code entries (table 34)

- Key, 11 bytes: `00 22`, `00`, then the account number in 8 bytes, most significant first.
  It is the code row's key with another table (`tables:2243-2249`, `tables:2923-2934`).
- Row: the PSSZ of `CodeEntriesRow { account, entries }`, where an entry is
  `CodeEntry { kind, hash }`: one byte and 32 bytes (`tables:782-785`, `tables:813-816`).
- An account with no entry has no row (`tables:896-897`).
- The node gives no kind a meaning. It stores the hashes and never opens, runs or judges
  what they name. Kind 1 names the folder of an account's pages and plugins
  (`tables:754-757`).

The bytes of a row with n entries, 16 + 38 n in all (`tables:2966-3010`):

| Bytes | What |
|---|---|
| `0c 00 00 00` | the size of the row's fixed part: 12 |
| 8 bytes | the account number, least significant byte first |
| `0c 00 00 00` | where the list begins: 12 bytes after the start of the fixed part |
| n times 4 bytes | where each entry begins, counted from the start of the list: 4 n for the first, 34 more for each next one; least significant byte first |
| n times 34 bytes | each entry: `21` (the size of its fixed part, 33), the kind, the 32 bytes of the hash |

A row of one entry is 54 bytes, and of two 92. The longest row has all 255 kinds and is
9,706 bytes (`tables:866-868`, `tables:2942-2960`).

### 3.3 The check at every write

Bytes under a key are a row of table 34 only if they pass this check, in this order. The
first rule broken gives the refusal (`tables:818-826`, `tables:906-931`).

1. The bytes are no longer than the longest row. Longer bytes are refused before anything is
   decoded.
2. The bytes are exactly the packing of a row: nothing the type does not have, and no byte
   too many (`rust/psibase/src/block_id.rs:37`).
3. The key is the key of the row's account.
4. The row has at least one entry.
5. Entry by entry, in the row's order: the kind is not 0; the hash is not 32 zero bytes; the
   kind is above the kind of the entry before.

So a row has at most 255 entries, one a kind, in rising order of kind, and an account's
entries have exactly one row of bytes (`tables:901-902`).

Where the check is made:

- At every put of a row of table 34 by a service in a block. A row that fails it fails the
  write, and with it the transaction (`checks:705-716`, `checks:761-762`,
  `checks:1836-1857`).
- At every row of table 34 in a state delta that a joining node applies (`checks:1013-1014`,
  `deltas:663-665`, `deltas:694-696`).

The code row has its own check at the same two places: the bytes are a `CodeRow`, and the
key is the key of `codeNum` (`checks:360-397`, `checks:735-736`, `checks:925-938`).

A service may remove a row of table 34. An account whose last entry goes has no row
(`checks:1311-1327`, `checks:1335-1346`).

### 3.4 Account 0

A row of account 0 is refused, in the code table and in table 34 alike, at a service's put
and in a state delta. The first block refuses a service of account 0
(`rust/node/psinode-native/src/transaction_context.rs:721`).

## 4. The leaf

### 4.1 Which accounts have one

An account has a leaf when its code row has a `codeHash` that is not 32 zero bytes, or when
it has a row of code entries. Otherwise it has none (`lib:61-90`).

| The account has | Leaf | Cases of the vectors (4.6) |
|---|---|---|
| a code row with a hash, and no row of entries | yes | `code row alone` |
| a row of entries, and no code row | yes | `kind 1 alone`, `kind 7 alone`, `kinds 2 and 255` |
| a row of entries, and a code row whose hash is zero | yes | `code row with no hash, and kind 1` |
| a row of entries, and a code row with a hash | yes | `code row and kind 1`, `code row and kind 7`, `code row and kinds 1, 2 and 7` |
| a code row whose hash is zero, and no row of entries | no | `code row with no hash` |
| neither row | no | `no row` |

Account 0 has no leaf. The end of a block gives it none (`node:479-481`), and bytes under
the leaf's key of account 0 are not a leaf's row (`lib:135-137`).

### 4.2 What a leaf holds

| Part | Bytes | From |
|---|---|---|
| site | 32 | the hash of the entry of kind 1; 32 zero bytes where the account has none (`lib:77-79`) |
| code | 32 | `codeHash` of the code row; 32 zero bytes where there is no code row, or one whose hash is zero (`lib:73-74`) |
| vm | 2 | `vmType`, then `vmVersion`; both zero where code is zero, whatever the code row says (`lib:73-76`) |
| further | 33 each | every entry of a kind from 2 to 255, in rising order of kind: the kind, then the hash (`lib:80-82`) |

By design a leaf does not commit to:

- the code row's `flags`: no part of a leaf is made from them (`lib:73-76`);
- the difference between no code row and a code row whose hash is zero: both give 32 zero
  bytes of code and two zero bytes of vm (`lib:73-76`).

### 4.3 The leaf's row

The row of table 33 that holds a leaf (`lib:96-106`):

| Bytes | What |
|---|---|
| 0 to 31 | site |
| 32 to 63 | code |
| 64 | vm type |
| 65 | vm version |
| then 33 for each further entry | the kind (1 byte), the hash (32 bytes) |

A leaf with no further entry has a row of 66 bytes. Each further entry adds 33. The longest
row has kinds 2 to 255 and is 8,448 bytes.

### 4.4 The leaf's hash

The hash of a leaf is the SHA-256 of these bytes (`lib:111-117`):

| Bytes | What |
|---|---|
| `40` | one byte |
| 8 bytes | the account number, least significant byte first |
| the rest | the leaf's row |

So 75 bytes are hashed for a leaf with no further entry, and 33 more for each further entry.

The bytes hashed hold no count of the entries, and no mark of their own but the first byte.
They read in one way all the same (`lib:96-117`, `lib:121-152`, `lib:179-189`):

- every part has a fixed width;
- the length of the whole gives the number of further entries;
- the further kinds rise from 2;
- the first byte is `40` for a leaf, `41` for a fork and `42` for the tree with no leaf.

### 4.5 A row that is not a leaf

Bytes under a leaf's key are a leaf's row only in the one form above (`lib:121-152`):

- the length is 66 or more, and what is past 66 is a whole number of 33s;
- the account is not 0, and site, code and the further entries are not all absent;
- vm is zero where code is zero;
- the further kinds rise strictly, the first above 1;
- no further hash is 32 zero bytes.

### 4.6 Vectors

`leaves` of `vectors/deployment-tree.json` has 15 cases. Each gives the account, its code
row, its entries, and then `row`, `hashed` (the bytes of 4.4), `hash` and `key`, or
`hasLeaf` false and no bytes.

| Cases | What they show |
|---|---|
| `code row alone`, `code row and kind 1`, `kind 1 alone` | no further entry: 66 and 75 bytes |
| `code row with no hash, and kind 1` | code and vm are zero though the code row has a vm version |
| `kind 7 alone`, `code row and kind 7` | one further entry: 99 and 108 bytes |
| `code row and kinds 1, 2 and 7`, `kinds 2 and 255` | two further entries: 132 and 141 bytes |
| `no row`, `code row with no hash` | no leaf |
| `account 1`, `account 2`, `account 3`, `account with the highest bit alone`, `account of all ones` | accounts by number, for the trees of 5.4 |

The case `code row and kind 1`, part by part:

```
key     00 21 01 40 5c5dc00000000000
row     b2 (32 times)   site: the hash of the entry of kind 1
        b1 (32 times)   code
        00 01           vm type, vm version
hashed  40
        0000000000c05d5c   the account, least significant byte first
        the row
hash    727347df4ed3eecf1eca9d3b479421d66363a93c4cbc189e30f26d8a4a8a3f98
```

The case `code row and kinds 1, 2 and 7` has the same parts and then two further entries:

```
row     d2 (32 times)   site
        d1 (32 times)   code
        00 02           vm type, vm version
        02 d3 (32 times)   the entry of kind 2
        07 d4 (32 times)   the entry of kind 7
hash    80f312aa14f64f9e2350ea2713e928af7d64288c2e1ec3073bd31d51e7bf61fe
```

## 5. The tree

### 5.1 Shape

The tree is a binary radix tree over the 64 bits of the account number, with no node that
has one child (`node:4-10`).

- A node is named by a prefix: a length in bits, 0 to 64, and that many of the highest bits
  of an account number, the bits below them zero.
- A leaf has length 64. Its prefix is the account number.
- A fork has a length from 0 to 63 and two children. Every leaf under it has the fork's
  prefix in its highest bits. The leaves whose next bit is clear are under the left child,
  and those whose next bit is set are under the right child.
- A fork exists only where leaves part: its length is the number of highest bits that its
  two children's prefixes share (`node:115-126`).

So the set of accounts that have a leaf fixes the shape, and the tree is the same in
whatever order the leaves came (`node:593-614`, `node:768-780`). With no leaf there is no
node. With one leaf the root is that leaf. With more, the root is the fork at the highest
bit in which two of the accounts differ.

### 5.2 Hashes

| Node | The bytes hashed |
|---|---|
| no leaf at all | the one byte `42` (`lib:187-189`) |
| leaf | `40`, the account number least significant byte first, the leaf's row (`lib:111-117`) |
| fork | `41`, one byte for the bit, the left child's hash, the right child's hash: 66 bytes (`lib:179-186`) |

The bit of a fork is 63 less its length: 0 is the least significant bit of the account
number and 63 the most (`node:124`).

The root of the tree is the hash of its root node. The root of a tree with no leaf is the
hash of `42`: `df7e70e5021544f4834bbee64a9e3789febc4be81470df629cad6ddb03320a5c`
(`node:200-202`).

### 5.3 The rows of table 33

Table 33 is in the `native` database (`tables:73-77`).

| Row | Key | Value |
|---|---|---|
| root row | `00 21 00` (`node:24`) | one link, to the root node: 41 bytes |
| leaf | `00 21 01`, `40`, the account number in 8 bytes, most significant first (`node:25`, `node:88-94`) | the leaf's row (4.3) |
| fork | `00 21 01`, the fork's length in one byte, its prefix in 8 bytes, most significant first | two links, to the left child and then to the right: 82 bytes (`node:128-131`, `node:220-227`) |

A link names a node, 41 bytes (`node:95-114`):

| Bytes | What |
|---|---|
| 0 to 7 | the node's prefix, most significant byte first |
| 8 | the node's length |
| 9 to 40 | the node's hash |

Rules of the rows:

- A link's length is at most 64, and its prefix has no bit set below its length
  (`node:102-105`).
- A fork's row is under the key its two links give: the length is the number of highest bits
  the two prefixes share, and the prefix is the left one cut to that length. That length is
  less than each child's length, and the left prefix is the smaller (`node:115-126`).
- The root row is there only while the tree has a leaf (`node:287-295`, `node:415-426`).
- A tree of N leaves has N leaf rows, N - 1 fork rows and the root row, and a tree with no
  leaf has no row (`node:609-613`).

### 5.4 Vectors

`trees` of `vectors/deployment-tree.json` has six cases. Each names the leaves it is made
of, and gives the root and every row of table 33 in key order: `no leaf`, `one leaf`,
`two that part at the lowest bit`, `two that part at the highest bit`, `the five by number`
and `every case that has a leaf`.

The case `two that part at the lowest bit` (accounts 2 and 3), with H2 and H3 for the two
leaves' hashes:

```
00 21 00                      0000000000000002 3f <root>     the root row
00 21 01 3f 0000000000000002  0000000000000002 40 <H2>       the fork: length 63, bit 0
                              0000000000000003 40 <H3>
00 21 01 40 0000000000000002  the leaf's row of account 2
00 21 01 40 0000000000000003  the leaf's row of account 3

root = SHA-256(41 00 H2 H3)
     = 0c8430e0460e4b74aede7d0fd73f6b3473be81285ab871b691efcc395d664616
```

## 6. The end of a block

A node brings the tree up to date once in a block: when the block's transactions have run,
and before the block's id is made. The rows it writes are part of the block's state, and
the root goes into the header (`block:1504-1517`).

### 6.1 Which accounts are looked at

An account is looked at when a transaction the block kept put or removed its code row or
its row of code entries. That is a write to the `native` database under a key of 11 bytes,
index 0, table 2 or 34 (`node:27-37`). No other write is a reason to look at an account: not
a write to another table, and not a write of any service's own rows (`node:683-718`).

- The account is noted where the change is made (`db:3736-3740`, `db:3792-3794`).
- A transaction that is undone leaves no account to look at, and neither does a nested
  session that is abandoned: what was noted since it began is dropped with its changes
  (`db:2691`, `db:2905-2907`, `test:1179-1244`).
- A put that leaves a row as it was still notes the account. The account is looked at and
  nothing is written for it (6.3; `test:1246-1311`).
- An account is looked at once, however many writes named it (`db:3810-3821`,
  `test:1360-1369`).
- Account 0 is not looked at (`node:479-481`).

### 6.2 The order

The accounts a block wrote are taken in rising order of their numbers, whatever order the
block wrote them in (`db:3815-3821`, `node:481-484`).

The order is a rule of consensus through the block's state delta, not through the root. The
tree a block leaves, and so its root, is the same in any order (`node:593-614`). The rows
written on the way are not. A fork made for one account and removed for the next is a row
the block wrote: the block's state delta has a record of it, the removal of a row that was
not there, and the header of the next block names that delta (6.4; `record:223-234`). Two
nodes that took the accounts in different orders would make different headers.

The test is `the_accounts_of_a_block_are_taken_in_rising_order` (`test:1420-1519`). In one
of its blocks rising order never makes the fork of the block's two accounts, and falling
order would make it and remove it. In the next, rising order makes that fork and removes it,
and falling order would not write it.

### 6.3 The steps

With no account to look at, nothing is read and nothing is written, and the block's root is
the root of the block before (`node:531-533`).

Otherwise the root row is read, once. The root it names must be the root in the header of
the block before, and with no root row that is the root of a tree with no leaf
(`node:191-202`, `node:474-477`, `block:251-255`). Before a chain's first block the tree has
no leaf (`block:796-803`).

Then, for each account in order, the leaf is made again from the account's two rows as the
block's transactions left them (section 4; `node:445-470`), and the tree is changed
(`node:228-286`):

1. Go down from the root. At a fork whose prefix is in the account's highest bits, read the
   fork's row and go to the child on the account's side. Stop at a leaf, at a node whose
   prefix is not in the account's highest bits, or at once where the tree has no leaf.
2. The account has no leaf now, and the node stopped at is not its leaf: write nothing.
3. The account has no leaf now, and the node stopped at is its leaf: remove the leaf's row.
   Where there is a fork above it, remove that fork's row; the fork's other child takes the
   fork's place. Put again every fork above that, with the changed link.
4. The account has a leaf now, and the node stopped at is its leaf with the same hash: write
   nothing.
5. The account has a leaf now, and the node stopped at is its leaf with another hash: put
   the leaf's row. Put again every fork above it, with the changed link.
6. The account has a leaf now, and the node stopped at is another node: put the leaf's row.
   Put a new fork whose children are that node and the new leaf, the smaller prefix on the
   left. Put again every fork above it, with the changed link.
7. The account has a leaf now, and the tree has no leaf: put the leaf's row. It is the root.

Last, if the root is not the root of the block before, the root row is put with the link to
the new root node, or removed where no leaf is left (`node:287-295`, `node:485`). The root
is the one the block's header carries (`node:494`, `block:1506-1511`).

### 6.4 What is written, and what is not

- Rows of table 33, and no other row, are put or removed by these steps.
- A leaf that is as it was writes nothing: not its row, not a fork above it, not the root
  row (`node:254-262`, `test:1246-1311`).
- A block that wrote no code row and no row of code entries does not read the tree at all
  (`node:531-533`, `test:1337-1344`).
- No row of any service is read. A leaf comes from the two rows of section 3 and from
  nothing else (`node:12-13`, `node:445-470`).

Which keys are put or removed is part of the rule, not only what the rows hold afterwards.
Every key a block writes in `native` has a record in the block's state delta, also where the
row ends as it began and where it is made and removed within the block
(`record:96-101`, `record:223-234`, `db:3744-3748`, `db:3795-3799`;
[state-deltas.md](state-deltas.md), section 2, "Which record a row has"). The header of the
next block names that delta.

### 6.5 What it costs, and the bound

The work is for each account whose code row or row of code entries a kept transaction of
the block wrote, whether its leaf changed or not. It is not for each leaf that changed
(`node:515-529`, `test:1246-1311`).

The work is charged to no transaction. It runs after the block's transactions, and its
reads and writes go to the store directly, outside the path that counts a service's writes
(`block:1504-1510`, `node:171-181`, `checks:1845-1863`).

| For | Reads | Writes | Hashes |
|---|---|---|---|
| the block, if it looks at any account | the root row, once | the root row, at most once | none |
| each account looked at | its code row and its row of code entries; at most 64 forks | its leaf's row, at most once; at most 64 forks | at most 64 to check the forks read (`node:203-215`); one of the leaf (`node:255-259`); at most 64 of the forks put (`node:220-227`) |

One changed account under 64 forks costs 2 row reads, 65 reads of the tree and 66 writes of
the tree, and no account costs more (`test:1313-1358`). The node counts the reads and the
writes on each thread (`node:39-66`).

### 6.6 The end of a block does not fail from what a block holds

Every row that a block wrote, and that the steps read, was held to its form at its write
(7.1). In a node that runs blocks the tree's rows are written by these steps alone. So
nothing a block holds can make the end of a block fail (`node:497-506`). What can stop it
is damage to the node's own state or store (section 8). Rows that came by a snapshot were
not held to their form one by one (7.3).

## 7. How rows reach a node, and what is checked on each road

There are three roads: a block the node runs, state deltas, and a snapshot. They do not
check the same things.

### 7.1 A block the node runs

| Row | How it is written | What holds it to its form |
|---|---|---|
| code row | a service's put | its check (`checks:735-736`, `checks:360-397`) |
| code row, in the first block | the node itself, for each service the block names (`rust/node/psinode-native/src/transaction_context.rs:735-742`, `rust/node/psinode-native/src/vm_engine.rs:26-48`) | the node packs the row itself |
| row of code entries | a service's put | the check of 3.3 (`checks:761-762`) |
| row of table 33 | the steps of 6.3 and nothing else: a service's put or removal there is refused (`checks:763-769`, `checks:1305-1327`, `checks:1342-1346`) | the steps write it |

### 7.2 State deltas

A node that joins by state deltas takes the rows from the deltas. The tree's rows travel in
the delta with the code rows and the rows of code entries: all are rows of `native`
(`record:96-101`, `deltas:655-701`).

- Each row of `native` in a delta is held to its form: a code row to its check
  (`checks:925-938`), a row of code entries to the check of 3.3 (`checks:1013-1014`), a row
  of table 33 to the form below (`checks:909-913`, `node:136-165`).
- The root row is checked against the head's header: it names the header's root, and it is
  absent where the header's root is the root of a tree with no leaf (`deltas:856-863`,
  `deltas:1046-1051`, `node:415-426`).
- The leaves are not made again from the code rows and the rows of code entries. The tree is
  taken as the deltas give it.

The form of a row of table 33 in a delta, by its key and its bytes alone:

- under the root row's key it is one link;
- under any other key the key is 12 bytes, begins `00 21 01`, has a length of at most 64,
  and has no prefix bit set below the length;
- with length 64 it is a leaf's row (4.5);
- with a smaller length it is two links, and the key is the key those two links give (5.3);
- a removal is held to its key only.

A row of a delta that fails its form is refused, and that is the delta's fault, not this
node's (`node:136-141`).

### 7.3 A snapshot

A snapshot carries the `native` database whole, table 33 with it. The tree is carried, not
made again: the rows are put as they come, from a file
(`rust/node/psinode/src/load_snapshot.rs:735-746`) or from other nodes
(`rust/node/psinode-native/src/fork_db_snapshot.rs:333-362`).

- No row of `native` is held on this road to the check a write gets: not a code row, not a
  row of code entries, not a row of the tree.
- Only the root row is checked against the head's header, as in 7.2
  (`rust/node/psinode/src/load_snapshot.rs:819-834`,
  `rust/node/psinode-native/src/fork_db_snapshot.rs:989-991`, `forks:4259-4275`,
  `forks:178-191`, `node:415-426`).
- The forks and the leaves are not read, and no hash below the root row is checked.

The loader of a snapshot file reads every code row to find the verify services, and refuses
a file with a code row that does not decode (`rust/node/psinode/src/load_snapshot.rs:797-817`).
That is a read of the row, not the check a write gets.

A row that is not of its form is not found on this road. Where the end of a later block
reads it, it is damage (section 8).

### 7.4 A state the node opens

A state the node opens from its own store gets the same check of the root row, and no other
(`forks:424-432`).

## 8. Damage

What can stop the end of a block (`node:497-506`):

- a row of the tree that does not decode (`node:95-107`, `node:128-134`);
- a fork that is not there, or that is not the fork its link names (`node:203-215`);
- a root row that does not name the root in the header of the block before
  (`node:474-477`);
- a code row or a row of code entries that is not of its form (`node:450-470`);
- the store's own failure.

Each of these is the node's own error and says nothing of the block. It leaves the end of
the block as `Error::Storage`, with a text that begins `deployment tree: `. A store with no
room keeps its own kind, `Error::StorageFull` (`node:507-513`, `node:534`,
`rust/node/psinode-native/src/error.rs:98-113`).

The start of a block stops in the same way where the head of the node's own state has a
header without the root: `Error::Storage`, with a text that begins the same
(`block:790-803`).

What the node then does:

- A node that was sent the block does not take it. The block is not marked invalid and is
  not rejected, and no other fork is tried. The head stays on the block before. The node
  remembers the block as "not executed" with the error's text (`forks:2927-2930`,
  `forks:3309-3320`, `forks:3408-3417`).
- A node that was producing the block produces none, and remembers it as "not produced"
  (`forks:5251-5266`).
- Either node then says so once and stops (`run:739-756`, `run:1010-1012`).
- With the damage mended, the same node takes the same block (`test:1071-1164`).

## 9. Who writes the rows

Rows of table 34 are written through the `setcode` service. Only its interface is described
here. It is declared in `rust/psibase/src/services/setcode.rs`:

- `setEntry(account, kind, hash)` sets the account's entry of that kind to that hash. A
  hash of 32 zero bytes removes the entry, and removing the last entry removes the row.
  Kind 0 is refused. The sender is the account itself, or the account consented to exactly
  this write in this transaction. A write that leaves the row as it is writes nothing
  (lines 84-99).
- `authEntry(account, kind, hash)` is the sender's consent, for the rest of the
  transaction, to one `setEntry` of exactly this account, kind and hash by any sender
  (lines 101-109).

The actions are not consensus. The row, its check and the leaf are: whatever writes a row of
table 34 meets the check of 3.3.

A row of table 34 is counted to whoever pays for the write, as any row a service writes
(`checks:1845-1863`). The rows of table 33 are the node's own. No service can write them
(`checks:1305-1327`), and they are outside "consumed" storage
(`packages/system/VirtualServer/service/src/lib.rs:228-243`, lines 261-268 of the same
file).

## 10. Outside consensus: the proof address and the feed

A node can serve proofs and a feed of changes. Their types and addresses can change without
a change of the rule.

### 10.1 The proof address

A node serves it only when its environment has `PSIBASE_DEPLOYMENT_PROOFS=1`
(`http:24-32`). It answers a plain GET (`http:290-322`).

| Address | Answer |
|---|---|
| `/native/deployments` | the chain id, the head's header packed without `authCode`, and the block's signature (`http:48-73`, `http:88-126`) |
| `/native/deployments/<account>` | the same, and the account's proof |

With `Accept: application/pssz` the answer is the PSSZ of `Envelope` (`wire:10-21`),
otherwise JSON.

| Status | When |
|---|---|
| 404 | the account has no leaf, or the address names no account (`http:299-310`) |
| 501 | the account's leaf has an entry of a kind above 1 (`http:80-86`, `http:311`) |
| 503 | the node cannot answer: it has no signed head, or making the proof failed (`http:44-61`, `http:99-101`, `http:312`) |

A proof is the account's leaf without further entries, a mask of 64 bits and a list of
hashes (`lib:191-197`, `wire:35-46`). To check it against a root (`lib:199-219`):

1. Refuse account 0, a proof for another account, a leaf with neither site nor code, and a
   list whose length is not the number of bits set in the mask.
2. Begin with the leaf's hash: the 75 bytes of 4.4 (`lib:18-26`).
3. For each bit set in the mask, from the lowest, take the next hash of the list. Where the
   account has that bit clear, the new hash is that of the fork of that bit with the hash so
   far on the left; otherwise with it on the right (5.2).
4. The last hash must be the root.

The proof's type has no place for a further entry, so a leaf with one has no proof in this
form: the 75 bytes would not hash to it. The address answers 501 and says so in words
(`lib:154-164`, `node:321-333`, `node:428-439`).

### 10.2 The feed

A WebSocket upgrade of `/native/deployments/stream` opens the feed (`http:128-144`,
`rust/node/psinode-http/src/handle_request.rs:2106-2129`). Each message is the PSSZ of
`Update { head, before, transition }` (`wire:23-33`):

- The first message has the head and no `before`.
- A later message has the root the client saw last in `before`, and in `transition` the
  proof of every leaf that changed between the two roots (`http:246-287`). The same root
  has an empty transition.
- A message with no `before` and no transition bytes is a reset. It says nothing of what
  changed, and the client asks again for the proofs it needs (`http:181-192`, `wire:23-26`).

The transition lists the nodes of the two trees taken together, a node before its children
(`lib:226-233`):

| First byte | Then |
|---|---|
| 0 to 63 | a fork at that bit: the left subtree, then the right |
| 64 | a subtree that is the same in both trees: its hash, 32 bytes |
| 65 to 79 | a leaf that changed: the account number, least significant byte first, then the parts the low four bits of the first byte name, in this order: old site, old code and vm, new site, new code and vm |

A transition is at most 512 KiB (`lib:222-224`), and `lib:375-395` checks one against two
roots.

A transition has no place for a further entry either. Where a leaf that changed has one,
before or after, no transition is made, and the feed sends a reset (`node:359-369`,
`node:385-388`, `http:269-277`). A change of another leaf of the same tree has its
transition as ever (`node:941-947`).

## 11. The node program written in C++

The node program written in C++ has the header's codec, with the member
(`libraries/psibase/common/include/psibase/block.hpp:537-547`), and the number of table 33
(`libraries/psibase/common/include/psibase/nativeTables.hpp:55-57`). It has no table 34, no
tree and no rule at the end of a block. It follows the Rust one.

## 12. Tests

| What | Where |
|---|---|
| the vectors are what the rule gives, from the file's bytes alone | `test:434-523` |
| every form of the two rows ends its block, with the root of the vectors | `test:939-1069` |
| a damaged row of the tree stops the node and judges no block | `test:1071-1164` |
| an undone transaction leaves no account to look at | `test:1179-1244` |
| a row put back as it was writes no row of the tree | `test:1246-1311` |
| the bound | `test:1313-1394` |
| the accounts of a block are taken in rising order | `test:1420-1519` |
| a block whose header has no root is not taken, the first block's too | `test:1526-1593` |
| a leaf is as the vectors say; a row of another form is not a leaf | `lib:433-564` |
| the trees are as the vectors say; a row of a delta is held to its form | `node:727-874` |
| a leaf with a further kind has no proof and no transition | `node:892-948` |
| the check of table 34: bytes, order, texts | `tables:2885-3290`, `rust/node/psinode-native/tests/native_functions.rs:3375` and `:3466`, `rust/node/psinode-native/tests/state_deltas.rs:2190-2196` |

`vectors/deployment-tree.json` is made by `test` from fixed values, and `test:22-28` says
how.

## What changed from the first version

For whoever built against the first version of this rule:

- A leaf is made from the node's own rows only. The site hash is the hash of the entry of
  kind 1 in table 34. No table of a file store is read, and a write to one is no reason to
  look at an account.
- Table 34, its check and the `setcode` actions that write it are new.
- A leaf with no entry above kind 1 is byte for byte the first version's: the 66-byte row
  and the 75 bytes hashed. Each further kind adds its kind and its hash to both. A leaf's
  row in a state delta may now be longer than 66 bytes.
- The tree's shape, its hashes, its keys, the fork's row and the root row are as they were.
- There is no switch. The environment variable `PSIBASE_DEPLOYMENT_GENESIS` is gone, and
  with it everything about turning the rule on: every block of every chain has the root.
- A failure at the end of a block is the node's own error and stops the node. It no longer
  marks the block invalid.
- A transaction that is undone leaves no account to look at.
- A row of account 0 is refused at the write and in a state delta.
- A proof or a transition for a leaf with a further kind does not exist in the first
  version's form: the proof address answers 501, and the feed resets.
