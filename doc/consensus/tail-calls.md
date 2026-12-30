# Tail calls: code version 2

A service may use the two tail-call instructions of WebAssembly, `return_call` and
`return_call_indirect`, where its code is stored under code version 2 (`vmVersion` 2). Version 2
is version 1 with these two instructions and nothing else. Nothing changes for code stored under
versions 0 and 1 (gofractally/psibase#2260): what is admitted, what it costs, what the budget
does and the limits of their engines are what they were.

A TAIL CALL TAKES THE PLACE OF THE FUNCTION THAT MAKES IT ONLY WHERE THE FUNCTION CALLED HAS
THAT FUNCTION'S OWN TYPE (DECIDED by the owner, 29 December 2026; section 4). Every other tail
call is admitted and is a call followed by a return.

This page is the rule: what is admitted, what a function costs, what the stack budget does at a
tail call, and why the native stack stays bounded. `vectors/tail-calls.json` holds the modules
and what each must do; section 9 says how to read it.

- BUILT: the Rust node (`rust/node/psizam`: admission and the engine; `rust/node/psinode-native`:
  the node) and the Rust `setcode` service.
- NOT BUILT: the native node program written in C++ and the C++ services. They refuse version 2
  as they did. What they must do is section 10.
- WHAT THAT MEANS FOR A NETWORK OF BOTH PROGRAMS depends on which `setcode` service the chain
  runs.
  - With the Rust `setcode` service, storing code under version 2 takes one ordinary transaction
    by any account, for its own code (`setCode` naming 2; nothing more is asked than for
    version 1). The Rust node admits it. A node program that does not know version 2 refuses
    that transaction (`vmVersion is not supported`), so from the block that holds it on, that
    program cannot follow the chain: any one account can part the two.
  - With the C++ `setcode` service, the service itself refuses a named 2, and 2 as the default
    (`unsupported type or version`: `SetCode.cpp`, `resolveVersion` and `setDefaultVmVersion`),
    on every node alike. Code comes to version 2 there only in the first block.
  - This is accepted for the branch both halves are built on, and for no chain that both
    programs are to follow.

## 1. Code versions

| `vmVersion` | Rules |
|---|---|
| 0 | the strict float profile; no tail calls |
| 1 | the performance float profile; no tail calls. The chain's default |
| 2 | version 1 and the two tail-call instructions |
| any other | refused: `vmVersion is not supported` |

- The chain's default stays 1. `setcode` accepts 2 where a version is named for code (`setCode`,
  `stageCode`, `authCode`, as it accepts 1 today) and in `setDefaultVmVersion`. It refuses 3 and
  above there with `unsupported type or version`, as it refused 2. `setCodeStaged` takes the
  version the code was staged under: it accepts a named 0, and any other number only if it is
  that version; a named 3, like any version the code was not staged under, gets
  `staged code does not match`.
- `setcode` reads a named 0 as "this chain's default", when it stores. Only `setcode` does: the
  node takes the version of a row as it stands, and there 0 is the strict profile.
- A service keeps the version its code was stored under until code is next stored for it.

NO CODE THAT CHECKS A CLAIM MAKES A TAIL CALL, whatever a chain's default becomes. Code checks
a claim in one of two ways (`claims-build.md`, 3.2). A verify service of the consensus, which
is an account flagged for verify mode, checks a producer's claim: its rule is of the account's
row, and comes first here. Stored code that is named by its hash checks a transaction's claim:
its rule is of the bytes, CODE NAMED BY ITS HASH at the end of this section.

VERIFY CODE IS STORED WITHOUT TAIL CALLS. The code of a flagged account is never code that may
make a tail call. The node holds this where the code is stored, so that no block can lead to
an account that verify mode cannot run:

- The node refuses an account's code row that is flagged for verify mode (`isVerify`) and whose
  `vmVersion` is not 0 or 1, with

      verify code is stored without tail calls: name version 1

  That is version 2, which admits tail calls, and 3 to 255, which no node knows. (At the write
  check and in a delta, a flagged row of 3 to 255 used to pass, and to fail only where it was
  run, with `vmVersion is not supported`. A row without the flag still does: the rule is of
  verify code.)

  The row is looked at as it would be after the write, in every place where the node writes a
  code row or takes one:

  1. A write of the row in a block: the check of a row of the code table, after the check of the
     row's form and before every other check of it. So a transaction fails that stores code
     under version 2 for a flagged account (by `setCode` or `setCodeStaged`, the version named
     or the chain's default), and so does one that sets the flag (`setFlags`) on an account
     whose code is of version 2. Nothing of the transaction stays.
  2. The services of the first block: one that has the flag and another version than 0 or 1
     fails the block, with the same text. The rule of the row comes before the code is looked
     at: a flagged service of version 3 gets this text, one without the flag
     `vmVersion is not supported` as before.
  3. A row of the code table in a state delta: refused as every row of a delta is, with
     `state delta: native table 2: ` before the text. A record that puts such a row, and a
     record that changes bytes of a stored row so that it becomes one. (Held on the node's
     function that applies a delta, with deltas the test makes. It is NOT shown from node to
     node: the tests in which a node joins another's chain by deltas,
     `rust/node/psinode/tests/delta_join.rs`, join on chains that have no such row.)
  4. The verify services a header names. A header that changes the verify services
     (`newConsensus.services`, their code in `authCode`) makes the node write rows flagged for
     verify mode into the database that block signatures are checked with, before the block is
     run, and on a node that never runs it. A header that names a verify service under another
     version than 0 or 1 is refused with the text. So is a state whose consensus names one,
     where the node builds that database from a state.

- A SNAPSHOT brings rows into a node that are not looked at one by one: they are stored as
  they come. What holds them:
  - The rows must hash to the state checksum the producers signed, and the verify services
    the state's consensus names go through place 4 where the node builds the database of the
    verify services (from the state, or header by header).
  - A snapshot FILE is held further: the code rows of its state that have the flag must be
    exactly the verify services its consensus names (`Auth services in chain state do not
    match block header`). So a file that holds a flagged row of another version than 0 or 1
    is refused when it is loaded.
  - A snapshot from a PEER has no such comparison. A flagged row that the consensus does not
    name is stored, if the signed checksum covers it, and for that row the refusal of verify
    mode, below, is the lock that is live.
  - This is read from the code of the two loaders; no test loads such a snapshot.
- THE NODE'S OWN CODE TABLE IS NOT UNDER THIS RULE. A node has a code table of its own beside
  the chain's (in its database `nativeSubjective`): the services of the node itself, and code
  the node runs in place of a chain service's where it answers for itself. The rows there are
  in no block, header or delta, and no snapshot brings one: a part of a snapshot that comes
  from a PEER and names that database is refused, whatever it holds; a snapshot FILE may hold
  rows of that database, but only the data of a block of the file's own block log, and every
  other row of it in a file is refused, a code row among them. The node does not fix which
  service writes the rows; it fixes the mode: each use of a handle on that database, to read
  or to write, is refused outside the node's two own modes (a query, a callback). A handle on
  it comes first from privileged code that itself came out of that table (nothing else may
  open that database), and a handle can be passed on. The node also puts rows there itself,
  through no handle: the services it is packaged with, under version 0, before it serves. The
  write check of a code row written through a handle asks the row's form and its key and
  nothing else: no version is refused there, with the verify flag or without it. What holds:
  - Verify mode never reads that table. The node looks there for an account's code only in
    the modes that are a node's own (a query, a callback); verify mode is not one of them and
    reads the chain's table alone.
  - Of a row found there the node keeps two flags, `isPrivileged` and `isReplacement`: the
    verify flag on a row of the node's own table means nothing.
  - So code of version 2 in that table runs, with tail calls, on that node, in those modes,
    and nothing of consensus reads it.
  - Read from the code (`get_code` of the execution context, `verify_write_subjective`,
    `check_db_access` and `check_open`, `load_local_packages`, and of the two loaders of a
    snapshot `refuse_own_rows` for a peer's and `is_block_data_of` for a file's); no test
    writes a code row of version 2 there.
- IS A HEADER'S LIST OF VERIFY SERVICES CHECKED AGAINST THE STORED CODE WHEN ITS BLOCK IS RUN?
  Yes, through the block's id. A node that runs a block takes no list from the header: it makes
  the list from the code rows of its own state that have the flag, and the id of the block it
  made, whose hash covers `newConsensus`, has to be the id the header chain has
  (`blockId does not match`). `authCode` is not under the id. It is held where the header is
  taken: every code in it is the code a named service's hash names (`Wrong code`,
  `Missing required code`).
