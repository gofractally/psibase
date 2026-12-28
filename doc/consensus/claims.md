# Claims: what a key signs, the code that checks it, and its budget

What a builder assumes on `bytemaster/next`. Design and reasons: gofractally/psibase#3275 (the
set), #3274 (the block id). This text is the bytes. Section 9 says which of it is fixed and
which may still move; `NEXT.md` at the top of the branch says how much of it a node already
runs.

DECIDED ON 27 DECEMBER 2026, AND BUILT IN THE RUST NODE: a claim names its checker by the
WHOLE 32-byte hash of its code, and the binding of an id (check 7a of section 5; native
table 31) is gone. The Rust node finds a claim's code by its 32 bytes and keeps no such
table. The library written in C++ has the claim of 32 bytes. The node program written in
C++ owes its half (`cpp-follows.md`), and owes nothing for the table, which it never kept.
It is written out, with its bytes, its tests and the order of its build, in
`claims-build.md`, "The whole hash". THE VECTOR FILES MOVED FIRST:
`vectors/signed-transaction.json`, `vectors/checkers.json` and `vectors/code-hash.json` are
of the whole hash, and with them what this text says a `Claim` is (its line in the table of
section 1, its two members and its packed form in section 2, its form in JSON) and the
worked example of section 3, which is that file's first case. Sections 5 to 9 say the
hash wherever they speak of the code a claim names; where a line says "id" of code, it
names what left, to say that it left.

Bytes below are lower-case hex. Numbers are packed least significant byte first unless a line
says otherwise. "PSSZ" is the packed form every record of the chain uses.

## 1. In one minute

| | Before | Now |
|---|---|---|
| Header (`Tapos`) | 15 bytes, 4 from the named block's id | 13: the 4 leave, 2 of budget arrive |
| A key signs | the transaction's id | a hash over a tag, the block's WHOLE id, the id |
| A claim's checker is named by | an account with the producers' flag | the 32 bytes of its code's hash |
| Uploading a checker | waits for the producers; changes consensus | an ordinary `setCode` |
| Code on the chain | stored as uploaded | compressed; known by the hash of the compressed bytes |
| Cost of a proof | not metered, not billed | gas, stated in the header, billed |

Nothing old is kept: a chain is booted anew with these bytes.

## 2. A transaction

```
Tapos             expiration     i64   seconds (in the sequenced mode a sequence number, #2512)
                  flags          u16   1 = do not broadcast, 2 = sequenced; other bits refused
                  refBlockIndex  u8    which recent block is named (section 4)
                  claimBudget    u16   the budget for this transaction's proofs (section 7)
Action            sender, service, method (three 64-bit numbers), rawData      unchanged
Claim             verifier       32 bytes: the hash of the code that checks it (section 5)
                  rawData        bytes: what is claimed, for a signature the public key
Transaction       tapos, actions, claims
SignedTransaction transaction (the packed Transaction), proofs, subjectiveData   unchanged
```

`Tapos` packs to 13 bytes with no heading, in the order above. A `Transaction` therefore begins
`15000000` (21 bytes of fixed part: 13, and two 4-byte offsets); it began `17000000`. A `Claim`
is `24000000` (36 bytes of fixed part: the 32, and one 4-byte offset), the 32 bytes,
`24000000`, then `rawData`: 24 bytes more than a claim that named an account.

In JSON the members have the names above; `verifier` is the 32 bytes as 64 hex digits, the
code's hash as it is written everywhere.

**The transaction's id** is SHA-256 of the packed `Transaction`, as before. It needs no state
and is the same on every node and every fork.

## 3. What a key signs

```
signedHash = SHA-256( "psibase:transaction:v1" | blockId | id )
             22 bytes of ASCII, no terminator; 32 bytes; 32 bytes: 86 bytes in all
```

`blockId` is the whole id of the block the transaction names. It is not sent and not stored:
the signer reads it from a node (section 8), the checking node reads it from its own state. A
signature made for a block that is not in a node's chain does not verify there, and that is
the point: a signature cannot be moved to another fork or another chain.

A sign-in is a transaction that is never put in a block. It names no block: `refBlockIndex` is
0 and 32 zero bytes stand in place of `blockId`. No block has that id, so a sign-in can never
be used as a transaction, nor a transaction as a sign-in. It carries flag 1 (do not
broadcast); a node refuses a sign-in without it, and one whose `refBlockIndex` is not 0
(the hash does not depend on the index, so there is one spelling of a sign-in). Its one
action, `loginSys`, carries `rootHost` (text) and `nonce` (u32), in that order: a sign-in is
accepted once and expires on a whole second, so the signer puts in `nonce` any number two
sign-ins of that second do not share (the fraction of the second, or a count). Packed, that
data is `08000000 | 08000000 | nonce | the text's bytes`; the action's method is `loginSys`
(`000000801be8b212`).

A proof is what it was: for a signature, the signature of `signedHash` under the claim's key.

### Worked example (the first case of `vectors/signed-transaction.json`)

```
packed transaction, 166 bytes
  15000000                    21 bytes of fixed part follow
  08d2496b 00000000           expiration 1,800,000,008
  0000                        flags
  03                          refBlockIndex: block 387 (387 & 0x7f)
  0020                        claimBudget 0x2000
  15000000 3e000000           actions at 21, claims at 62
  04000000                    one action
    1c000000 00000000008f1709 00000000f46aa61f 000000000000483b 1c000000 00017f80ff
  04000000                    one claim
    24000000                  36 bytes of fixed part follow
    93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476
                              verifier: the hash of the code that checks the claim
    24000000                  rawData at 36
    3036301006072a86...d2c1b7eb82
                              rawData: the public key, 56 bytes
id         = bc6b9b6d77bdbcf9d27da8549f9a9a417d6c1a751554537fa81e5a3ad678bde8
blockId    = 000001839a51ae855aa243d1908c6f49e6363a9c3b9b4234effd31631ae377e9   (block 387)
signedHash = SHA-256( 707369626173653a7472616e73616374696f6e3a7631 | blockId | id )
           = eb47a6659054e0775dade598e633a0bb942adb6377c94cdc86e4281b36718246
```

The same transaction on a fork with another block 387 has the same id and another
`signedHash` (the second case of the file).

## 4. The block a transaction names

One byte names a block the node still remembers:

- `refBlockIndex` under 128: the newest block whose number has those low 7 bits. That reaches
  the 128 newest blocks.
- `refBlockIndex` of 128 or more: the newest block whose number is a multiple of 8,192 and
  whose number / 8,192 has those low 7 bits. That reaches 128 old blocks, about 12 days at a
  block a second; it is for a transaction signed offline, in the sequenced mode. No block has
  the number 0: the chain's first block stands in its place (index 128) until block 1,048,576
  takes that slot, so a young chain has an old block to name from its first block on.

A node keeps the whole id of each: 256 entries of 32 bytes in a table of its own, written by
the node as a block becomes the head, read by services. A slot that was never written names
nothing and the transaction is refused. The first block of a chain is block 2.
(`namedBlock` in the vector file gives the block named for a head and an index.)

A wallet names the newest block that is final, not the head: a final block cannot lose, so a
refusal there is never a fork. The refusal names the block the node used, number and id, so a
signer can tell "another block than I signed" from "a bad signature".

## 5. Verify code is named by the hash of its code

```
code     = the WebAssembly module, compressed: one Brotli stream (below)
codeHash = SHA-256( code )      the hash of the COMPRESSED bytes: how code is known and stored
```

A claim's `verifier` is the `codeHash`, all 32 bytes of it. The node runs that code,
whichever account holds it: no account is named, and an account changing its code changes
nothing for a claim.

**No id is bound: native table 31 is gone.** While a claim named its code by the first 8
bytes of the hash, a node kept, in a table only it wrote (native table 31), the whole hash
each id was first seen with, so that two codes never answered to one id. A claim names all
32 bytes now, and there is nothing to bind. The Rust node writes no row under the number
31, at a first block or where code is stored; it refuses a service's write there, and a row
there in a state delta, as a row of a table it does not know; and it has neither refusal of
the binding (`claims-build.md`, H.4). The node program written in C++ never kept the table
and owes nothing for it (`cpp-follows.md`). What holds without it:

