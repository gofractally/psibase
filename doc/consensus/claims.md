# Claims: what a key signs, the code that checks it, and its budget

What a builder assumes on `bytemaster/next`. Design and reasons: gofractally/psibase#3275 (the
set), #3274 (the block id). This text is the bytes. Section 9 says which of it is fixed and
which may still move; `NEXT.md` at the top of the branch says how much of it a node already
runs.

Bytes below are lower-case hex. Numbers are packed least significant byte first unless a line
says otherwise. "PSSZ" is the packed form every record of the chain uses.

## 1. In one minute

| | Before | Now |
|---|---|---|
| Header (`Tapos`) | 15 bytes, 4 from the named block's id | 13: the 4 leave, 2 of budget arrive |
| A key signs | the transaction's id | a hash over a tag, the block's WHOLE id, the id |
| A claim's checker is named by | an account with the producers' flag | 8 bytes of its code's hash |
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
Claim             verifier       8 bytes: the id of the code that checks it (section 5)
                  rawData        bytes: what is claimed, for a signature the public key
Transaction       tapos, actions, claims
SignedTransaction transaction (the packed Transaction), proofs, subjectiveData   unchanged
```

`Tapos` packs to 13 bytes with no heading, in the order above. A `Transaction` therefore begins
`15000000` (21 bytes of fixed part: 13, and two 4-byte offsets); it began `17000000`. A `Claim`
is `0c000000`, the 8 bytes, `0c000000`, then `rawData`: the same size as before.

In JSON the members have the names above; `verifier` is the 8 bytes as 16 hex digits, the
first 16 of the code's hash as it is written everywhere.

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
packed transaction, 142 bytes
  15000000                    21 bytes of fixed part follow
  08d2496b 00000000           expiration 1,800,000,008
  0000                        flags
  03                          refBlockIndex: block 387 (387 & 0x7f)
  0020                        claimBudget 0x2000
  15000000 3e000000           actions at 21, claims at 62
  04000000                    one action
    1c000000 00000000008f1709 00000000f46aa61f 000000000000483b 1c000000 00017f80ff
  04000000                    one claim
    0c000000 93a44bbb96c75121 0c000000 3036301006072a86...c2d1b7eb82
             verifier                  rawData: the public key, 56 bytes
id         = 460b0c0939f2b1b602d71de8c4684104d3d4a254850c294f0a8d3326c19c39bc
blockId    = 000001839a51ae855aa243d1908c6f49e6363a9c3b9b4234effd31631ae377e9   (block 387)
signedHash = SHA-256( 707369626173653a7472616e73616374696f6e3a7631 | blockId | id )
           = 410089b6751d5402f9d0357e878bfe2cca18833349cc4a11571602604e34e081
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
codeId   = the first 8 bytes of codeHash, in order
```

A claim's `verifier` is a `codeId`. The node runs that code, whichever account holds it: no
account is named, and an account changing its code changes nothing for a claim.

**An id is bound for good.** The node keeps, in a table only it writes, the whole hash each id
was first seen with. Storing code:

- an id not seen before is bound to the code's hash;
- an id bound to the same hash is accepted (the same code set again, by anyone);
- an id bound to another hash is refused, for ever: two different codes never answer to one
  id, even after the first one's bytes are gone;
- 8 zero bytes are refused: a claim whose `verifier` is zero names no code (a producer
  without a key has such a claim, with the empty proof).

Removing the code's bytes does not remove the binding. A claim that names code whose bytes
are not stored is refused until someone stores the same bytes again.
(`vectors/code-id.json`.)

**The key and its checker are a pair.** The auth service stores the `codeId` beside each key
of an account and accepts a claim only if `verifier` and `rawData` are that pair. Moving a key
to newer verify code is the account's own act; no upload by anyone else can reach an existing
key.

### The compressed form

All code, of services and of checkers alike, is uploaded and stored compressed. A node
inflates it when it compiles it.

- `code` is exactly one complete Brotli stream as RFC 7932 defines it. Any encoder and any
  quality; any window the RFC allows (up to 16 MiB). Not accepted: bytes after the end of the
  stream, a stream that ends early, a custom or shared dictionary, the "large window" extension.
- The same module compressed two ways is two codes with two ids. That is accepted: what must
  hold is that two different codes never answer to one id. So keep the compressed file that
  was uploaded; compressing again may give another id.
- The inflated module may be at most a size the chain sets.
- `setCode` is charged for 4 times the INFLATED size (the compiled form a node keeps is about
  4 times the module). The uploader states the inflated size in one more claim of the same
  transaction, with the empty proof; a standard checker reads the code from the transaction,
  inflates it and checks the size, off the main thread, paid from the transaction's budget.
  `setCode` only checks that this claim is there for the code it was given.

### The claim that states what code inflates to

