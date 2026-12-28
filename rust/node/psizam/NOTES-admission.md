# psizam, module `admission`: notes

(Until 2026-12-03 this was a crate of its own, `psizam::admission`; it is now
`psizam::admission` in `rust/node/psizam`, and what was `src/` is `src/admission/`.)

What this crate is, what it was checked against, and what was not checked.
Written against psibase `6e2099fdc` (`bytemaster/head`) and psizam
`412cf0b0f648eb6dba8cecbeb7ed0acdf58a42dc`, the commit
`cmake/PsibaseDependencies.cmake` pins. Line numbers of `parser.hpp` are of that
psizam commit.

## 1. What the node decides, and what it keeps

The C++ node decides with `psibase::admitNativeWasm(code, options, vmVersion,
allowLocal)` (`libraries/psibase/native/src/PsizamPolicy.cpp:1005`). It is
called when a code row is written (`allowLocal = false`) and again before an
engine compiles (`ExecutionContextWasmtime.cpp:299`, `allowLocal = true`). In
order:

1. `NativeVMOptions`' constructor (`PsizamPolicy.cpp:123`): the code version
   names a float profile, `max_pages <= 65536`, `max_stack_bytes <= INT32_MAX`.
2. `validateNativeWasm` (`PsizamPolicy.cpp:327`): a pass over the declarations.
3. psizam's `binary_parser<AdmissionWriter, NativeVMOptions>::parse_module`
   (`PsizamPolicy.cpp:957`): psizam's parser and validator, with a code writer
   that checks block parameters and the branch-local-pairs measure.
4. `checkImports` and `nativeEntryPoints` (`PsizamPolicy.cpp:625`, `:657`).

What it keeps (`NativeAdmission`, `PsizamPolicy.hpp:404`):

- `costs`: `function_body::byte_stack_usage` of every function the module
  defines, in order. **This is a consensus value, not a by-product.** The node
  passes exactly this vector to wasmtime's metered compile
  (`ExecutionContextWasmtime.cpp:305`, `compile_metered(wasm, admitted.costs)`),
  and the wasmtime fork charges a call that many bytes of `max_stack_bytes`.
  Nothing else of the parse is passed on (`psizam/wasmtime_admission.hpp`
  returns the same vector and only that).
- `entryPoints`: the function indexes of `start`, `called`, `serve`,
  `processTransaction`.

`Admitted` here carries both, plus `branch_local_pairs` (what the C++ computes
and only compares with its limit; `nativeBranchLocalPairs` returns it),
`imported_functions` and the float profile.

The definition of a cost (`parser.hpp:3331`, `:112`-`:162`, `:277`-`:289`):
`16 +` the largest value the counter `_count` takes, where the counter is, in
32-bit arithmetic, the bytes of the parameters, plus the bytes of the declared
locals, plus the bytes of the operands on the stack (`max_func_local_bytes_flags
= params | locals | stack`), with i32/f32 = 4, i64/f64/funcref/externref = 8,
v128 = 16 (`get_size_for_type`, `parser.hpp:29`). The counter is sampled when
the function starts and at every push. Section 5 lists three ways in which the
counter is not "the deepest operand stack".

## 2. Judgment calls

**The decision does not use `wasmparser`.** The task said to build on
`wasmparser` "where that is sound". It is not sound anywhere in the decision:

- The decision must equal psizam's, and psizam is not the specification's
  validator. Where psizam admits what the validator refuses (section 4.1),
  a `wasmparser` front end would refuse and the two nodes would disagree.
- The costs come out of psizam's operand stack tracker, including its
  behaviour in unreachable code (section 5.1). They cannot be computed on top
  of another validator's notion of the stack without re-implementing that
  tracker, at which point the other validator contributes nothing.
- A crate upgrade must never change what a node accepts.

So `src/` is a statement-for-statement port of the three C++ passes with no
dependency at all, and `wasmparser` is a **dev-dependency**, pinned exactly
(`wasmparser = "=0.263.0"`, the version `PsizamPolicy.hpp:62` names for the
node's engine). It is used by one test (`tests/wasmparser_differences.rs`) to
keep a record of where psizam and the validator differ. Upgrading it changes
that record and nothing else. `rust/Cargo.lock` gained the one entry.

**Refusal reasons are ported too**, although only accept/refuse is consensus.
The Rust port raises psizam's literal messages in psizam's order, and the tests
compare the whole reason. Without that, two implementations that both refuse a
mutated module for different reasons would count as agreement, and a mutation
corpus is 95% refusals. With it, the order of the checks is tested.

**What is behind a switch that is off is not ported.** Exception handling,
typed references, memory64 and extended constant expressions are refused
at psizam's switch with psizam's message; the code psizam runs when the switch
is on is not here. `options.rs` has a `const` assertion that the switches are as
`NativeVMOptions` has them. Turning one on means porting what is behind it.

**Tail calls are ported, and their switch follows the code version.** Version
2 has `return_call` and `return_call_indirect`; versions 0 and 1 refuse them at
psizam's switch as before (`admits_tail_calls`, `body.rs`). The rule, with what
the native node program written in C++ must do for it, is
`doc/consensus/tail-calls.md`; the vectors are
`doc/consensus/vectors/tail-calls.json` (`tests/tail_calls.rs`). One text is
not psizam's: `return_call_indirect type index out of range`, where psizam's
parser reads the type with `types.at()` and throws without a text of its own.

**The opcode tables are generated**, not typed in: `tools/gen_tables.py` reads
psizam's `parser.hpp` and `opcodes_def.hpp` and writes `src/tables.rs` (151
one-byte and 254 `0xFD` instructions with what each pops and pushes).
`tools/gen_tables.py $PSIZAM > src/tables.rs && cargo fmt` reproduces the file
byte for byte (checked).