- What follows for a chain that makes 2 its default: code for an account that is flagged for
  verify mode is stored naming version 1. Stored without a version it would be of version 2,
  and the transaction fails; the account keeps the code it had. The same for taking its code
  away: `setcode` keeps the row of a flagged account that has no code, under the version the
  request resolves to, so a removal that names no version is refused and the account keeps its
  code; a removal that names version 1 is taken.
- VERIFY MODE BY ACCOUNT itself still refuses to run an account whose code row is of version
  2, with
  `service account NAME cannot be used in verify mode: its code version admits tail calls`
  (after the check that the account is flagged for verify mode, which has the text it had). No
  block, header or delta leads there, nor a snapshot file that is taken. It is the last lock,
  and the one that is live for a row that came into a database in any other way (a snapshot
  from a peer, above); the test reaches it by writing the row into the database directly. The
  check is on the account's row, which is where the node finds the code to run in that mode.
  The node itself enters that mode in one place, `VerifyProver::prove`
  (`rust/node/psinode-native/src/verify_prover.rs`), which checks what a producer signed: a
  block, a message of the consensus, a commit to a delta set, a snapshot's signature.

CODE NAMED BY ITS HASH. A transaction's claim names its checker by the hash of stored code,
all 32 bytes; that code may call other code by its hash; and a service may have a claim checked
by code it names by its hash (`claims-build.md`, 3.2, 3.5 and H.2). No account's row is read
there, and no flag. The hash is of the stored bytes and carries no version. So the rule is of
the bytes: code named by its hash is judged and run by the rules of version 0, whatever version
its row is stored under.

(a) BYTES WITH A TAIL CALL IN THEM ARE REFUSED, before anything of them runs (a start function
included), with

    code named by its hash has a tail call: it is run by the rules of code version 0, which have none

That is so for the code a claim names, for code that such code calls, and for the code a
service asks: the claim is refused, and the run of the service that asked ends with the text.
A chain may hold such bytes under version 2 and run them as a service all the same. What
refuses is the admission of version 0 (section 2: it reads every instruction of every
function, reachable or not), made where the node loads the code to run it by its hash. Nothing
is left to a compiler: the bytes are refused before one is given them. The text is for a
module whose refusal by that admission is the refusal of a tail-call instruction. A module
that the limits for proofs refuse at something admission reads before its first tail call is
refused with the text of that (`claims-build.md`, 3.2, V4): refused either way. (The text is
of code named by its hash alone. Anywhere else a tail call that a version does not admit has
admission's own text, section 2, as before.)

(b) BYTES WITH NO TAIL CALL IN THEM, STORED UNDER VERSION 2 ALONE (or under 1), ARE RUN, and by
the rules of version 0: judged by its admission and compiled for its float profile, the strict
one. The version of a row says where the bytes are and nothing about how they are run by
their hash. For whoever writes a checker: the limits its code is judged and run under are the
chain's limits FOR PROOFS (native table 6; `claims-build.md`, 3.2), not those for
transactions. THE FLOAT PROFILE IS VERSION 0'S, WHATEVER VERSION THE BYTES ARE STORED
UNDER. The profiles differ in the
relaxed multiply-add alone (one step under versions 1 and 2, two under version 0:
`psizam_unfused_madd`, `rust/node/psizam/src/engine/config.rs`), which is a vector operator,
and code named by its hash may hold it (`claims.md`, section 7): bytes that
answer differently as a service of version 1 or 2 answer by their hash as version 0
computes, under whichever version they are stored. (While code named by its hash was held
to no vector and no float, 26 to 29 December 2026, such bytes were refused by their hash.
Before that rule such bytes were run
where a claim named them, in two steps, and this paragraph said that the same bytes can
answer differently the two ways.)

(c) A NODE THAT HOLDS THE BYTES COMPILED FOR VERSION 2, because a service of that version ran
them, AND A NODE THAT DOES NOT, GIVE THE SAME ANSWER in (a) and in (b). A node keeps a compiled
module by three things: the hash of the code, every member of the limits it was compiled
under, and the code version (`CodeKey`, `rust/node/psizam/src/engine/cache.rs`: the map of a
thread and the map of the process are by it; a module kept on disk is by those three, the
engine's own options and the identity of the build: `artifact_key` of the same file,
`build_identity` of `rust/node/psizam/src/engine/config.rs`). A check by hash asks for version
0. So
it never finds what was compiled for version 2: bytes with a tail call are judged again each
time, and refused, however often a service has run them; bytes without one are compiled a
second time, for version 0. And a service of version 2 never finds what a check by hash left
compiled. A node's own shortcut for a claim it ran before (its token, `claims-build.md`, 3.2)
stands for a run that was taken and for no other, so a claim that was refused is checked
again wherever it is checked. A RULE FOR WHOEVER CHANGES ADMISSION: neither the key of a
module kept on disk nor a token names the rules of admission (a module found on disk is
loaded without being judged again, and it holds the costs admission measured for it when it
was compiled; a token stands for a run that is not made again), so a change of what any
version admits or measures must raise `ARTIFACT_REVISION` (`config.rs`, part of the build's
identity), and where it is of version 0, by whose rules a claim's code is run, it must see
too that no token made before the change is taken. (Followed where code named by its hash
came to hold no float and no vector: the revision is 2. And where no code came to hold the
type externref, `claims.md`, section 7: the revision is 3. And where the compiler came to
be handed a module without its author's custom sections, the same section: the revision is
4. And where code named by its hash came to hold floats, vectors and atomic operators
again: the revision is 5. And where the compiler came to be handed a tail call to a
function of another type as a call and a return, section 4: the revision is 6. The token
needed nothing any of these times: a node takes one only where the process that takes it
made the run and remembers it, `claims-build.md`, 4.5, so no token outlives the program
that made it.)

- Held by the node's tests `verify_mode_makes_no_tail_call_in_code_named_by_its_hash` and
  `code_named_by_its_hash_is_answered_the_same_whatever_the_node_has_compiled`
  (`rust/node/psinode-native/tests/tail_calls.rs`). Each row of stored code that is named by
  its hash is put by a service in a transaction. One row of stored code is written into the database by the test: a row of version 1
  that holds the bytes with a tail call, with its account's row. No block stores it (the put
  of it is refused, which the test holds too); it is there to show that the text of (a) is
  of code named by its hash alone.
  - (a) is shown for each of the three ways in, and with bytes whose start function would end
    the run.
  - (b) is shown with bytes stored under version 2 alone, for each of the three ways in, and
    with bytes stored under version 1 alone. Code that tells the float profiles apart (it
    would accept only where a multiply-add is computed in two steps) returns nothing as the
    service of version 2 it is, and accepts by its hash, stored
    under version 2 or under version 1.
  - (c) is shown in one process, in both orders, each with bytes of its own, with the count
    of what the node compiled: a service of version 2 first and then a claim, and a claim
    first and then the service. And with the code of the vector operators: compiled once
    for its hash and once as the service, each found again by its version.