- 32 zero bytes name no code (a producer without a key has such a claim, with the empty
  proof). A transaction's claim that has them is refused: `a transaction's claim names no
  code`;
- a claim that names code whose bytes are not stored is refused until someone stores the
  same bytes again: `the claim names code this chain does not hold`;
- a hash finds only a row of `vmType` 0 in the chain's state (table 3, below). Bytes that
  are stored under another `vmType` only are not held. Where rows of several `vmVersion`s
  hold the hash, the lowest is the one that is read, and its version decides nothing but
  where the bytes are read: the code runs by the rules of section 6 whatever version it
  is stored under. The claim is taken while any such row is there;
- the node asks both of the state in every check, in that order and before the code is
  counted or loaded, whether or not it holds the compiled form: a node that holds it and
  one that does not agree.

(The file of the id and of its binding has left the tree with native table 31, which no
node keeps: `claims-build.md`, H.4. What names code is in `vectors/code-hash.json`.)

**The key and its checker are a pair.** An auth service that stores an account's keys
(`auth-sig`; `auth-multi` for a member that is a key, built in Rust and run in the node's
tests) stores the `codeHash` beside each key and accepts a claim only if `verifier` and
`rawData` are that pair.
It holds the code of that hash, so that the code stays stored (section 5, "Who keeps the
bytes"). Moving a key to newer verify code is the account's own act; no upload by anyone else
can reach such a key. A key that no service stored with a `codeHash` (a credential's key)
is checked by the code its checker's account holds when the key is used: that follows the
chain's own authority over those accounts, not this rule (`claims-build.md`, 3.3; the
service `auth-recover`, which kept such keys too, is retired: its package has left the
tree). In both cases an account counts as a standard checker only where it carries the
flag `isVerify`, which the chain's authority alone sets: a name is not enough, because
anybody can make an account that a chain does not have.

**How a shared account counts keys** (`auth-multi`; `claims-build.md`, 3.3, "how approvals
are counted"). In a transaction of the account's own, one key is one member, whatever
hashes it is claimed under and in whichever of its forms: one signature counts once. On a
proposal no claim is read at all: approvals are counted by seat, each the act of the
member account that sent `approve`, so one key that stands behind two member accounts
approves once as each and is two approvals. That is the owner's rule of 26 December 2026
(his words are quoted there, with what was settled from them); a shared account whose
members each have a key of their own is not affected. Where others act for the account
with no proposal of its own (`transact::runAs`, the staged-transaction service), they
find its members by a walk of who stands behind whom, and from a walk at most one seat is
counted: by this service's answers, an account that needs two or more approvals is acted
for only by its own transaction with enough keys or by its own proposal. (Not every road
asks an auth service, and those are the chain's rules: the account itself and the base
account of a shared account that is a sub-account, through `transact::runAs`, and a
service with the privilege.) A
rejection found by a walk is one seat's as well: it counts only where a member that is an
account and may approve rejected, and is weighed against every approving seat of the
record, its keys included. The account's own rejection is final, whatever the action. A
question that names no action asks about every action: it is answered at the larger of
the two numbers, and the account's own word is not taken as an acceptance of it (its own
rejection is taken, as always). A key that a definer service answers
for a shared account was never stored by `auth-multi`: it counts only while the hash it is
answered with is that of the code a standard checker for its type of key holds then.

Where `auth-multi` stands (a Rust build only): built, and run in the node's tests, 23 of
them. The service's own tests need the tester: they are changed to the rule and compiled,
not run where this was built. Of the count by seat, shown by no test: an approval that
comes by a route the chain lets through without asking the member's auth service (its
base account, a consent in force, a service with the privilege: the staged-transaction
service has no stored module in the node's tests), and that service's side of the rule
for a walk. What else no test shows of `auth-multi` is listed in `claims-build.md`, 3.3.

### The compressed form

All code, of services and of checkers alike, is stored compressed. A node inflates it when
its row is written, to check it, and again when it compiles it (a node that already holds
the compiled form of a code does not read its row again: "Other ways", below).

- `code` is exactly one complete Brotli stream as RFC 7932 defines it. Any encoder and any
  quality; any window the RFC allows (up to 16 MiB). Not code: bytes after the end of the
  stream, a stream that ends early, the "large window" extension.
- **No dictionary is given to the decoder** beyond the one RFC 7932 itself defines. A stream
  made with a custom or shared dictionary is read without it like any other bytes: it is
  code only if it is still one stream of the stated size, and what runs is what it inflates
  to without the dictionary.
- **One decoder says what a stream is.** It is the Rust crate `brotli-decompressor`, version
  4.0.3, with the large-window extension turned off, in both nodes. The whole rule of this
  section's checks 5 and 6 is one small crate, `rust/psibase_code`, which pins that version
  exactly. The Rust node runs it. The native node program written in C++ is to link the
  same code through `rust/psibase_code_c` (a static library; its header is
  `include/psibase_code.h`), as it already links the Rust engine: the interface is built and
  held to the vector file from Rust; the C++ node program's use of it is not built yet, and
  until it is that node has no rule for stored code. THAT C LIBRARY IS FOR NATIVE PROGRAMS
  ONLY. No wasm links it: a wasm is of one language, and C++ that runs as a wasm and has to
  form code does it with a few lines of its own ("Who compresses", below). NO SERVICE
  DECIDES WHAT CODE IS: `setcode` compares hashes and sizes and inflates nothing, and the
  node holds the row to the rule. (A service written in Rust can use the Rust crate, and
  some services hold a Brotli decoder for data of their own, the file stores for one.
  Nothing in this section rests on what a service makes of a stream.) The decoder's answer
  for every corner found so far is in `vectors/stored-code.json`, in streams the vector
  script makes bit by bit:
  - taken: several meta-blocks; a metadata meta-block (bytes that give no output), empty or
    full, before the module or after it; a last meta-block that is metadata of no bytes
    (the bytes `1a`, and `df 00` with a window of 2^24); a stream that declares a window of
    2^24 for a module of 16 bytes; the empty stream, which inflates to nothing;
  - refused, as RFC 7932 has it: a metadata meta-block whose reserved bit is set; a metadata
    length written in more bytes than it needs; a meta-block's length written in more
    nibbles than it needs; fill bits that are not zero before bytes that are not compressed,
    or in a metadata meta-block, also in a last one that has no bytes (`df f8`);
  - taken, where RFC 7932 (section 9.2) has the stream rejected: bits left over in the last
    byte after a last meta-block that is EMPTY, that are not zero. This decoder does not
    look at them. (Nothing is ever left over after a last meta-block that is metadata: the
    bits up to the byte boundary are its own fill bits, which are held to zero.)

  The decoder's version is part of the rule. Another version is a change both nodes make
  together, after the vectors were run against it.
- The same module compressed two ways is two codes with two hashes. That is accepted: what
  must hold is that two different codes never answer to one hash. So keep the compressed file
  that was uploaded; compressing again may give another hash.
- **The limit.** A module inflates to at most 15 MiB (15,728,640 bytes). That is the ceiling
  of the engine's `maxModuleBytes`: the most any chain can allow a module to be. It is a
  constant of the node (`MAX_INFLATED_CODE`), the same on every chain, and no row holds it.
  A chain's own `maxModuleBytes` (8 MiB unless the chain set another) is lower or equal, and
  the admission rule applies it to code the chain runs. Two limits that were there before
  hold as well: the row is a value like any other, so at most the chain's `maxValueSize`
  (itself at most 15 MiB), and an upload has to fit in a transaction. A producer takes a
  transaction only if, with its proofs, it fits in a block (the chain's `maxBlockSize`,
  itself at most 8 MiB): `transaction is N bytes with its proofs; a block holds at most M
  (maxBlockSize)`. That is a producer's rule for what it takes: a node that receives a
  block of one transaction does not refuse the block for its size.
- To compare deployed code with a build, inflate and compare the modules, never the hashes: two
  encoders, or two versions of one, may write different streams for the same module.

### The code's row

Code is stored in one row of the database `native`, under its hash:

```
key   (37 bytes) = 0003 | 00 | codeHash (32) | vmType (1) | vmVersion (1)
                   the table (3, a u16) and the index (0), most significant byte first
value            = 2a000000                    42 as a u32: the size of the fixed part
                 | codeHash (32)               SHA-256 of `code`
                 | vmType (1) | vmVersion (1)
                 | inflatedSize (u32)          what `code` inflates to
                 | 2a000000                    where `code` begins, from the fixed part's start
                 | code                        the Brotli stream
                 = 46 bytes and the stream
```

Numbers are least significant byte first unless said otherwise. (`row` of
`vectors/stored-code.json` is the key and value of the smallest service, 41 bytes.)

### What an upload states, and who checks it

```
setCode   ( service, vmType, vmVersion, inflatedSize, code )
stageCode ( service, id, vmType, vmVersion, inflatedSize, code )

code          the module, compressed: the one Brotli stream
inflatedSize  u32: the number of bytes it inflates to
```

Whoever gives code to `setcode` states what it inflates to. `setcode` puts the number in the
code's row and makes no check of the size or of the limit for code that is new. THE NODE
holds the row to both, at the moment the row is written.

**A write of a code row in a transaction** (`kvPut` to `native`) passes these in this order.
The first that fails refuses the write, and with it the transaction:

| # | Check | Refused with |
|---|---|---|
| 1 | the key is at most `maxKeySize`, the value at most `maxValueSize` | `key is too big`, `value is too big` |
| 2 | the value is a code row and nothing else | `CodeByHashRow has invalid format` |
| 3 | `codeHash` is the SHA-256 of `code` (the compressed bytes) | `CodeByHashRow has incorrect codeHash` |
| 4 | the key is the row's own | `CodeByHashRow has incorrect key` |
| 5 | `inflatedSize` is at most the limit | `the code states a size above the limit for a module` |
| 6 | `code` is one stream that inflates to exactly `inflatedSize` | one of three texts, below |
| 7 | where `vmType` is 0 (code the chain runs): the inflated module passes the chain's admission rule, as before | the admission rule's own texts |
| 7a | NO CHECK. The binding of the code's id stood here; it left with native table 31, and no node asks it (`claims-build.md`, H.4) | none: the two texts of the binding are gone |
| 8 | the row is counted (below) | |

Checks 2 to 4 are the row's own, in that order, and none of them inflates anything (`rows`
of the vector file: rows that are wrong in one of them and hold code that is no stream, and
one under a wrong key that also states a size above the limit: the key is what is told).
Check 5 is made before anything is inflated. Check 6 is one function, the same in both
nodes (`stored_module` of `rust/psibase_code`), with three texts:

- `the code does not inflate to the size stated for it`: more comes out than was stated, or
  the stream is complete, nothing follows it, and less came out;
- `the code is not one complete Brotli stream`: the stream is damaged, or ends before it is
  complete;
- `bytes follow the end of the code's Brotli stream`: the stream is complete and bytes
  follow it (also where less came out than was stated).

THE RULE IS WHETHER THE CODE IS TAKEN: it is taken exactly when it is one stream that
inflates to exactly the stated size. Which of the three texts a code gets that is wrong in
more than one way is what that function gives, and is not part of the rule (a refused write
refuses its transaction, which leaves no state). `stated` of the vector file has examples:
for a stream cut short, or with a byte after its end, a stated size that is too small is
what is told; for a stream that is damaged after its module, the damage is.

**The work a wrong stream can cause.** The node takes the output in pieces of 32 KiB and
stops with the piece that passes the stated size, so it never keeps more than the stated
size. The decoder itself may fill its own window (as large as the stream declares, at most
16 MiB) before it hands a piece out (so its source has it, in the version that is pinned).
So the work is bounded by one window and the stated size, and the stated size by the limit:
not by the stated size alone. It runs in the transaction's own time, as all of a write
does. Check 6 comes before check 7: a module within the limit and above the chain's own,
lower `maxModuleBytes` is inflated whole before admission refuses it. A node that inflates
code again to compile it ("Code a node is about to compile", below) does so outside any
transaction's time: that is the node's own cost.

Rows of another `vmType` are held to checks 1 to 6 and counted; the chain does not run them
and no admission rule is applied.

**The count.** Storage billing counts a row by the lengths of its key and its value
(`storage-billing.md`). A code row is counted as

```
counted = cost( 37 + max( value.len, 4 * inflatedSize ) )
```

- 4 times the inflated size, because the compiled form a node keeps is about 4 times the
  module, whatever the compressed bytes come to;
- or the value's own length where that is more. A stream can be longer than 4 times what it
  inflates to (metadata gives no output), and such a row is counted as any stored bytes are.
  Without this, a megabyte could be stored at the count of a 16-byte module.

The row is checked before it is counted, so the size counted is one the node has checked.
The count is 64 bits wide and cannot overflow (`storage-billing.md` has the largest).