**The C++ reference is the real `PsizamPolicy.cpp`.** `cpp-reference/build.sh`
compiles `libraries/psibase/native/src/PsizamPolicy.cpp` from this checkout,
unmodified, with the defines of the psibase target, and links it with a
`main()`. It does not link libpsibase: the object's undefined psibase symbols
(the bodies of the host functions, the AOT cache: 46 of them) are generated as
stubs that abort. None is reached: the host function *signatures* come from the
real declarations in `NativeFunctions.hpp` through the real
`psizam::registered_host_functions`. Nothing was replicated by hand.

**Corpus (b) was regenerated.** psizam's `tests/spec/testsuite` submodule is not
checked out in the psizam checkout I was pointed at. Its pinned commit
(`51279a9d`) is checked out in `<home>/psizam-debug`, and I converted
every `.wast` of it with `wasm-tools json-from-wast` (1.246.2). 281 files
converted, 7 did not (`custom/branch_hint`, `custom/custom_annot`,
`custom/name_annot`: annotation syntax; `legacy/rethrow`, `throw`, `try_catch`,
`try_delegate`: legacy exception text). That gives 6,718 binaries, the
`assert_invalid` and binary `assert_malformed` modules included. Text-only
malformed modules (1,284 `.wat`) have no binary and are not in it.

**Test data is committed with the crate** (`tests/data`, 6.7 MB): the two
corpora packed (`structured.pack` 1.8 MB, `spec.pack` 0.9 MB) and the recorded
C++ results (4.0 MB of text). Without them `cargo test` could compare nothing.
The owner may prefer to generate them; `tools/pack.py` and the `live_*` tests
with `PSINODE_ADMISSION_RECORD=1` rebuild everything.

**`external/psio` is a symlink** to `<home>/psibase-tokens/external/psio`
(the pinned commit) in this worktree. The `rust/` workspace does not load
without `external/psio/rust/psio`, which CMake normally fetches. It is
untracked and must not be committed.

**The crate is in `default-members`**, so that a plain `cargo test` in `rust/`
runs it. It does not depend on `psibase-rust-workspace-hack` (it has no
dependencies to unify); `cargo hakari` was not run.

**`admit` does not apply the ceilings**, because the C++ does not
(`checkVMOptionCeilings` runs when a configuration row is written).
`VmOptions::check_ceilings` is there for that.

## 3. The rules

Every rule, where it comes from, and where it is here. "PP" is
`PsizamPolicy.cpp`, "parser" is `psizam/detail/parser.hpp`.

### 3.1 Configuration (`lib.rs`, `run`)

| Rule | Source |
|---|---|
| `vmVersion` is 0 (strict floats), 1 (performance) or 2 (performance, with tail calls; not yet in the native node program written in C++); any other is refused | PP:110, :128 |
| `max_pages <= 65536` | PP:134 |
| `max_stack_bytes <= 2^31 - 1` | PP:136 |

`VmOptions` has the 28 members of `VMOptions` (`block.hpp:171`) with the same
defaults, and `VmOptions::MEMBERS` their ceilings (`vmOptionCeilings`,
`PsizamPolicy.hpp:175`). The table is compared with what the C++ prints.

### 3.2 First pass: declarations (`prepass.rs`; PP:327-538)

Reads sections loosely (does not check that a section is used up, skips unknown
ids, reads a repeated section again; the parser refuses those).

| Rule | Source |
|---|---|
| module bytes `<= max_module_bytes` | PP:329 |
| header is `\0asm` version 1 | PP:331 |
| custom section name `<= max_symbol_bytes` | PP:359 |
| types `<= max_type_section_elements`; each is a function type (0x60) | PP:364, :368 |
| parameters `<= max_function_params`, results `<= max_function_results` | PP:372, :376 |
| a value type byte 0x63 or 0x64 (typed reference) is refused, wherever this pass reads a value type | PP:253 |
| imports `<= max_import_section_elements`; both names `<= max_symbol_bytes` | PP:385-389 |
| **every import is a function** | PP:390 |
| type size (`1 +` per import and export: `2 + params + results` for a function whose type is known, else 1) `<= max_type_size` | PP:348, :394, :457 |
| functions `<= max_function_section_elements` | PP:400 |
| tables `<= max_table_section_elements`, memories `<= max_memory_section_elements`, and **at most one of each whatever the configuration says** | PP:409-415 |
| the table is `funcref` (0x70) | PP:418 |
| table and memory flags are 0 or 1 (no shared, no 64-bit) | PP:421 |
| table initial `<= max_table_elements`; memory initial `<= max_pages` | PP:426, :428 |
| a maximum is `>=` the initial, and a memory's `<= 65536` | PP:432 |
| globals `<= max_global_section_elements`; each initialiser has the shape of a constant expression | PP:440, :268 |
| exports `<= max_export_section_elements`; names `<= max_symbol_bytes` | PP:451, :454 |
| element segments `<= max_element_section_elements`; flags `<= 7`; items `<= max_element_segment_elements` | PP:463, :467, :487 |
| each body `<= max_code_bytes` | PP:501 |
| parameters + declared locals `<= max_function_locals` (64-bit sum, checked after every group) | PP:503-512 |
| data segments `<= max_data_section_elements`; flags `<= 2`; bytes `<= max_data_segment_bytes` | PP:518, :522, :529 |
| a tag section (id 13) is refused | PP:533 |
| LEB128 u32: at most 5 bytes, the 5th below 0x10; padding accepted | PP:218 |

### 3.3 Second pass: psizam's parser (`module.rs`, `body.rs`, `reader.rs`)

