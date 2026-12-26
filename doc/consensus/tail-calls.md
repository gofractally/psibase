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
  as they did. What they must do is section 10. Until they do, a chain that stores code under
  version 2 can only be followed by Rust nodes.

## 1. Code versions

| `vmVersion` | Rules |
|---|---|
| 0 | the strict float profile; no tail calls |
| 1 | the performance float profile; no tail calls. The chain's default |
| 2 | version 1 and the two tail-call instructions |
| any other | refused: `vmVersion is not supported` |

- The chain's default stays 1. `setcode` accepts 2 where a version is named for code (`setCode`,
  `stageCode`, `authCode`, as it accepts 1 today) and in `setDefaultVmVersion`. It refuses 3 and
  above with `unsupported type or version`, as it refused 2. `setCodeStaged` checks no version
  of its own: it takes the one the code was staged under.
- A service keeps the version its code was stored under until code is next stored for it.
- VERIFY MODE runs no code of version 2. An account whose code is of version 2 is refused there
  with `service account NAME cannot be used in verify mode: its code version admits tail calls`
  (after the check that the account is flagged for verify mode, which has the text it had).
  So the code that checks a claim is never code with tail calls, whatever version a chain's
  default becomes. What follows for a chain that makes 2 its default: code for an account that
  is flagged for verify mode must then be stored naming version 1 (`setcode` reads a named 0 as
  "the default"); stored without a version it would be of version 2, and that account would be
  refused in verify mode until its code is stored again.

## 2. Admission

Admission reads every instruction of every function, reachable or not.

UNDER VERSIONS 0 AND 1, as before: a function that holds `return_call` (opcode 0x12) or
`return_call_indirect` (0x13) anywhere is refused with

    tail calls not enabled: tail calls not enabled

at that instruction, before its operands are read.

UNDER VERSION 2 the checks are these, in this order; the first that fails refuses the module with
the text given (the text is printed twice with `: ` between, as all the parser's refusals are).
`F` is the function that holds the instruction.

`return_call x` (0x12, then the function index `x`):

1. `x` is the index of a function, imported or defined: else `return_call function index out of
   range`.
2. The result types of function `x` are exactly those of `F`, the same types in the same order:
   else `return_call type mismatch`.
3. The parameters of `x` are popped from the operand stack, last first, as `call` pops them:
   else `wrong type`.
4. The results of `x` are pushed, and the instruction then does what `return` does: the results
   of `F` must be on the stack (they are, by 2), and the code that follows in the block is
   unreachable.

`return_call_indirect y t` (0x13, then the type index `y`, then the table index `t`):

1. `y` is the index of a type: else `return_call_indirect type index out of range`.
2. The result types of type `y` are exactly those of `F`: else `return_call_indirect type
   mismatch`.
3. The module has a table: else `return_call_indirect requires a table`.
4. An `i32` is popped (the index into the table), then the parameters of `y`, last first: else
   `wrong type`.
5. The results of `y` are pushed.
6. `t` is the index of a table: else `return_call_indirect table index out of range`.
7. Table `t` holds `funcref`: else `return_call_indirect requires funcref table`. (A node never
   gives this text: the first pass over a module's declarations refuses a table of any other
   type under every version, with `native WASM requires a funcref table`. The vectors hold
   that.)
8. As step 4 of `return_call`.

The function called may be an import (a host function). No other instruction is added:
`call_ref` and `return_call_ref` stay refused, and so does everything else version 1 refuses.

A module with no tail-call instruction is admitted under version 2 exactly as under version 1,
with the same costs, and is refused with the same text where version 1 refuses it.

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
The vectors pin this for every module they hold (`admission`, member `costs`).

The arguments of a tail call are operands of the calling function before the call, so:

> (A) A function with a tail call that can be reached costs at least 16 plus the bytes of that
> callee's parameters.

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
   if `r` is less than its own cost. So a function may tail-call one with a larger frame only if
   the larger frame fits in what the calling function itself was given.
3. **A host function reached by a tail call** sees `r` as the remaining budget, where the same
   function reached by `call` sees `r - cost(F)`. This matters for the calls that take from the
   budget: `call` (to another service; `stack overflow` below 4,096 remaining, and the service
   entered gets what remains after them) and every call that runs `psibase_alloc`.
4. The traps of `return_call_indirect` are those of `call_indirect`, taken in the function that
   holds the instruction: an index past the end of the table, an empty slot, a function of
   another type. They come before anything is passed on.

What follows from 1 and 2:

- A chain of tail calls of any length uses the budget of one function at a time: the budget in
  use is the sum of the costs of the functions that have not returned and have not been replaced
  by a tail call.
- Recursion by tail call runs in a constant budget. `down` of `recursion` (cost 28) counts down
  from 1,000,000 with a budget of exactly 28. The same recursion by `call` needs 28 for each
  level and is stopped by the budget.
- A small function that tail-calls a large one needs the larger cost, not the sum:
  `small_to_big` of `frames` (cost 28) tail-calls `$big` (cost 280). With a budget of 279 it
  traps; with 280 it returns. By `call` the same pair needs 24 + 280.

## 5. The native stack

What must hold, for any engine: the native stack a service uses is bounded by a function of the
budget it has used, so that the budget, which every node counts alike, is the limit that stops a
service, and never the native stack of one machine.

Tail calls must not weaken that. Three statements, each about the code the engine compiles to;
(N1) and (N2) are properties the engine must have, (N3) follows from them and (A).

- **(N1) A tail call leaves nothing behind.** When `F` tail-calls `G`, the native frame of `F`
  is removed before `G` starts. `G` returns to the caller of `F`. So the native stack of a
  chain of tail calls is that of one function at a time, as the budget is.
- **(N2) The only native memory a tail call adds is room for the callee's arguments.** A
  function that makes tail calls may reserve, in its own frame, room for the stack-passed
  arguments of the largest callee it can tail-call. That room is at most twice the bytes of the
  callee's parameters as the cost counts them, plus 16 (an i32 or f32 counted as 4 may take a
  slot of 8; a hidden budget argument takes 8; rounding to 16 takes at most 8). When the tail
  call is made, the callee's arguments take the place of the caller's: the areas do not add up
  along a chain.