**Counted once, when it is written; never when it goes.** The count is added
(`objectiveAdded`) when the row is written where there was none. A row written again with
the same bytes adds nothing. NOTHING is counted as removed (`objectiveRemoved`) when a code
row is removed, or when it is written over. Why: code is shared. An account that sets code
another account already stored writes no row and is counted nothing ("Code that is already
stored", below), so whoever let go of the code last would be counted the removal of what
another account's upload was counted for, or of what nobody was: the code of the first
block is counted to no one. (`counted` of the vector file: `removed` is 0 for every row.)

The node reports nothing else for stored code and `setcode` adds no count of its own. What a
count costs the account that pays is the billing service's rule, and not part of this text.

**Other ways a code row comes to be**, and what each is held to:

| Where | Held to | Counted |
|---|---|---|
| a put whose condition does not hold (nothing is written) | checks 1 to 4 | no |
| `kvRemove`, and each row of a `kvRemoveRange` | one rule, asked after the row is gone: code under a producer's claim stays (below) | no: a code row is never counted as removed |
| the first block: the code of each service its first action names | checks 5 to 7 (below); the node writes the rows itself | no |
| a node-local service's own `kvPut` (the node-local database) | checks 1 to 7, admission by the rule for the node's own code | never |
| the services a node installs for itself when it starts | admission of each module as it was built, by the rule for the node's own code; the node compiles it there, from the module as it was built, with no check 5 or 6 (below); then it compresses the module and writes its row itself (no check 2 to 6 there); a later compile is held to the last line of this table | never |
| a row in a state delta a node applies | checks 2 to 6 | no |
| a code row of a snapshot a node is started on | nothing by itself; other rows of a snapshot are checked (below) | no |
| verify code a block header carries | see "Headers" below | no |
| code a node is about to compile | checks 5 and 6 again, then admission again (below) | |

**Code under a producer's claim stays.** One rule is asked after every write and every
removal a service makes of an account's code row (table 2 of `native`) or of a row of
stored code, in any block but the first: every hash that a producer's claim names, in
office or pending, is still held by a listed verify service. A write or a removal that
leaves it false is refused, and its transaction with it: `a producer's claim names this
verify service`. So the code a producer signs with is not removed or replaced, and its
account does not lose the flag `isVerify`, while a claim names it and no other listed
account holds the same code. The rule is written once, with what "held" is, in
`header-v2.md` (L5, the table of what a block does).

**The node's admin service** (`x-admin`, node-local; in the C++ half, not built yet).
`PUT /services/<name>` takes a module as it was built (`application/wasm`): the service puts
it in a stream without compressing it (below) and states the body's length as its size; the
row is held to the fourth line of the table. `GET /services/<name>` answers the stored
stream as it is, with `Content-Type: application/wasm` and `Content-Encoding: br`: the reply
is the module, Brotli-coded, and whoever fetches it inflates it. The service holds no
decoder and can give nothing else.

**The first block.** Its transaction has exactly one action (`genesis transaction must
have exactly 1 action`), whose data must be the action's form before anything else is done
(`invalid genesis action data`). A node that already holds a debug setting from an earlier
first-block record refuses one that differs (`the genesis records differ in debug`). The
action names each service with its flags, `vmType`, `vmVersion`, `inflatedSize` and `code`
(`GenesisService`: `inflatedSize` is the member after `vmVersion`). For each, in order: the
account's primary is not 0 (`an account whose primary is 0 is no account`: the numbers 0 to
255, the primary being the number with its lowest 8 bits made zero) and the account has no
row yet (`account already created`); a service that carries the flag `isVerify` names
`vmVersion` 0 or 1 (`verify code is stored without tail calls: name version 1`, asked
before its code is looked at: `tail-calls.md`, section 1); its row is written; the code is
held to checks 5 and 6 and, where `vmType` is 0, to check 7 by the chain's rule; then the
account's row is given the code's hash, with `vmType` and `vmVersion` AS THEY WERE GIVEN
(0 is not turned into the chain's default there: whoever makes the first block names the
version), and the code's row is written unless a row with that key is there already (two
services of the first block with the same code: the second keeps the first one's row).

**A state delta.** A code row a delta brings is held to checks 2 to 6, as a write in a block
is, without admission and without a count: every code row a node holds from a block or from
a delta states the size of its code. The refusal is `state delta: native table 3: ` and the
check's own text.

