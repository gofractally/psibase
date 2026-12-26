# Tail calls: code version 2

A service may use the two tail-call instructions of WebAssembly, `return_call` and
`return_call_indirect`, where its code is stored under code version 2 (`vmVersion` 2). Version 2
is version 1 with these two instructions and nothing else. Nothing changes for code stored under
versions 0 and 1 (gofractally/psibase#2260).

This page is the rule: what is admitted, what a function costs, what the stack budget does at a
tail call, and why the native stack stays bounded. `vectors/tail-calls.json` holds the modules
and what each must do; section 9 says how to read it.

- BUILT: the Rust node (`rust/node/psizam`: admission and the engine; `rust/node/psinode-native`:
  the node) and the Rust `setcode` service.
- NOT BUILT: the native node program written in C++ and the C++ services. They refuse version 2
  as they did. What they must do is section 10.
- WHAT THAT MEANS FOR A NETWORK OF BOTH PROGRAMS: storing code under version 2 takes one ordinary
  transaction by any account, for its own code (`setCode` naming 2; nothing more is asked than
  for version 1). The Rust node admits it. A node program that does not know version 2 refuses
  that transaction (`vmVersion is not supported`), so from the block that holds it on, that
  program cannot follow the chain: any one account can part the two. This is accepted for the
  branch both halves are built on, and for no chain that both programs are to follow.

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

VERIFY CODE IS STORED WITHOUT TAIL CALLS. The code that checks a claim is never code that may
make a tail call, whatever a chain's default becomes. The node holds this where the code is
stored, so that no block can lead to an account that verify mode cannot run:

- The node refuses an account's code row that is flagged for verify mode (`isVerify`) and whose
  `vmVersion` admits tail calls (2), with

      verify code is stored without tail calls: name version 1

  The row is looked at as it would be after the write, in three places:

  1. A write of the row in a block: the check of a row of the code table, after the check of the
     row's form and before every other check of it. So a transaction fails that stores code
     under version 2 for a flagged account (by `setCode` or `setCodeStaged`, the version named
     or the chain's default), and so does one that sets the flag (`setFlags`) on an account
     whose code is of version 2. Nothing of the transaction stays.
  2. The services of the first block: one that has the flag and version 2 fails the block, with
     the same text.
  3. A row of the code table in a state delta: refused as every row of a delta is, with
     `state delta: native table 2: ` before the text.

- What follows for a chain that makes 2 its default: code for an account that is flagged for
  verify mode is stored naming version 1. Stored without a version it would be of version 2,
  and the transaction fails; the account keeps the code it had.
- VERIFY MODE itself still refuses to run an account whose code row is of version 2, with
  `service account NAME cannot be used in verify mode: its code version admits tail calls`
  (after the check that the account is flagged for verify mode, which has the text it had). No
  block can lead there now; it is kept as the second lock, and the test reaches it by writing
  the row into the database directly. The check is on the account's row, which is where the
  node finds the code to run. A way to pick the code that checks a claim by anything else than
  that row (there is none in this tree) has to hold the same there.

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
everything else version 1 refuses.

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

Two things follow that section 5 uses:

> (A) A function with a tail call that can be reached costs at least 16 plus the bytes of that
> callee's parameters: the arguments are operands of the calling function before the call.
>
> (B) Every function costs at least 16 plus the bytes of its own parameters.

## 4. The stack budget when the code runs

The budget is `max_stack_bytes` of the chain's limits (less what calls between services take).
The rule without tail calls, unchanged: a function entered with `r` bytes remaining traps with
`stack overflow` if `r` is less than its cost `c`; otherwise the functions it calls are entered
with `r - c`. When it returns, its caller goes on with what the caller had.

With tail calls:

1. **A tail call passes on what the calling function was entered with.** If `F`, entered with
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
5. **A host function reached by a tail call** sees `r` as the remaining budget, where the same
   function reached by `call` sees `r - cost(F)`. This matters for the calls that take from the
   budget: `call` (to another service; `stack overflow` below 4,096 remaining, and the service
   entered gets what remains after them: `host`) and every call that runs `psibase_alloc`
   (4,096, then the cost of that export: `host-alloc`).
6. The traps of `return_call_indirect` are those of `call_indirect`, taken in the function that
   holds the instruction: an index past the end of the table, an empty slot, a function of
   another type. They come before anything is asked of the function in the slot: with a budget
   in which that function would not fit, a function of another type is `indirect call type
   mismatch`, not `stack overflow` (`indirect-order`).

What follows:

- A chain of tail calls of any length uses the budget of one function at a time: the budget in
  use is the sum of the costs of the functions that have not returned and have not been replaced
  by a tail call.
- Recursion by tail call runs in a constant budget. `down` of `recursion` (cost 28) counts down
  from 1,000,000 with a budget of exactly 28. The same recursion by `call` needs 28 for each
  level and is stopped by the budget.
- A small function that tail-calls a large one needs the larger cost, not the sum:
  `small_to_big` of `frames` (cost 28) tail-calls `$big` (cost 280). With a budget of 279 it
  traps; with 280 it returns. By `call` the same pair needs 24 + 280.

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

## 5. The native stack

What must hold, for any engine: the native stack a service uses is bounded by a function of the
budget it has used, so that the budget, which every node counts alike, is the limit that stops a
service, and never the native stack of one machine.

THE BOUND. Call a function LIVE while it has been entered and has neither returned nor been
replaced by a tail call. For the live functions of a run, with `cost` as in section 3:

    native stack in use  <=  sum over live F of ( frame(F) + room(F) )
    room(F)              <=  2 x cost(F) - 16

    so:  native stack in use  <=  sum of frame(F)  +  2 x budget in use

`frame(F)` is what `F` takes where no tail call is compiled: its ordinary frame. `room(F)` is
what tail calls add to it, which is room for arguments and nothing else (N2). The first term is
the engine's bound for ordinary frames, which the node takes to be at most 16 native bytes for a
byte of cost; this work does not touch that and does not prove it (see NOT SHOWN). The second
term is new, and the node gives it room of its own:

| Engines of | Native bytes for a byte of budget | Native stack |
|---|---|---|
| versions 0 and 1 | 16, as before | 256 MiB = 16 x the largest `max_stack_bytes` (16 MiB) |
| version 2 | 18: 16 for ordinary frames, 2 for `room` | 288 MiB = 18 x 16 MiB |

So what ordinary frames were given is not made less by tail calls. A thread maps one stack for
its outermost call into a service, and services of every version run nested on it, so that stack
is mapped at 288 MiB whichever version is entered first. The engine's own limit for one entry
into a service stays half of what the engine is given (128 MiB; 144 MiB for version 2), as it
was.

The three statements the bound rests on, each about the code an engine compiles to:

- **(N1) A tail call leaves nothing behind.** When `F` tail-calls `G`, the native frame of `F`
  is removed before `G` starts. `G` returns to the caller of `F`. So the native stack of a
  chain of tail calls is that of one function at a time, as the budget is.
- **(N2) What tail calls add to a live function is room for stack-passed arguments, once.**
  A function entered by a tail call may have more stack-passed arguments than the function its
  caller first called had room for, and a function that makes tail calls may reserve room for
  the stack-passed arguments of the callee that has the most. That room, with the fixed bytes
  the calling convention puts around it, is at most twice the bytes of the function's
  parameters as the cost counts them, plus 16. (Why twice: a slot is 8 bytes, which is twice an
  i32 or f32 and no more than an i64 or f64; a v128 takes 16 and may be moved 8 to be aligned.
  Why the rest fits: the arguments passed in registers take no slot and are counted in the
  bound. Where any argument is passed on the stack, six integers or eight floats are in
  registers on aarch64, which is 24 bytes of the parameters or more, so 48 of the bound or more
  beside its 16: 64 for what is not a slot. That is the area rounded up to 16, 8 at most, and
  the fixed bytes: measured there, 32 where a function is entered by a tail call, and no more
  than 48 where a function keeps the room for a tail call it can make. So the list that leaves
  the least to spare is 64 i32, the most parameters a function may have: 32 bytes to spare as
  measured below, and 8 or more by this count.) When the tail call is made, the callee's
  arguments take the place of the caller's: the areas do not add up along a chain, and
  `room(F)` is at most the larger of the two.
- **(N3) So `room(F) <= 2 x cost(F) - 16`.** For the arguments of `F` itself: (B) gives
  `cost(F) >= 16 + P`, `P` the bytes of its parameters, so `2 x P + 16 <= 2 x cost(F) - 16`.
  For the arguments of a function `F` can tail-call: (A) gives the same with that function's
  parameters. (A) speaks of the tail calls the cost counts. So (N3) needs one more thing of the
  compiler: (N2') it reserves room only for the tail calls it compiles, and compiles none in
  code the cost does not count. What the cost does not count is code after an instruction that
  ends reachable code, in the same block: it is never reached. `dead-code` of the vectors has
  such a tail call in a function that costs 16; what it takes on the native stack is measured
  below, on a callee with 40 parameters.

No module has to be refused at admission for its tail calls. The case that could break a bound,
a small function that tail-calls a function with a much larger frame, is stopped by rule 2 of
section 4 when the larger frame does not fit, and by (N3) for the arguments.

WHAT IS PROVEN, WHAT IS ARGUED, WHAT IS MEASURED:

- HELD AT THE EXACT BYTE, by the vectors, for any implementation that runs them: the budget
  rules of section 4.
- ARITHMETIC, true of every admitted module: (A) and (B), and so (N3) wherever (N2) holds.
- READ FROM THE COMPILER, not proven here: (N1), (N2) and (N2'). In the pinned wasmtime fork,
  tail calls use the `tail` calling convention, in which the callee removes its own stack
  arguments, and code after an instruction that ends reachable code is not compiled. A second
  engine has to establish them for itself.
- MEASURED, on aarch64 and on no other architecture, on the modules of the test
  (`rust/node/psizam/tests/tail_calls.rs`; the modules are the test's own, not the vectors').
  The tests hold the bounds on whatever machine runs them, so they are the measure for another
  architecture too, and have to pass there before a node on it takes code of version 2: the
  registers that carry arguments and the fixed bytes differ from one architecture to the next.
  - (N1), `a_chain_of_tail_calls_uses_the_native_stack_of_one_function`: the machine's stack
    pointer inside a function reached through 1,000,000 tail calls is the one after a single
    tail call, also where the functions of the chain have different parameter lists; through
    1,000 ordinary calls it is lower by at least 16 bytes a call.
  - (N2) and (N3),
    `a_tail_call_into_a_larger_frame_adds_room_for_its_arguments_and_leaves_no_frame`, on four
    parameter lists: a function entered by a tail call runs at most `2 x P + 16` bytes lower
    than the same function called directly, and never higher. The function that makes the tail
    call holds 150 values across calls, so that its own frame is more than that room (the test
    holds that it is, by the same function making a call): were its frame left behind, the
    bound would fail. What was measured:

    | Parameters of the function entered | `P` | Lower by | `2 x P + 16` | By a call, lower by |
    |---|---|---|---|---|
    | 40 i64 | 320 | 304 | 656 | 1,536 |
    | i64, 24 i32, 24 f32, 4 f64, 2 v128 | 264 | 368 | 544 | 1,600 |
    | 64 i32 (the most parameters there are) | 256 | 496 | 528 | 1,728 |
    | 40 i64, through `return_call_indirect` | 320 | 304 | 656 | 1,536 |
  - (N2'), `a_tail_call_the_cost_does_not_count_takes_no_room`: a function with a tail call
    into the function of 40 i64 after its `return` runs exactly where the same function without
    that tail call runs. With the same tail call where it can be reached, and not made, it runs
    320 bytes lower (272 are the 34 arguments passed on the stack), of the 656 that (N2) allows
    for those arguments: the room is kept while the function is live.
  - in each of these the native bytes used are at most 18 for a byte of budget used, and at
    most 16 where no tail call is made.
- NOT SHOWN, and not changed by this work: that an ordinary frame, on every machine and for
  every admitted function, takes at most 16 native bytes for each byte of its cost. That is the
  margin the node relies on for all code, with or without tail calls; gofractally/psibase#2279
  is where it is followed. The tests above measure it on the modules they run; they are not a
  proof for all modules.

## 6. Traps, the time limit, fuel

- A trap in code reached by a tail call is the trap it would be anywhere. The instance is as
  usable afterwards as after any trap (`traps`).
- An endless chain of tail calls uses a constant budget, so only the time limit stops it. The
  engine must be able to interrupt it: a tail call is a point where the interrupt is seen
  (`spin` of `traps`, stopped after 50 ms with the budget at exactly its cost).
- FUEL, where it is counted (the engines of the index threads):
  - A tail-call instruction counts one, as a `call` does, and entering the function called
    counts one, as entering any function does. A chain of `n` tail calls counts what `n` calls
    of the same functions count.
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

## 7. Engines

The engine (wasmtime) takes its set of WebAssembly proposals for a whole engine, not for a
module. So the node has engines of its own for version 2: the configuration of version 1 with
the tail-call proposal on and the native stack of section 5, and nothing else different. The
engines of versions 0 and 1 are configured exactly as before, with the proposal off: they refuse
to compile a module with a tail call even if one reached them.

- WHAT IT COSTS A NODE: a node makes six engines at start where it made four (for each version,
  one with a pool of instances and one without), whether or not its chain stores any code under
  version 2. The two more are a pool of 256 instance slots (address space kept for each slot,
  memory only where a slot is used) and the compiler's state. A node with index threads makes
  six more where it made four, with fuel counted and pools of 64 slots.
- The key under which compiled code is kept holds the code version and, for version 2, the
  proposal's bit (bit 6 of the feature set, as the engine's shim numbers it). Keys of versions 0
  and 1 hash what they hashed. A stored artifact holds the stack costs it was compiled with and
  its key does not say them: a change to what a function costs under any version, version 2's
  tail calls included, must change the revision in the key (`ARTIFACT_REVISION`).
- Not in the vectors: held by `the_module_cache_keeps_version_2_on_engines_of_its_own`,
  `only_the_engine_of_version_2_compiles_a_tail_call` and the unit tests of the engine's
  configuration (`an_engine_with_tail_calls_is_given_the_larger_native_stack`,
  `a_thread_maps_one_stack_for_the_engines_of_every_version`).
- NOT DECIDED HERE: whether the proposal, were it on for all versions, would change how a module
  with no tail call is compiled. Nothing here depends on it. For what it is worth, the test
  `a_module_without_tail_calls_compiles_alike_with_the_proposal_on_and_off` compares the machine
  code of nine such modules with the proposal on and off, under both float profiles, on the
  machine that runs it.

## 8. What stays as it was

- Versions 0 and 1: admission, costs, engine configuration, the native stack their engines are
  given, artifact keys.
- The cost of every function that holds no tail call.
- The 4,096 bytes of `call` and of `psibase_alloc`, `maxCallDepth`, and every other limit.

## 9. The vectors

`vectors/tail-calls.json`, written by the Rust test (`PSIBASE_WRITE_VECTORS=1`) from the cases
in `rust/node/psizam/tests/tail_calls.rs` and the modules in `vectors/tail-calls/*.wat`; the test
fails when the file is not what it would write, and runs every case from the file. One JSON
value; every entry of the three arrays is on one line. 33 modules, 101 admission entries, 30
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
   feature set and the native stack of section 5 (18 native bytes for a byte of budget where 0
   and 1 have 16; the check of `max_stack_bytes` against the native stack by version; the stack
   a thread maps large enough for a version 2 service called by a service of another version);
   `Runtimes` and the artifact key by version.
6. THE ENGINES, each for itself. The node program written in C++ is built with one of several
   engines, or with several to choose from when it starts (`external/psizam-core.cmake`:
   WASMTIME, LLVM_AOT, JIT2, JIT1). For each engine it can be built with, either that engine
   does what sections 4 to 6 say and holds the run vectors and the vectors of fuel, or a node
   running on it refuses version 2 at admission, with the text of an unknown version
   (`vmVersion is not supported`). An engine that admits version 2 and runs it by another rule
   parts the chain.
   - Required: the wasmtime engine. The Rust node runs the fork of wasmtime at the commit
     `rust/node/psizam/Cargo.toml` pins, and that fork passes the budget as section 4 says (a
     tail call passes on the budget the function was entered with). Which commit of the fork
     the node program written in C++ links is NOT confirmed here: `rust/node/psizam/
     NOTES-engine.md` names another for the shim. The run vectors decide, not the commit.
   - (N1) and (N2) of section 5 have to be established for each engine that admits version 2,
     on each architecture it runs on.
7. `SetCode.cpp`: the two checks against `vmVersionPerformance` accept 2
   (`setDefaultVmVersion`, and where a requested version is resolved); a constant for 2 beside
   `vmVersionPerformance`.
8. THE NODE REFUSES THE WRITE of a code row that is flagged for verify mode and names a version
   that admits tail calls, with the text of section 1, in the three places section 1 names: the
   write check of the code table, the services of the first block, a row of a state delta. This
   is a consensus rule: a transaction fails on one program and not on the other without it.
9. Verify mode refuses to run an account whose code is of version 2, with the text of section 1,
   in BOTH places that program checks an account for verify mode, each beside its check of
   `isVerify`: the execution context of the wasmtime engine
   (`libraries/psibase/native/src/ExecutionContextWasmtime.cpp`) and the execution context of
   the other engines (`libraries/psibase/native/src/ExecutionContext.cpp`).
10. `cpp-reference/vm-reference` takes `--version N`; a test reads `vectors/tail-calls.json` and
    holds the admission verdicts, the costs and the lines of every run; a test reads
    `gas-vectors-tail-calls.txt` on an engine of version 2.
11. The C++ test that holds `return_call` refused under `NativeVMOptions` stays, for versions 0
    and 1.
