# What the node program written in C++ lacks

There are two node programs, one written in Rust and one written in C++, and many services
have a Rust build and a C++ build. Until batch 33 (25 December 2026) a change of consensus
landed on `bytemaster/head` only with both. From batch 33 on a change lands when it is
built and tested on the Rust side (the Rust node program, the Rust builds of the services,
the Rust tools), and the C++ side follows, piece by piece.

This page is the one place that says, for this branch as it stands, what the node program
written in C++ and the C++ builds of the services do not have yet. It is changed in the
pull request that lands a piece on the Rust side first, and again in the one that lands
its twin. If this page and the code differ, the page is wrong: open an issue.

## On this branch now

The table lists each piece that is built and tested on the Rust side and that the node
program written in C++, or the C++ build of a service, does not have yet. It keeps each
piece whose twin has landed, with where it landed, and it names a piece that owes no twin
where a reader would look for one. A chain that uses a piece whose last column is empty
runs on the Rust node program alone.

How to read it:

- Every file and line was opened at commit `ac8461b222`, and a line's number is of that
  commit. A path without its folders is the path given in full earlier in the table.
- Native table 34 came after that commit (merge `2a1bdfbd3c`). What this page says of it was
  opened at `e6860c3895`, and it says so wherever a line's number is of that commit: in the
  rows "An account's code entries" and "A code row and a row of code entries are refused",
  and beside the list `lacking`. The runs named with that commit are of it too.
- Nothing was built and no test was run for this page. Where a row says what a run showed,
  it names the commit or the page that reports the run.
- "The builders' text" is `doc/consensus/claims-build.md`; its section 4.9 is its own list
  of what the C++ side has to do for the budget of a transaction's proofs.
- "Not marked" means: the test has none of the marks of the section "Tests on the C++ side
  that must fail meanwhile", and it is on neither list named there.
- The marks of the C++ test cases came after all of that, at `e8a1d55e67`. Where a row
  says "marked", the case and its issue are in the section "Test cases marked as known to
  fail".