**A snapshot.** A node that is started on a snapshot takes the snapshot's rows as they
come: no row of STORED CODE is checked by itself. Some other rows are, of a snapshot from
a file and of one from a peer alike. The status row must be there and name a head; the
head's header must be the header of the head's block id; and the root row of the
deployment tree must be the root that header names (`deployment-directory.md`). The two
rows of limits, and the limits for proofs that the status row's consensus announces, are
held to what a block could have written: `Snapshot holds limits no block could have
written: ` and the check's own text. Of a snapshot file two things more. The status row's
consensus is the one its head's header names (`Consensus state does not match block
header`). And every account's code row is read: those that carry the flag `isVerify` must
be exactly the verify services of that consensus, of the pending one where a change is
pending (`Auth services in chain state do not match block header`). What holds the rows
of stored code is the state checksum the snapshot carries and the producers' signatures
on it, which need only the lower of the chain's two thresholds
(`vectors/snapshot-signature-threshold.json`). A code row in a signed state that no block
could have written is therefore possible only if that many producers signed it.

**Code a node is about to compile.** The first time a transaction uses a service, the node
checks that the code's row IS THERE, whether it holds the code's compiled form or not
(`service code record is missing` where it is not: a node that holds the compiled form and
one that does not give the same answer). It is checked once for a service in a transaction:
what the node made at the first use is kept to the transaction's end, so a service that was
already used keeps running in that transaction after its code's row is removed in it.
(Calls in a changed run mode, a callback or a subjective call, use a second set of
instances, one for both modes, each made with the same check. A node that is not producing
runs only the callbacks: a subjective call's answer is read from the transaction. That
second set may be dropped before the transaction ends, after a failed callback or when no
instance is left on such a node, and is then made again.) A node that holds the compiled
form (in memory, or in its store of compiled modules, under the code's hash, its version
and the limits it was compiled with) then runs it and does not read the row. Otherwise it
reads the code's row, holds it to
checks 5 and 6 again, and admits the module again before it compiles it: with the chain's
limits as they are now, which may have changed since the row was written, and by the rule
that also lets through what a node's own services import. The chain's own rule for imports
was applied when the row was written in a block, by every node that ran that block. A node
that got the row in a state delta or a snapshot never applies it: what holds such a row to
the chain's rule is that the nodes which signed that state ran the block. Code whose stream
or size is wrong does not compile, and so does not run on a node that has to compile it.
One compile reads no row and makes neither check: that of a node's own (node-local)
services where the node installs them. It compiles each from the module as it was built,
after admission and before the row is written; the stream of that row is the node's own
work. A later compile of such code (under other limits, or where the install compiled
nothing) reads the row and is held to checks 5 and 6.

**Code that is already stored.** Where the same bytes are stored already for the same
`vmType` and `vmVersion` (another account holds them, or they are staged), no row is
written: the node inflates nothing and counts nothing more. `setcode` keeps the size the
code was stored with beside its count of the holders (`CodeRefCountRow`: `codeHash`,
`vmType`, `vmVersion`, `inflatedSize`, `numRefs`), and refuses a stated size that differs:
`the code is stored with another size than was stated`. The row is removed in the
transaction of whichever holder lets go last, and nothing is counted for that. So the first
holder's transaction is counted for the code, later holders' are counted nothing, and
nobody is counted its removal. (Who is counted for shared code is a question of money and
is with the owner; this is what is built until he says otherwise. Section 9.)

**`setcode`'s own rules**, which stand beside the node's:

`setCode` makes its checks in this order, and the first that fails aborts the action:

1. `vmType` must be 0: `unsupported type or version`. `vmVersion` 0 means the chain's
   default version (1 unless `setcode` was told another) and is stored as that number; a
   version above 2 is refused with the same text (2 is version 1 with tail calls:
   `tail-calls.md`, which says where that is built). Both hold for a removal too.
2. Removing an account's code is `setCode` with `code` of no bytes and `inflatedSize` 0; any
   other number is refused: `removing code states no size`. No row is written, so nothing is
   inflated or checked. (No bytes are not a stream: as CODE they are refused, which is the
   case "no bytes at all" of the vector file.)
3. The sender is the account itself, or the account has consented to exactly this code,
   type and version in this transaction with `authCode`, which names the hash of the
   COMPRESSED bytes. A consent is given by the account itself or, for a numbered
   sub-account, by its primary; it is used up by one `setCode`; and it cannot name the hash
   of no code (`authCode names the hash of the code to be set`), so only the account itself
   removes its code.
4. Code that is stored already: the stated size is the stored one (above).

Then: an account that already runs exactly this code under this type and version is left as
it is (nothing is written and nothing is told). Otherwise, in this order:

- the account lets go of the code it ran (`Missing reference count` where `setcode` holds
  no count for that code, which happens only before `init`, below);
- where the account is a verify service and a change of consensus is pending that was
  not made in this same block, the action aborts: `Cannot update verify services while a
  consensus update is pending`. Any pending change counts, of the producers or of the
  verify services: a change of a verify service's code is itself a change of consensus,
  so the next one waits until that one has ended;
- the account's row is written, or removed where the account then has neither code nor
  flags, and the change is told;
- the new code gains a holder (`Integer overflow` where the count would wrap), and the
  code's row is written only where the code had no holder.

The node holds the account's row to two rules of its own, whichever service writes it. A
row that carries the flag `isVerify` names `vmVersion` 0 or 1: a put of one that names 2,
or a version the node does not know, is refused with `verify code is stored without tail
calls: name version 1` (`tail-calls.md`, section 1). And code under a producer's claim
stays ("Other ways", above).

An account with no row whose code is removed is not "left as it is" unless the version
comes to 0: the version is the one named, or the chain's default where 0 is named, and the
missing row's is 0. So with the default at 1 the change is told, and no row is written.

- An action that names code already stored by its hash (`setCodeStaged`) is given no bytes
  and states no size. A staged code counts as a holder. When the account takes it, the
  staged row's hold becomes the account's; where the account already runs exactly that
  code, the staged row's hold is given back (gofractally/psibase#3296).
- `init` builds the holders' counts again: every account's code row (table 2 of `native`),
  every staged row and every hold (a row of `holdCode`: "Who keeps the bytes", below) is
  one holder of the code it names. The size beside a count is the one in the code's own
  row (0 where no such row is stored, which is the case for the hash of no code: accounts
  that have flags and no code are counted under it). `init` may be called by anyone and
  gives the same counts each time.
- **`init` has to run in the boot, before any transaction of a person.** The code of the
  first block is stored by the node before `setcode` runs, so until `init` has run
  `setcode` holds no count for it, and what it then does with that code is NOT what this
  section says of code that has holders:
  - an upload or a staging of the same bytes finds no count: the same row is written again
    (checked again, counted nothing more), and one holder is counted where the first
    block's services hold the code too;
  - whoever uploaded or staged those bytes and then lets go of them (its own `setCode` to
    other code or to none, or `unstageCode`) takes one from that count: where its hold was
    the only one counted, the count comes to 0 and the code's row is removed from under the
    first block's services. No first-block account has to act;
  - a first-block account that changes or removes its code aborts with `Missing reference
    count` where nobody has uploaded or staged the same bytes since. Where somebody has, it
    takes one from THAT count, and at 0 the code's row is removed from under whoever still
    runs it;
  - a first-block account that takes staged code which is the code it runs, under the same
    type and version, gives back the staged row's hold: where that was the only one
    counted, the count comes to 0 and the row of the code it runs is removed. (The first
    block stores a version as it was given; staged code is under the resolved one. Where
    the two differ the account does not "run it already", and the bullet before applies.)

  None of this can happen once `init` has run: it counts every account's row, every
  staged row and every hold. The system's own package marks `setcode` to be initialised,
  so its boot runs `init` in the boot's own transactions and no transaction of a person
  comes first. `setcode` does not itself refuse to act before `init`: a boot that leaves
  `init` out is not caught by it ("Built, and not yet").

It does not matter which service writes the row or where the bytes came from: an action's
own data, an action inside a proposal that runs days later, or a file. A stated size that
is wrong fails the transaction as any failed action does: nothing is stored and nothing is
counted.

**Who compresses.** Whoever forms the upload. A package holds each service's module as it
was built, not compressed: the tool that installs a package compresses each module (the
encoder's highest quality, in a window fitted to the module: "The window", below) and
states its length; whoever boots a chain from packages
does the same for the first block, with the same setting, so that the same package
installed again by the same tool stores nothing twice. A package that holds its code
already compressed would be a change of tooling, not of these rules, and is not part of
this set.

A hash names the stored bytes, which are the compressed ones. The same program compressed
in another place (another encoder, another version or another build of one: the tools'
library runs natively and, in a browser, as wasm) or at another setting can have other
bytes and so another hash, and that is accepted (above, "The compressed form": what must
hold is that two different codes never answer to one hash). To compare deployed code with a
build, inflate both and compare the programs, never the hashes.

**The window** the tools' compressor states, at either of its settings. This is the tools'
choice and no rule: a node takes any window up to 2^24. An encoder asks for its memory by
the window before it reads a byte (at the highest quality about 160 MiB in a window of
2^24, for a module of any size), and a wasm keeps what it asked for: a boot from a browser
runs this compressor as wasm. A Brotli stream states its window as n, for a window of 2^n
bytes, and such a window reaches back 2^n - 16 bytes (RFC 7932, section 9.1). The window
stated is the smallest of 2^16, 2^18, 2^19, 2^20, 2^21, 2^22, 2^23 and 2^24 that reaches
back at least the module's length:

| the module's length, in bytes | window |
|---|---|
| 0 to 65,520 | 2^16 |
| 65,521 to 262,128 | 2^18 |
| 262,129 to 524,272 | 2^19 |
| 524,273 to 1,048,560 | 2^20 |
| 1,048,561 to 2,097,136 | 2^21 |
| 2,097,137 to 4,194,288 | 2^22 |
| 4,194,289 to 8,388,592 | 2^23 |
| 8,388,593 and more | 2^24 |

2^17 is never stated: a stream states that one window in 7 bits, where 2^16 takes 1 bit
and each of the others 4, and the code was seen a byte longer there than in a wider
window. The edges are in `vectors/code-window.json`, with the bits a stream begins with
for each window. The file holds no compressed bytes and no hash: what an encoder makes of a
module is not pinned anywhere.

A SERVICE that makes a module, or hands one on, inside a transaction runs no compressor
there. It puts the module in a stream as it is: meta-blocks that are not compressed, 3
bytes before every 64 KiB and one byte at the end (`code_not_compressed` of
`rust/psibase_code`; for no bytes, the one byte `06`). That is code like any other, and
its row is counted the same (4 times the module). Of a module that compresses, a
compressor gives other bytes, and so another hash. Not of every module: the tools'
compressor keeps a module as it is too when compressing gains nothing, and where it then
states the same window (2^16: a module of up to 65,520 bytes) it can give these very
bytes, which are then one code with one hash (a test of `rust/psibase_code` holds that both
settings do for bytes that do not compress, at six sizes from 1 to 65,520 bytes). One
service does so today: the file store's `deploy`, which sets an app's code from the code
file of its folder. One plugin sends that form in a transaction too, where a module comes
from a file on the device: Accounts' (a file the person chose). (PowerPlay, whose miners
compared the hash of the same form, and Workshop, whose plugin sent it, are retired:
their packages have left the tree.) The hash an app's account consents to for a deploy
is therefore of that stream (`app_deploy::deployed_code_hash`).
C++ code that runs as a wasm and forms code (a test chain's first block and package
install, the node's admin service installing a module) writes the same few lines in C++:
no compressor, no decoder, and nothing of the other language. So that every writer of this
form gives the same bytes, and so the same hash, the vector file has it (`notCompressed`:
modules of 0 to 131,073 bytes). It is a form for tools, not a rule of the chain: a node
takes any stream that is code.
An app folder that holds its code compressed is the app half of gofractally/psibase#2480:
not built, and no rule here changes when it is. Until it is, a deploy reads and hashes every
code file of the folder each time, to find whether the account already runs it: the file
store knows a file by the hash of its module, and the chain knows code by the hash of the
stream.

**Headers.** Verify code that a block header carries (the producers' list, section 9) is the
code as it is stored: compressed. A header states no size. Whoever follows headers inflates
only code that is newly listed, reads its size from the stream itself, within the limit,
and writes the row with that size. The header is refused with `Wrong code` where it carries
code its list of services does not name; with `Missing required code` where newly listed
code is not carried; and with `Wrong code: ` and the stream's text where the code is not
one stream (`the code is not one complete Brotli stream`, `bytes follow the end of the
code's Brotli stream`) or inflates past the limit (`the code inflates to more than the
limit`). The admission rule is not applied there. No byte of a header changes.

A program that follows headers and runs as a wasm inside the tester (the two snapshot
tools) links no decoder, as no wasm does. Where it forms a code row from a header's code it
asks the tester for the size: `testerCodeInflatedSize(code, codeLen)`, a function of both
testers (import module `psibase`), answered by the one decoder within the limit for a
module. It returns the size, or -1 with the rule's text in the tester's result buffer. It
names no chain and writes nothing. A chain service cannot ask: it is not a call of the node.

Measured on three service modules of 207 to 284 KB (one core, optimized): the admission check
a node already runs at the write costs 3.2 ms per MB of module; inflating costs 3.0 ms per MB
of module. A usual upload therefore gains under 1 ms on the main thread, beside a check of
the same size that is there today. (The two figures came into this text on 25 December
2026, from a measurement whose record is not in the tree: no program that measures them
is kept, and what kind of machine it ran on was not written down.)

An earlier draft had the size checked off the main thread, by a standard checker reading the
code out of the transaction through a claim. It is withdrawn: a checker sees only the
transaction it runs for, so it cannot check code that a later transaction, a proposal or the
file store brings; and the node needs the inflated module at the write in any case, for
admission. Verify code reading its transaction is therefore not part of this set.

**Built, and not yet** (this branch, step 3 of the build):

| | Rust | C++ |
|---|---|---|
| the node's checks and the count; the first block; state deltas; headers | built | not yet |
| `setcode`: the two actions, the holders' sizes, `init`, the staged hold given back | built | not yet |
| the binding of code ids, native table 31: GONE (`claims-build.md`, H.4) | taken out: the node keeps no such table | nothing owed: that node never kept it |
| a transaction's claim checked by the code it names, by the whole 32-byte hash: the node (`claims-build.md`, H.3; by id it was 3.2). Of the services in the rows below, `auth-sig`, `auth-multi`, `credentials`, `producers` (`claims-build.md`, 5.5) and the checkers `verify-k1`, `verify-r1`, `verify-bls` and `verify-384` are built by the whole hash | built | not yet: the library written in C++ has the claim of 32 bytes, and the node program's half is owed (`cpp-follows.md`) |
| the same in the services (`claims-build.md`, 3.3): the library, `verify-k1`, `verify-r1`, `verify-bls`, `auth-sig`, `setcode`'s hold of code, `producers`' use of a checker's answer, `credentials`' `get_active` | built | not yet |
| the same in `credentials`' `checkAuthSys` and in the checkers `verify-384`, `verify-fn5`, `verify-mld`, each of which has a Rust build only (`claims-build.md`, 3.3). (`auth-recover` stood in this row; it is retired, and its package has left the tree) | changed and compiled, not run: their tests need the tester (those of `verify-384` that sign a transaction name the checker by the hash of its code, through the tester library's `Chain::key_claim`; not run either) | no C++ build (the C++ test of `credentials`: not yet) |
| the same in `auth-multi`, for a member that is a key (a Rust build only; `claims-build.md`, 3.3) | built, and run in the node's tests: in a transaction of the account's own one key is one member, as before; a proposal's approvals are counted by seat, each the act of one member account, and no claim is read for them; from a walk of who stands behind whom (`transact::runAs`, the staged-transaction service) at most one seat is counted. The service's own tests need the tester: changed and compiled, not run. What no test shows is said above, under "How a shared account counts keys" | no C++ build |
| a checker's answer `true` in `verify-br1` (a C++ build only) and in the C++ builds of `verify-k1`, `verify-r1`, `verify-bls`; the C++ callers by account that take `true` only; the C++ service library's `checkerAccepts` (`claims-build.md`, 3.3 and 3.5) | no Rust build of `verify-br1`; the rest built | written, not built or run |
| the same in the relay and its checker `verify-rly` (with step 5) and in the node-local services that check a signature themselves (`claims-build.md`, 3.3) | not yet | not yet |
| the signers (`claims-build.md`, 3.4; by the whole hash, H.9 and H.10) | built: the Rust library, the Rust tester library, the node tests' Python signer and the plugins of `auth-sig`, `auth-multi` and `transact` form a claim from the 32 bytes of the code's hash, read from the node's list (`key_claim`; `claims-build.md`, H.9). The pages and the terminal client are their keepers' | not yet |
| library and tester: `setCode` formed from a module; boot and install compress | built | not yet |
| Rust callers of the two actions: the file store's deploy (not compressed, above); the Accounts client plugin (passes on what it is given); the SetCode and Packages plugins; their tests; the node's Python tests. (PowerPlay and the Workshop plugin stood in this row; both are retired) | built; the services' own tests and the Python tests are not yet run | |
| the C++ service, library, tester and tests (`SetCode.cpp`, `package.cpp`, `DefaultTestChain.cpp`, the node's own install in `XAdmin.cpp`) | | not yet: they call the old form |
| vectors for a header that carries code and for a first block | not yet | not yet |
| `setcode` refusing its other actions until `init` has run (what holds without it is said above) | not built | not built |
| PowerPlay's page: a miner compared the hash of its program in the stored form | RETIRED: PowerPlay's package has left the tree, and its page with it | |

(`vectors/stored-code.json`: streams that are code and that are not; stated sizes that are
accepted and refused; the limit; the data of a `setCode`; the row; rows wrong in their form,
hash or key; what rows are counted as, written and removed.)

### Uploading verify code

Nothing special: `setCode` on any account the uploader controls, as for any service. No flag,
nobody's approval, no change of consensus. The hash is known before the upload (hash the
compressed file).
Claims can name it from the block after the one that stored it, for as long as its row is
stored: while some account runs it, has staged it, or holds it (`holdCode`, below).

The standard checkers stay where they are (`verify-k1`, `verify-r1`, ...). The hash of one is
the `codeHash` in that account's code row, all 32 bytes; a wallet reads it from the node's
list (`GET /common/checkers`) when a key is registered, and afterwards reads the pair the
auth service stored. Never build a hash into a program: it changes whenever the checker is
rebuilt.

**Who keeps the bytes.** The service that stores a key keeps the code the key is checked by.
`setcode` lets an account hold stored code without running it (`holdCode`, `releaseCode`; a
hold is one more holder of the code), and `auth-sig` holds the code of every hash it stores a
key with, for good. So the account of a standard checker can be given a newer version, or
the same module compressed again, and every key stored with the older code goes on being
checked by it. Moving a key to the newer checker is offered to its owner, never forced. What
this costs (code found to be wrong is not withdrawn by replacing an account's code) is said
in `claims-build.md`, 3.3.

`holdCode` names the code by its hash, its `vmType` and the `vmVersion` it is stored under
(0 is not read as the chain's default there). It refuses the hash of no code, and code
that is not stored under that type and version: `the code to hold is not stored`. A hold
the sender already has changes nothing. `releaseCode` of a hold the sender does not have
aborts: `the sender does not hold that code`.

## 6. What verify code is given and may do

It is entered with the action

```
sender 0, service 0, method "verifySys",
rawData = its own codeHash (32 bytes) | VerifyArgs
VerifyArgs = { transactionHash: 32 bytes, claim: Claim, proof: bytes }
             transactionHash is the member's name; it holds signedHash (section 3)