**One rule of this pass is not psizam's parser's: no code writes the reference type
`externref`** (the byte 0x6F; gofractally/psibase#3420; `doc/consensus/claims.md`,
section 7). The parser takes the type wherever it takes `funcref`, and the rows of
the two tables below are the parser's. Admission refuses a module that writes the
type, as `externref not enabled`, at once where the type's byte is read and before
anything the type is checked against, so a module is refused for it whatever it
holds after that byte. One function asks it (`no_externref`, `module.rs`), at each
place a type is read:

| Where a module writes the type | Asked in |
|---|---|
| a parameter and a result of a function type | `parse_func_type` |
| a global (and an imported one, which the first pass has refused already) | `parse_global_variable`, `parse_import_entry` |
| a reference type: the type of a table's elements, the type an element segment states (flags 5, 6 and 7) | `parse_reftype` |
| `ref.null` in a constant expression: the value of a global, an item of an element segment | `parse_init_expr`, `parse_elem_expr` |
| a group of locals, whatever its count | `parse_function_body` |
| the type of a block, a loop or an `if` | `block_type` (`body.rs`) |
| the type a `select` states | the operator 0x1C (`body.rs`) |
| `ref.null` in a function | the operator 0xD0 (`body.rs`) |

A table of the type does not reach this pass: the first pass refuses a table that is
not of `funcref` (3.2), in its own words. The null of the type in a constant
expression is read after the type of its global or of its segment, so it is the
first of the type to be read only where that other type is `funcref`; such a module
is refused with or without this rule (a null of one reference type is no value of
the other), and there the rule decides the words alone. THE C++ ADMISSION DOES NOT
HAVE THIS RULE YET: section 6.

Module level:

| Rule | Source |
|---|---|
| `psizam.execution` custom sections are scanned first, over the section envelopes; a payload that is not one or more copies of one known profile is refused | execution_profile.hpp:35 |
| magic, version | parser:445 |
| section id `< 14`; non-custom sections in the order type, import, function, table, memory, tag, global, export, start, element, data count, code, data, each at most once | parser:410, :457 |
| a section is consumed exactly | guarded_ptr.hpp:74 |
| LEB128: u32 at most 5 bytes, u64 and s64 at most 10, s32 at most 5, unused bits zero (signed: equal to the sign); padding accepted; varuint1 is the byte 0 or 1 | leb128.hpp:75, :166 |
| names (custom section, import module and field, export) are UTF-8: shortest form, no surrogates, at most U+10FFFF | parser:318 |
| `metadata.code.branch_hint` is read and must read exactly; other custom sections (the name section too) are skipped. (What admission skips, the compiler is not handed: every custom section but `psizam.execution` is left out of the module a compiler gets, the engine notes, section 5, "What the compiler is handed") | parser:544, :603 |
| section counts: `<=` the limit and `<=` the bytes left in the section | parser:3390 |
| a function type: form 0x60; parameter and result types among i32 i64 f32 f64 funcref externref v128; results `<= 16` and `<= 128` bytes at 8 each, 16 for v128 | parser:839-875 |
| import: names `<= max_symbol_bytes`; a function's type index exists | parser:625 |
| function section: type indexes exist | parser:913 |
| table: `funcref` or `externref`; flags `<= 1`; maximum `>=` initial; initial `<= max_table_elements`; a table with an initialiser (0x40 0x00) is refused | parser:694-745 |
| memory: flags `<= 7`; 64-bit refused; initial `<= max_pages` and `<= 65536`; shared needs a maximum; maximum `>=` initial and `<= 65536`; with a memory16 profile, not shared | parser:764-798 |
| memory section count `<= max_memory_section_elements`, with imported ones | parser:3443 |
| global: type as above; mutability 0 or 1; bytes of mutable globals `<= max_mutable_global_bytes` (32-bit counter) | parser:747, :57 |
| constant expression: exactly one of i32.const, i64.const, f32.const, f64.const, v128.const, ref.null, ref.func, global.get, then `end`; its type is the declared one; ref.null's heap type is func or extern and the declared one; ref.func names a function that exists; **global.get only of an imported global, so never** (imports are functions) | parser:1030-1117 |
| export: name `<= max_symbol_bytes`; kind 0 to 3 and the index exists; no two exports with one name | parser:818, :3632 |
| start: the function exists and is `() -> ()`. It is validated like any other; that the node defers calling it (`defer_start`) is not an admission matter | parser:3470 |
| element segment: flags `<= 7`; an active one's table exists and has the segment's type; element kind 0; items `<= max_element_segment_elements` and `<=` bytes left; a function index exists; an item expression is ref.null of the segment's type, ref.func, or global.get (refused as above), then `end` | parser:918-1023 |
| data count: a u32 | parser:3593 |
| code: count `<= max_function_section_elements`, and equal to the function section's; a body `<= max_code_bytes`; local types as above; bytes of parameters and locals `<= max_func_local_bytes`; the body's last byte is `end` | parser:1150-1190, :3485 |
| data segment: flag 0, 1 or 2; an active one needs a memory (flag 2: the named one); bytes `<= max_data_segment_bytes`; the count equals the data count if there is one | parser:3354, :3587 |
| at the end: bodies = functions; data count = data segments; a memory16 module has exactly one memory of 1 page with maximum 1 | parser:499-517 |

Function bodies (`body.rs`):