```
CodeSize   32 bytes  codeHash      SHA-256 of the compressed bytes
            4 bytes  inflatedSize  u32   what they inflate to
            4 bytes  offset        u32   where they begin in the data of the action that holds them
            4 bytes  size          u32   how many they are: the compressed code, whole

claim = Claim { verifier: the codeId of the standard checker `verify-brotli`, rawData: CodeSize }
proof = empty
```

44 bytes, numbers least significant byte first. The checker accepts if the transaction the
claim is of has an action whose data holds, from byte `offset`, `size` bytes whose SHA-256 is
`codeHash`, and those bytes are one Brotli stream (above) that inflates to exactly
`inflatedSize` bytes. It tries the actions in order and reads nothing else of the transaction:
not who sends the action, not which service it is for. Bytes with one hash are the same bytes
wherever they are, so the claim is a fact about the code and about nothing else.

- The place is counted in the ACTION'S data, not in the transaction: whoever writes the action
  knows it without knowing what else the transaction will hold. For `setCode(service, vmType,
  vmVersion, code)` called directly it is always 18, and `size` is the length of `code`.
- Code handed on inside another action's data (an action that calls `setCode` itself) is
  named the same way: its place in the data of that outer action.
- Every action of `setcode` that is GIVEN code needs the claim in the same transaction:
  `verifier` the id of the code the account `verify-brotli` holds at that moment, and
  `codeHash` the hash of the bytes it was given. It reads `inflatedSize` from the claim,
  refuses more than the chain's limit, and charges 4 times it. An action that names code
  already stored by its hash is given no bytes and needs no claim. Removing an account's code
  (code of no bytes) needs none.
- A checker of another compressor would be another checker with another id; this one never
  learns a second format.
- The code a chain begins with is stored by the first block as it is given, compressed, with
  no claim: nobody is charged for it.

(`vectors/code-size.json`: streams that are code and that are not; claims that hold and that
do not; the data of a `setCode`.)

### Uploading verify code

Nothing special: `setCode` on any account the uploader controls, as for any service. No flag,
nobody's approval, no change of consensus. The id is known before the upload (hash the
compressed file).
Claims can name it from the block after the one that stored it, for as long as some account
holds those bytes.

The standard checkers stay where they are (`verify-k1`, `verify-r1`, ...). The id of one is
the first 8 bytes of the `codeHash` in that account's code row; a wallet reads it when a key
is registered, and afterwards reads the pair the auth service stored. Never build an id into
a program: it changes whenever the checker is rebuilt.

**Who keeps the bytes.** The account of a standard checker always holds the newest version for
its kind of key. Before a release replaces it, the release sets the old code on an archive
account of the system, so the old bytes stay and every key registered with them keeps working.
Moving a key to the newer checker is offered to its owner, never forced.

## 6. What verify code is given and may do

It is entered like any service, with the action

```
sender 0, service = its own codeId as a 64-bit number, method "verifySys",
rawData = VerifyArgs { signedHash: 32 bytes, claim: Claim, proof: bytes }
```

and accepts only by returning the value `true` from `verifySys` (packed: the one byte `01`).
Returning nothing, returning anything else, or aborting refuses. So code that does not
understand the call refuses: "did not refuse" can never be the result of "did not understand"
(#3152), which matters now that a claim may name any code. The bytes of `VerifyArgs` are what
they were (its first member was called `transactionHash`; it now holds `signedHash`).

- No database, no clock, no randomness, no sockets: the answer depends on its arguments and
  on the code it calls, nothing else.
- It may call other verify code, and nothing else: `call` with `service` set to the callee's
  `codeId` and `sender` to its own. The callee runs under the same rules and draws on the same
  budget. Which id it calls is its own matter: a constant in its code, or part of the claim's
  data. The depth limit is the chain's call depth.
- It runs under one fixed profile of the engine (the strict, deterministic one), whatever
  profile the account that holds the bytes was deployed with: one id, one behaviour.
- It cannot learn or rely on an account name for itself: it has none.

### The transaction a claim is of

Verify code may read the transaction its claim is a claim of:

```
getClaimTransaction() -> u32     the size of the packed transaction; its bytes become the
                                 call's result, read whole or in pieces with `getResult`
                                 0xffffffff where the claim is of no transaction
```

- The bytes are exactly the packed `Transaction` whose SHA-256 is the transaction's id: the
  header, the actions, the claims. No proofs, nothing of state, nothing of time. So the
  answer of verify code still depends on its arguments alone: `signedHash` is a hash over
  that id.
- A claim that is not a transaction's (a producer's claim in a block's header, a claim
  checked for a message between nodes) has none: the call answers `0xffffffff`, never an empty
  transaction, so one checker can serve both and refuse where it needs one.
- Verify code called by verify code gets the same answer as its caller.
- Outside verify code the call does not exist.
- It is charged as any call that hands bytes over (section 7): nothing is copied, and nothing
  is charged, for verify code that does not ask. A signature check costs what it did.

## 7. The budget