| Piece | Rust side landed | What the C++ side lacks | Tests that fail there meanwhile | Issue | Twin landed |
|---|---|---|---|---|---|
| On a node applying a block, a callback's dropped failure leaves no abort marks | pull request 3335 (commit cede04f7ac) | nothing since its twin. In `libraries/psibase/native/src/TransactionContext.cpp` the four marks (`serviceAbort`, `abortError`, `aborting`, `firstAbort`) are set aside before the dropped run and put back on every way out by a guard, `AbortMarksAside`, declared before the `try` (`clearAltExecutionContexts` throws the timeout from inside the `catch`); `failIfAborting()` is called after `execCalledAction` inside the `try`; `atrace.error` is set for a callee that was told of an abort and returned | none. `CallbackAbortMarksTests` (`libraries/psibase/native/tests/`: the four cases of the Rust node's tests) was seen red, four cases of four, on the commit that adds it alone, and green with the change; a fifth case in `PsizamTests` tells "put back" from "cleared". Built with warnings denied and run on x86_64 Linux with the wasmtime backend only; not seen on another engine | gofractally/psibase#3326 | the pull request that adds this line (commit a715c4727b) |
| Code is stored compressed: one Brotli stream held to its stated size, counted once | commit 3b9362b100; the rule as a crate that the C++ side links, commit f0e73e2164 | nothing known in the code: it is built in the node program written in C++ (commit 01e6cd7189) and, by `NEXT.md`, that program's tests of stored code pass. The own tests of the tester written in C++ (`programs/psitest/tests/stored_block.cpp`, `index.cpp`) are not registered in a build with the Rust tester (`CMakeLists.txt:86-87`), so by `NEXT.md` its stored-block test in the new form has never been compiled. One recorded file of a join, which a test of that program writes (`doc/consensus/vectors/join-fallback.json`), and the captures of a running chain are of older forms and are to be taken again; the mark of each test that reads one says which form | one case of the entry `test_consensus-deltas`: "delta join: the fallback vector" (`libraries/net/test/test_delta_join.cpp`), marked. Four tests of the Rust node that read those files, each marked `#[should_panic]`: `the_fallback_case_both_nodes_run` (`rust/node/psinode/tests/delta_join.rs:1119`), `native_rows_decode_as_their_tables` (`rust/node/psinode-difftest/tests/chain.rs:198`), `captured_state_reads_back_and_hashes_to_the_signed_checksum` (`rust/node/psinode-native/tests/fixture_state.rs:233`), `blocks_signed_with_every_kind_of_key` (`rust/node/psinode-prover/tests/node_signatures.rs:104`) | gofractally/psibase#3275 (the rule: #2480, #3296) | |
| A claim names its checker's code by its id: the binding of code ids (native table 31) and the proof check by id, in the node | commit edbcb8dfcd, and the merges of that line up to 3ff87e91c2 | the whole rule. That program has no native table 31: its table numbers go from 30 to 33, with 31 and 32 named in a comment as reserved (`libraries/psibase/common/include/psibase/nativeTables.hpp:53-56`; the Rust library has 31 at `rust/psibase/src/native_tables.rs:66`), and no file of `libraries/psibase/native/src` or `libraries/psibase/native/include` names a code id. It reads the 8 bytes of a claim as an account: the service of the verify action is `claim.service` (`TransactionContext.cpp:520-524`), and the claims of a consensus are found by `codeKey(service)` (`libraries/psibase/native/src/NativeFunctions.cpp:364-367`). So it looks for an account of that number where the claim names code, and cannot check a claim made by id. By `NEXT.md` its `nativeRoot` differs from the Rust node program's from the second block on | `IndexBlockVectorsTests` (`libraries/psibase/native/tests/IndexBlockVectorsTests.cpp`, eight cases, of which three pass by `NEXT.md`): the five that fail are marked. Under the tester written in C++, every case that pushes a transaction signed by a key; those cases are on no list, and no comparison has run since the rule (`rust/node/psitest/compare.py:126-138` says both) | gofractally/psibase#3275 | |
| A service has a claim checked: `call` in the run mode `verify` | merge fa265b39c3 | the run mode. `callService` (`NativeFunctions.cpp:1713`) takes the flags none, rpc and callback; any other value fails with "Invalid call flags: " and the number (`NativeFunctions.cpp:1725-1734`). So `psibase::checkerAccepts` fails at its first question on that program | none in a build with the Rust tester, which every build runs. Under the tester written in C++, 32 cases: 3 of `psibase-tests.wasm`, 10 of `Transact-test.wasm`, 16 of `XSignup-test.wasm`, 3 of `XKeys-test.wasm`. Each is on the list `RUST_ONLY` (`compare.py:143-179`), with this issue's number in its reason (`CALL_VERIFY`, line 139). The count is of the list's lines, not of a run. On that program itself, seven cases of `programs/psinode/tests/test_ui_events.py`, which sign in under a key or as a guest under one: it answers POST `/login` and `/guest-login` with 500, and its log says "x-http::serve failed: Invalid call flags: 3" (a run of commit `3bff25265c` on an x86_64 Linux machine). Each of the seven is an entry of its own, marked `WILL_FAIL TRUE` (`programs/psinode/CMakeLists.txt`) and named in the section "Test cases marked as known to fail" | gofractally/psibase#3275 | |
| `setcode` holds and releases code by its id (`holdCode`, `releaseCode`) | commit 9a532ba321 (`packages/system/SetCode/service-rs/src/lib.rs:810`, `:842`) | both actions. The C++ declaration has `init`, `setCode`, `authCode`, `stageCode`, `unstageCode`, `setCodeStaged`, `setFlags`, `verifySeq`, `defaultVmVersion` and `setDefaultVmVersion`, and no other (`packages/system/SetCode/include/services/system/SetCode.hpp:244-254`) | two tests of `rust/psibase/tests/psio_twins.rs` (entry `rs-tests`), which hold the Rust declarations to the C++ ones: `rust_and_cpp_declare_the_same_services` (`:887`) and `rust_views_name_parameters_as_the_implementation_does` (`:968`), each marked `#[should_panic]` | gofractally/psibase#3275 | |
| The snapshot tools' validator finds a claim's checker by its code id | merge 2073d56ad5 has the Rust light validator's reading of a header's code; that the whole piece is in it was not checked | the C++ snapshot tools still name the checker by its account: the service of the verify action is `claim.service` in `programs/snapshot/LightValidator.hpp:354-357` and `:464-470`, and in `programs/snapshot/load-snapshot.cpp:361-369`. By `NEXT.md` the tester then answers "the claim names code this chain does not hold" | seven of the twelve cases with the tag `[snapshot-tools]` in `libraries/net/test/test_snapshot_tools.cpp` (entry `test_consensus-snapshot-tools`): marked, in a build with the Rust tester alone | gofractally/psibase#3275 | |
| The tester tells a test chain of a transaction its proof check refused | commit 333384b40f (its tests: commit 5a0f7bc611) | the tester written in C++ tells nobody. It hands `verifyProof` no block context to tell (`programs/psitest/main.cpp:2091`, and `:896`), and `verifyProof` tells of a failure only where it is given one (`libraries/psibase/native/src/BlockContext.cpp:1528-1529`) | none in a build with the Rust tester: the own tests of the tester written in C++ are not registered there (`CMakeLists.txt:86-87`) | gofractally/psibase#3275 | |
| The budget of a transaction's proofs, the node's half: the pair of native table 32, the count of a claim's run by the table of weights, one function that makes every check of a transaction before any run (the builders' text, 4.1 to 4.5) | merge 20d0f936fd; the count by weights and the one function, merge 439f1ff9d4 | the whole half. No native table 32 (`nativeTables.hpp:53-56`; the Rust library has it at `rust/psibase/src/native_tables.rs:71`), and no file of `libraries/psibase/native/src` or `libraries/psibase/native/include` names claim gas. What is to be built is listed in the builders' text, 4.9: the cost table through the engine's shim, held to `vectors/claim-gas-costs.json` and `vectors/claim-gas-unit.json`; the order of calls; the rules of a put of the pair; the one function, entered with nothing asked of the transaction before it. No recorded file runs a call to the node: none of the 47 modules of `vectors/claim-gas-unit.json` imports a function. So the charges of the node's calls (the member `node` of `vectors/claim-gas-costs.json`; the builders' text, 4.1, "The node's calls") are held by a test of the Rust node program alone (`a_claims_code_pays_for_its_calls_to_the_node`), and a second program held to the recorded files alone is not held to them. Mended: the C++ library's default `setup` is 1,000,000, as the Rust library's (`libraries/psibase/common/include/psibase/claims.hpp:259`, `rust/psibase/src/claims.rs:193`; commit 176e67f8ad, gofractally/psibase#3416). Still open: the tester's library signs under the default pair whatever the chain's row holds (`libraries/psibase/tester/src/tester.cpp:617-622`, `:656`) | none named: by the builders' text (4.9) that program has no test that reads either file yet | gofractally/psibase#3275 | |
| The code a claim names holds no float, no vector and no atomic operator (`doc/consensus/claims.md`, section 7) | commit 7a637ada3f, in merge 439f1ff9d4; the text made exact and cases added, merges 337448df09 and ac8461b222; externref, the custom sections and the run cases, merge eac7f4dec7 | not built. That program runs such code by its id, so a block with a claim whose code holds one is refused by the Rust node program and taken by the other (the builders' text, 4.9). `vectors/claim-code.json` has 117 cases for its test to read as the Rust one does (`admission_for_a_claim_follows_the_vectors`), 51 accepted and 66 refused; 16 of the refused are of the type externref, which admission refuses for every code, a service's as a claim's (gofractally/psibase#3420). `vectors/claim-code-run.json` has 81 cases of what a node then does with code a claim names, 53 accepted and 28 refused: the first 27 for the rule that nothing an author writes in a custom section reaches the compiler, the other 54 for code of the one-page profile. That program refuses no externref, hands its compiler the author's custom sections, reads no file of run cases, and asks its engine without a pool whatever its pool said, where the Rust node program asks it for a full pool alone and makes no second try (the builders' text, 4.9, the three entries that name the issue). A second need: compiled code stored before the rule is kept out. The Rust node program does it by a number in the key of everything it stores (`ARTIFACT_REVISION`, 2 with the rule, 3 with externref refused, 4 with the custom sections left out: `rust/node/psizam/src/engine/config.rs:635`); that program is to move the part of its own key that says what it admits, or begin with an empty store (the builders' text, 4.9) | none named | gofractally/psibase#3275 | |
| The C++ build of the services asks for no vector instructions | commit d71d942774, merge 8651eff935 | nothing owed by the Rust side: a change of the C++ build alone. The C++ build of `verify-br1` held vector types and operators through one compiler flag, which the rule of the row above refuses; the flag is dropped, and the rule is unchanged (the builders' text, 4.9). The merge says that the module alone was built without the flag and is admitted for a claim, and that the whole build was left to the build of that candidate: no result of it is written in the tree. A set of packages built before the change still holds the refused module | two cases that run in the build's tester (`t-psibase-tests`, `t-Transact-test`): each stores, as a second code for one key, a verifier built from its C++ source. Such a build is in no package, and it holds a float type, which the rule of the row above refuses as it refuses a vector (the issue's note of 27 December). Both are marked | gofractally/psibase#3410 | none owed |
| The limits for proofs: 8 pages where a chain wrote none and 512 at the most; the floor of the stack; limits held where they enter a state (a header, a state delta, a snapshot, the node's own state); a service does not write the consensus in office | commits 2e42c410a3, 0e67941f7f, 1d45af182d, 360de96406 and f4fdb51bed, in merge 439f1ff9d4 | WRITTEN, and still marked "WRITTEN, NOT COMPILED" by the tree's own comments: `WasmConfigRow::defaultFor` and `defaultProofPages = 8` (`nativeTables.hpp:314`, `:323-333`), which the C++ Transact asks where a boot ends (`packages/system/Transact/src/Transact.cpp:223-229`); `checkStackFloor` with the floors 48 and 24 (`libraries/psibase/native/include/psibase/PsizamPolicy.hpp:311-318`, `libraries/psibase/native/src/PsizamPolicy.cpp:184`), asked where a service writes a row of limits (`NativeFunctions.cpp:583-584`). NOT BUILT: that program's own readers of a missing row of limits for proofs still take 512 pages (`BlockContext.cpp:1146-1148`, `TransactionContext.cpp:510-511`), so the two programs differ on block 1 of every chain that wrote no row; the ceiling of 512 pages; the checks of a header's, a delta's and a snapshot's limits; the refusal of a put that changes the consensus in office (the builders' text, 4.9) | by commit 72c38c08ab, the three tests of that side that read the two recorded files written again with the 8 pages (`rust/node/psinode-native/tests/data/index-block-vectors.txt`, `doc/consensus/vectors/state-delta-reference.json`): `IndexBlockVectorsTests`, `StorageLayoutTests` (`libraries/psibase/native/tests/StorageLayoutTests.cpp`) and the index test of the tester written in C++ (`programs/psitest/tests/index.cpp`). Five cases of the first are marked; the other two tests are not | gofractally/psibase#3275 | |
| No limits allow a table larger than a slot of the engine's instance pool holds (65,536 elements); the limits for proofs allow a table of 8,192 elements at the most | commits 3babfaa1ae and 69fa52133e, in merge 439f1ff9d4 | the first number is WRITTEN and, by the builders' text (4.9), NOT COMPILED: `max_table_elements` in `vmOptionCeilings` is 65,536 where it was 1,048,576 (`PsizamPolicy.hpp:181`). Until it is compiled that program takes limits above a slot. The second, 8,192 for proofs, is NOT BUILT there. Six recorded lines of the admission's tests were set by hand to the Rust admission's word and are confirmed by nothing of the C++ side (`rust/node/psizam/tests/admission-data/recorded/NOT-YET-PRINTED-BY-CPP.txt`, which says what is run before it is deleted) | Two cases of `libraries/psibase/native/tests/VmLimitsTests.inc` are to be written again with the number: "A module at the ceilings that size an instance at once is stored and runs" (`:1243`) and the case after it (the builders' text, 4.9). The second fails where the number is compiled (the run of `e6860c3895` that gofractally/psibase#2599 reports) and is marked | gofractally/psibase#3399 | |
| The stated gas of a transaction's proofs is billed; a signer is answered the pair in force (the builders' text, 4.7 and 4.2) | merge 439f1ff9d4 | the C++ build of Transact bills no proof gas: it hands `useCpuSys` a 0 for it (`Transact.cpp:1481-1482`). It answers a signer the default pair whatever the chain's row holds, because it does not read native table 32 (`packages/system/Transact/include/services/system/Transact.hpp:687-703`). The C++ header of the billing service has the new action `cpu_proof_rate` and the third argument of `useCpuSys` (`packages/system/VirtualServer/service/cpp/include/services/system/VirtualServer.hpp:352`); the service itself has a Rust build only | none named | gofractally/psibase#3275 | |
| Billing keeps its price adjuster inside the billing service | merge 439f1ff9d4 | nothing found: the billing service has no C++ build. The C++ lines that came with it are a test helper (`Calls::peer`, 52 names: `packages/psibase_tests/include/services/test/Calls.hpp:69`), a test of the service count, and comments | none named | gofractally/psibase#3275 | none owed |
| A node remembers the run of a claim's pre-check that made a call, and a block takes the remembered run | merge 7cc6ce30d1 | no rule between nodes: it is a node's own shortcut under the budget (the builders' text, 4.5). That program has no such memory; whether it needs one is its own matter | none named | gofractally/psibase#3275 | none owed |
| Tail calls for code stored under code version 2 | merges 4844674487, 42a2fd6efe and b57674bdd1 | all of it (`doc/consensus/tail-calls.md`, section 10). That program knows code versions 0 and 1 and refuses any other (`PsizamPolicy.cpp:110-121`, `:128-130`), and its engine setting has tail calls off (`PsizamPolicy.hpp:365`). It cannot follow a chain from the first block that stores code of version 2. By the rule text (section 5) its limit of native stack for one entry is 128 MiB where the Rust node program's is 160; its own sources state the 256 MiB a thread maps (`libraries/psibase/native/include/psibase/WasmtimeHost.hpp:49`) | none named | gofractally/psibase#2260 | |
| The deployment root: the tree of native table 33, the root in every block's header, the check of a block's root | merges bad423371f, 7932d75784 and 85a18df9b2 | everything but the bytes. The C++ library packs and reads the header member (`libraries/psibase/common/include/psibase/block.hpp:547`, `:562`) and declares the table's number (`nativeTables.hpp:56`). No file of `libraries/psibase/native/src`, `libraries/psibase/native/include`, `programs/psinode` or `programs/psitest` names `deploymentRoot`: that program builds no tree, puts no root in a header and checks none. It starts a chain again (the row below), and a header of that chain has no root: the Rust node program refuses a header without one wherever it takes a header (`doc/consensus/deployment-directory.md`, section 2). Whether it follows a chain that the Rust node program makes is not shown: no run has put the two on one chain, and the section "What a listed piece means for whoever runs a node" holds for it | `IndexBlockVectorsTests` (as above: the recorded blocks have the root): five cases, marked. The index test of the tester written in C++ (`programs/psitest/tests/index.cpp`): not registered in a build with the Rust tester | gofractally/psibase#3374 | |
| An account's code entries: native table 34, `setcode`'s `setEntry` and `authEntry`, a site published by its entry | merges 1d090786ea and cdac000f85; the Files page's own publish, merge 0308fba1a0 (a page and a plugin: no twin owed) | the two actions, in the C++ declaration of `setcode`: it has neither (`SetCode.hpp:244-254`, the same lines at `e6860c3895`; the Rust service has them at `packages/system/SetCode/service-rs/src/lib.rs:935` and `:953`). NATIVE TABLE 34 IS THERE since merge 2a1bdfbd3c, as the Rust library has it (`rust/psibase/src/native_tables.rs:83`). The lines named from here on are of `e6860c3895`. It has the table's number, the row and its key (`nativeTables.hpp:63`, `:509-522`, `:492`) and the one check of a row's canonical form, `codeEntriesRowRefusal` (`libraries/psibase/common/src/nativeTables.cpp:60-88`). The check refuses, in this order and in the words that `doc/consensus/vectors/code-entries.json` states (`nativeTables.hpp:468-489`): bytes longer than the longest row, or not exactly a packed row; a key that is not the key of the row's account; an account whose primary is 0; a row with no entry; then, entry by entry, a kind 0, a hash of zeros, a kind not above the one before. It is made where a service puts a row (`verifyWriteConstrained`, `NativeFunctions.cpp:809-810`, through `verifyCodeEntriesRow`, `:693-697`) and of a row in a state delta (`verifyNativeRowOfDelta`, `:1146-1147`); a service's removal of a row is taken, and a delta's (`serviceWrittenNativeTable`, `:994-1001`). THAT PROGRAM STARTS A CHAIN AGAIN: `psinode_test_connect` passed, 4 tests, on an x86_64 Linux machine at `e6860c3895`. Before the merge it refused the row that `setcode::setEntry` puts at start-up, with "Unrecognized key in nativeConstrained" (a run on an x86-64 Linux machine at commit 4ec5ae1e08: 68 starts, one cause). The C++ tools do build the `setEntry` action that publishes a site (`libraries/psibase/common/src/siteFiles.cpp:410`) | the two tests of `psio_twins` named above, which wait for the declaration: marked. None is known of the table. On an x86_64 Linux machine at `e6860c3895` its tests passed (the entries `n-psibase-common-tests`, `PsizamTests` and `PsitriDatabaseTests`), and `HostApiConformanceTests` passed with each of its 162 cases compared, the case "native: code entries row format" among them: its list of the cases that are not compared is empty (`libraries/psibase/native/tests/HostApiConformanceTests.cpp:253-258`). Of the test entries that start a chain on that program (`psinode_test_...`, 34 entries at `programs/psinode/CMakeLists.txt:126-178`) `psinode_test_connect` passed there; the other 33 had not been run at that commit when this was written | gofractally/psibase#3374 | the table: merge 2a1bdfbd3c. The two actions of the C++ declaration: not yet |
| A code row and a row of code entries are refused for the accounts 0 to 255; a node's own damaged state is the store's failure | merges 7932d75784 and 85a18df9b2 | what `setcode`'s `setEntry` and `authEntry` refuse of such an account (`packages/system/SetCode/service-rs/src/lib.rs:942`, `:956`): the C++ declaration has neither action (the row above). Of the node's own refusals nothing is known to lack: both halves are there (lines of `e6860c3895`). The code row's: `verifyCodeRowAccount` (`NativeFunctions.cpp:389-408`, asked at `:439` and `:1113`) and the first block's refusal (`TransactionContext.cpp:392-395`). The entries', with table 34 since merge 2a1bdfbd3c: the check of the row above refuses a row of an account whose primary is 0, "CodeEntriesRow is of an account whose primary is 0, which is no account" (`libraries/psibase/common/src/nativeTables.cpp:72-73`, `nativeTables.hpp:476-477`), at a service's put and in a state delta (`NativeFunctions.cpp:809-810`, `:1146-1147`). `doc/consensus/vectors/code-entries.json` has rows of the accounts 0, 1 and 255, each refused, and of 256, taken; `PsizamTests` reads every row of the file as a service's put and `PsitriDatabaseTests` as a put record of a delta, and both passed on an x86_64 Linux machine at `e6860c3895`. The store's failure is about the tree, which that program does not have | none of its own | gofractally/psibase#3374, #3379, #3397 | the node's two refusals: the code row's with the Rust side's (commit 01862e9b86), the entries' in merge 2a1bdfbd3c |
| A Rust service asks `db` once for its own range, in each mode | commits 8d7a063350 and 2bab3555fe, merge 11338f8f1b; the eighteen stored test modules built again, commit e8b50d8d76 | the C++ service library keeps no such handle: it keeps up to sixteen handles for the length of one dispatch and asks `db` again in the next (`libraries/psibase/service/src/Table.cpp:24-37`, whose comment counts 47 handles left to a service; commit 8d7a063350 says the Rust library now leaves 44). No rule between nodes is in it: a service built with one library makes other calls than the same service built with the other. With the Rust library the gas an index event uses depends on its place in the block, alike on every node (commit 2bab3555fe says why) | none named | gofractally/psibase#3345 | |
| A sign-in ends when the account's keys change, when it is frozen and when it is paused | merge 217e45e727 | nothing known. AuthSig has both builds and the merge changes both (`packages/system/AuthSig/service-rs/src/lib.rs`, `packages/system/AuthSig/src/AuthSig.cpp`). The lookup of a request's sign-in is in RTransact, which has a C++ build only (`packages/system/Transact/src/RTransact.cpp`): no twin is owed for it | none in a build with the Rust tester. Under the tester written in C++, four cases of `Transact-test.wasm` on the list `RUST_ONLY`, for the cause of the row on `call` in the run mode `verify` (`compare.py:176-179`; they are among the 32 counted there) | gofractally/psibase#2817 | the same merge, for AuthSig |
| A service gives the payload of its WebSocket's close frame, checked where the send enters | merge 217e45e727 (the Rust half: `rust/node/psinode-native/src/socket.rs`, `rust/node/psinode-http/src/websocket.rs`) | nothing known: both halves came in the one merge, and it is a node's own matter, no block's verdict. The C++ half: `closePayloadRefusal` (`libraries/psibase/common/include/psibase/WebSocket.hpp:159`), the check where `socketSend` is entered (`NativeFunctions.cpp:2623`), the frame (`libraries/psibase_http/websocket.hpp:160`). Its unit test is `libraries/psibase/common/tests/close_payload.cpp`; this page knows of no run of it | none known | gofractally/psibase#2817 | the same merge |
| The node services' doors: who a request is at x-http, x-events, x-peers, x-signup and x-usage; a token's form read apart from its signature; CommonApi | merge 217e45e727 | none of it is a twin. These services have a C++ build only (`packages/local/XEvents`, `XHttp`, `XPeers`, `XSignup` and `XUsage` hold no Rust service), and both node programs run them | the node's Python tests of it (nine files of `programs/psinode/tests` that the merge changes) start a chain on the node program written in C++. Until merge 2a1bdfbd3c they failed for the cause the row "An account's code entries" names, before they reached what they test. Of the nine, `psinode_test_connect` passed on an x86_64 Linux machine at `e6860c3895`; the other eight had not been run at that commit when this was written | gofractally/psibase#2817 | none owed |
| An action of the key service says what changed, to the account and to its recovery partner | merge e1c8d10d99; the bytes of its vector files, commit 051f6667b2 (merge 4ec5ae1e08) | nothing known. AuthSig has both builds and the merge changes both. By commit 051f6667b2 the tests of the C++ build (`AuthSig-events-test`, `AuthSig-pql-test`) wrote the three files of `packages/system/AuthSig/test/vectors` from the running service on an x86-64 Linux machine, and the six Rust tests that read them lost their ignore | none known | gofractally/psibase#2599 (named by the commit of the bytes) | the same merge |
| The node's admin page states a claim by the checker's code id | commit 9a0055f091, merge e6b77b6878 | nothing: a page, and no twin is owed. It is listed so that a reader knows the page and the C++ tests of a sender read the same form of a claim | none | gofractally/psibase#3412 | none owed |
| A socket of the event service is closed when the token it is held to ends by itself: the account's sign-in number moved, the token expired, or the chain went on from another branch below the look at the token. x-events gives the node, with a socket's filters, THE END FILTER (a mask with `eventSpareBit` and no kind; the service and the type bit of the accounts service's event `AuthSeqMoved`, `user` the account, `from` the block after the look, `sub` the expiry in seconds). The hub takes it out of the filters and closes the socket: with 4401 `invalid_token` when a block that is the head carries that event for the account at or after `from` (nothing more of a block in progress that carries it, whatever is said of the socket meanwhile; the blocks kept are held the same way when the filters arrive) and when it has something to send past the expiry; with 1012 `branch switched` when the chain goes on from a branch whose first block is below `from`. The same filters under another end replace nothing and say nothing | commits 2306be32a5 and ed2754db9b (`rust/node/psinode-native/src/ui_events.rs`: `SignInEnd`, `branch_taken`; its tests are the seven of `ui_events::tests` after "THE END OF A SOCKET'S SIGN-IN") | the hub holds no socket to the end filter. `UiEventHub::subscribeNow` (`libraries/psibase/native/src/UiEvents.cpp`) drops it from a subscription (commit 4a13f2396c, not compiled when it was written), and nothing else reads it: no close when the number moves, none at a delivery past the expiry, none at a switch of branch. A token renewed alone gives the hub the same filters again, which `UiEventDispatcher::subscribe` takes as new: the socket is told `subscribed` again and is sent again what the block in progress has brought so far. What is in the services is the same on both programs: a token that is given up closes its sockets (x-events, `tokenRetired`), and a socket that stops being an account keeps no filter it made as that account | two cases of `programs/psinode/tests/test_ui_events.py`, each an entry of its own with `WILL_FAIL TRUE` (`programs/psinode/CMakeLists.txt`, written and not run by a build): `psinode_test_ui_events-test_replaced_key_closes_the_accounts_sockets_and_no_event_follows` and `psinode_test_ui_events-test_expired_token_ends_its_socket_at_the_next_delivery`. The first of the two signs in under a key, so today it stops at `/login`, for the cause of the row on `call` in the run mode `verify`. Eight more cases of the file are entries of their own, for that cause and for gofractally/psibase#3424 (the section "Test cases marked as known to fail"); the entry `psinode_test_ui_events` runs every other case of the file. No case plays a switch of branch on a node | gofractally/psibase#3381 | |

Not in the table, because neither side has it: gofractally/psibase#3406 (two default
database handles). Nothing in the tree names it yet.

What is being built ahead of this branch, with what the C++ side lacks there, is in
`NEXT.md` on the branch `bytemaster/next`.

## What a listed piece means for whoever runs a node

- Build against the Rust node program. A chain that uses a listed piece runs on it alone.
- The node program written in C++ cannot follow a chain from the first block that uses a
  listed piece: it refuses the block or computes another state. The two kinds of node are
  not run in one network on such a chain until the piece's twin has landed.
- A chain that uses none of the listed pieces is followed by both, as before.
- On this tree no chain is of that last kind: every block's header has the deployment
  root, which the node program written in C++ neither makes nor checks. The start of a
  chain writes rows of native table 34, which that program has since merge `2a1bdfbd3c`, so
  it no longer refuses them: it starts a chain of its own again (`psinode_test_connect`
  passed on an x86_64 Linux machine at `e6860c3895`), with headers that have no root.
  Whether it follows a chain that the Rust node program makes is not shown: no run has put
  the two kinds of node on one chain of this tree, and the second point above holds until
  the twins land.

## Tests on the C++ side that must fail meanwhile

A test of the C++ side that cannot pass until a twin lands is not deleted and not skipped.
It stays in the build and in every run, marked as expected to fail, with the issue's
number beside the mark:

- a case of a Catch2 test program: the tag `[!shouldfail]`;
- a whole entry of the test set: the property `WILL_FAIL TRUE` where the entry is
  registered.

Both marks turn a pass into a failure. So when the twin lands, the test goes red until
its mark is taken out, and no mark outlives its reason. Each marked test is named on
this page, in the table of the section "Test cases marked as known to fail", with the
kind of its mark: a case of a Catch2 program, and an entry of the test set. Ten entries of
the C++ side have `WILL_FAIL TRUE` (gofractally/psibase#3381, #3275 and #3424).

A Rust test has neither of those marks. One that waits has the attribute
`#[should_panic(expected = "...")]`, with the issue's number in the comment above it. It
means: the test waits for the C++ side (a declaration, or a file that side writes) or for
a stored capture to be taken again. `expected` is a part of the failure's own words that
names that cause, so a failure in other words is red, and a pass is red: the mark is
taken out then. Marked so:

- `rust/node/psinode/tests/delta_join.rs`: `the_fallback_case_both_nodes_run`;
- `rust/node/psinode-difftest/tests/chain.rs`: `native_rows_decode_as_their_tables`;
- `rust/node/psinode-native/tests/fixture_state.rs`:
  `captured_state_reads_back_and_hashes_to_the_signed_checksum`;
- `rust/node/psinode-prover/tests/node_signatures.rs`: `blocks_signed_with_every_kind_of_key`;
- `rust/psibase/tests/psio_twins.rs`: `rust_and_cpp_declare_the_same_services` and
  `rust_views_name_parameters_as_the_implementation_does`.

The tree has two more ways to say that a case is expected to fail, each for a case that
neither mark above fits:

- the list `lacking` of the host conformance test
  (`libraries/psibase/native/tests/HostApiConformanceTests.cpp:253-258` at `e6860c3895`):
  the cases of a rule the node program written in C++ does not have yet. Such a case must
  end otherwise than recorded, and the test fails when it ends as recorded, so a name
  leaves the list in the commit that builds its rule. The list is empty now: its one name,
  the case "native: code entries row format", left it with native table 34 (merge
  `2a1bdfbd3c`), and every case is compared;
- the list `RUST_ONLY` of the run that compares the two testers
  (`rust/node/psitest/compare.py:142-201`): the cases that pass under the Rust tester and
  not under the tester written in C++. The tag `[!shouldfail]` is not the mark for them:
  it would turn their pass under the Rust tester, which every build runs, into a failure
  (`packages/psibase_tests/test/test_checker_accepts.cpp:21-23`). Beside the 32 cases of
  the table above the list holds 21 for two older reasons that are no rows of it: the
  vault of the tester written in C++ has no passkeys (15 cases), and the node program
  written in C++ takes no reply that is a file of the store (6 cases).

### Each test that fails meanwhile, and its mark at this commit

Sixteen C++ test cases have the tag `[!shouldfail]`, and twelve entries have
`WILL_FAIL TRUE`: the section "Test cases marked as known to fail" names each, with its
mark. Ten of the entries are of the node program written in C++, in the last three rows of
the table below (gofractally/psibase#3381, #3275 and #3424). The eleventh is a test of the
Rust node's UI events (`rust/CMakeLists.txt`, gofractally/psibase#2423). It is no part of
what this page is about, and is named in that section so that every mark of its kind is
held to a row. The twelfth is the entry that hands the same modules to both admissions and
compares the answers (`rust/CMakeLists.txt`, gofractally/psibase#3420), in the row before
those three.

| Fails | Where | Cause | Mark |
|---|---|---|---|
| The test entries that start a chain on the node program written in C++: NOT KNOWN TO FAIL NOW. `psinode_test_connect` passes (4 tests, on an x86_64 Linux machine at `e6860c3895`); the other 33 had not been run at that commit when this was written | the entries `psinode_test_...` of `programs/psinode/CMakeLists.txt` (34 entries, `:126-178`) | until merge 2a1bdfbd3c, no table 34: the start's `setEntry` was refused. That cause is gone. Whether another stops one of the 33 was not shown then. `psinode_test_ui_events` has been seen red since, for the causes of the last two rows (a run of `3bff25265c` on an x86_64 Linux machine: 36 tests, 7 errors, 1 failure); those eight cases are entries of their own now | NOT MARKED |
| `IndexBlockVectorsTests`, five of eight cases | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp`; its entry at `libraries/psibase/native/tests/CMakeLists.txt:301` | no deployment root; no table 31; the 8 pages of the limits for proofs | `[!shouldfail]`, each of the five |
| `StorageLayoutTests`: NOT KNOWN TO FAIL NOW. Commit 72c38c08ab named it. It is not among the six entries that were red of the 93 C++ entries run at `e6860c3895` on an x86_64 Linux machine (gofractally/psibase#2599) | `libraries/psibase/native/tests/StorageLayoutTests.cpp` | the 8 pages of the limits for proofs, for a chain that wrote no row | NOT MARKED |
| `test_consensus-deltas`, one case | "delta join: the fallback vector", `libraries/net/test/test_delta_join.cpp` | a stored file of the older form of a code row | `[!shouldfail]` |
| `test_consensus-snapshot-tools`, seven cases | seven of the twelve `[snapshot-tools]` cases of `libraries/net/test/test_snapshot_tools.cpp` | the snapshot tools name a checker by account | `[!shouldfail]`, in a build with the Rust tester alone |
| `VmLimitsTests`, one case | "A module too large for an instance-pool slot is loaded from the artifact store after a restart", `libraries/psibase/native/tests/VmLimitsTests.inc` | the case builds a module "too large for a slot" at the ceiling of a table, which is a slot's length now | `[!shouldfail]` |
| `t-psibase-tests`, one case; `t-Transact-test`, one case | "auth-sig: a claim must name the verifier stored with the account's key", `packages/psibase_tests/test/test_verifier_keys.cpp`; "Test push_transaction: two claims that name two codes", `packages/system/Transact/test/Transact-test.cpp` | each stores a verifier built from its C++ source, which holds a float type | `[!shouldfail]` |
| The index test of the tester written in C++ | `programs/psitest/tests/index.cpp` | no deployment root; the 8 pages | not registered in a build with the Rust tester, so it does not run there; no mark |
| 32 cases under the tester written in C++ | `rust/node/psitest/compare.py:143-179` | no run mode `verify` of `call` | on the list `RUST_ONLY`; they pass under the Rust tester, which every build runs |
| `the_fallback_case_both_nodes_run` | `rust/node/psinode/tests/delta_join.rs:1119` | a recorded file of the older form of a code row | `#[should_panic]` (merge 1b05a5a655, as the five below) |
| `native_rows_decode_as_their_tables` | `rust/node/psinode-difftest/tests/chain.rs:198` | a capture of an older form | `#[should_panic]` |
| `captured_state_reads_back_and_hashes_to_the_signed_checksum` | `rust/node/psinode-native/tests/fixture_state.rs:233` | a capture of an older form | `#[should_panic]` |
| `blocks_signed_with_every_kind_of_key` | `rust/node/psinode-prover/tests/node_signatures.rs:104` | a recording of an older form | `#[should_panic]` |
| `rust_and_cpp_declare_the_same_services`, `rust_views_name_parameters_as_the_implementation_does` | `rust/psibase/tests/psio_twins.rs:887`, `:968` | the C++ `setcode` lacks `authEntry`, `holdCode`, `releaseCode`, `setEntry` | `#[should_panic]` |
| `rust-node-admission-live`, six of its nine cases (run on an x86_64 Linux machine at `4d35f6fe16`) | the tests named `live_` of `rust/node/psizam/tests/admission_differential.rs`, one entry in `rust/CMakeLists.txt` | the C++ admission refuses no `externref`: the two verdicts differ for every module that names the type, and the words of the refusal for others (gofractally/psibase#3420) | `WILL_FAIL TRUE` |
| `psinode_test_ui_events-test_replaced_key_closes_the_accounts_sockets_and_no_event_follows`, `psinode_test_ui_events-test_expired_token_ends_its_socket_at_the_next_delivery` | two cases of `programs/psinode/tests/test_ui_events.py`, an entry each in `programs/psinode/CMakeLists.txt` | the event hub of the node program written in C++ holds no socket to the end of its sign-in (gofractally/psibase#3381) | `WILL_FAIL TRUE`, each of the two |
| `psinode_test_ui_events-` with each of `test_guests_cookie_or_header_at_the_handshake_is_nobody`, `test_a_guest_made_nobody_keeps_no_filter_on_a_node_that_answers_the_identified`, `test_query_on_a_socket_whose_token_has_ended_closes_it`, `test_subscribe_on_a_socket_whose_token_has_ended_closes_it`, `test_token_message_the_node_does_not_take_closes_with_invalid_token`, `test_a_socket_made_nobody_keeps_no_filter_of_the_account_it_was`, `test_a_socket_made_another_account_keeps_no_filter_of_the_account_it_was` | seven cases of `programs/psinode/tests/test_ui_events.py` that sign in under a key, or as a guest under one; an entry each in `programs/psinode/CMakeLists.txt` | no run mode `verify` of `call`: the node program written in C++ answers POST `/login` and `/guest-login` with 500 (gofractally/psibase#3275; a run of `3bff25265c` on an x86_64 Linux machine) | `WILL_FAIL TRUE`, each of the seven |
| `psinode_test_ui_events-test_query_with_a_token_the_node_does_not_take_is_answered_401` | one case of `programs/psinode/tests/test_ui_events.py`, an entry in `programs/psinode/CMakeLists.txt` | no node program answers `/common/whoami` to a query over the events socket: `HttpServer::serve` alone answers that path (`packages/system/HttpServer/src/HttpServer.cpp`), and the case's query for it, which brings no token, is answered 404 where the case expects 200 (the same run). The case fails the same way on the Rust node program, where no entry runs it: the entries of `rust/CMakeLists.txt` name their cases, and none names this one. The open half "whoami" of gofractally/psibase#3424 | `WILL_FAIL TRUE` |

The first and the third row carry no mark and need none while nothing of theirs is known
to fail: an entry or a case found red is marked then. The rows that say `[!shouldfail]`
are written out case by case in the next section.

### Test cases marked as known to fail

Sixteen cases of six C++ test programs fail on this branch by plan, and each has its mark
in the source: the tag `[!shouldfail]`, and directly above the case a comment of at most
four lines that begins `// KNOWN TO FAIL`, names the issue the case waits for, and ends
"Take this mark out in the commit that lands it: the case then passes and the mark makes
it fail." The marks were written at `e8a1d55e67`, by reading: the cases and their causes
are those of the run of `e6860c3895` on an x86_64 Linux machine that gofractally/psibase#2599
reports. No program with a mark had been compiled or run when this was written.

Twelve entries of the test set are marked the other way, and are the last twelve rows of
the table: the property `WILL_FAIL TRUE`, given by a `set_tests_properties` command, and
directly above that command the same comment with the sign of a CMake file,
`# KNOWN TO FAIL, gofractally/psibase#N: ...`, of at most four lines and with the same
last sentence. Ten are entries of the node program written in C++
(`programs/psinode/CMakeLists.txt`): one for each of ten cases of
`programs/psinode/tests/test_ui_events.py`, named from three lists, a list an issue, each
by a `foreach` of its own. Two wait for gofractally/psibase#3381: the event hub of that
program holds no socket to the end of its sign-in. Seven wait for gofractally/psibase#3275:
they sign in under a key, or as a guest under one, and that program answers POST `/login`
and `/guest-login` with 500, because it does not take `call` in the run mode `verify`. One
waits for gofractally/psibase#3424: no node program answers `/common/whoami` to a query
over the events socket, so the case fails on the Rust node program too, where no entry
runs it. The eight of the last two issues were seen red in a run of commit `3bff25265c` on
an x86_64 Linux machine; the CMake file had not been configured with their marks when this
was written. The other two are the Rust node's (`rust/CMakeLists.txt`): one for which the
C++ side owes nothing, and `rust-node-admission-live`, which compares the Rust node's
admission with the C++ one and fails while the C++ one refuses no `externref`. The column
"Mark" says which kind a row is of.

What the tag does, by the code of Catch2 3.16.1, the pin of `external/Catch2`
(`src/catch2/internal/catch_run_context.cpp`, `src/catch2/catch_session.cpp`):

- While a marked case fails, its program ends with 0. The last two lines of the run count
  the case and its failed checks as "failed as expected"; "All tests passed" is not
  written. The failed checks are printed where they happen, as before.
- A marked case that passes is counted as failed: the program ends with 42, and the last
  lines count one failed case with no failed check of its own. So the mark is taken out
  in the commit that lands what the case waited for.
- A case without the mark fails its program as ever.
- Inside a marked case every failed check is counted as expected, a new one as much as the
  known ones. What shows a new one is the count of checks "failed as expected" in the
  last line of the run: a run is held to that number too.

What the property does, by CMake's text on `WILL_FAIL` (nothing was configured or run for
this): the entry passes while its command ends with another code than 0, and fails when
the command ends with 0. So here too the mark is taken out in the commit that lands what
the entry waited for. An entry that runs out of its time fails with the mark as without.

| Program | File | Case | Issue | Mark |
|---|---|---|---|---|
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry the reference of the head's delta` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry the events databases of index threads 1 to 3` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry an events database that alone has rows` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `a snapshot file brings no row of the node's own database but the data of its blocks` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `a load that fails leaves the place of the database as it found it` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools count the producers that signed a state` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the loader of a snapshot file holds the headers of a change of consensus to L5 and L6` | gofractally/psibase#3275 | `[!shouldfail]` |
| `test_consensus-deltas` | `libraries/net/test/test_delta_join.cpp` | `delta join: the fallback vector` | gofractally/psibase#3275 | `[!shouldfail]` |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `The blocks the Rust node recorded are produced here byte for byte` | gofractally/psibase#3374, #3275 | `[!shouldfail]` |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A node that applies the recorded blocks holds what the file says` | gofractally/psibase#3374, #3275 | `[!shouldfail]` |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A block that is not the chain's is not indexed` | gofractally/psibase#3374, #3275 | `[!shouldfail]` |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A block without an index request removes the erased rows of failed events` | gofractally/psibase#3374, #3275 | `[!shouldfail]` |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A node that follows holds a block to its record of failed events at the join` | gofractally/psibase#3374, #3275 | `[!shouldfail]` |
| `VmLimitsTests` | `libraries/psibase/native/tests/VmLimitsTests.inc` | `A module too large for an instance-pool slot is loaded from the artifact store after a restart` | gofractally/psibase#3399 | `[!shouldfail]` |
| `t-psibase-tests` | `packages/psibase_tests/test/test_verifier_keys.cpp` | `auth-sig: a claim must name the verifier stored with the account's key` | gofractally/psibase#3410 | `[!shouldfail]` |
| `t-Transact-test` | `packages/system/Transact/test/Transact-test.cpp` | `Test push_transaction: two claims that name two codes` | gofractally/psibase#3410 | `[!shouldfail]` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_replaced_key_closes_the_accounts_sockets_and_no_event_follows` | gofractally/psibase#3381 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_expired_token_ends_its_socket_at_the_next_delivery` | gofractally/psibase#3381 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_guests_cookie_or_header_at_the_handshake_is_nobody` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_a_guest_made_nobody_keeps_no_filter_on_a_node_that_answers_the_identified` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_query_on_a_socket_whose_token_has_ended_closes_it` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_subscribe_on_a_socket_whose_token_has_ended_closes_it` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_token_message_the_node_does_not_take_closes_with_invalid_token` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_a_socket_made_nobody_keeps_no_filter_of_the_account_it_was` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_a_socket_made_another_account_keeps_no_filter_of_the_account_it_was` | gofractally/psibase#3275 | `WILL_FAIL TRUE` |
| `psinode` | `programs/psinode/CMakeLists.txt` | `psinode_test_ui_events-test_query_with_a_token_the_node_does_not_take_is_answered_401` | gofractally/psibase#3424 | `WILL_FAIL TRUE` |
| `psinode-rs` | `rust/CMakeLists.txt` | `rust-node-ui-events-test_first_subscriber_reads_again_once` | gofractally/psibase#2423 | `WILL_FAIL TRUE` |
| `psizam` | `rust/CMakeLists.txt` | `rust-node-admission-live` | gofractally/psibase#3420 | `WILL_FAIL TRUE` |

What each waits for:

- The seven of `test_consensus-snapshot-tools`: the C++ snapshot tools naming a claim's
  checker by its code id (the row of the first table on the snapshot tools' validator).
  By reading, they wait for gofractally/psibase#3410 after that: the chains of
  `test_consensus` store the verifiers built from C++ source (`makeBoot`,
  `libraries/net/test/test_util.cpp`), and a claim may not name code that holds a float
  type.
- The case of `test_consensus-deltas`: `doc/consensus/vectors/join-fallback.json` written
  again by a build of this tree. The file has code rows of the form before code was stored
  compressed.
- The five of `IndexBlockVectorsTests`: the deployment root, native table 31 and the 8
  pages of the limits for proofs in the node program written in C++ (the rows of the
  first table that name the test).
- The case of `VmLimitsTests`: the case written again with the ceiling of a table at
  65,536. It builds a module "too large for a slot" at the ceiling, and the ceiling is a
  slot's length now.
- The cases of `t-psibase-tests` and `t-Transact-test`: a verifier built from its C++
  source that holds no float type. Each case stores such a build as a second code for one
  key, and by the issue the node refuses a claim that names it, "the type f64: a claim's
  code may hold none".
- The two entries of `psinode_test_ui_events` for gofractally/psibase#3381: the event hub
  of the node program written in C++ holding a socket to the end of its sign-in (the row
  of the first table on the sockets of the event service). The first of the two signs in
  under a key, so it waits for the next point too: today it stops at `/login`.
- The seven entries of `psinode_test_ui_events` for gofractally/psibase#3275: the node
  program written in C++ taking `call` in the run mode `verify` (the row of the first
  table on it), so that it answers a sign-in under a key, an account's at `/login` and a
  guest's at `/guest-login`.
- The entry of `psinode_test_ui_events` for gofractally/psibase#3424: a node answering
  `/common/whoami` to a query over the events socket. Today `HttpServer::serve` alone
  answers that path (`packages/system/HttpServer/src/HttpServer.cpp`), on both node
  programs: the case fails on the Rust node program too, where no entry runs it.
- The entry of the Rust node: events written as they are emitted, and not while nobody
  wants them, so that a first subscriber is told to read again (the comment above the
  entry in `rust/CMakeLists.txt`).

Where the tag alone did not fit:

- THE SEVEN OF `test_snapshot_tools.cpp` RUN THE TOOLS IN THE BUILD'S TESTER
  (`libraries/net/test/CMakeLists.txt`, `PSIBASE_PSITEST_EXECUTABLE`). They fail in the Rust
  tester. In the tester written in C++ they pass, by reading and by no run: it runs the
  account the tools name (`testerRunAction`, `programs/psitest/main.cpp`). The tag would
  turn that pass into a failure, which is why `test_checker_accepts.cpp` does not use it.
  So these seven have the tag through the macro `KNOWN_TO_FAIL_ON_THE_RUST_TESTER` of
  that file: the tag in a build with the Rust tester (`PSIBASE_TESTER_IS_RUST`, set by the
  same `CMakeLists.txt`), nothing in a build with the other. It goes by the build's
  tester, whatever `PSITEST_EXECUTABLE` names when the program is run.
- THE CASE OF `t-Transact-test` WAS A SECTION of the case "Test push_transaction": "Two
  claims that name two codes: the code a key service holds stays, the other goes". Catch2
  has the tag for a case and none for a section, and a tag on the whole case would let
  its other sections fail unseen. The section stands, with no line changed, in a case of
  its own with that case's set-up; a note in "Test push_transaction" says where it stood.
- THE TWO `t-` CASES RUN IN THE BUILD'S TESTER TOO, and one test module is run by both
  testers in the run that compares them, so their tag cannot go by the tester. It is right
  under both now. Under the Rust tester they fail for gofractally/psibase#3410. Under the
  tester written in C++ they fail too, by reading and by no run: that program reads a
  claim's 8 bytes as an account and takes no transaction signed by a key
  (`rust/node/psitest/compare.py`, the comment above `CALL_VERIFY`). The tag becomes wrong
  there on the day that program takes a claim by its code id and still runs code with a
  float type. Neither case is on a list of `compare.py`, and no line of it changes. That
  run reads Catch2's XML report, in which a marked case that fails as known has
  `OverallResult success="true"`: `compare.py` writes "pass" for it under each tester, and
  "fail" on the day it passes. The text of the two reports is compared as before.

To list them: `git grep -n '// KNOWN TO FAIL,' -- '*.cpp' '*.inc'` gives the first line of
each mark's comment, with its issue: sixteen lines. `git grep -n '!shouldfail' -- '*.cpp'
'*.inc'` gives the nine tags written out, the macro's definition and the comment of
`test_checker_accepts.cpp`; `git grep -n KNOWN_TO_FAIL_ON` gives the macro and its seven.
`git grep -n WILL_FAIL -- '*CMakeLists.txt'` gives the five commands that mark the twelve
entries, and `git grep -n '# KNOWN TO FAIL,' -- '*CMakeLists.txt'` their comments.
`tools/check-known-failures.py` prints the twenty-eight by name, each with its kind, and fails
where the table above and the marks differ: a mark without a row, a row without a mark,
other issues, the other kind, a mark without its comment. It reads `WILL_FAIL` in every
CMake file of the tree, and fails too where the word is written in a way it does not read:
anything but `set_tests_properties(<names> PROPERTIES ... WILL_FAIL TRUE)`, or a name whose
`foreach` goes over values the file does not write out. A mark the tool does not see would
stay after its mend. It is run by hand; no test entry runs it yet. By Catch2's code
a program runs its marked cases alone when it is given the tag:
`IndexBlockVectorsTests "[!shouldfail]"`.

A commit that changes a consensus path on one side only says so on a line of its message,
`Consensus-twin: none, <why>`, as `tools/check-consensus-twins.py` asks; "the twin
follows" with the issue's number is a reason.

## A network of both kinds of node

A run of one network with both kinds of node is part of a landing only while nothing is
listed above. It was last owed for batches 30 to 33 and is tracked in
gofractally/psibase#2599; when it has been run on this branch, its date and the commit it
ran on are written here.

| Run on | Commit | What ran | Result |
|---|---|---|---|
| (owed) | | | |