| Rule | Source |
|---|---|
| open blocks, loops, ifs and the function `<= max_nested_structures`, checked when the next instruction is read | parser:1534 |
| operand typing with psizam's stack (`operand_stack_type_tracker`): scope tags, an unreachable tag, `any_type` | parser:1219-1314 |
| block types: empty, one of i32 i64 f32 f64 v128 funcref externref, or a type index (s33); 0x63/0x64 refused | parser:1567 |
| if without else: parameters equal results, or no result | parser:1443 |
| `else` only directly in an if | parser:1749 |
| br, br_if, return: the label exists and its operands are on the stack | parser:1404 |
| br_table: labels `<= max_br_table_elements`; every label has as many operands as the default; outside unreachable code also the same `label_result` (section 4.1) | parser:1920 |
| call: the function exists. call_indirect: the type exists, there is a table, the named table exists and is `funcref` | parser:1986-2014 |
| return_call, return_call_indirect: refused (`tail calls not enabled`) unless the code version is 2. There: the checks of call and call_indirect under their own texts, the callee's result types exactly the function's, then what `return` does | parser:2025-2086 |
| drop; select (operands equal, numeric or v128); select t (one type, a value type) | parser:2234-2267 |
| locals: the index exists; globals: the index exists, global.set only of a mutable one | parser:2268-2298 |
| ref.null func or extern only; ref.is_null on a reference; ref.func of a function that exists and is declared outside the bodies (export, element segment, global initialiser) | parser:2299-2341 |
| table.get/set/grow/size/fill: the table exists | parser:2342, :3265 |
| loads and stores: a memory exists; alignment `<=` the natural one (so the multi-memory bit is refused); with a memory16 profile, offset `<= 65535` | parser:2358-2421 |
| memory.size, memory.grow: a memory exists; the reserved byte is the single byte 0x00 | parser:2423 |
| numeric instructions by table (generated) | parser:2450-2619 |
| 0xFD: by table (generated); lane indexes in range; shuffle lanes `< 32`; relaxed SIMD 0x100-0x113. Its loads and stores (`v128.load`, the loads that extend, splat or zero, `v128.store`, and the loads and stores of one lane) as the loads and stores above: a memory exists; alignment `<=` the natural one; with a memory16 profile, offset `<= 65535` | parser:2621-3143 |
| 0xFC: 0-7 saturating truncation; 8-17 bulk memory and tables (memory.init and data.drop need the data count section and an index below it; the reserved bytes are single 0x00 bytes; table.init and table.copy need equal element types); 19-22 wide arithmetic | parser:3144-3292 |
| 0xFE: 0-3 and 0x10-0x4E; a memory exists (not for fence); alignment exactly the access size; the address is i32; with a memory16 profile, offset `<= 65535` (every one of them but fence, which is written with no offset) | parser:3293 |
| every other opcode is refused: all exception handling (0x06-0x0A, 0x18, 0x19, 0x1F), typed references, GC | parser:1772, :3328 |
| bytes of parameters + locals + operands `<= max_func_local_bytes` at every push | parser:120, :145 |
| the function's cost is the counter's maximum + 16 | parser:3331 |
| after the last instruction the control stack is empty, and the function's `end` is the body's last byte | parser:1549, :3342 |

Admission's code writer (`writer.rs`; PP:734-915):

| Rule | Source |
|---|---|
| parameters of a block, loop or if `<= max_block_params` | PP:872 |
| the measure of a function `<= max_branch_local_pairs` | PP:777 |
| the sum over the functions so far `<= max_module_branch_local_pairs` | PP:782 |

### 3.4 Service rules (`host.rs`)

| Rule | Source |
|---|---|
| every import is `env.<name>` of `PSIBASE_NATIVE_HOST_FUNCTIONS` (33 functions) with exactly that signature; with `allowLocal`, also `PSIBASE_LOCAL_HOST_FUNCTIONS` (9) | PP:625, NativeHostFunctions.hpp |
| an export named `start`, `called`, `serve` or `processTransaction` is a function `(i64)`, `(i64, i64)`, `()`, `()` with no result | PP:657 |
| `start` and `called` are exported | PP:700 |

The table of signatures is written out in `host.rs`. In C++ it is derived from
the member functions of `NativeFunctions`; the two are compared
(`admission-reference --host-functions`, recorded in
`tests/data/recorded/host-functions.txt`). **If a host function is added or its
C++ signature changes, `host.rs` must change with it**; `live_tables` then
fails until it does.

### 3.5 The code a claim names (`claim.rs`; no part of the port)

One rule here is not the C++ policy's: `admit_for_a_claim` is `admit_with`, and then
refuses what was admitted if the module holds a float or a vector (the type f32, f64 or
v128 wherever a value type is written; an operator of floats; any operator of the prefix
0xFD) or an atomic operator (the prefix 0xFE). The rule and its numbers are
`doc/consensus/claims.md`, section 7; the engine asks it where a cache of the engines
that count a claim's gas admits a module (`engine/cache.rs`, `ModuleCache::obtain`).

The parser is not changed by it. As it reads a module it notes the first of these it
meets (`Notes`, a field of the parser and of the validator of a body), and nothing in
the port reads a note. So `admit_with` answers every module as before, and the
differential test against the C++ is of `admit_with`.

What the notes do not cover, because no admitted module has it: a shared memory, and a
global the module imports. The first pass refuses both for every code (3.2), and
`tests/claim_code.rs` holds it to that.

The rule has a vector file, `doc/consensus/vectors/claim-code.json`, which that test
file reads (`admission_for_a_claim_follows_the_vectors`). It is not written by this
crate: `claim_code_vectors.py`, beside it, puts each module together byte by byte and
takes each verdict from the numbers of the document. The file is one JSON value with
every case on a line of its own, so the test reads it with a line scanner and the crate
needs no JSON library for it.

## 4. psizam against the WebAssembly validator