- **(N3) So a tail call adds, to the one frame that is live, at most `2 x cost - 16` native
  bytes**, where `cost` is that of the function making the tail call. By (A) the callee's
  parameter bytes are at most `cost - 16`, and (N2) gives `2 x (cost - 16) + 16`. The compiler
  only reserves for tail calls it compiles, and it compiles none in code the cost does not
  count (what the cost treats as unreachable is never reached).

So, with tail calls: native stack in use `<=` (what the same functions use without tail calls)
`+ 2 x` (budget in use). The first term is the engine's bound for ordinary frames, which this
change does not touch and does not prove: see "Not shown" below.

No module has to be refused at admission for its tail calls. The case that could break a bound,
a small function that tail-calls a function with a much larger frame, is stopped by rule 2 of
section 4 when the larger frame does not fit, and by (N3) for the arguments.

SHOWN BY TEST on the Rust node (`rust/node/psizam/tests/tail_calls.rs`):

- the budget rules of section 4, at the exact byte, by the vectors;
- (N1): the machine's stack pointer inside a function reached through 1,000,000 tail calls is
  the one after a single tail call, also where the functions of the chain have different
  parameter lists (`signatures`); through 1,000 ordinary calls it is lower by at least 16 bytes
  a call;
- (N2), (N3): a function entered by a tail call from a function with one parameter, itself
  taking 40 parameters, runs at most `2 x 320 + 16` bytes lower than when it is called directly,
  and never higher;
- in each of these the native bytes used are at most 16 for each byte of budget used
  (`NATIVE_BYTES_PER_BUDGET`, the ratio the node provides native stack for).

NOT SHOWN, and not changed by this work: that an ordinary frame, on every machine and for every
admitted function, takes at most 16 native bytes for each byte of its cost. That is the margin
the node relies on for all code, with or without tail calls (gofractally/psibase#2279, open).
The tests above measure it on the modules they run; they are not a proof for all modules.
(N1) and (N2) are read from the compiler (the pinned wasmtime fork: tail calls use the `tail`
calling convention, in which the callee removes its own stack arguments) and measured as above;
a second engine has to establish them for itself.

## 6. Traps, the time limit, fuel

- A trap in code reached by a tail call is the trap it would be anywhere. The instance is as
  usable afterwards as after any trap.
- An endless chain of tail calls uses a constant budget, so only the time limit stops it. The
  engine must be able to interrupt it: a tail call is a point where the interrupt is seen
  (`spin` of `traps`, stopped after 50 ms with the budget at exactly its cost).
- Where fuel is counted (the engines of the index threads), a tail-call instruction counts one,
  as a `call` does, and entering the function called counts one, as entering any function does.
  The count goes on in the function called, so fuel ends an endless chain of tail calls.

## 7. Engines

The engine (wasmtime) takes its set of WebAssembly proposals for a whole engine, not for a
module. So the node has engines of its own for version 2: the configuration of version 1 with
the tail-call proposal on, and nothing else different. The engines of versions 0 and 1 are
configured exactly as before, with the proposal off: they refuse to compile a module with a tail
call even if one reached them.

- The key under which compiled code is kept holds the code version and, for version 2, the
  proposal's bit (bit 6 of the feature set, as the engine's shim numbers it). Keys of versions 0
  and 1 are what they were.
- NOT DECIDED HERE: whether the proposal, were it on for all versions, would change how a module
  with no tail call is compiled. Nothing here depends on it. For what it is worth, the test
  `a_module_without_tail_calls_compiles_alike_with_the_proposal_on_and_off` compares the machine
  code of nine such modules with the proposal on and off, under both float profiles, on the
  machine that runs it.

## 8. What stays as it was

- Versions 0 and 1: admission, costs, engine configuration, artifact keys.
- The cost of every function that holds no tail call.
- The 4,096 bytes of `call` and of `psibase_alloc`, `maxCallDepth`, and every other limit.

## 9. The vectors

`vectors/tail-calls.json`, written by the Rust test (`PSIBASE_WRITE_VECTORS=1`) from the cases
in `rust/node/psizam/tests/tail_calls.rs` and the modules in `vectors/tail-calls/*.wat`; the test
fails when the file is not what it would write, and runs every case from the file. One JSON
value; every entry of the three arrays is on one line.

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
  order: the step, ` -> `, and `ok` with the results, or the kind of failure, a tab, and its
  text.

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
   feature set; `Runtimes` and the artifact key by version.
6. The pinned wasmtime fork already passes the budget as section 4 says (a tail call passes the
   budget the function was entered with). The C++ side links the same fork: it needs no change
   there, only the tests.
7. `SetCode.cpp`: the two checks against `vmVersionPerformance` accept 2
   (`setDefaultVmVersion`, and where a requested version is resolved); a constant for 2 beside
   `vmVersionPerformance`.
8. Verify mode refuses an account whose code is of version 2, with the text of section 1.
9. `cpp-reference/vm-reference` takes `--version N`; a test reads `vectors/tail-calls.json` and
   holds the admission verdicts, the costs and the lines of every run.
10. The C++ test that holds `return_call` refused under `NativeVMOptions` stays, for versions 0
    and 1.