- NOT SHOWN by a test: two processes; a module kept on disk, which the nodes of the tests do
  not have (that its key carries the version is read from the code); what is said of the
  token, which is read from the code too (`run_action` of `run_queue.rs` makes it,
  `verify_proof_of` of `block_context.rs` takes it); and a thread that does not load modules
  (a thread of the node's HTTP server, `rust/node/psinode-http/src/threads.rs`). By the code,
  such a thread hands a run that meets code the process does not hold compiled to a thread
  that loads, but only until the run's first step that leaves the thread; from that step on
  it loads the module itself, by the same path and under the same key. So the answer is the
  same wherever the module is loaded.

## 2. Admission

Admission reads every instruction of every function, reachable or not.

UNDER VERSIONS 0 AND 1, as before: a function that holds `return_call` (opcode 0x12) or
`return_call_indirect` (0x13) anywhere is refused with

    tail calls not enabled: tail calls not enabled

at that instruction, before its operands are read.

UNDER VERSION 2 the checks are these, in this order; the first that fails refuses the module with
the text given (the text is printed twice with `: ` between, as all the parser's refusals are).
`F` is the function that holds the instruction. The name after each check is the module of the
vectors that fails it.

`return_call x` (0x12, then the function index `x`):

1. `x` is the index of a function, imported or defined: else `return_call function index out of
   range` (`bad-function-index`).
2. The result types of function `x` are exactly those of `F`, the same types in the same order:
   else `return_call type mismatch` (`bad-result`, `bad-result-type`; before check 3:
   `order-result-argument`, which fails both).
3. The parameters of `x` are popped from the operand stack, last first, as `call` pops them:
   else `wrong type` (`bad-argument`, `missing-argument`).
4. The results of `x` are pushed, and the instruction then does what `return` does: the results
   of `F` must be on the stack (they are, by 2), and the code that follows in the block is
   unreachable.

`return_call_indirect y t` (0x13, then the type index `y`, then the table index `t`):

1. `y` is the index of a type: else `return_call_indirect type index out of range`
   (`indirect-bad-type-index`).
2. The result types of type `y` are exactly those of `F`: else `return_call_indirect type
   mismatch` (`indirect-bad-result`).
3. The module has a table: else `return_call_indirect requires a table` (`indirect-no-table`;
   before check 4: `order-no-table-missing-index`).
4. An `i32` is popped (the index into the table), then the parameters of `y`, last first: else
   `wrong type` (`indirect-missing-index`; before check 6: `order-missing-index-table-index`).
5. The results of `y` are pushed.
6. `t` is the index of a table: else `return_call_indirect table index out of range`
   (`indirect-bad-table-index`).
7. Table `t` holds `funcref`: else `return_call_indirect requires funcref table`. (A node never
   gives this text: the first pass over a module's declarations refuses a table of any other
   type under every version, with `native WASM requires a funcref table`:
   `indirect-externref-table`.)
8. As step 4 of `return_call`.

Every push is held to the limit of every push: the bytes of a function's locals and operands at
one time are at most `max_func_local_bytes`, else

    native WASM exceeds max_func_local_bytes: local variable limit exceeded: local variable limit exceeded

This is no new check, but the results a tail call pushes (step 4, step 5) and the results pushed
over them at the end of the block or function (section 3) can be the push that meets it. Not in
the vectors, which are admitted under the default limits: held by the test
`the_results_of_a_tail_call_meet_the_limit_of_every_push`.

The instruction may stand anywhere an instruction may: in a block or a loop whose type is not
the function's (the check of the results is against `F`, not against the block), followed by
more code in its block (not counted, never run), twice in one block (`blocks`), and in the start
function (`start`). A function may have 16 results, the most there are, and return them by a
tail call (`sixteen-results`).

The function called may be an import (a host function), named or through a table (`host`,
`host-table`). No other instruction is added: `call_ref` (0x14) and `return_call_ref` (0x15)
stay what they were under every version, no instructions, refused with
`Illegal instruction: Illegal instruction` (`call-ref`, `return-call-ref`), and so does
everything else version 1 refuses. (Nothing in admission names these two: they are refused as
every byte is that is no instruction. The vectors are what holds that, and they do: with
0x14 made an instruction that admission passes over, the three lines of `call-ref` fail.)

A module with no tail-call instruction is admitted under version 2 exactly as under version 1,
with the same costs, and is refused with the same text where version 1 refuses it (`plain`,
`madd`; over the corpora of the admission tests:
`over_the_corpora_version_2_admits_what_version_1_does_and_no_invalid_tail_call`).

## 3. What a function costs

The stack cost of a function is what it was: 16, plus the most bytes its parameters, locals and
operands take at one time (i32 and f32 4, i64 and f64 8, v128 16, a reference 8), with the two
known properties of that count: operands of unreachable code are not counted, and operands that
an instruction which ends reachable code leaves on the stack stay counted to the end of the
function.

A tail call is counted as a `call` followed by a `return`:

- the arguments are popped and the callee's results are pushed, and counted;
- those results are then "left on the stack" in the sense above, so they stay counted, and the
  end of the block (or of the function) pushes its own results over them.

So `(func (param i32) (result i32) local.get 0 return_call $g)` costs 28, not 24: 16, the
parameter (4), the operand (4), which the tail call replaces by its result (4, still counted),
and the function's result pushed at its end (4). The same function with `call $g` costs 24.
The vectors pin this for every module they hold (`admission`, member `costs`), and each
module's `.wat` derives its costs by hand.

Costs under version 2 were not compared with the C++ engine; it follows. The test that runs
the Rust admission against the C++ one over the corpora (`admission_differential.rs`) does so
under versions 0 and 1 and leaves version 2 out: the C++ engine it runs has no version 2. What
holds the costs of version 2 are the vectors' costs, derived by hand, and that a module without
a tail call costs under version 2 what it costs under version 1.

The cost of a function does not depend on the type of the function it tail-calls: a tail call
is counted the same whether it takes the calling function's place or is a call followed by a
return (section 4).

## 4. The stack budget when the code runs

The budget is `max_stack_bytes` of the chain's limits (less what calls between services take).
The rule without tail calls, unchanged: a function entered with `r` bytes remaining traps with
`stack overflow` if `r` is less than its cost `c`; otherwise the functions it calls are entered
with `r - c`. When it returns, its caller goes on with what the caller had.

WHICH TAIL CALLS TAKE THE CALLING FUNCTION'S PLACE (DECIDED by the owner, 29 December 2026). A
tail call takes the place of the function that makes it only where the function called has
that function's OWN TYPE: the same parameter types and the same result types, each in the same
order. Every other tail call is a `call` followed by a `return`, in everything: the budget, the
native stack, fuel.

- The type of the function called is read from the module's bytes, so every node reads the
  same. For `return_call x` it is the type of function `x`, imported or defined. For
  `return_call_indirect y t` it is type `y`: the function in the slot has that type or the
  call traps (rule 6).
- A type is its two lists. Two entries of the type section with the same lists are the same
  type, under whatever index each is written (`under_another_index` of `types`).
- The results are the same already (section 2, check 2), so the parameters decide.
- Every tail-call instruction is read this way, reached or not.
- Nothing is refused for it. Code whose compiler made a tail call between functions of two
  types loads and runs, and that call uses the budget as a call does.
- WHY. A function of the same type takes its arguments exactly where the calling function
  took its own, on any engine and on any machine, so it can take that function's place with
  no room the function did not have. A function with more or larger parameters needs room
  for them, and how much depends on how one compiler passes arguments: a bound for it has to
  be established for each engine on each architecture. This page did that for one compiler on
  two machines, 26 to 29 December 2026, and gave every engine more native stack for it. No
  rule of the chain rests on a compiler's layout now (section 5).
- WHAT IT COSTS A SERVICE. Recursion by tail calls between functions of different types uses
  the budget at every level and is stopped by it (`signatures`). Tail calls between functions
  of one type, which is how an interpreter's dispatch and a state machine are written, run in
  a constant budget. (From memory, not checked here: Rust's `become` and clang's `musttail`
  ask for matching types already.)

With a tail call to a function of the calling function's own type:

1. **The tail call passes on what the calling function was entered with.** If `F`, entered with
   `r`, executes `return_call` or `return_call_indirect`, the function called is entered with
   `r`, not with `r - cost(F)`: it takes the place of `F`, and the cost of `F` is charged no
   longer.
2. **The function called is charged like any function entered.** It traps with `stack overflow`
   if `r` is less than its own cost, and the functions it calls are entered with `r` less its
   cost. So a function may tail-call one with a larger frame only if the larger frame fits in
   what the calling function itself was given.
3. **The function that makes the tail call was itself charged when it was entered**, as any
   function: it must fit before it can make the call.
4. **When the function called returns, it returns to the caller of `F`**, which goes on with
   what it had: its own budget is as if `F` had returned.
5. **A host function reached by the tail call** sees `r` as the remaining budget, where the
   same function reached by `call` sees `r - cost(F)`. This matters for the calls that take
   from the budget: `call` (to another service; `stack overflow` below 4,096 remaining, and
   the service entered gets what remains after them: `of_its_type` of `host`) and every call
   that runs `psibase_alloc` (4,096, then the cost of that export: `get_of_its_type` of
   `host-alloc`).
6. The traps of `return_call_indirect` are those of `call_indirect`, taken in the function that
   holds the instruction: an index past the end of the table, an empty slot, a function of
   another type. They come before anything is asked of the function in the slot: with a budget
   in which that function would not fit, a function of another type is `indirect call type
   mismatch`, not `stack overflow` (`indirect-order`). This is so for a
   `return_call_indirect` of either kind.

With a tail call to a function of another type: what a `call` followed by a `return` does. The
function called is entered with `r - cost(F)`. `F` stays charged until that function returns,
and then returns what it returned. A host function reached this way sees `r - cost(F)`
(`by_tail_call` of `host`, `get_by_tail_call` of `host-alloc`: the lines of `by_call` and of
`get_by_call`).

What follows:

- A chain of tail calls between functions of one type, of any length, uses the budget of one
  function at a time: the budget in use is the sum of the costs of the functions that have not
  returned and have not been replaced by a tail call.
- Recursion by such a tail call runs in a constant budget. `down` of `recursion` (cost 28)
  counts down from 1,000,000 with a budget of exactly 28. The same recursion by `call` needs
  28 for each level and is stopped by the budget.
- A small function that tail-calls a large one of its own type needs the larger cost, not the
  sum: `small_to_big` of `frames` (cost 28) tail-calls `$big` (cost 280). With a budget of 279
  it traps; with 280 it returns. By `call` the same pair needs 24 + 280.
- By a tail call to a function of another type the pair needs the sum: `another` of `types`
  (cost 32) and `$big` (280) need 312, where `same` (28), which is of the type of `$big`,
  needs 280. `$narrow` and `$wide` of `signatures` (120 and 128), which tail-call each other,
  need 120 and 128 in turn for every level: 248 for two levels, 368 for three.

WHICH LINE OF THE VECTORS HOLDS EACH RULE. In `nested`, `outer` (cost 24) calls `$f` (28), `$f`
tail-calls `$g` (40), `$g` calls `$leaf` (28); then `outer` calls `$big` (264). Each function
notes in a global that its body began (`stage`: 1 `outer`, 2 `$f`, 3 `$g`, 4 `$leaf`, 5 `outer`
after `$f` returned, 6 `$big`). With `r` given to `outer`: `$f` is entered with `r - 24`; `$g`
with `r - 24`; `$leaf` with `r - 64`; `$big` with `r - 24`. So a run comes to stage 1 from 24,
to 2 from 52, to 3 from 64, to 5 from 92, and ends from 288; the vectors run it one byte below
and at each. An implementation with another rule prints another line:

| Another rule | The line that differs |
|---|---|
| a tail call charged as a call (`$g` entered with `r - 52`) | after `stack=64`: stage 2, not 3 |
| no check of the function entered by a tail call | after `stack=52`: stage 3, not 2 |
| the function that makes the tail call not checked (rule 3) | after `stack=24`: stage 2, not 1 |
| `$g` entered with the budget of the outermost call (`r`) | after `stack=52`: stage 3, not 2 |
| `$g` checked but not charged (`$leaf` entered with `r - 24`) | after `stack=64`: stage 5, not 3 |
| `outer` left with too little after `$f` returned (rule 4) | `stack=288`: an overflow, not `ok` |
| `outer` left with too much | `stack=287`: `ok`, not an overflow |

(`$f` and `$g` are of one type.) Which tail calls take a place is held by `types`, where
`$big` (280) is reached from a function of its own type (28) and from one of another (32):

| Another rule | The line of `types` that differs |
|---|---|
| a tail call to a function of another type takes its place too | `stack=311`: `ok`, not an overflow |
| no tail call takes a place | `stack=280`: an overflow, not `ok` |
| a type is the same only under the same index | `stack=280`, `under_another_index`: an overflow, not `ok` |

## 5. The native stack

What must hold, for any engine: the native stack a service uses is bounded by a function of the
budget it has used, so that the budget, which every node counts alike, is the limit that stops a
service, and never the native stack of one machine.

THE BOUND. Call a function LIVE while it has been entered and has neither returned nor been
replaced by a tail call (one to a function of its own type: no other replaces it). For the
live functions of a run:

    native stack in use  <=  sum over live F of frame(F)

`frame(F)` is what `F` takes as an ordinary function. This is the bound of code without tail
calls: TAIL CALLS ADD NO TERM TO IT. The node takes a frame to be at most 8 native bytes for a
byte of cost; this work does not touch that and does not prove it (see NOT SHOWN).

WHAT THE BOUND ASKS OF AN ENGINE, in words no compiler's layout enters:

- **(N1) A tail call to a function of the calling function's own type leaves nothing behind.**
  When `F` tail-calls `G`, the native frame of `F` is removed before `G` starts, and `G`
  returns to the caller of `F`. So the native stack of a chain of such tail calls is that of
  one function at a time, as the budget is.
- **(N2) It adds nothing either.** `G` takes its arguments where `F` took its own. However an
  engine passes arguments, in registers or on the stack and in whatever order, it passes those
  of the two alike, because the two have one type. So `F` needs no room that it would not have
  without the tail call, and `G` runs where it would run called by the caller of `F`.
- **(N3) Every other tail call is a call and a return.** The frame of `F` stays until `G`
  returns, and the budget says the same: `F` stays charged (section 4).

No module has to be refused at admission for its tail calls. A small function that tail-calls
one of its own type with a much larger frame is stopped by rule 2 of section 4 when the larger
frame does not fit.

HOW THE RUST NODE HOLDS (N3): NOT BY THE COMPILER. The node hands the compiler every module
with each tail call to a function of another type written as a call and a return:
`return_call x` as `call x`, `return`; `return_call_indirect y t` as `call_indirect y t`,
`return`. The compiler never sees a tail call between two types.

- WHERE: `stack_meter::with_costs`, the one place every module passes on its way to the
  compiler, whatever compiles it (a service's code, code named by its hash, the tester's).
  The module stored on the chain is not changed, and nothing reads the module that is handed
  on but the compiler.
- THE TWO ARE THE SAME CODE TO WEBASSEMBLY. The results of the function called are those of
  the calling function (section 2, check 2), so the `return` returns exactly what the call
  left, and what follows either in the body cannot be reached. Admission judged the module as
  it was written, and its costs are those of section 3, which count a tail call as a call
  followed by a return already.
- A module with no such tail call is handed on byte for byte, so nothing changes for code of
  versions 0 and 1.
- What was compiled before this is not found again: the revision in the key of stored
  compiled code is 6 (section 1, (c)).
- Held by the unit tests of `stack_meter`
  (`a_tail_call_to_a_function_of_another_type_is_handed_on_as_a_call_and_a_return`: the same
  type under one index, under another index, the host's, and through the table are left; of
  another type, named and through the table, twice in a body, inside a block, in code never
  reached and in a body whose size takes a byte more, are written;
  `a_size_written_long_is_read_and_written_as_its_number`), and through the whole road by
  every line of the vectors where the two rules differ (section 4), and by
  `the_module_cache_keeps_version_2_on_engines_of_its_own`, which reaches the compiler
  through the store of compiled code.

THE LIMITS, AND THE ARITHMETIC THEY ARE MADE BY. `C` is the largest `max_stack_bytes` a chain
may set, 16 MiB. The engines of every version have the same two figures, which are those the
engines of versions 0 and 1 had before there were tail calls and those of the node program
written in C++:

| | Every version |
|---|---|
| The limit of one entry into a service | 128 MiB = 8 x `C` |
| Native bytes an entry has for a byte of budget | 8 |
| The stack a thread maps | 256 MiB = 16 x `C` |

- ONE ENTRY, AND THE SPAN UNDER ITS LIMIT. The engine has one limit for the native stack. Each
  time the host enters an instance that is not running, the code of that instance traps with
  `stack overflow` once the machine's stack is more than the limit below where that entry
  began. A call back into an instance that is running sets no limit: the instance runs on
  under the limit of its FIRST entry. So what lies under one limit is a SPAN of the stack:
  from where an instance was first entered down to its deepest frame, with the frames of that
  instance in every entry, the frames of every service called in between, of whatever
  version, and the host's frames between them.
  - The functions live in a span belong to one transaction, and the budget is one number for
    all of them (NESTED ENTRIES, below): their costs together are at most `max_stack_bytes`,
    so at most `C`. Their frames, at 8 native bytes for a byte of cost, take at most
    8 x `C` = 128 MiB, which is the limit.
  - It is the same for a span that holds frames of version 2 and for one that holds none:
    tail calls put nothing in a span that calls do not.
  - Held by `a_call_back_runs_under_the_limit_of_its_first_entry_the_same_for_every_version`,
    on engines given a small stack (16 parts of 256 KiB) and a budget that does not run out:
    an instance of version 0, 1 or 2 calls one of another version, which calls it back; the
    instance called back goes down until the engine stops it, and that is 8 parts below
    where its first entry began, with the frames of the other instance in between.
  - What this arithmetic does not count is the host's own frames in a span: NOT SHOWN, below.
- BOTH OVERFLOWS READ THE SAME. Running out of budget and meeting the native limit are the
  same trap, with the same words (`stack overflow`): nothing in the outcome of a transaction
  says which one it was. A run that met the native limit first on one machine and the budget
  first on another would end at different depths on the two, and be a disagreement nobody is
  told of. That is why the native limit has to be the one that is never met first, and why
  no part of it may rest on how one compiler lays out a frame.
- NESTED ENTRIES SHARE THE MAPPED STACK AND ONE BUDGET. A thread maps one stack for its
  outermost entry. A service that calls another service enters it on the same stack, below
  its own frames and the host's. The budget is ONE number for all of them: where a service
  calls another, the host takes 4,096 from what the calling service has left and the service
  entered starts from the remainder (the same where the host enters `psibase_alloc`). So over
  every entry on the thread together the costs of the live functions are at most `C`, and
  their frames take at most 8 x `C` = 128 MiB. The stack is 256 MiB: those 128 MiB, and
  128 MiB more for all else that is on it (the frames of the host between the entries are).
  It is the same whichever version is entered first. The limits of the entries are NOT what
  bounds the whole: each counts from where its own instance was first entered, wherever on
  the stack that was, so they add up to nothing (three limits of 128 MiB do not fit in
  256 MiB). Only the budget bounds the sum, and NOT SHOWN says what that rests on.
- THE NODE'S CHECK. Before it runs code, of any version, the node holds `max_stack_bytes` x 8
  to be at most the limit of one entry, else `max_stack_bytes is larger than the wasmtime
  engine's native stack allows`. That says `max_stack_bytes` is at most `C`, which the ceiling
  of that limit says already where a chain sets it: the check refuses only a setting that came
  into a state without the ceiling being asked (as with a snapshot). The node's test
  `a_budget_above_the_ceiling_runs_no_code` writes one into a database and sees code of
  version 1 and of version 2 run at `C` and not one byte above.
- Each constant is held to its formula by the unit tests of the engine's configuration
  (`the_stack_ceiling_fits_the_native_stack`,
  `every_engine_has_the_one_stack_and_the_one_limit_of_an_entry`): `C` to the ceiling
  admission has for `max_stack_bytes`, the limit and the stack to the products above, and the
  engines of every version to both.

WHAT IS PROVEN, WHAT IS ARGUED, WHAT IS MEASURED:

- HELD AT THE EXACT BYTE, by the vectors, for any implementation that runs them: the budget
  rules of section 4, and with them which tail calls take a place.
- HELD BY UNIT TESTS, for the Rust node: (N3), above.
- ARGUED, for any engine: (N2). It asks one thing of an engine, that where a function takes
  its arguments follows from its type alone.
- READ FROM THE COMPILER, not proven here: (N1), and what (N2) asks. In the pinned wasmtime
  fork every wasm function is compiled to one calling convention, in which the function
  called removes its own stack arguments and the place of each argument follows from the
  list of types. A second engine has to establish the two for itself; it has no layout to
  bound and no arithmetic to redo.
- MEASURED, on aarch64 (29 December 2026, macOS), on the modules of the test
  (`rust/node/psizam/tests/tail_calls.rs`; the modules are the test's own, not the vectors').
  The tests hold what they measure on whatever machine runs them. They have to pass on an
  architecture before a node on it takes code of version 2, and again there after every
  change of the engine or of the compiler. ON X86_64 THEY HAVE NOT RUN SINCE THE RULE BECAME
  THIS ONE. In `rust/node`:

      cargo test --locked -p psizam --features psizam/engine --lib --test tail_calls -- --nocapture

  (`--nocapture` prints what each call measured.)
  - (N1), `a_chain_of_tail_calls_uses_the_native_stack_of_one_function`: the machine's stack
    pointer inside a function reached through 1,000,000 tail calls of its own type is the one
    after a single tail call (48 bytes below where the run began, both times). Through 1,000
    ordinary calls it is lower by at least 16 bytes a call (48 a call, measured). Through
    1,000 tail calls between two functions of different types it is lower by at least 16 a
    call too (88 a call), and the budget in use is the sum of all their costs.
  - (N1), (N2) and (N3),
    `a_tail_call_to_a_function_of_its_own_type_adds_nothing_and_any_other_is_a_call`, on
    seven functions. A function entered by a tail call of its own type runs EXACTLY where it
    runs called directly. The function that makes the tail call holds 150 values across
    calls, so its own frame is at least 1,200 bytes (the test holds that it is, by the same
    function making a call): were its frame left behind, or room added for arguments, the
    two could not be equal. A function entered by a tail call of another type runs EXACTLY
    where it runs when the same function calls it, below that function's frame. Bytes of the
    machine's stack below where the run began:

    | Function entered | Called directly | By a tail call of its own type | By a call | By a tail call of another type | By that function's call |
    |---|---|---|---|---|---|
    | 40 i64 | 32 | 32 | 1,568 | 1,568 | 1,568 |
    | i64, 24 i32, 24 f32, 4 f64, 2 v128 | 32 | 32 | 1,632 | 1,632 | 1,632 |
    | 64 i32 | 32 | 32 | 1,760 | 1,760 | 1,760 |
    | 40 i64, through `return_call_indirect` | 32 | 32 | 1,568 | 1,568 | 1,568 |
    | 4 i32 | 32 | 32 | 1,280 | 1,280 | 1,280 |
    | 41 i64, returning 16 i64 | 48 | 48 | 1,664 | 1,664 | 1,664 |
    | 3 i32, returning 16 i64 | 48 | 48 | 1,360 | 1,360 | 1,360 |

- NOT SHOWN, and not changed by this work: WHAT THE 128 MiB AND THE 256 MiB REST ON.
  1. ONLY THE BUDGET BOUNDS THE SUM. The engine's limits are not shared by the nested entries
     of a transaction: the limit of each instance counts from where its own first entry
     began. So the limits on a stack add up to no bound, and the budget, which is one number
     for all the entries, alone stands between a transaction and the end of the mapped stack.
  2. FROM THE BUDGET TO BYTES OF THE MACHINE'S STACK THERE ARE TWO ASSUMPTIONS.
     - That an ordinary frame, on every machine and for every admitted function, takes at
       most 8 native bytes for each byte of its cost. That is the margin the node relies on
       for all code, with or without tail calls. It is NOT PROVEN; gofractally/psibase#2279
       is where it is followed. Nothing here holds the 8: the frames these tests run take
       less than 2, and no test that measures a few frames can fail for it, so the tests
       assert no ratio for ordinary frames.
     - That the host's own frames between the entries fit: in the other 128 MiB of the mapped
       stack, and, inside one span, in the 32,768 native bytes that the 4,096 a call takes
       from the budget leave under the limit, at 8 for a byte. What the host puts on the
       stack between a service and the service it enters (its function `call` and the entry
       into the engine; the same for `psibase_alloc`) was NEVER MEASURED for the node, on any
       machine. Two things are known. How many there can be: a transaction has at most 15
       services entered by calls at one time (the action the node starts and 14 calls below
       it, the most `maxCallDepth` may be), and one `psibase_alloc`. And one figure, which is
       not the node's: in the test of the call back, between a frame of the service that
       calls and the first frame of the service it enters lie 8,352 bytes (aarch64, a build
       that is not optimized; the test prints it). That is the test's own small `call` and
       the engine's way in; the node's `call` does more.
  3. BELOW THE MAPPED STACK THERE IS ONE PAGE THAT CANNOT BE TOUCHED, and that is all there
     is. Reaching it is a fault that ends the process: no trap, no failed transaction. A
     frame larger than a page that does not touch each of its pages as it is made could step
     over it. (The engine is configured to have the compiler probe the frames of compiled
     code, `enable_probestack`: read, not tried. Nothing here says it of the host's frames.)

  Tail calls change none of the three and hide none of them, and they add nothing to them:
  it is the open matter of gofractally/psibase#2279.

## 6. Traps, the time limit, fuel

- A trap in code reached by a tail call is the trap it would be anywhere. The instance is as
  usable afterwards as after any trap (`traps`).
- An endless chain of tail calls between functions of one type uses a constant budget, so only
  the time limit stops it. The engine must be able to interrupt it: a tail call is a point
  where the interrupt is seen (`spin` of `traps`, stopped after 50 ms with the budget at
  exactly its cost). Between functions of two types the budget stops it.
- FUEL, where it is counted (the engines of the index threads):
  - A tail-call instruction counts one, as a `call` does, and entering the function called
    counts one, as entering any function does. A chain of `n` tail calls counts what `n` calls
    of the same functions count.
  - That is so for a tail call of either kind (section 4). One to a function of another type
    is a `call`, which counts the one, and a `return`, which counts nothing in the table of
    these engines. So the rule of section 4 changes no count and no place where the count is
    compared: the vectors of fuel are what they were before it (`tail-alternate`, whose two
    functions are of two types, among them).
  - The count is compared with what was given where it always is: when a function is entered,
    however it is entered, and at the head of every turn of a loop; nowhere else. So along a
    chain of tail calls it is compared once a link. On entering a function its own one is
    counted first; the function runs if the count is then less than what was given, and the
    call fails there if it is not. Code between two such places runs whole whatever it counts,
    and a call that ends has what was given less what was counted, or nothing.
  - So fuel ends an endless chain of tail calls: where each link counts `c`, link `k` (from 0)
    runs if `c x k + 1` is less than what was given.
  - A host function that takes gas reached by a tail call takes it from what is left then: the
    count of the instructions before it, the tail call among them, has been taken already.
  - THE VECTORS OF FUEL for version 2 are `rust/node/psizam/tests/engine-data/
    gas-vectors-tail-calls.txt`, in the form of `gas-vectors.txt` beside it (a line: name, the
    module in hexadecimal, the export called with one i32, its argument, the gas given, `ends`
    or `fails`, the gas left), run on an engine of version 2 that counts fuel. It is a file of
    its own because that form has no field for a code version, and what reads `gas-vectors.txt`
    runs every line on an engine without tail calls. Held by
    `fuel_follows_the_gas_vectors_of_version_2`; the host function, which no line of that form
    can reach, by `a_host_function_reached_by_a_tail_call_takes_gas_from_what_is_left`.
  - WHAT IN THAT FILE IS BY HAND. Its lines are what the Rust engine did when the file was
    written, so the file alone holds an engine to itself. What ties it to the rule is in the
    test: for each of the five modules that end, the count of its call and the least gas it
    ends with, each counted by hand from the module's instructions, and every line of the
    file follows from those two (below the second the call fails; from it on it ends with what
    was given less the first, or with nothing). The test holds each line to them. The form has
    no line that is not a vector, so the file itself cannot say this.

    | Module (argument) | Counts | Ends from | By hand |
    |---|---|---|---|
    | `tail-down` (100) | 805 | 802 | 100 levels of 8, the bottom 5; last compared entering it |
    | `call-down` (100) | 805 | 802 | the same: a call counts what a tail call counts |
    | `tail-indirect` (100) | 905 | 902 | a level has the index into the table more: 9 |
    | `tail-alternate` (101) | 966 | 963 | 51 links of 11, 50 of 8, the bottom 5 |
    | `tail-into-loop` (20) | 189 | 185 | 3, 1, 20 turns of 9, 4, 1; last compared at a loop head |

    `fails-endless-chain` and `fails-trap-after-tail-call` end with no gas at all, by what
    they are. The endless chain of `fuel_is_counted_through_tail_calls` is by hand too: with
    `g` given, it makes `(g - 1) / 9` links, rounded up.

## 7. Engines

The engine (wasmtime) takes its set of WebAssembly proposals for a whole engine, not for a
module. So the node has engines of its own for version 2: the configuration of version 1 with
the tail-call proposal on, and nothing else different. The engines of versions 0 and 1 have
the proposal off, as before: they refuse to compile a module with a tail call even if one
reached them. The limits of the native stack are the same for the engines of every version
(section 5: 128 MiB an entry, of a stack of 256 MiB), and are what they were before version 2.

- WHAT IT COSTS A NODE: a node makes six engines at start where it made four (for each version,
  one with a pool of instances and one without), whether or not its chain stores any code under
  version 2. The two more are a pool of 256 instance slots (address space kept for each slot,
  memory only where a slot is used) and the compiler's state. A node with index threads makes
  six more where it made four, with fuel counted and pools of 64 slots.
- The key under which compiled code is kept holds the code version and, for version 2, the
  proposal's bit (bit 6 of the feature set, as the engine's shim numbers it). Keys of versions 0
  and 1 hash what they hashed. A stored artifact holds the stack costs it was compiled with and
  its key does not say them: a change to what a function costs under any version, version 2's
  tail calls included, must change the revision in the key (`ARTIFACT_REVISION`). So must a
  change to what the compiler is handed of a module (section 5, (N3)).
- Not in the vectors: held by `the_module_cache_keeps_version_2_on_engines_of_its_own`,
  `only_the_engine_of_version_2_compiles_a_tail_call`,
  `a_call_back_runs_under_the_limit_of_its_first_entry_the_same_for_every_version` and the
  unit tests of the engine's configuration (`the_stack_ceiling_fits_the_native_stack`,
  `every_engine_has_the_one_stack_and_the_one_limit_of_an_entry`,
  `a_thread_maps_one_stack_for_the_engines_of_every_version`).
- AN ENGINE COUNTS FUEL WHICHEVER WAY ITS OPTIONS ARE ASKED. The node asks an engine for tail
  calls and then for fuel. Asked for fuel first and for tail calls after, an engine counts
  fuel as well (`an_engine_counts_fuel_whichever_way_its_options_are_asked`). A FAULT THAT NO
  TEST CAUGHT when it was planted, early in this work: with the asking for tail calls made to
  turn the count of fuel off, every test passed, because each built its engine the node's way
  and the asking for fuel, coming after, turned the count on again. No engine a node makes
  was changed by it; the first one built the other way would have counted nothing. Two tests
  fail for that fault now: that one, and the unit test that holds an engine with tail calls
  to differ from the one without in nothing else
  (`every_engine_has_the_one_stack_and_the_one_limit_of_an_entry`).
- NOT DECIDED HERE: whether the proposal, were it on for all versions, would change how a module
  with no tail call is compiled. Nothing here depends on it. For what it is worth, the test
  `a_module_without_tail_calls_compiles_alike_with_the_proposal_on_and_off` compares the machine
  code of nine such modules with the proposal on and off, under both float profiles, on the
  machine that runs it.

## 8. What stays as it was

- Versions 0 and 1: admission, costs, the code their engines compile, the limits of their
  engines. The keys of stored compiled code hash what they hashed, with the revision that
  every key holds (section 1, (c)).
- The cost of every function that holds no tail call.
- The 4,096 bytes of `call` and of `psibase_alloc`, `maxCallDepth`, and every other limit.

## 9. The vectors

`vectors/tail-calls.json`, written by the Rust test (`PSIBASE_WRITE_VECTORS=1`) from the cases
in `rust/node/psizam/tests/tail_calls.rs` and the modules in `vectors/tail-calls/*.wat`; the test
fails when the file is not what it would write, and runs every case from the file. One JSON
value; every entry of the three arrays is on one line. 34 modules, 104 admission entries, 33
runs.

THE LIMITS: admission and the runs are under the default limits of a chain (`VmOptions`'
defaults: among them `max_stack_bytes` 1,048,576, `max_func_local_bytes` 65,536, 16 results).
A run that sets no `stack=` has the default budget, 1,048,576.

- `modules`: `name`, and `wasm`, the module's bytes in lower-case hex (the `.wat` of that name,
  assembled).