Measured by `tests/wasmparser_differences.rs` over 224,850 inputs (both
corpora, the repository's service modules, the limit probes that need no
setting, and 14 mutations of each), with `wasmparser` 0.263.0 under the
proposals the node enables in wasmtime (my mapping of `WasmtimeHost.hpp`
`wasmFeatures` to wasmparser's flags; it is not taken from the engine):
11,984 admitted and valid; 210,086 refused and invalid; **7 admitted and
invalid**; 2,773 refused and valid. Both lists are recorded
(`tests/data/recorded/wasmparser-{refuses,accepts}.txt`) and the test fails if
either changes.

(Those four numbers, and the counts by reason in 4.1 and 4.2, are of the first
measurement. The corpus and the rules have moved since, and the two recorded lists
are what the test holds. As the tree is, with `externref` in no code (3.3), the
test counts 11,852 admitted and valid, 210,046 refused and invalid, 5 admitted and
invalid and 2,947 refused and valid. Just before that rule the lists had 5 and
2,816.)

### 4.1 Admitted by psizam, invalid WebAssembly (matched)

One cause, found by reading the parser and then built as two probes (the 7 are
those two and five of their mutations); nothing in the corpora or among the
mutations of the corpora hit it by chance.

**br_table does not check the operand types of its labels, only of its
default** (`parser.hpp:1945-1956`). For each label it compares the number of
operands with the default's and, outside unreachable code, `label_result`,
which is the first result type of a block and always "none" for a loop. The
operands on the stack are then checked against the default label only
(`compute_depth_change(default_label)`, `:1978`). So these are admitted:

- `probe/br-table-loop-parameters-differ`: a br_table whose labels are a loop
  taking an i32 and a loop taking an i64.
- `probe/br-table-second-results-differ`: a br_table whose labels are blocks
  with results `(i32, f64)` and `(i32, i64)`.

wasmparser refuses both ("type mismatch"). The C++ admits both (live run), and
so does this crate. See section 5.2.

### 4.2 Valid WebAssembly, refused (matched)

By admission's reason; counts are over the inputs above
(`wasmparser-accepts.txt` has all 36 lines).

- **Policy of the host**: non-function imports (1,860), more than one table
  (403), shared memory or flags above 1 (46), a non-funcref table (3).
- **Limits of the configuration**: results, params, locals, br_table, nesting,
  pages, table elements, section counts, symbol bytes, block params, local
  bytes.
- **Proposals that are off in psizam and that this wasmparser feature set
  accepts**: the two-byte reference type forms `0x63/0x64 0x70|0x6f`, which are
  the long spelling of `funcref`/`externref` (36: "typed function references",
  "typed references not enabled", "invalid value type for select").
- **psizam's stricter readings of the binary format**:
  - the reserved bytes of `memory.copy`, `memory.fill` (and `memory.size`,
    `memory.grow`, `memory.init`) must be the single byte `0x00`; a padded LEB
    (`0x80 0x00`) is refused (`parser.hpp:2426`, `:3210`, `:3224`);
  - a function type's results must fit 128 bytes: 9 v128 results are refused
    though the count limit is 16 (`parser.hpp:873`);
  - a `metadata.code.branch_hint` custom section must parse; the validator does
    not look into custom sections (`parser.hpp:603`);
  - a `psizam.execution` custom section is psizam's own: a malformed one, or a
    memory16 module with the wrong memory or an offset above 65,535 in any
    operator that is written with an offset into memory (every load and every
    store, those of the prefix 0xFD among them, and every operator of the
    prefix 0xFE but the fence), is refused
    (`execution_profile.hpp`). WHAT "MATCHED" IS SHOWN FOR HERE: the probes of
    the profile (`tests/support/mod.rs`, 17 of them) hold an `i32.load` and an
    `i32.atomic.load` with an offset, and no operator of the prefix 0xFD. So
    the match with the C++ admission is shown for a load of integers and for
    an atomic load, and for the vector operators it is not shown by a probe:
    for those the rule is held on this side alone, by
    `an_offset_above_65535_in_code_of_the_profile_is_refused_by_admission_whatever_the_operator`
    of `tests/sections_the_engine_reads.rs` (fifteen operators: a load and a
    store of integers, seven vector operators, six atomic ones). The check here
    is the port of psizam's, one place for every load and every store, the
    vector operators' among them, and one more for the atomic operators; no
    probe compares the two programs for a vector operator.

- **The node's own rule, which psizam's parser does not have** (3.3; the C++
  admission does not have it yet, so this one is NOT matched: section 6): a module
  that writes the reference type `externref`, 138 inputs as the tree is
  (`externref not enabled`). Just before the rule 131 of them were admitted, and 7
  were refused for a `select` that states the type ("invalid value type for
  select").

Things I expected to differ and that do not, on these inputs: padded LEB128
elsewhere (both accept), the data count rules, `ref.func` declaration, UTF-8.

## 5. In the C++ policy: bugs and risks (not fixed, all reproduced here)

### 5.1 Stack costs undercount after two branches in one block

**Fixed 2026-12-02**, in psizam (`6ad3a93`, pinned by psibase `bytemaster/head`
`934bbb98c`) and here (`body.rs`, `start_unreachable`): only the first
instruction that ends a scope's reachable code counts it as unreachable. The
recorded C++ results in `tests/data/recorded` are from the fixed psizam. No
version switch: the modules of the repository and of this machine have the
same costs before and after (`recorded_repo_modules`,
`recorded_machine_modules` passed against the old records with the fix in),
so no compiled service has the shape. **A node of this branch and a C++ node
built before `934bbb98c` disagree about modules of this shape** (the frozen
reference in `~/psibase-cpp-reference` is such a node). What follows is the
defect as it was.

`operand_stack_type_tracker::start_unreachable` (`parser.hpp:1275`) increments
`unreachable_depth` every time it runs, and a scope's end decrements it once,
for the one unreachable tag it finds (`pop_scope_multi`, `:1297`). Two
instructions that end reachable code in the same block (`br 0` twice,
`return` then `unreachable`, `br` then `br_table`, ...) therefore leave
`unreachable_depth` above zero after the block ends, for the rest of the
function. While it is above zero, `push_stack` and `pop_stack` count nothing
(`:146`, `:151`).

Consequence, verified against the C++ (probe
`stack-bytes-after-two-branches`; unit test
`stack_costs_around_unreachable_code`): after `block br 0 br 0 end`, a function
can hold any number of operands live at once at a cost of 16. 100 live i64
(800 bytes) are admitted under `max_func_local_bytes = 64`, and the function's
cost is 16 where the same pushes without the block cost 816. So:

- `max_func_local_bytes` does not bound the operand stack of such a function;
  only `max_code_bytes` does.
- its stack cost, which the wasmtime engine charges against `max_stack_bytes`,
  is far below what its frame needs. `ExecutionContextWasmtime.cpp:41-47`
  sizes the native stack on the assumption that a frame takes at most 16 native
  bytes per budget byte. A recursive function of this shape breaks that
  assumption: the native stack can run out before the byte budget does, and
  where it runs out depends on the compiler's frame layout, that is on the
  architecture and the wasmtime build. That would be a difference between
  nodes. **I have not built such a module and run it on two engines; this is a
  reading of the code plus the measured costs, not an observed fork.**

Dead code after a single `unreachable` or `br` is uncounted too, which is
harmless (it does not run). The defect is that the state leaks out of the block.

Two related properties, both in the safe direction: operands discarded by a
branch stay counted for the rest of the function (`start_unreachable` drops
them from the type stack without `pop_stack`), so costs can be higher than the
real depth; and the counter is 32-bit with a wrap check on the way up only.

A compiler can emit the shape without anyone intending it (a `br` or `return`
directly followed by `unreachable` in the same block is enough), so real
services may already have undercounted functions. I did not survey whether
any does.

### 5.2 Admitted modules that the engine's validator refuses

Section 4.1. `PsizamPolicy.hpp:318` states that admission refuses whatever
wasmtime refuses, and the test `VmAdmissionCorpus` holds that over psizam's
corpus; the corpus has no br_table with mismatched label operands. A code row
with such a module passes `admitCode` and then fails to compile on wasmtime.
On psizam's own engines it would compile, with operands of the wrong type
reaching a label. I verified the refusal with `wasmparser` 0.263.0, not with
the node's wasmtime.

### 5.3 Undefined behaviour in psizam's parser on an export's kind

`parse_export_entry` casts the kind byte to `external_kind` and switches on it
(`parser.hpp:820-822`). `external_kind` is an unscoped enum with enumerators 0
to 4 and no fixed underlying type, so a byte above 7 is not a value of it and
loading it is undefined behaviour. UBSan reports it on about 1,770 of the
inputs (nearly all of them mutations). In the builds I ran the `default:` case is taken ("Unknown export
kind") and the module is refused, which is what this crate does. A compiler is
entitled to do otherwise. (The import's kind is switched on as `uint8_t`,
`:629`, and is fine.) With that one check disabled, ASan and UBSan are silent
over every corpus and the 209,860 mutations.

### 5.4 Smaller observations

- `validateNativeWasm` is what protects psizam's parser from a large
  allocation: `parse_function_body` allocates `local_cnt` entries before
  reading them (`parser.hpp:1158`), with no limit of its own
  (`max_local_sets` is not a member of the configuration). The first pass
  refuses a body whose groups do not fit in it. Correct as it stands; fragile
  if the two passes drift.
- `max_table_section_elements` is a member of the configuration with ceiling
  1, and the first pass also hard-codes "one table and one memory"
  (`PsizamPolicy.cpp:414`); the parser's table count is unlimited
  (`max_section_elements` is not a member). The first pass is the only bound.
- The reason of an import refusal quotes the import's name. A name may contain
  a zero byte (it is valid UTF-8), and `what()` then ends there. Only the text
  is affected. The tests cut the Rust reason at a zero byte to compare.
- `nativeEntryPoints` takes the last export of a name; export names are
  unique, so there is one.
- Atomic instructions are admitted on an unshared memory, as the policy says.
- The ceilings are held where a configuration row is written
  (`VmOptions::check_ceilings`), and the node asks the same check wherever
  limits come into a state it holds (`doc/consensus/claims-build.md`, 4.3,
  "Where limits are held"). Where code is loaded only two members are asked
  again, `max_pages` and `max_stack_bytes` (section 3.1, and the engine's
  native stack). A configuration with any other member above its ceiling,
  were one in a state all the same, is refused by no node where code is
  loaded. The kinds of node are alike there only in that none asks.
  Of the ceilings not asked again there, nine are limits of the engine's
  own, a name of 100,000 bytes (`max_symbol_bytes`; the validator's
  `MAX_WASM_STRING_SIZE`), a function body of 7,654,321 bytes
  (`max_code_bytes`; the validator's `MAX_WASM_FUNCTION_SIZE`), a branch
  table of 65,520 labels beside its default (`max_br_table_elements`; the
  compiler's `MAX_BR_TABLE_TARGETS`) and six more by the validator's numbers
  (`max_function_locals`, `MAX_WASM_FUNCTION_LOCALS`; `max_function_params`,
  `MAX_WASM_FUNCTION_PARAMS`; `max_element_section_elements`,
  `MAX_WASM_ELEMENT_SEGMENTS`; `max_data_section_elements`,
  `MAX_WASM_DATA_SEGMENTS`; `max_element_segment_elements`,
  `MAX_WASM_TABLE_ENTRIES`; `max_type_size`, one under `MAX_WASM_TYPE_SIZE`,
  which is asked with less-than), and the rest are under the validator's
  number where it has one, so under limits above one of the nine admission
  would admit code that the compiler then refuses (by reading, with what
  each side measures compared for the first three alone: nothing was run
  under such limits), and what keeps such limits from a state is the rule
  of the write, asked on each way that passage lists, with no second rule
  where code is loaded, which would be the first rule written twice.
- A module with a `psizam.execution` section (memory16) is admitted by the
  chain rule if its memory is 1 page fixed. Whether the node's wasmtime
  configuration is meant to run such modules I did not check. (Since
  answered: it runs them, `NOTES-engine.md`, 8.2, and how is a rule,
  `doc/consensus/claims.md`, section 7.)

## 6. What was compared, and the result

The comparison is of the whole line the C++ tool prints: accept/refuse; for an
admitted module the number of functions, FNV-1a-64 of the per-function costs,
FNV-1a-64 of the per-function measure, and the entry points; for a refused one
the reason. "Scopes" are `module` (`admitNativeModule`), `service`
(`admitNativeWasm`, chain rule) and `local` (`allowLocal`).

| Corpus | Inputs | Scopes | Judgments | Admitted | Verdicts differing | Lines differing |
|---|---|---|---|---|---|---|
| (a) psizam's structured corpus (`gen_admission_corpus.py --seed 1 --count 0`, what `VmAdmissionCorpus` runs) | 8,184 | module, service | 16,368 | 2,452 | 0 | 0 |
| (b) spec testsuite `51279a9d`, all module binaries | 6,718 | module, service | 13,436 | 1,708 | 0 | 0 |
| (a) + (b) + probes, every member at its ceiling | 14,988 | module, service | 29,976 | 4,276 | 0 | 0 |
| the 4 service modules in `libraries/psibase/native/tests` | 4 | all three | 12 | 10 | 0 | 0 |
| (c) every `.wasm` under `<home>/psibase-cpp-reference` (475 files, the copies of corpus (a) excluded) and psizam's `tests/fuzz` (879 files), 1,000 distinct | 1,000 | all three | 3,000 | 855 | 0 | 0 |
| (d) limit probes (section 7) | 205 | module, service | 410 | 230 | 0 | 0 |
| (d) mutations: 14 of each of 14,990 seeds ((a), (b), repo modules, small probes) | 209,860 | module, service | 419,720 | 11,610 | 0 | 0 |
| (d) mutations: 48 of each of the 1,000 modules of (c) | 48,000 | module, local | 96,000 | 6,744 | 0 | 0 |

SINCE THAT COMPARISON the ceiling of `max_table_elements` came down from 1,048,576
to 65,536, what a slot of the engine's instance pool holds (gofractally/psibase#3399;
doc/consensus/claims-build.md, 4.3, "Where limits are held"). At the ceilings two
modules of (a) whose table is made with more are now refused, so 4,272 are admitted
there, and three are refused in words that state the new number. THE C++ TOOL WAS
NOT RUN FOR IT: the member's line of `recorded/members.txt` and those five modules'
lines of `recorded/ceilings.txt` were changed by hand to what this crate says, and
the row "every member at its ceiling" above is of the comparison before. It is to be
made again (`live_at_ceilings`, `live_tables`) when the C++ number is compiled. The
six lines are named in `recorded/NOT-YET-PRINTED-BY-CPP.txt`, which a test holds to
the recorded files and which is deleted when the comparison is made.

AND SINCE THEN no code writes the reference type `externref` (3.3;
gofractally/psibase#3420), in this crate alone: the C++ admission takes the type as
psizam's parser does. 559 recorded lines are this crate's word for it, each one
unit of the comparison (a module, or a module and its 14 mutations): 161 of
`recorded/ceilings.txt`, 237 of `mutations.txt`, 1 of `probes.txt`, 13 of
`spec.txt` and 147 of `structured.txt`. The tests wrote them from this crate's rule
(`PSINODE_ADMISSION_RECORD_RUST=1`); the C++ tool printed none of them, and the rows
above are of the comparison before. EACH MOVED FOR THE TYPE AND FOR NOTHING ELSE. The
322 lines of one module each now hold the one refusal, under both scopes: 60 of
those modules were admitted, and 262 were refused for something admission comes to
after it has read the type. Of the mutations, every judgment was listed under
admission as it was and as it is: 1,728 judgments of 864 inputs differ, in the 237
units whose lines moved and in no other, 174 of them admissions before and 1,554
refusals in other words, and every one of the 1,728 is now `externref not enabled`.
The 559 lines are named in `recorded/NOT-YET-PRINTED-BY-CPP.txt` after the six, and
are to be confirmed by every live test of `tests/admission_differential.rs` when the
C++ admission has the rule. UNTIL THEN "Disagreements left: none", below, is of the
two admissions without this rule: with it, this crate refuses what the C++ admits
wherever a module writes the type.

In addition:

- **Costs in full, not hashed**, for (c): both tools with `--costs` print every
  function's cost and measure; the outputs are byte-identical (1,381 files,
  181 admitted in `local` scope, 44,962 functions).
- The options table and the host function tables equal the C++ ones
  (`live_tables`), and `vmVersion` 0, 1, 2, 255 and the all-ceilings
  configuration agree on a minimal service.
- 89 of the 119 service modules at the top of the tokens build are admitted
  under the chain rule; the rest are test modules importing `psibase.*` or
  node-local functions.
- **No panic**: `recorded_mutations` runs the 209,860 mutations (and
  `recorded_*` everything else) in a debug build, with overflow checks, under
  `catch_unwind`; a panic would be a line no recorded result has.

**Disagreements left: none.**

Mutations are deterministic (SplitMix64 seeded by the seed module's hash and
the mutation's index; `tests/support/mod.rs` `mutate`): byte changes to
meaningful and to random values, bit flips, increments, truncation, insertion,
deletion, a copied run, and repeating, removing and moving a section. 2.8% of
the judgments of mutated inputs are admissions (11,610), so the costs of that
many mutated modules were compared as well, not only refusals.

## 7. Limit probes

`tests/support/mod.rs` `probes()`: 205 generated modules. For each limit, a
module just under, at and just over it, with the limit set low (so the module
is small) and, where a module of that size is cheap, at the default: counts of
types (also 4096/4097), imports, functions (also 20,000/20,001), globals,
exports, element segments, element items, data segments, data bytes; symbol
bytes for an export, an import and a custom section; type size; params;
results (also 16/17, and 8/9 v128); locals (also 2048/2049, 50,000, 1,000,000,
and a count that overflows 32 bits); local bytes by locals and by operands
(also 65,536/65,544 at the default); code bytes (also 1 MiB and 1 MiB + 1);
br_table (also 4096/4097); nesting by block, loop and if (also 1024/1025/5000);
block, loop and if parameters (also 16/17); branch-local pairs for a function
and for a module; mutable global bytes; table elements; pages (also
65,536/65,537); two memories; two tables; module bytes. Then constant
expressions (each admitted kind; `i32.add`, `i64.mul`, two values, a `nop`,
1,000 additions, `global.get` of a defined global), every proposal that is off
and each that is on, memory16 (17 probes), custom sections (10), and the
configurations that cannot be used.

Each probe says what it was built to get, and
`limit_probes_stand_where_they_were_built` checks that (202 probes), so a probe
that is refused for some other reason than its limit cannot pass unnoticed.

## 8. Not verified

- **Other configurations.** Bulk corpora ran under the defaults and under
  all-ceilings. Each limit was moved on its own by a probe. Arbitrary
  combinations of settings were not explored, and configurations above the
  ceilings were not (there the C++ may allocate what this crate does not, for
  example `lastWrite` sized to a function's locals; the verdicts should still
  be equal but nothing tested it).
- **`vmVersion` other than 0** on the corpora (only on one module): the
  version does not reach the parser, by reading.
- **The proposal switches in any other position** than `NativeVMOptions`'.
- **Another psizam commit.** The port is of `412cf0b`. A change to psizam's
  parser, to `PsizamPolicy.cpp`, to `VMOptions` or to the host function list is
  a change to this crate; the `live_*` tests are how to find out, and nothing
  runs them automatically.
- **x86-64 and Linux.** Everything ran on arm64 macOS with Apple clang 17.
  The C++ decision is integer logic and I expect no difference, but the UB of
  5.3 is exactly the kind of thing that could differ.
- **wasmtime itself.** Section 4 used the `wasmparser` crate, not the node's
  wasmtime fork; `VmAdmissionCorpus` (which needs the full build) was not run.
- **That the stack costs are what wasmtime should charge.** They are what the
  C++ computes; section 5.1 says why that number is sometimes too small.
- **Seven spec `.wast` files** did not convert (section 2), and text-only
  malformed modules have no binary.
- **Machine modules in `cargo test`.** `recorded_machine_modules` compares only
  when `PSINODE_ADMISSION_MODULES` is set; the modules are not in the
  repository. Their mutations are compared live only.
- **Performance.** Not measured beyond test times (the 420,000 judgments of
  `recorded_mutations` take about 2 s in a debug build).

## 9. Commands

All from `rust/node/psizam`.

```
# the crate's own tests: no C++ needed
perl -e 'alarm 900; exec @ARGV' cargo test -p psizam
perl -e 'alarm 900; exec @ARGV' cargo clippy -p psizam --all-targets -- -D warnings

# the C++ reference (needs psizam at the pinned commit, and psio, ucc, psitri,
# simdjson, boost, openssl headers: see the variables at the top of the script)
perl -e 'alarm 900; exec @ARGV' cpp-reference/build.sh
SANITIZE=1 SANITIZE_SKIP=enum perl -e 'alarm 900; exec @ARGV' cpp-reference/build.sh

# live comparison against the C++ tool; add PSINODE_ADMISSION_RECORD=1 to
# rewrite tests/data/recorded from what the C++ says
PSINODE_ADMISSION_REFERENCE=$PWD/cpp-reference/build/admission-reference \
PSINODE_ADMISSION_MODULES=<home>/psibase-cpp-reference:<home>/psizam-jit2-nan/tests/fuzz \
  perl -e 'alarm 1500; exec @ARGV' \
  cargo test --release -p psizam --test admission_differential -- --ignored live_ --nocapture

# one module, both sides, costs in full
cpp-reference/build/admission-reference --mode service --costs X.wasm
cargo run --release -p psizam --example admit -- --mode service --costs X.wasm

# after a change to psizam's instruction set
tools/gen_tables.py /path/to/psizam > src/tables.rs && cargo fmt -p psizam

# the record of differences with the WebAssembly validator
PSINODE_ADMISSION_RECORD=1 cargo test -p psizam --test admission_wasmparser_differences
```

The corpora were packed with `tools/pack.py DIR tests/data/NAME.pack` from
`gen_admission_corpus.py --seed 1 --count 0 --out DIR` and from
`wasm-tools json-from-wast` over the testsuite.