```

The node finds the code by the first 32 bytes of the data. The code is handed the words 0,
0 and the method, and as its arguments the bytes AFTER the 32: it unpacks `VerifyArgs` and
reads no hash before them. It is told no name of its own and nothing of who called it
(`claims-build.md`, H.5).

The node forms that action itself for a transaction's claim. A run that is handed to it
in another form (a row of the node's own queue of runs, a tool) is refused before anything
is counted or loaded, in this order: where `service` is not 0 (`an action that names code
by its hash has service 0`); where `sender` is not 0 (`a verify run has sender 0`); where
the data is shorter than 32 bytes (`an action that names code has the code's 32-byte hash
before its arguments`). Next, of a transaction's claim, come the two refusals of section
5: it names code, and code the chain holds. Before any of this a transaction has as many
proofs as claims (`proofs and claims must have same size`: section 7 has the order of
what is asked before a run).

It accepts only where the value of its action is `true` when the action ends (packed: the
one byte `01`). That value is what the node reads, and all it reads. `verifySys` sets it
by returning `true`. A module's start function, or its `start` export, may have set it
before: the node runs both before `called`, in the same action, the first time a check
enters the code (`start` is handed 0), and the last value set counts. So code whose
start function or `start` left `01`, and whose `verifySys` returns nothing, accepts. No
value, any other value, or an abort in any of the three refuses: an abort with the
code's own text, the others with `the claim's code did not accept the proof`. So code
that does not understand the call refuses: "did not refuse" can never be the result of
"did not understand" (#3152), which matters now that a claim may name any code. The bytes
of `VerifyArgs` are what they were. Its first member is still NAMED `transactionHash`: in
the Rust library, in the library written in C++, and as the first parameter of every
checker's `verifySys`. The name stayed and the content changed: it HOLDS `signedHash`,
where it held the transaction's id.

- No database, no clock, no randomness, no sockets: the answer depends on its arguments and
  on the code it calls, nothing else. No event, no file and no section of the node's own
  data either (`checkoutSubjective`, `commitSubjective` and `abortSubjective` are refused
  outright: `subjective sections are disabled during proof verification`). It is given
  neither of the two handles a service starts with and can open none (`kvOpen`: `service
  may not open databases`), so every call that uses a handle finds none. Every call of
  the node, with what verify code is told for it, is listed in `claims-build.md`, 3.2.
- It may call other verify code, and nothing else: `call` with `sender` 0, `service` 0 and
  the callee's `codeHash`, 32 bytes, before the arguments in `rawData`. The callee is entered
  as above, runs under the same rules and draws on the same budget. Which hash it calls is
  its own matter: a constant in its code, or part of the claim's data. The depth limit is the
  chain's call depth. A call in another form is refused, in this order and each in its own
  words: with a flag (`Can only change run mode in a transaction` for a run mode,
  `Invalid call flags: N` for any other value); with a `sender` other than 0 (`service is
  not authorized to call as another sender`); with a `service` other than 0, or data
  shorter than 32 bytes (the two texts of the entry, above); where the check has no room
  for one more code (next point); of code the chain does not hold (`verify code calls
  code this chain does not hold`). A callee that aborts refuses the claim, whatever its
  caller does after it. (A run that ended accepted and had recorded the answer of a
  subjective call would be refused all the same, `proof called a subjective service`: a
  second guard, since verify code makes no call with a flag.)
- How many different codes one check runs, the claim's own among them, is limited:
  `numExecutionMemories` of the chain's limits for proofs, which is 64 at the most. A
  code is counted before it is looked for, and one more than the limit is refused:
  `exceeded maximum number of running services`. The rule is `service-count.md`'s
  ("Every execution has its own count": the verification of one proof); section 7 has
  what is asked of that limit before any run.
- It runs under one fixed profile of the engine (the strict, deterministic one), whatever
  profile the account that holds the bytes was deployed with: one hash, one behaviour.
  It is judged by the rules of that profile's code version, 0, where a node loads it to
  run it by its hash, and under the chain's limits FOR PROOFS, not those for transactions
  under which it was stored. Code those limits do not admit refuses every claim that
  names it, in admission's words, though the chain holds it (section 5, "Code a node is
  about to compile"). Code with a tail-call instruction in it is refused, though a row of
  version 2 may hold it: `code named by its hash has a tail call: it is run by the rules
  of code version 0, which have none` (`tail-calls.md`, section 1). And so is code that
  holds a float, a vector or an atomic operator (section 7, which has that rule).
- It cannot learn or rely on an account name for itself: it has none.

## 7. The budget

A proof is paid for in gas. Gas is a count, the same on every node, so whether a proof is in
budget does not depend on a machine's speed. A run of a checker counts:

- for each WebAssembly operator it executes, the operator's weight. The weight is 1, but
  for these:

  | Operator | Weight |
  |---|---|
  | `else`, `end` (they mark where a block, a loop, an `if` or a function ends) | 0 |
  | a load of any width and kind: of an integer, a float or a vector, and the 7 atomic loads (`i32.atomic.load` to `i64.atomic.load32_u`) | 16 |
  | a store of any width and kind: the same, and the 7 atomic stores (`i32.atomic.store` to `i64.atomic.store32`) | 16 |
  | an integer `div` or `rem`, of 32 or 64 bits, signed or not | 4 |
  | an integer `popcnt`, of 32 or 64 bits (the vector operator `i8x16.popcnt` is 1) | 4 |
  | `call` (and `return_call`) | 64 |
  | `call_indirect` (and `return_call_indirect`, `call_ref`, `return_call_ref`) | 64 |
  | `if`, whichever arm runs | 8 |
  | `br_if`, taken or not | 4 |
  | `br_table`, wherever it goes | 8 |
  | `memory.copy` | 32 |
  | `memory.init` | 8 |
  | `table.copy` | 4 |
  | `table.init` | 4 |
  | `elem.drop` | 8 |
  | `table.grow` | 16 |
  | `memory.grow` | 32 |
  | `memory.fill` | 128 |

  `nop`, `drop`, `block`, `loop`, `return`, `unreachable` and `br` are operators like any
  other, at 1; `loop` is one each time it is entered from above and not each turn. AT 1
  AS WELL, named here because a checker's code may hold each of them and a reader could
  look for it in the table: `select`, with a type and without; `memory.size` (where
  `memory.grow` is 32); `table.get`, `table.set`, `table.size` and `table.fill` (its
  elements are counted besides, below); `ref.null`, `ref.is_null` and `ref.func`;
  `data.drop` (where `elem.drop` is 8); and the wide arithmetic, `i64.add128`,
  `i64.sub128`, `i64.mul_wide_s` and `i64.mul_wide_u` (0xFC 19 to 22). OF THE ATOMIC
  OPERATORS ONLY THE 7 LOADS AND THE 7 STORES WEIGH 16: the 49 that read, change and write
  (those with `rmw` in their names, the 7 `cmpxchg` among them), `memory.atomic.wait32`,
  `memory.atomic.wait64`, `memory.atomic.notify` and `atomic.fence` are at 1. No checker's
  code holds any atomic operator, weighed or not: every operator of the prefix 0xFE is
  refused in code named by its hash (below). (The engine knows 35 atomic operators more, of
  globals (9), of tables (4), of structs (11) and of arrays (11), and its table has each
  at 1. Admission admits none of them in any code, a service's or a claim's, so no run
  counts one: they are no part of this rule.) A weight is not what its operator usually
  costs a node: it is set so that no code found takes more than a nanosecond for a counted
  unit on either of two reference hosts, and so follows the costliest use of the operator
  (`claims-build.md`, 4.1, "The weights", which has the measurements and says what the
  bound rests on);
- 1 more for each function of its module that begins to run, whether the module called it
  (`call`, `call_indirect`) or the node entered it;
- 1 more for each byte of a `memory.fill`, `memory.copy` or `memory.init`;
- 1 more for each element of a `table.fill`, `table.copy` or `table.init`;
- nothing more for a `memory.grow` or a `table.grow`: each is the operator's weight,
  whatever is asked and whatever is granted;
- 500 for each call it makes to the node, and 1 for each byte the call copies.

An operator that is not executed counts nothing. This is what the engine both native node
programs link counts, under a cost table the node sets; it is written here so that another
engine could count the same. THE TABLE ABOVE IS THE RULE, and
`vectors/claim-gas-costs.json` is the same table entry by entry, for every operator the
engine knows by its name there: where a reader finds the two apart, that is a fault to
report, not a choice. (`vectors/claim-gas-unit.json`: 40 small modules, each with its
count and how to make it by hand, four that show where the engine looks at the gas left,
and three that never end.)

WHAT THE COUNT DOES NOT WEIGH, THE CODE DOES NOT HOLD: NO FLOAT, NO VECTOR, NO ATOMIC
OPERATOR. Code named by its hash (the code a claim names, code that such code calls, the
code a service asks to check a claim) is refused where a node loads it to run it so,
before anything of it runs and before a compiler is given it, if its module holds any of
these, reachable or not:

- the value type f32 (the byte 0x7D), f64 (0x7C) or v128 (0x7B), wherever a value type is
  written: a parameter or a result of a function type, whether or not a function has the
  type; a global; the type of a group of locals; the type of a block, a loop or an `if`;
  the type of a `select` that states one. (A function's body writes its locals as groups,
  each a count and a type, and a group writes its type WHATEVER ITS COUNT, the count 0
  among them: a body with a group of no locals of f32, the bytes `01 00 7D` where it
  states its locals, gives its function no local and is refused all the same. The rule
  goes by the type that is written, not by the locals a function has);
- an operator of floats, which is every operator that takes or gives an f32 or an f64: the
  one-byte operators 0x2A and 0x2B (the loads), 0x38 and 0x39 (the stores), 0x43 and 0x44
  (the constants), 0x5B to 0x66 (the comparisons), 0x8B to 0xA6 (the arithmetic), 0xA8 to
  0xAB and 0xAE to 0xBF (the conversions from a float and to one), and 0xFC followed by 0
  to 7 (the truncations that do not trap): 76 operators;
- any operator of the prefix 0xFD (the vectors, the relaxed ones among them) or of the
  prefix 0xFE (the atomic ones).

THE RULE GOES BY THE OPERATORS AND THE TYPES A MODULE HOLDS, AND TAKES NOTHING FROM A
CUSTOM SECTION. Of the value types that admission admits it refuses those three and no
other: i32, i64 and the reference type funcref (the byte 0x70) are written wherever a
value type is. A reference type is written in places that
take no other type too (the type of a table's elements, the type an element segment
states, the type `ref.null` is the null of), and there, as in the operators of
references and of tables that admission admits (none of those is one of the 76, none has
the prefix 0xFD or 0xFE), the rule finds nothing. (The four atomic operators of tables
that the engine knows, above, do take or give a reference under the prefix 0xFE. A module
that holds one is refused by admission, before this rule is asked of it, and the rule's
own words are of every operator of that prefix.) The bound on references is ADMISSION's,
which asks it of every code, a service's as a claim's, by
rules of its own that are not this rule. THE OTHER REFERENCE TYPE, externref (the byte
0x6F), IS IN NO CODE AT ALL: a module that writes it is refused, wherever it writes it.
As a value type: a parameter or a result of a function type, whether or not a function
has the type; a global; the type of a group of locals, whatever its count; the type of a
block, a loop or an `if`; the type of a `select` that states one. As a reference type:
the type of a table's elements, and the type an element segment states. And as the type
`ref.null` is the null of, in a function and in a constant expression (the value of a
global, an item of an element segment). The refusal comes where the type is read, before
anything the type is checked against, but in three places, where a rule of admission
that is older than this one is asked first and refuses the module in words of its own:
a table whose elements are of the type is refused as every table that is not of funcref
is; an imported global or table of the type as everything imported that is no function
is; and `ref.null` of the type, written where a constant expression is to give a number
(the offset of a segment is such a place), as any `ref.null` there is. Such a module is
refused all the same. With none of those a module has no value of the
type: no host function takes or gives one, and a module imports nothing but functions.
(Why: a value of the type could be the null alone, so the type gives an author nothing;
and the engine keeps what an external reference refers to in a heap of its collector. A
node's engines are made with no collector and their pools of instances with no such heap,
so a module with a global of the type got no instance from a pool and was run outside the
pool every time: gofractally/psibase#3420.) Of funcref admission asks one
thing more: a `select` that states no type takes no reference. And no name of a feature
is read anywhere,
by this rule or by admission: of the custom section `target_features`, in which a
toolchain lists the features a module was built to use, admission reads the section's
name and passes over the rest. So a module whose list names `simd128` and that holds no
vector operator and no vector type is admitted. A linker writes the name where any part
it linked was built with the feature on, whether or not an instruction of it is left,
and an implementation that went by the list would part from this one on such a module.

That is said of this rule and of that list, and not of admission, which a module passes
before the rule is asked of it and which does read custom sections. It reads the NAME of
each: the name is UTF-8 and no longer than the limit `max_symbol_bytes`, or the module
is refused. It reads the branch hints, `metadata.code.branch_hint`, for their form
alone. And it reads ONE section in which a module says of itself what it is built for:
`psizam.execution`, the profile the module is to be run under. A module with a section
of that name is refused unless the content of every such section is one or more copies
of one profile that the node knows, and it is then held to more than a module without
one: exactly one memory, of one page and stated never to be more, and no offset above
65,535 in any operator that is written with an offset into memory (every load and every
store, the vector operators that read or write memory, and every atomic operator but the
fence, which is written with none). These are admission's rules for every code, a
service's and a claim's alike, and this document does not state them:
`rust/node/psizam/NOTES-admission.md` does, in 3.2 (the limit of a custom section's
name), 3.3 and 4.2, and `NOTES-engine.md` beside it, 8.2, says how the engine runs such
a module.

`psizam.execution` ON A CLAIM'S CODE IS ALLOWED, AND THIS IS WHAT DIFFERS IN ITS RUN
(gofractally/psibase#3420). The one profile a node knows is that of one page. A module
declares it with the four bytes `01 10 10 00` (pointers of 16 bits) or `01 10 20 00`
(pointers of 32), and a node runs the two forms alike. Code that declares it is run as
the same code without the section is, a claim's as a service's, but for what follows.

- THE ADDRESS OF A LOAD OR A STORE is the address the operator takes from the stack, cut
  to its low 16 bits, plus the offset the operator is written with, which is not cut:
  `(address AND 65,535) + offset`. So the address 65,536 is the byte 0 and the address
  4,294,967,295 the byte 65,535, and no load and no store ends a run for where it
  points. Without the section each of those ends the run.
- THE BYTES ABOVE THE PAGE. The largest address in 16 bits is 65,535. The largest
  offset admission lets such a module write is 65,535. The widest access is of 16
  bytes. So an access ends at the byte 65,535 + 65,535 + 16 - 1 = 131,085 at the most,
  and the memory of such an instance is 131,086 bytes: the 65,536 of the page, and
  65,550 above it, the bytes 65,536 to 131,085. They are zero when an instance is made,
  and an instance is made for each run of a claim's code. A load and a store reach them
  as they reach the page: code writes them and reads them back. A claim's code holds no
  vector operator, so its widest access is of 8 bytes and it reaches 65,542 of them, to
  the byte 65,535 + 65,535 + 8 - 1 = 131,077; the 8 bytes after that are reached by an
  access of 16 bytes alone, which a service's code may make. In everything else that is
  said here a claim's code and a service's are run alike.
- NOTHING BUT A LOAD AND A STORE REACHES THOSE BYTES, AND NOTHING ELSE CUTS AN ADDRESS.
  The memory's size is one page: `memory.size` answers 1. `memory.fill`, `memory.copy`
  and `memory.init` take their addresses whole and hold them to the 65,536 bytes of the
  page, as for a module without the section: a range that passes the byte 65,535 ends
  the run, a range of no bytes at 65,536 does not, and a range of no bytes that begins
  beyond does. A data segment is placed the same way. And a call to the node hands over
  an address whole: the bytes the node is to read or to write lie within the 65,536 of
  the page, or the call fails, and the run with it. So the byte that a load reads at the
  address 65,536 is, to a call of the node, no byte of the memory; and what code keeps
  above the page it can give the node only by copying it into the page first, with
  loads and stores.
- `memory.grow` answers as it does for any memory of one page that may never be more:
  -1 for one page or more, and 1, the size, for none. The profile changes nothing in
  it; it is said here because the instance holds more bytes than a page.
- A SPAN OF NO BYTES. Where code hands the node no bytes at an address above 65,536,
  the call fails for a module with the section and is taken for a module without it:
  for that one the node holds a span of no bytes to no address. No bytes at the address
  65,536 itself are taken for both.
- NO POOL. An instance of such a module is made outside the engine's pool of instances,
  whose memories are not of this shape. No answer of a node hangs on it.

(`vectors/claim-code-run.json`, the cases whose names begin `code of one page`: nineteen
codes, each with the section in its two forms and, for sixteen of them, without it, 54
modules, each with what the check of a claim that names it comes to, and each count
stated by the rule's numbers. A service's code may hold vector operators and atomic
operators, which a claim's may not: what the profile changes for those, and how this
text stands to the document of the profile that the engine's source keeps, is in
`rust/node/psizam/NOTES-engine.md`, 8.2. As this is written, no checker and no service
stored in this tree declares the profile; one test module of the native node program
written in C++ does.)

NOTHING ELSE THAT AN AUTHOR WRITES IN A CUSTOM SECTION REACHES THE COMPILER
(gofractally/psibase#3420). Code is judged before it is compiled, and no step of a
compiler is to be part of the judgment: no answer of a node is to be a compiler's word
on bytes that admission did not judge. A custom section is such bytes, and the engine's
compiler reads custom sections by their names. It refuses
a module that has a section named `webidl-bindings` or `wasm-interface-types`. It takes
the stack cost of each function from a section `psizam.stack-costs`, and the word to
hold a module's start function back from a section `psizam.defer-start`: the node
writes both itself, after everything a module holds, and the compiler holds EVERY
section of the first name to one cost of four bytes for each function, an author's with
the node's. It reads the names of functions (`name`) on every engine. And where an
engine is set to, it reads debugging information (the sections whose names begin
`.debug_`) and the branch hints.
So A NODE HANDS THE COMPILER A MODULE WITHOUT ITS AUTHOR'S CUSTOM SECTIONS: every section
of id 0 is left out, whatever its name, whatever it holds and wherever it stands, but
`psizam.execution`, which admission judged and the run needs; every other section is
handed on as it is, in its place; and the node's own two come after them. This is of
every code, a service's as a claim's, on every engine of a node. A module that
admission admits is therefore taken and run as the same module without its author's
custom sections: the same result, and for a claim the same count. (Admission itself
refuses a module for a custom section in the two ways said above, a name that is not
UTF-8 or is over the limit, and branch hints that do not read: that is its own
judgment of the bytes as they are stored, and no compiler's.) What is STORED is the
module as its author
wrote it, and code is named by the hash of those bytes (section 5): two modules that
differ in a custom section alone are two codes with two hashes that run alike. The limits
on a module, on the length of a custom section's name among them, are asked of the
bytes as they are stored. (`vectors/claim-code-run.json`: code that accepts, with each
of eleven custom sections after everything it holds and before it, and code whose start
function accepts, with three: each is accepted as the code without the section is, and
counts the same, 570 and 572.) ONE CASE OF THE COMPILER'S WORD IS KNOWN AND OPEN
(gofractally/psibase#3420), of an operator and of no custom section, and this rule does
not mend it: a `br_table` whose labels differ in the types of their operands is admitted,
and no engine compiles it (`rust/node/psizam/NOTES-admission.md`, 4.1 and 5.2).

Why: the table weighs none of them. Each would count 1, the square root of a float like
the sum of two integers, and the count is to stand for what a run costs a node. A chain
may store such code and run it as a service; what is refused is running it by its hash. The
rule is asked of a module that is admitted as code under the limits for proofs, so a
module those refuse is refused in their words. Its own refusal says the first thing
found, by its bytes, and that a claim's code may hold none (`the float operator 0x44: a
claim's code may hold none`, `the type v128: ...`, `the vector operator 0xfd 12: ...`,
`the atomic operator 0xfe 16: ...`): the words are the Rust node program's and no rule
between nodes, the refusal is. (`vectors/claim-code.json`: 117 modules by their bytes.
101 are admitted as code, and the file has what the rule says of each: the three types
in each of nine places
(a parameter, a result, a local, a global, the result of a block, of a loop and of an
`if`, the type of a `select` that states one, a parameter of a function type that no
function has), each of the three as the type of a group of no locals, refused,
the operators at the ends of each range above and those just outside them,
two of each prefix, a module of integers alone (an integer type as a parameter, a result,
a local, a global and the result of a block), each of i32 and i64 in each of the other
four places, admitted, funcref in each of the nine, admitted,
funcref where no value type is written (a table of funcref; an element segment that
writes that type, with the flags 5, 6 and 7) and the operators of references (`ref.null`
of funcref, `ref.is_null`, `ref.func`, `table.get`, `table.set`, each alone and all
reached in one module), admitted, the other operators of tables (`table.init`,
`elem.drop`, `table.copy`, `table.grow`, `table.size`, `table.fill` and `call_indirect`,
each alone and all reached in one module), admitted, and a
module whose feature list names `simd128` and that holds no vector operator and no
vector type, which is admitted. The other 16 are refused by admission, for every code,
before the rule is asked, and the file says of each that the refusal is admission's:
externref in each of the nine places, as the type of a group of no locals, as the type of
a table's elements, as the type of an element segment that is kept for the code to use
and of one that declares, each with one item and with none, and as what `ref.null` is
the null of in a function.) With this rule nothing that code
named by its hash may hold can tell the engine's float profiles apart (section 6). A shared
memory needs no word here: it is in no code at all, a claim's or another's, and nor is a
global or a memory that a module imports; admission refuses them wherever code is stored
or loaded.
The table is of every operator the engine knows, so it has entries that no counted run
reaches: the loads and the stores of floats and of vectors and the 7 atomic loads and
the 7 atomic stores at 16, the tail calls and the calls through a reference at 64 (code
named by its hash has neither), like `i8x16.popcnt` and every other atomic operator at 1,
are there for the table to be whole.

Of this chain's own checkers, the four whose modules are stored with the node's tests
(`VerifyK1`, `VerifyR1`, `VerifyBls`, `VerifyP384`) are run under the rule by those
tests. Of the other three, the modules of `VerifyFalcon` and `VerifyMlDsa`, as their
packages build them, hold none of it (read by their disassembly, every operator and every
type) and were run under the rule by hand, by the node's measuring test of the checkers
given their modules: admitted, and their checks answered as their cases say.

`VerifyBr1` IS REFUSED UNDER THE RULE AS IT IS BUILT TODAY. Its module as the packages of
a Linux build hold it (`verify-br1`, 46,173 bytes) names the vector feature (`simd128`)
and holds 78 vector operators, and three locals of the type v128 in one function. None is
written in its source: the C++ build of services asks the compiler for vector
instructions, and the compiler made these, most of them for copies
(`v128.store` 24, `v128.load` 16, `v128.const` 10, `i32x4.extract_lane` 9,
`i32x4.replace_lane` 6, `i32x4.add` 4, `i32x4.splat` and `i8x16.shuffle` 2 each, and one
each of `v128.load32_zero`, `v128.and`, `i32x4.shr_u`, `i16x8.extend_low_i8x16_u` and
`i32x4.extend_low_i16x8_u`). It holds no float and no atomic operator. A node with the
rule refuses it where its code is admitted for a claim, before anything of it runs: AT THE
TYPE OF THOSE LOCALS, which is read before any operator (`the type v128: a claim's code
may hold none`); the 78 operators would be refused too. THE RULE IS UNCHANGED, and no
vector operator is admitted: the C++ build of services stops asking for vector
instructions (gofractally/psibase#3410), and until a set of packages is built so,
`verify-br1` cannot check a claim on a node with the rule. (CORRECTED: this paragraph said
before that the modules of all three had been read and held none of it. Of `VerifyBr1`
that was wrong: another file had been read for it.)

The count begins with the first operator the checker's code executes for the claim, and
holds everything it executes: the function its start section names, its `start` export,
the check itself, and the same of every code it calls. Nothing of a checker's code runs
before the run has its gas, so code that never ends stops when the gas is used, wherever
it loops. Making an instance of a code (its tables, its globals, its segments) is no part
of the count: it is bounded by the code's size and by the limits the code of a proof is
held to, and belongs to `setup`; the memory an instance holds is paid by the page (below).
So a node makes the instance first, then gives it the gas, then enters it
(`claims-build.md`, 4.4, "The order of calls").

Why a grow costs nothing by its size IN THE COUNT: what an instance may grow to is bounded
by the limits the code of a proof is held to (its pages, its table elements), once for
each instance. The pages a memory grew by are paid all the same, by the node and not by
the operator, from the size the memory has when the code that grew it returns (below).
(The engine can count a page or an element, but whether it
counts one that is REFUSED hangs on what its compiler sees as a constant, which is no rule
a second implementation could follow: `claims-build.md`, 4.1. The node's cost table sets
both to nothing, and nine of the vectors hold it there.)

A transaction states ONE budget for all its claims, in the 2 bytes of `claimBudget`. They are
not an amount but a share of the chain's limit `L` for one transaction's proofs:

```
e = claimBudget >> 13          3 bits
m = claimBudget & 0x1fff       13 bits
value = m                      if e == 0
value = (8192 + m) << (e - 1)  otherwise
TOP   = 1,048,512              the value of 0xffff
gas   = L * value / TOP        rounded down; the product needs more than 64 bits
```

Zero is nothing, `0xffff` is exactly `L`, every pattern is valid, a larger pattern is never
less gas, and the step from one pattern to the next is never more than 1 part in 8,192.

The rules, with `n` the number of claims and `setup` the chain's charge for making one
instance of a checker ready:

- A transaction with no claim states 0; anything else is refused.
- `n * setup` over `gas`: refused before anything runs.
- Each claim's run draws `setup`, then what it uses: its count, `setup` for a checker it
  calls (the first time), and a quarter of `setup` for each 64 KiB page of memory an
  instance of the check holds. The runs together may use at most `gas - n * setup`, and
  so no run more. Over: refused. A node need not run more than that to know: it gives
  each run what the runs before it left, and the first that cannot end in it refuses the
  transaction. So what a transaction's proofs cost a node is within what the transaction
  states.
- Accepted, the sender is billed `gas`, the whole stated amount, as processor time at the
  billing service's rate for a unit. State what the proofs need, not more.

`L` and `setup` are settings of the chain. A transaction is held to the pair in force at the
block it names, which is the pair its signer read: the node keeps the current pair, the
previous one and the number of the block where they changed. They may change again only once
the last change is 1,048,576 blocks back, so that no transaction can name a block under a
pair the node has forgotten; while the current and the previous pair are equal (a chain that
never changed them) nothing can be forgotten and they may change in any block. A sign-in
names no block and is never in one, so no rule between nodes holds it: the node that checks
it holds it to the pair its own signing head (section 8) carries at that moment, which is the
pair a signer who asked that node was told.
(`vectors/claim-gas.json`: the patterns, the pair in force, the change rule, the sums.)

What the lines above leave open, as step 4 writes it out (`claims-build.md`, "Step 4", has
each point with its exact refusal texts and says what of it is built):

- A call to the node costs its 500 before the call is looked at, also where the call is
  refused. Its bytes are those the node copies out of or into the caller's memory; a byte
  `sha256` hashes costs 20 in place of 1. `abortMessage` costs nothing.
- A checker that a run calls draws `setup` from that run once in one check: the first time
  it is entered, after it is found and before it is loaded. A call of a code to its own hash
  draws nothing.
- MEMORY IS PAID BY THE PAGE (DECIDED 26 December, an engineering settlement). A check
  costs, as one total, `setup`, the count, and `setup / 4` (rounded down) for each 64 KiB
  page of the memory of each instance it makes: the pages the memory is made with, and
  the pages it grows by, each once. It is accepted only where its budget covers the
  whole. The page is 64 KiB whatever the host's own pages are. A run that cannot pay for
  a page is over its limit like one that runs out of count. A table's elements are
  not charged, and what a run is granted of them is bounded on every chain: code has
  one table at the most, and the limits for proofs allow it 8,192 elements at the
  most, a ceiling of their own (`claims-build.md`, 4.1, "Tables", with what such a
  table costs a node). (`page` of the vector file; the measurement behind the
  quarter, and what it is not, in `claims-build.md`, 4.1.)
- One rule wherever a checker's code runs. The code a service asks to check a claim
  (`call` with the flag value 3) is counted in the same way and may use what one claim of
  a transaction can be given at most: `L - setup`. Over that the node refuses, which ends
  the run of the service that asked. Nothing of this section is about any other run: a
  transaction's actions and a query are billed by time, elsewhere.
- A transaction with no claim and no proof states 0, and the node asks nothing more of
  its proofs: whether it names a block is the rule of the service that runs it. Of every
  other, before anything runs and in this order: the named block is held; there are as
  many proofs as claims; `n * setup` is at most `gas`; and four things of the chain's
  limits for proofs, each of which reads that row and no byte of a checker's code: the
  stack (`max_stack_bytes`) is at most 16 MiB; there is room for at least one running
  code (`numExecutionMemories`); a memory has at most 65,536 pages (`max_pages`); the
  stack is at least what the entry of a checker's code costs, 48 bytes. A block's write
  of those limits is held to all four, and so is every other way limits come into a
  state a node holds: the four are a second guard behind those checks. THEY ARE THE
  REFUSALS THAT READ ONLY THE LIMITS, NOT ALL THAT LIMITS CAN REFUSE: there are limits
  a block may write under which no checker's code is accepted, whatever the code, and
  nothing here asks for them (OPEN: `claims-build.md`, 4.3, "Limits a block may write
  under which no claim is accepted"). What comes next for each claim, in the order of
  the claims and before its code is loaded, reads rows too: it names code, and code the
  chain holds (section 6). A NODE THAT RUNS NO CHECKER'S CODE ASKS ALL OF THIS TOO; what
  it leaves to the producers is what loading a checker's code says and what a run of it
  says (`claims-build.md`, 4.3, which lists every refusal with what it reads).
- A run is over where it used more than `gas - n * setup`: exactly, although the engine does
  not stop a run at the operator that passes a limit. It looks at the gas left where a
  function begins, at the head of each turn of a loop and after a bulk operator (a fill, a
  copy or an init, of memory or of a table, whose size is not a constant of at most 128;
  not a grow), and stops a run that has by then used as much as it was given, or more. So
  the node gives a run its limit and 1 more, and the run is over exactly where the engine
  stopped it for gas, or a charge of the node was more than it had left, or it ended with
  nothing left.
- A run that goes over its limit and then fails by a trap, before the engine has looked
  again, is refused with the trap's text and not with the budget's. It is refused either
  way, and the text of a refusal is no rule between nodes.
- The verdict is one: a transaction is accepted exactly where every claim's code accepts
  and the runs together use at most the limit. A node reaches it claim by claim, giving
  each run what the runs before it left; one that gives every run the whole limit and
  adds up afterwards reaches the same verdict, and has no bound on its work. Where a
  transaction is refused for more than one reason, which of them a node says is no rule
  between nodes.
- A node's own earlier check of a claim may stand for a run only with what that run used
  (its count and its pages), which is held to the limit and added to the sum as if the
  run were made again.
- The record of the pair is one row of the node (native table 32: `limit`, `setup`, the
  previous two, the block of the change; 36 bytes), written by a privileged service and
  held to this by the node when it is put: a put that keeps the pair keeps the whole
  record; a put that changes the pair (either number, also back to the pair before) is
  made where the change rule allows one and is the record changed in the block of the
  put, with the pair that was in force as its previous pair and that block as the block
  of the change. A chain that never wrote the row has the default pair as both pairs,
  changed at block 0: an `L` of 4,294,967,296 and a `setup` of 1,000,000, PROVISIONAL
  DEFAULTS FROM MEASUREMENT ON TWO HOSTS. The row is not removed. (`table` of
  `vectors/claim-gas.json`.)
- A transaction that changes the pair is held to the pair in force and to the pair it
  writes: it has a claim, and its own claims are accepted under both, or it fails and the
  write with it. Under the pair it writes its runs are not made again: each is counted as
  what it used, with the new `setup` for each checker it called and the new quarter of it
  for each page its instances held, against the same `claimBudget` under the new `L`. So
  whoever changes the pair has shown, in the same transaction, that the same signers can
  change it again; a transaction with no claim shows nothing, and changes no pair. A chain
  whose pair none of its signers can meet has no way out and is given none: this rule is
  what keeps a chain from getting there.
  (BUILT in the Rust node, which asks it at the put. `table.changedBy` of the same file.)
- The number of the block a transaction names is the first 4 bytes of the id it names.
- The service Transact hands `gas` to the billing service in the call it makes for
  processor time. What a unit of gas costs is the billing service's rule.
  (BUILT in the Rust builds of both services. In the C++ build of Transact, the one in the
  packages, it is written and was not compiled or run where it was written, so no run has
  shown a chain booted from the packages billing for proofs yet: `claims-build.md`, 4.7.)

## 8. What a signer does, in order

1. The person says yes. Nothing a person waits on comes after this.
2. Read the head from the node, one answer from one state: the block to name (its index and
   whole id), the head's time, and `L` and `setup` in force for that block. It is
   `GET /common/tapos/head`, answered as one packed record, `SigningHead` (below).
3. Build the transaction: `expiration` from the head's time, `refBlockIndex`, one claim for
   each key (`verifier` and `rawData` as the auth service has them), and the smallest
   `claimBudget` whose gas covers `setup` plus the proof's need for each claim.
4. `id`, then `signedHash` with the block's id, then one proof for each claim.
5. Push the `SignedTransaction` (the packed transaction, then the proofs; its bytes are the
   cases `signedTransaction` of the vector file). The call is unchanged.
6. On a refusal that names another block than was signed: do not sign again without the
   person. A program run with a key file may, once.

What one proof needs is published with each standard checker (to begin with as constants of
the libraries, measured on the one engine that meters). It is a signer's statement and no
rule between nodes: a node holds a transaction to the budget it states. The Rust library
has one number for each verifier it has measured, in its table of verifiers. For a key it
states the number of the default verifier of the key's type, whatever hash the claim names
(no number goes by a hash), and it signs nothing with a key of a type whose verifier it has
no number for (`claims-build.md`, 4.1, "The numbers", with the signers that still state
one figure for every check). A verifier whose
code is replaced by costlier code makes transactions that state the old number fail until
the libraries follow: an open point.

### The head a signer reads

```
SigningHead   1 byte    66: the size of the fixed part, which follows. Today the fixed
                        part is the eight members. A member the record gains adds one
                        byte to it, a slot; the member's value follows the fixed part
              4 bytes   headNum        u32
              8 bytes   headTime       i64, whole seconds: count an expiration from this
              1 byte    refBlockIndex  the block to name
              4 bytes   refBlockNum    u32
              32 bytes  refBlockId     its whole id: what goes into signedHash
              1 byte    isFinal        1 if the named block is final, else 0
              8 bytes   claimGasLimit  u64   L for a transaction that names that block
              8 bytes   claimGasSetup  u64   setup
```

67 bytes today, `application/octet-stream`. The node names the newest final block while its record
still holds it (the head is less than 128 blocks past it), otherwise the head itself, with
`isFinal` 0 unless the head is that final block: a signature for a block that is not final is
no signature on a fork without it. The service Transact answers it (action `signingHead`): the
block from the status row and the record of recent blocks (the cases `headNamed` of the vector
file pin which block), and the pair from the claim gas record (native table 32), the one in
force for the block the answer names (section 7). That is the Rust build of Transact, and the
C++ build, the one in the packages, as it is written now: its reading of the claim gas record
was not compiled or run where it was written (`claims-build.md`, 4.2).
It is not consensus: no node keeps it. A sign-in reads it for `L` and `setup` only.

## 9. Fixed, and what may still move

**Fixed** (a change here would be a new decision, and would be announced on #3275):

- the 13 bytes of `Tapos` and their order; the packing of `Claim` and `Transaction`;
- the id of a transaction; the 86 bytes and the tag of `signedHash`; 32 zero bytes for a
  sign-in;
- how one byte names a block, and that whole ids are kept for 128 new and 128 old blocks;
- code is one Brotli stream (RFC 7932, as one named decoder reads it) and is known by the
  hash of the compressed bytes, all 32 of them, and by nothing shorter; 32 zero bytes are
  no code;
- the code's row and what an upload states (`inflatedSize`); the limit of 15 MiB; what a
  code row is counted as when it is written;
- the 16-bit pattern, `TOP`, the rounding; one budget for a transaction; billed as stated;
- what verify code is given (`VerifyArgs`, the action), that it accepts only by the value
  `true` of its action (section 6), and that it has no database.

**May still move** (none of it changes the bytes of a transaction):

- the numbers: `L`, `setup`, the 500 and the 1, and what each standard checker needs. They
  come from measurement (made, on two hosts: `claims-build.md`, 4.1, "The numbers") and
  may be measured again before this lands on the integration head;
- the form of the head's answer in step 2, and the names of the node's new calls (how a
  service asks for a checker to be run, the numbers of the node's three new tables);
- the member names in section 2 (`claimBudget`, `verifier`, `signedHash`), if review asks;
- how a wallet learns what a proof needs (constants now, data on the chain later);
- whether code found to be wrong can be withdrawn from the keys stored with it (a list of
  withdrawn ids in the key service, set by the chain's authority: proposed, not built).

**Written down, not built yet** (section 5 says which):

- a claim naming code by its hash, in the relay (with step 5) and in the node-local
  services that check a signature themselves (written in C++, not built or run). The
  signers have moved (`claims-build.md`, 3.4, which says what holds each and that none
  was run against a node here). (Built and run in Rust: the
  node's check of a claim by the code its hash names, `verify-k1`, `verify-r1`,
  `verify-bls`, `auth-sig`, the hold of code in `setcode`, `credentials`' `get_active`,
  and `auth-multi`: a member that is a key, the direct path with one key one member as
  before, and a proposal's approvals counted by seat. Changed and compiled, not run:
  `credentials`' `checkAuthSys`, the three checkers that have a Rust build only, and
  `auth-multi`'s own tests, which need the tester; `auth-recover` stood here and is
  retired. `claims-build.md`, 3.1 to 3.3.);
- stored code in the C++ node and the C++ services; the callers of `setCode` listed at the
  end of section 5.

**Asked of the owner, and built as section 5 has it until he says otherwise:** who is
counted for code that several accounts hold, and so whether anything is counted when code is
removed (section 5, "Counted once" and "Code that is already stored"). Built: counted once,
to the upload that wrote the row; nothing counted at removal.

**Not in this set:** a call by which verify code reads the transaction its claim is of
(nothing needs it).

**The producers' own signatures** change in three things, written out as step 5 of
`claims-build.md` and not built. A producer's claim names its checker by the whole hash of
its code, which must be code the consensus record lists: the code of an account that
carries the flag `isVerify`. That code accepts only by the value `true` of its action and
is run by the rules of code named by its hash, as the code of a transaction's claim is
(section 6). And it calls listed code only. The list stays in the consensus record, and it
is the only verify code a header ever carries. A check of a producer's signature is
counted, under one ceiling that is the same on every node; it states no budget, draws on
none and is billed to nobody.

THAT LAST SENTENCE IS TURNED BY THE OWNER'S WORD (24 December 2026: "a white listed set
has no gas limit"; applied to this step on 27 December 2026): the check programs the
producers list are NOT counted and have NO ceiling. The sentence is rewritten when that
step is taken up. Nothing of a count or a ceiling for listed code is built, and none is to
be built from the sentence as it stands.

## 10. Vector files

| File | What it pins |
|---|---|
| `vectors/signed-transaction.json` | header; ids; sign-in data; pushed record; named block; head |
| `vectors/claim-gas.json` | the pattern; the pair in force; when it may change; the page of a `setup`; the sums; the row of the record, what a put of it and a row in a state delta are held to, and what the transaction that changes the pair is held to |
| `vectors/claim-gas-unit.json` | the unit of gas: what the engine counts for 40 small modules, run in the order a node enters code; where it looks at the gas left; code that never ends |
| `vectors/claim-gas-costs.json` | the cost table a node gives the engine for a claim's run, whole: every operator the engine knows, and every cost by size; and what the node draws besides: a call, a byte copied, a byte hashed, the page |
| `vectors/claim-code.json` | what code named by its hash may hold: 117 modules by their bytes, each accepted or refused with the words, 16 of the refusals being admission's, for every code (externref). Written by `vectors/claim_code_vectors.py`, which puts the modules together by itself and takes each verdict from the numbers of section 7 |
| `vectors/claim-code-run.json` | what a node does with code a claim names where the code holds what admission does not judge, or declares the one-page profile: 81 modules by their bytes, each with what the check of a claim that names it comes to, accepted with what its run counts (53) or failed (28). Code alone and with a custom section of its author's (27), and nineteen codes of one page with the profile in its two forms and without it (54). Written by the Rust node program's test from its own table, which states each count by the rule's numbers |
| `vectors/code-hash.json` | the hash that names code, all 32 bytes; the one action a node enters such code with, as it is entered and as the code is handed it (`claims-build.md`, H.4 and H.5). It took the place of the file of the id of code |
| `vectors/stored-code.json` | code as one Brotli stream; the stated size; the limit; the row; its count |
| `vectors/code-window.json` | no rule of the chain: the window the tools' compressor states |

They are written by `vectors/claim_vectors.py`, which packs by itself and imports neither
node's code: a third reading of the rules. It writes `vectors/checkers.json` too
(`claims-build.md`, 3.4), its sixth file. The script is held to its six files by
its own check, `python3 -I vectors/claim_vectors.py --check`: it writes nothing, makes the
six in memory, compares each byte for byte with the file beside it, names every one that
differs and ends with status 1 where there is one. It is run by hand, with the checks of a
commit. And the tree's check of makers runs the script itself, into a folder of its own,
and compares what it wrote with the six (`tools/check-vector-makers.py`, the test entry
`vector-files-are-their-makers`). Both nodes' tests and the browser library read the
files (the last, which states no rule, is read by the tests of the tools' compressor only:
`rust/psibase_code_c/tests/c_interface.rs`). `claim-gas-unit.json` alone is written by the
Rust node's engine crate, from counts made by hand: it is the engine's count, which no third
program could give. So is `claim-gas-costs.json`, from the table that crate gives the engine.