- `admission`: `module`, `version`, and either `"verdict": "accept"` with `costs` (the stack
  cost of each function the module defines, in order) or `"verdict": "refuse"` with `text`.
  Admission here is without the rules for a service (imports and entry points are not checked).
- `runs`: `module`, `version`, `mode` (`module`, or `service`: admitted as a service of a debug
  chain and run with the test double of the host functions), `steps` and `expect`. The steps are
  those of the engine's scenario runner (`psizam::engine::testing::run_scenario`, and its C++
  twin `rust/node/psizam/cpp-reference`): `stack=N` sets the budget of the calls that follow,
  `interrupt=MS` fires the time limit that many milliseconds into the next call, `call:NAME` or
  `call:NAME:TYPE:VALUE,...` calls an export. `expect` holds the line each call prints, in
  order: the step, ` -> `, and then `ok` with the results (`TYPE:VALUE`, an f64 as its 16 hex
  digits), or the kind of failure, a tab, and its text (`trap:stack_overflow`, tab,
  `stack overflow`; `host`, tab, the host function's text). The one call the time limit ends
  has three parts: `timeout`, a tab, `trap:interrupt`, a tab, `wasm trap: interrupt`.

What the runs hold beside sections 4 and 6: `madd` is one fused multiply-add
(`f64x2.relaxed_madd`) under versions 0, 1 and 2, whose result says which float profile the
version has (0 where the product is rounded before the sum, the strict profile; 2^-60 where it
is not): version 2 has version 1's. `start` holds that the start function ran. `plain` is the
same under every version.

Not in the vectors: fuel (section 6 says where it is held), the limits of section 2 that the
default limits do not meet, the native stack (section 5: it is not a property a vector can
state), the node's refusals of section 1 (held by the node's tests,
`rust/node/psinode-native/tests/tail_calls.rs` and the `setcode` tests of `system_services.rs`
beside it), and `setcode`'s own checks (the same file).