A proof is paid for in gas: one unit for each WebAssembly operator the checker executes, 500
for each call it makes to the node and 1 for each byte the call copies. Gas is counted the
same on every node, so whether a proof is in budget does not depend on a machine's speed.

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
- Each claim's run draws `setup`, then what it uses (a checker it calls draws `setup` too, the
  first time). A run may use at most `gas - n * setup`, and so may all the runs together. Over
  either: refused. So a node may check a transaction's proofs side by side and reach the same
  verdict as one that checks them in turn.
- Accepted, the sender is billed `gas`, the whole stated amount, as a second processor
  resource. State what the proofs need, not more.

`L` and `setup` are settings of the chain. A transaction is held to the pair in force at the
block it names, which is the pair its signer read: the node keeps the current pair, the
previous one and the number of the block where they changed. They may change again only once
the last change is 1,048,576 blocks back, so that no transaction can name a block under a
pair the node has forgotten; while the current and the previous pair are equal (a chain that
never changed them) nothing can be forgotten and they may change in any block. A sign-in is
held to the current pair.
(`vectors/claim-gas.json`: the patterns, the pair in force, the change rule, the sums.)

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
the libraries, measured on the one engine that meters).

### The head a signer reads

```
SigningHead   1 byte    66: the size of the members that follow (the record may gain members)
              4 bytes   headNum        u32
              8 bytes   headTime       i64, whole seconds: count an expiration from this
              1 byte    refBlockIndex  the block to name
              4 bytes   refBlockNum    u32
              32 bytes  refBlockId     its whole id: what goes into signedHash
              1 byte    isFinal        1 if the named block is final, else 0
              8 bytes   claimGasLimit  u64   L for a transaction that names that block
              8 bytes   claimGasSetup  u64   setup
```

67 bytes, `application/octet-stream`. The node names the newest final block while its record
still holds it (the head is less than 128 blocks past it), otherwise the head itself, with
`isFinal` 0 unless the head is that final block: a signature for a block that is not final is
no signature on a fork without it. The service Transact answers it (action `signingHead`) from
the status row and the record; the cases `headNamed` of the vector file pin which block.
It is not consensus: no node keeps it. A sign-in reads it for `L` and `setup` only.

## 9. Fixed, and what may still move

**Fixed** (a change here would be a new decision, and would be announced on #3275):

- the 13 bytes of `Tapos` and their order; the packing of `Claim` and `Transaction`;
- the id of a transaction; the 86 bytes and the tag of `signedHash`; 32 zero bytes for a
  sign-in;
- how one byte names a block, and that whole ids are kept for 128 new and 128 old blocks;
- code is one Brotli stream (RFC 7932) and is known by the hash of the compressed bytes;
  `codeId` = the first 8 bytes of that hash; bound for good; zero is no code;
- the 16-bit pattern, `TOP`, the rounding; one budget for a transaction; billed as stated;
- what verify code is given (`VerifyArgs`, the action), that it accepts only by returning
  `true`, and that it has no database.

**May still move** (none of it changes the bytes of a transaction):

- the numbers: `L`, `setup`, the 500 and the 1, and what each standard checker needs. They
  come from measurement before this lands on the integration head;
- the form of the head's answer in step 2, and the names of the node's new calls (how a
  service asks for a checker to be run, the numbers of the node's three new tables);
- the member names in section 2 (`claimBudget`, `verifier`, `signedHash`), if review asks;
- the limit on a module's inflated size (16 MiB until the chain sets another), and the gas
  the claim of a `setCode` needs;
- the name of the call `getClaimTransaction`, if review asks;
- how a wallet learns what a proof needs (constants now, data on the chain later);
- how the bytes a stored key depends on are kept: a rule of each release now; later the auth
  service holds a reference to the code of every key it stores, so that no replacement of
  code by anyone can remove bytes a key depends on.

**Written down, not on the branch yet** (the bytes are in sections 5 and 6 and in
`vectors/code-size.json`; the library reads them; no node or service acts on them until step
3 of the build; they join the fixed list above once a second reader has read them):

- the claim that states what code inflates to, and its checker `verify-brotli` (#2480);
- the call by which verify code reads the transaction its claim is of.

**Not in this set:** the producers' own signatures change only in that a producer's claim
names its checker by `codeId`, which must be code of an account that carries the flag
`isVerify`; that list stays in the consensus record, and it is the only verify code a header
ever carries. Checks of producers' signatures are not metered.

## 10. Vector files

| File | What it pins |
|---|---|
| `vectors/signed-transaction.json` | header; ids; sign-in data; pushed record; named block; head |
| `vectors/claim-gas.json` | the pattern; the pair in force; when it may change; the sums |
| `vectors/code-id.json` | the id of code; the binding rule |
| `vectors/code-size.json` | code as one Brotli stream; the claim of its inflated size |

They are written by `vectors/claim_vectors.py`, which packs by itself and imports neither
node's code: a third reading of the rules. Both nodes' tests and the browser library read the
files.