The `setcode` tests run a stored module of the Rust `setcode` service
(`rust/node/psinode-native/tests/data/setcode-service.wasm`), built again here for the two
constants this work changes in that service. It is 2,133 bytes smaller than the module it
replaces (160,736 for 162,869). That is not the two constants: the module it replaces had been
built by another state of the toolchain, and the service's source as it was before this work
builds here to 160,726 bytes.

FOUR TEST TARGETS OF `rust/node` DO NOT PASS ON THE BRANCH THIS IS BUILT ON, each in one test.
They fail there without this work as with it (run on that branch as it was before: the same
four tests, with the same texts), and none is of this rule:

- `psinode`, target `delta_join`: `the_fallback_case_both_nodes_run`, with
  `state delta: native table 3: CodeByHashRow has invalid format`. It is the one join that
  both programs run, from stored messages that a node of the program written in C++ gave. The
  other seven tests of the target, joins by state deltas between nodes of the Rust program,
  pass. None of the eight carries a row this rule refuses (a code row flagged for verify
  mode under another version than 0 or 1), so the refusal of section 1, place 3, is not shown
  from node to node by any of them, whether this one passes or not.
- `psinode-difftest`, target `chain`: `native_rows_decode_as_their_tables`, with
  `not strictly valid: pssz: required record field missing` for a row of native table 3 of a
  stored snapshot.
- `psinode-native`, target `fixture_state`:
  `captured_state_reads_back_and_hashes_to_the_signed_checksum`, with
  `row does not decode: pssz: required record field missing`.
- `psinode-prover`, target `node_signatures`: `blocks_signed_with_every_kind_of_key`, which
  finds no block in what it reads (`blocks signed with node-generated verify-k1`).

## 10. What the native node program written in C++ must do

Nothing of this is built. From this text and the vectors:

1. `nativeFloatProfile(2)` is the performance profile; versions above 2 stay unsupported.
2. `NativeVMOptions::enable_tail_calls` is true for version 2 and false for 0 and 1 (it is a
   constant false today).
3. psizam's parser reads `return_call_indirect`'s type index with `types.at()`, which throws
   without the parser's text. It needs the check of step 1 of that instruction, with the text
   `return_call_indirect type index out of range`.
4. The measuring code writer of admission counts nothing for a tail call (as for `return`).
5. Engines for version 2: the engine options of version 1 with the tail-call bit (bit 6) in the
   feature set; `Runtimes` and the artifact key by version. The limits of section 5 are the
   ones that program has: 128 MiB an entry, 256 MiB a thread, and the check of
   `max_stack_bytes` at 8 for a byte. Nothing changes there.
5a. WHICH TAIL CALLS TAKE A PLACE (section 4): the compiler is handed a tail call to a
   function of another type as a call and a return. The Rust node does it where it attaches
   the stack costs to a module (`rust/node/psizam/src/engine/stack_meter.rs`), and that file
   is a port of the shim's (`wasmtime/shim/src/stack_meter.rs` of the psizam repository),
   which can take the same change. The run vectors decide (`types`, `signatures`, `indirect`,
   `blocks`, `host`, `host-alloc`).
6. THE ENGINES, each for itself. The node program written in C++ is built with one of several
   engines, or with several to choose from when it starts (`external/psizam-core.cmake`:
   WASMTIME, LLVM_AOT, JIT2, JIT1). For each engine it can be built with, either that engine
   does what sections 4 to 6 say and holds the run vectors and the vectors of fuel, or a node
   running on it refuses version 2 at admission, with the text of an unknown version
   (`vmVersion is not supported`). An engine that admits version 2 and runs it by another rule
   parts the chain.
   - Required: the wasmtime engine. The Rust node runs the fork of wasmtime at the commit
     `rust/node/psizam/Cargo.toml` pins, and that fork passes the budget as section 4 says of
     a tail call it is given (the budget the function was entered with is passed on); it is
     given those of one type alone (item 5a). Which commit of the fork
     the node program written in C++ links is NOT confirmed here: `rust/node/psizam/
     NOTES-engine.md` names another for the shim. The run vectors decide, not the commit.
   - (N1) of section 5, and what (N2) asks, have to be established for each engine that
     admits version 2, on each architecture it runs on.
7. `SetCode.cpp`: the two checks against `vmVersionPerformance` accept 2
   (`setDefaultVmVersion`, and where a requested version is resolved); a constant for 2 beside
   `vmVersionPerformance`.
8. THE NODE REFUSES a code row that is flagged for verify mode and names another version than
   0 or 1, with the text of section 1, in the four places section 1 names: the write check of
   the code table, the services of the first block, a row of a state delta, and the verify
   services a header or a state's consensus names (`writeCode` of `headerValidation.hpp`).
   This is a consensus rule: a transaction or a header fails on one program and not on the
   other without it.
9. Verify mode refuses to run an account whose code is of version 2, with the text of section 1,
   in BOTH places that program checks an account for verify mode, each beside its check of
   `isVerify`: the execution context of the wasmtime engine
   (`libraries/psibase/native/src/ExecutionContextWasmtime.cpp`) and the execution context of
   the other engines (`libraries/psibase/native/src/ExecutionContext.cpp`).
   Where that program comes to run code named by its hash (`claims-build.md`, 3.2 and 3.5,
   which it has not built), it holds CODE NAMED BY ITS HASH of section 1 there: the code is
   admitted and compiled for version 0 whatever version its row is stored under; a module
   that this admission refuses for a tail-call instruction is refused with the text of (a),
   before a compiler is given it; and a compiled module is kept and looked for by the code
   version it was compiled for (item 5), so that what a service of version 2 left compiled
   is not what a check by hash finds.
10. `cpp-reference/vm-reference` takes `--version N`; a test reads `vectors/tail-calls.json` and
    holds the admission verdicts, the costs and the lines of every run; a test reads
    `gas-vectors-tail-calls.txt` on an engine of version 2.
11. The C++ test that holds `return_call` refused under `NativeVMOptions` stays, for versions 0
    and 1.
