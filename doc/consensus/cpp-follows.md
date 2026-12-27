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
- The last four rows (the two database handles a service starts with,
  gofractally/psibase#3406, and the table of failed events in the write-only database) were
  opened at commit `bbc4ce72fd`, and a line's number in them is of that commit.

| Piece | Rust side landed | What the C++ side lacks | Tests that fail there meanwhile | Issue | Twin landed |
|---|---|---|---|---|---|
| On a node applying a block, a callback's dropped failure leaves no abort marks | pull request 3335 (commit cede04f7ac) | nothing since its twin. In `libraries/psibase/native/src/TransactionContext.cpp` the four marks (`serviceAbort`, `abortError`, `aborting`, `firstAbort`) are set aside before the dropped run and put back on every way out by a guard, `AbortMarksAside`, declared before the `try` (`clearAltExecutionContexts` throws the timeout from inside the `catch`); `failIfAborting()` is called after `execCalledAction` inside the `try`; `atrace.error` is set for a callee that was told of an abort and returned | none. `CallbackAbortMarksTests` (`libraries/psibase/native/tests/`: the four cases of the Rust node's tests) was seen red, four cases of four, on the commit that adds it alone, and green with the change; a fifth case in `PsizamTests` tells "put back" from "cleared". Built with warnings denied and run on x86_64 Linux with the wasmtime backend only; not seen on another engine | gofractally/psibase#3326 | the pull request that adds this line (commit a715c4727b) |
| Code is stored compressed: one Brotli stream held to its stated size, counted once | commit 3b9362b100; the rule as a crate that the C++ side links, commit f0e73e2164 | nothing known in the code: it is built in the node program written in C++ (commit 01e6cd7189) and, by `NEXT.md`, that program's tests of stored code pass. The own tests of the tester written in C++ (`programs/psitest/tests/stored_block.cpp`, `index.cpp`) are not registered in a build with the Rust tester (`CMakeLists.txt:86-87`), so by `NEXT.md` its stored-block test in the new form has never been compiled. One recorded file of a join, which a test of that program writes (`doc/consensus/vectors/join-fallback.json`), and the captures of a running chain are of older forms and are to be taken again; the mark of each test that reads one says which form | one case of the entry `test_consensus-deltas`: "delta join: the fallback vector" (`libraries/net/test/test_delta_join.cpp`), marked. Four tests of the Rust node that read those files, each marked `#[should_panic]`: `the_fallback_case_both_nodes_run` (`rust/node/psinode/tests/delta_join.rs:1120`), `native_rows_decode_as_their_tables` (`rust/node/psinode-difftest/tests/chain.rs:207`), `captured_state_reads_back_and_hashes_to_the_signed_checksum` (`rust/node/psinode-native/tests/fixture_state.rs:233`), `blocks_signed_with_every_kind_of_key` (`rust/node/psinode-prover/tests/node_signatures.rs:107`) | gofractally/psibase#3275 (the rule: #2480, #3296) | |
| A claim names its checker's code by its id: the binding of code ids (native table 31) and the proof check by id, in the node | commit edbcb8dfcd, and the merges of that line up to 3ff87e91c2 | the whole rule. That program has no native table 31: its table numbers go from 30 to 33, with 31 and 32 named in a comment as reserved (`libraries/psibase/common/include/psibase/nativeTables.hpp:53-56`; the Rust library has 31 at `rust/psibase/src/native_tables.rs:66`), and no file of `libraries/psibase/native/src` or `libraries/psibase/native/include` names a code id. It reads the 8 bytes of a claim as an account: the service of the verify action is `claim.service` (`TransactionContext.cpp:520-524`), and the claims of a consensus are found by `codeKey(service)` (`libraries/psibase/native/src/NativeFunctions.cpp:364-367`). So it looks for an account of that number where the claim names code, and cannot check a claim made by id. By `NEXT.md` its `nativeRoot` differs from the Rust node program's from the second block on | `IndexBlockVectorsTests` (`libraries/psibase/native/tests/IndexBlockVectorsTests.cpp`, eight cases, of which three pass by `NEXT.md`): the five that fail are marked. Under the tester written in C++, every case that pushes a transaction signed by a key; those cases are on no list, and no comparison has run since the rule (`rust/node/psitest/compare.py:126-138` says both) | gofractally/psibase#3275 | |
| A service has a claim checked: `call` in the run mode `verify` | merge fa265b39c3 | the run mode. `callService` (`NativeFunctions.cpp:1713`) takes the flags none, rpc and callback; any other value fails with "Invalid call flags: " and the number (`NativeFunctions.cpp:1725-1734`). So `psibase::checkerAccepts` fails at its first question on that program | none in a build with the Rust tester, which every build runs. Under the tester written in C++, 32 cases: 3 of `psibase-tests.wasm`, 10 of `Transact-test.wasm`, 16 of `XSignup-test.wasm`, 3 of `XKeys-test.wasm`. Each is on the list `RUST_ONLY` (`compare.py:143-179`), with this issue's number in its reason (`CALL_VERIFY`, line 139). The count is of the list's lines, not of a run | gofractally/psibase#3275 | |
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
| A Rust service asks `db` once for its own range, in each mode | commits 8d7a063350 and 2bab3555fe, merge 11338f8f1b; the eighteen stored test modules built again, commit e8b50d8d76 | the C++ service library keeps no such handle: it keeps up to sixteen handles for the length of one dispatch and asks `db` again in the next (`libraries/psibase/service/src/Table.cpp:24-37`, whose comment counts 47 handles left to a service; commit 8d7a063350 says the Rust library now leaves 44). No rule between nodes is in it: a service built with one library makes other calls than the same service built with the other. With the Rust library the gas an index event uses depends on its place in the block, alike on every node (commit 2bab3555fe says why). REPLACED ON THIS BRANCH by the two handles a service starts with (gofractally/psibase#3406, under the table): the Rust library keeps no handle for its own range any more, opens a service's own rows from handle 0 with nobody asked, and leaves a service 45 | none named | gofractally/psibase#3345 | |
| A sign-in ends when the account's keys change, when it is frozen and when it is paused | merge 217e45e727 | nothing known. AuthSig has both builds and the merge changes both (`packages/system/AuthSig/service-rs/src/lib.rs`, `packages/system/AuthSig/src/AuthSig.cpp`). The lookup of a request's sign-in is in RTransact, which has a C++ build only (`packages/system/Transact/src/RTransact.cpp`): no twin is owed for it | none in a build with the Rust tester. Under the tester written in C++, four cases of `Transact-test.wasm` on the list `RUST_ONLY`, for the cause of the row on `call` in the run mode `verify` (`compare.py:176-179`; they are among the 32 counted there) | gofractally/psibase#2817 | the same merge, for AuthSig |
| A service gives the payload of its WebSocket's close frame, checked where the send enters | merge 217e45e727 (the Rust half: `rust/node/psinode-native/src/socket.rs`, `rust/node/psinode-http/src/websocket.rs`) | nothing known: both halves came in the one merge, and it is a node's own matter, no block's verdict. The C++ half: `closePayloadRefusal` (`libraries/psibase/common/include/psibase/WebSocket.hpp:159`), the check where `socketSend` is entered (`NativeFunctions.cpp:2623`), the frame (`libraries/psibase_http/websocket.hpp:160`). Its unit test is `libraries/psibase/common/tests/close_payload.cpp`; this page knows of no run of it | none known | gofractally/psibase#2817 | the same merge |
| The node services' doors: who a request is at x-http, x-events, x-peers, x-signup and x-usage; a token's form read apart from its signature; CommonApi | merge 217e45e727 | none of it is a twin. These services have a C++ build only (`packages/local/XEvents`, `XHttp`, `XPeers`, `XSignup` and `XUsage` hold no Rust service), and both node programs run them | the node's Python tests of it (nine files of `programs/psinode/tests` that the merge changes) start a chain on the node program written in C++. Until merge 2a1bdfbd3c they failed for the cause the row "An account's code entries" names, before they reached what they test. Of the nine, `psinode_test_connect` passed on an x86_64 Linux machine at `e6860c3895`; the other eight had not been run at that commit when this was written | gofractally/psibase#2817 | none owed |
| An action of the key service says what changed, to the account and to its recovery partner | merge e1c8d10d99; the bytes of its vector files, commit 051f6667b2 (merge 4ec5ae1e08) | nothing known. AuthSig has both builds and the merge changes both. By commit 051f6667b2 the tests of the C++ build (`AuthSig-events-test`, `AuthSig-pql-test`) wrote the three files of `packages/system/AuthSig/test/vectors` from the running service on an x86-64 Linux machine, and the six Rust tests that read them lost their ignore | none known | gofractally/psibase#2599 (named by the commit of the bytes) | the same merge |
| The node's admin page states a claim by the checker's code id | commit 9a0055f091, merge e6b77b6878 | nothing: a page, and no twin is owed. It is listed so that a reader knows the page and the C++ tests of a sender read the same form of a claim | none | gofractally/psibase#3412 | none owed |
| The cases of a claim's frame: every fixed part under 36 and every wrong offset is refused, a longer fixed part is taken (`doc/consensus/vectors/signed-transaction.json`: `claim`, `takenLonger`, `refused`; the builders' text, H.2, "What a reader takes") | the cases, and the Rust library's tests of them (`rust/psibase/tests/claims_vectors.rs`, `claim_shapes.rs`), in the set of the whole hash; they pass from the commit that gives the Rust library's claim its 32 bytes | no rule, a test. The reader of the library written in C++ has the same frame in the same words (`external/psio/cpp/include/psio/detail/pssz_record_layout.hpp:74-113`), and its default validation takes a longer fixed part as the Rust reader does (`external/psio/cpp/include/psio/pssz.hpp:4741-4755`): both read at the pin of `external/psio` on the branch of the whole hash, nothing compiled. No C++ test reads the three members: `libraries/psibase/common/tests/claims_vectors.cpp` reads `transactions`, `header`, `signingHead`, `loginData`, `signedTransaction`, `headNamed` and `namedBlock` of the file. That library's claim still has an account where the file has 32 bytes, so a test of the members waits for its claim by the whole hash | none: no C++ test reads the members | gofractally/psibase#3275 | |
| A claim holds the 32 bytes of its code's hash, the member `verifier`, where an account's number was; `aggregateFinality` of a consensus record is such a hash (the builders' text, H.2 and 5.2) | the Rust library (`rust/psibase/src/block.rs`), in the set of the whole hash: the commit that gives the library's claim its 32 bytes. The Rust node program and the Rust builds of the services take it in later commits of the same set | the claim of the library written in C++ has an account as its first member (`libraries/psibase/common/include/psibase/block.hpp:96-102`), and a record's `aggregateFinality` is an optional account there (`block.hpp:409`): read at that commit, nothing compiled. Every C++ program is built on that struct: the node program written in C++, its tester, the C++ builds of the services. A chain whose claims hold a hash runs on the Rust node program alone | every C++ test that reads a vector file this set makes again with a claim in it; each such file has its own row below, which names the tests | gofractally/psibase#3275 | |
| The fixture of the forms both languages declare holds a claim by its code's hash (`libraries/psibase/common/tests/rust-twins.json`) | WRITTEN BY HAND in the set of the whole hash: the 18 lines that hold a claim or `aggregateFinality` (the schema, which is line 2; 14 values, of `Claim`, `Producer`, `CftConsensus`, `BftConsensus`, `Consensus`, `StateSignature`, `SnapshotStateItem` and `SnapshotRow`; the calls `setProducers` of `producers` and `checkAuthSys` of `auth-delg`; the transaction `boot`). The Rust test of the fixture passes with them (`rust/psibase/tests/psio_twins.rs`). ONE OF THE 18 NO TEST READS YET: the call `checkAuthSys` stands behind the mark of `rust_and_cpp_declare_the_same_services`, which is expected to stop earlier, at `setcode`, until the C++ declaration of `setcode` follows; it was read once by hand with the Rust declaration of the call | the file's maker is the C++ test `libraries/psibase/common/tests/rust_twins.cpp` ("The fixture of the types Rust also declares is current", told to write by `PSIBASE_WRITE_RUST_TWINS`), and it still writes a claim with an account. When the library written in C++ has the claim by its hash, that maker writes the file on the Linux build machine and the result is compared with the 18 lines: THAT RUN IS WHAT CONFIRMS THEM. THE 17 LINES OF VALUES, CALLS AND THE TRANSACTION ARE EXPECTED TO STAND as the hand wrote them. LINE 2, THE SCHEMA, WILL DIFFER, and is taken from that run. Where a type has no name the schema gives it a number (`@N`), which is how many types the writer had met before it. The hand kept every number of the old line; the writer will not: it first met the optional hash at `BlockHeader.deploymentRoot` and numbered it 48, and with `aggregateFinality` an optional hash it meets that type earlier, at `Consensus.aggregateFinality`, where the optional account stood as 43. So the numbers from there on move, and the C++ case that compares the file's whole text is red on line 2 while the other 17 lines are right. The Rust test does not see it: it compares the types with every number resolved. The line was not written again by the rule, which would be a second guess | the C++ cases marked `[twins]` that read the fixture, until then | gofractally/psibase#3275 | |
| The header's vector file has a producer's claim by its code's hash, and among `refused` a header whose claim has a longer fixed part (`doc/consensus/vectors/block-header-v2.json`) | made again by its maker, `rust/node/psinode-net/tests/block_header_v2.rs`, in the set of the whole hash. The seven cases without a consensus record are the bytes they were. The four with one (`newConsensus`, `newConsensusAndPreviousDelta`, `all`, `deploymentRoot-all`) are 24 bytes longer, the one claim's, and have new ids. The 22 forms of `refused` are the bytes they were, and a 23rd is added: `producersClaimWithALongerFixedPart`, which the Rust exact reader refuses (`bytes_that_are_not_exactly_a_packed_header_are_refused`; the library's three tests of the file in `rust/psibase/src/block_id.rs`) | the C++ readers of the file read a record with the library's claim, which has an account (the row of the claim above): `libraries/psibase/common/tests/block_header_v2.cpp`, `exact_pssz.cpp`, `delta_attest.cpp` (the case `previousDelta` only, which did not change), `inclusion_proof.cpp` and `programs/psitest/tests/stored_block.cpp`. `exact_pssz.cpp:262` requires 22 forms of `refused`, and the file has 23. Read at the commit that made the file; nothing compiled | not known by a run. By reading: the cases of `block_header_v2.cpp` and `exact_pssz.cpp` that read the four headers with a record, and the count at `exact_pssz.cpp:262` | gofractally/psibase#3275 | |
| The vectors of the proof that a transaction is in a block have a Rust maker; their four headers with a consensus record hold claims by hash (`doc/consensus/vectors/inclusion-proof.json`) | `rust/psibase/tests/inclusion_proof_vectors.rs`, told to write (`PSIBASE_WRITE_INCLUSION_PROOF_VECTORS=1`), in the set of the whole hash. It builds every case as the C++ test did: the tree is hashed in the maker itself, and the header and the record are packed by the format's packer. For the fourteen blocks without a record and for the nineteen of `refused` it wrote the bytes the C++ test had written: the file as made differs from the file as it was in 13 lines, the line `about` (the maker's name) and `blockId`, `packed` and `header` of the four cases with a record. Those four records now keep the claims rule: `services` lists the code of both kinds of key. A TWENTIETH REFUSED CASE WAS ADDED SINCE, which the C++ test never wrote: the proof of the case with new producers, with one claim of its header's record in the longer form a transaction's reader takes; every hash of it holds, and it is refused because a proof's header is exact (`header-v2.md`, L3). A reader written in C++ must refuse it for that | `libraries/psibase/common/tests/inclusion_proof.cpp` was the file's maker AND STILL WRITES IT WHEN TOLD, by the same variable as the Rust maker (`PSIBASE_WRITE_INCLUSION_PROOF_VECTORS`, `inclusion_proof.cpp:1115-1127`) and in the form that left; its head still says it writes (`:9-12`). One variable, two writers, two forms: until this test is made a reader of the file, nobody runs it with the variable set, and a file it wrote is refused by the Rust maker's test. Its case "The vector file of inclusion proofs is what this test writes" compares the file with its own text and fails until then; its four cases with a record build a claim with an account (`inclusion_proof.cpp:174-183`). `tx_proof_vectors.cpp` reads the file too: which of its cases meet a header with a record was not read | not known by a run. By reading: the case that compares the file with the test's own text | gofractally/psibase#3275 | |
| The key service's vector of stored keys and its published schema are NOT turned yet (`packages/system/AuthSig/test/vectors/record-pql.json`, `packages/system/AuthSig/schema.bin`) | nothing yet, on purpose. One run of the C++ test `packages/system/AuthSig/test/src/AuthSig-pql-test.cpp` on the running service writes both files, and the pages' prepared queries are compiled from `schema.bin`: a new one beside the old other turns the pages' tests red. Both come in ONE commit made from the files of the Linux build of the branch of the whole hash, and in no commit before it | not a lack of the C++ side: the files wait for a build. Until then the vector answers a key's checker in 8 bytes, and the Rust library's reader refuses that: `rust/psibase/tests/stored_keys_vector.rs` (`stored_keys_are_asked_and_read_as_auth_sigs_own_vector_has_them`) fails with "the `auth-sig` query service answered a key's checker in 8 bytes: a code's hash is 32 bytes" | that test, from the commit that gives the Rust library's claim its 32 bytes. The other readers of the vector still read 8 bytes, and are turned with the two files (none of them was run for this row): the tests of `packages/system/AuthSig/client-plugin` (`callers`, `live`, `picture`, `record`) and of `packages/system/AuthSig/record` (`lists`, `vector`), eight test files of the browser's host under `packages/user/Supervisor/ui/src`, and the terminal client's | gofractally/psibase#3275 | |
| The services that the package set builds from C++ read, form and have checked a claim in the form that left: the claim of the service library written in C++ with an account as its first member, its entry action and its question to a checker by an id of 8 bytes, the list of checkers at 16 bytes an entry | nothing lands for them on the Rust side: none has a Rust build that the set packages (four have a Rust form in the tree: `transact`, `auth-delg`, `auth-any`, `auth-none`). The Rust library, the Rust node program and the Rust builds of the services take the whole hash in the set of the whole hash | the table of the builders' text, H.5, "The services the package set builds from C++", which has each file, its lines and the smallest edit: the library's `Claim` and `aggregateFinality`, `makeVerify`, `checkerId`, `keyClaim`, `checkerAccepts` and `checkers()`; a line or two in each of `RTransact.cpp`, `XRun.cpp`, `XKeys.cpp` with `VaultSign.hpp`, `Handover.cpp`, `XSignup.cpp` and `RAuthSig.cpp`; and the build of all 62 modules again. DECIDED on 27 December 2026: of the node programs only the Rust one is built now, and a service written in C++ follows a change of the chain's rules in C++, in the set that makes the change. So these edits are the set's own, made after the Rust node program. NOT EDITED YET, and nothing of it compiled or run. As they are, a chain of the Rust node program that runs them takes no transaction with a claim. The check of code by its hash (`tools/check-code-by-hash.py`) lists the twelve files that hold one of its patterns as this set's to mend, and its landing mode fails while one of them is listed | every test that pushes a signed transaction to a chain with these modules, and every test that asks `/common/checkers` of one; none was run | gofractally/psibase#3275 | |
| The node program written in C++, its tester, its snapshot tools and the tests written in C++ name the code of a claim by an id of 8 bytes | the set of the whole hash, on the Rust side alone | all of it. The check of a claim in that node program (`libraries/psibase/native/src/TransactionContext.cpp`); the tester (`libraries/psibase/tester`); the snapshot tools (`programs/snapshot`); the two generators and the text of `doc/verify-sig`; the tests in `libraries/psibase/common/tests`, `libraries/net/test` and `packages/psibase_tests`, and the tests of `XKeys`, `XSignup`, `AuthSig`, `Db`, `SetCode`, `Transact` and `CommonApi`; and the C++ build of `Producers`, which the set does not package. The check of code by its hash lists the 28 of these files that hold one of its patterns, under the keeper "follows in C++". They follow, and nothing waits for them | each of those tests from the commit that changes the library's claim under it; none is built against a claim by hash today | gofractally/psibase#3275 | |
| Every service starts with two open database handles: 0, its own rows of the service database, to read and write; 1, the rows of the accounts that share its first 7 bytes, to read. Neither can be closed; 64 handles in all are the limit, the two included (`doc/consensus/host-api.md`, "The two handles a service starts with") | commits 0a22314a26, 5fe7f85d74 and 2541ec06c4, and their mends 343f442f9f to 97ef34a88b (`starting_handles` in `rust/node/psinode-native/src/db_mode.rs`, the table in `bucket_set.rs`) | the whole rule. An instance's table starts empty (`libraries/psibase/native/src/BucketSet.cpp:34-96`): handle 0 is no handle there ("Invalid bucket", `:91-96`) until the service opens something, and is then whatever it opened first; a service has 64 handles of its own where the rule leaves it 62; `kvClose` of 0 or 1 is not refused in the rule's words (`libraries/psibase/native/src/NativeFunctions.cpp:1935`). It gives a service on an index thread no handle either, where the rule gives it the two of the thread's `events` database. THE TWIN OF THIS ROW IS WHAT THE NEXT ROW WAITS FOR. Owed later: a recorded case for the empty table of a verify run, when that program has call flag 3 (the row "A service has a claim checked"); the recorded cases of both programs (`doc/consensus/host-api-vectors/conformance.json`) hold the rest of the rule and not this clause, which the Rust node program's own tests hold | BY READING, NOT RUN. `HostApiConformanceTests` ("Every script of the host API conformance service ends as the vectors record", `libraries/psibase/native/tests/HostApiConformanceTests.cpp:261`): the cases that open a database and then name the handle's number, and the seven named `starting handles: ...`; the scripts of 100 cases changed, which of them end otherwise there is not established, and the list `lacking` (`:258`) is empty. The cases of the index event vectors that count handles (`libraries/psibase/native/tests/IndexEventVectorsTests.cpp:323`). NOT MARKED: the marks are made from the first run of them on an x86-64 Linux machine | gofractally/psibase#3406 | |
| The Rust service library opens a service's own tables from the two handles (`kvOpenAt` beneath 0, or beneath 1 to read the rows of the accounts beside it) and asks `db` for every other open | commits c538ae0249 and 352274af48 (`starting_handle` in `rust/psibase_service/src/lib.rs`); the eighteen stored test modules built again, commit 816ab2c631 | A SERVICE BUILT WITH THE RUST LIBRARY DOES NOT RUN ON THAT PROGRAM ANY MORE. It opens its own tables with `kvOpenAt(0, ...)` (`rust/psibase_service/src/lib.rs:165-172`), and there handle 0 is "Invalid bucket", or the first handle that service opened, with other rows beneath it (the row above). So from the day the packages are built with this library, a chain started on the node program written in C++ stops in its start: the smallest package set, `Minimal`, holds the billing service (`CMakeLists.txt:2317-2318`), which has a Rust build only, and the start runs its `init` (`packages/system/VirtualServer/service/Cargo.toml:32`), whose first line reads a row of its own (`packages/system/VirtualServer/service/src/lib.rs:374-377`). The same open fails under the tester written in C++; the tester's package set holds the token service too (`CMakeLists.txt:2326`), which has a Rust build only. WHAT BRINGS IT BACK IS THE TWIN OF THE ROW ABOVE, the two entries in an instance's table, and nothing else. The C++ service library itself owes no rule between nodes: it asks `db` or `x-db` for every open (`libraries/psibase/service/src/Table.cpp:16`, `:79`; its comment counts 47 handles left to a service, `:24-37`, and with the two it is 45), so a service built with one library makes other calls than the same service built with the other | BY READING, NOT RUN: each of the 34 entries `psinode_test_...` that starts a chain (`programs/psinode/CMakeLists.txt:126-178`; the ones opened start `Minimal` and more, for one `programs/psinode/tests/test_at_least_block.py:33`), which were not known to fail before; and under the tester written in C++ every package test, and every case of the run that compares the two testers (`rust/node/psitest/compare.py`), in which a Rust-built service opens a table of its own. Which of them reach such an open was not established one by one. A build with the Rust tester, which every build runs, is not touched. NOT MARKED | gofractally/psibase#3406 | |
| On an index thread `call` is refused whatever it names: the node answers no call itself there (`doc/consensus/host-api.md`, section 3; `doc/consensus/host-api.json` says `refused` for it) | commits d1a12f04ef and aa5def4e25 (the entry of `call` in `rust/node/psinode-native/src/index_gas.rs`) | it still answers one call itself on an index thread, `db::open` of a service's own rows (`standardOpen`, `libraries/psibase/native/src/NativeFunctions.cpp:1691`, used at `:1841`), with the rule of `db` written a second time (`standardOpenRefusal`, `libraries/psibase/common/src/indexRequests.cpp:265`), and its table of index gas charges for `call` (`libraries/psibase/native/include/psibase/indexGas.hpp:67`). To go with them: its own tests of that answer (`libraries/psibase/native/tests/IndexEventVectorsTests.cpp:1115`, `:1159`; `IndexBytesTests.cpp:310`, the one reader left of `rust/node/psinode-native/tests/data/standard-open-vectors.txt`, which goes with it) and the test service `psizam-index-call-service.wat`. An index service built with the library of the row above uses handle 0 and so runs on no index thread of that program until the first of these three rows has its twin | BY READING, NOT RUN. "The tables of host functions are those of doc/consensus/host-api.json" (`libraries/psibase/native/tests/PsizamTests.cpp:2227`): the table says `refused` for `call`. The index event vectors (`IndexEventVectorsTests.cpp:323`): every service of the file uses handle 0 without opening it, and the case `fails-call-db-open-of-its-own-rows` ends there where the file says it fails. The index block vectors (`IndexBlockVectorsTests.cpp:45`, `:64`) and the index test of the tester written in C++ (`programs/psitest/tests/index.cpp`): the five blocks were made again, by services that use handle 0; both were red before, for the causes of the section below. NOT MARKED | gofractally/psibase#3406 | |
| A service's put or remove under the prefix of the table of failed events is refused in the write-only database too (`events0`) | older than this page: the guard came with the index threads. Its test came with gofractally/psibase#3406: `a_service_cannot_write_the_table_of_failed_events` (`rust/node/psinode-native/tests/index_threads.rs`) | THE TWO PROGRAMS DIFFER, by reading. The Rust node program counts the write-only database as the `events` database of index thread 0 (`rust/psibase/src/db.rs:225-233`), so its guard (`rust/node/psinode-native/src/native_functions.rs:1642-1649`, asked at every put, `:1927`, and every remove, `:2032`) refuses there a put or a remove of a key that begins with the table's 11 zero bytes. The node program written in C++ asks `eventsThread`, which answers for `events1` to `events3` only (`libraries/psibase/common/include/psibase/indexRequests.hpp:48-55`), so its guard (`libraries/psibase/native/src/NativeFunctions.cpp:191-206`, asked at `:2032` and `:2118`) takes it. A service that may open databases (the privileged flag) and puts such a key in the write-only database inside a transaction is refused by one program and taken by the other: another end of the transaction. No index service reaches the guard, and thread 0 takes no index requests, so the node itself writes no row of the table there. DECIDED (gofractally/psibase#3464): the Rust node program has the rule, and the node program written in C++ follows. The C++ side owes the refusal in the write-only database: `eventsThread`, or the guard alone, answers for that database too | none: no C++ test has the guard's words. The test that would show it is one both programs read: a script of the host API conformance service (`doc/consensus/host-api-vectors/conformance-scripts.json`, run there by `HostApiConformanceTests.cpp:261`) in which a privileged service opens the write-only database and puts a key that begins with 11 zero bytes; until the two agree its name is on that test's list `lacking` | gofractally/psibase#3464 | |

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
  THAT ENDS WITH THE TWO STARTING HANDLES (gofractally/psibase#3406): once the packages are
  built with that change's Rust service library, the start stops where the billing service
  first opens a table of its own, until that program gives every service the two handles
  (the rows of that change in the table above). By reading; no run has shown it.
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
this page: a case of a Catch2 program in the section "Test cases marked as known to
fail". No entry of the C++ side has `WILL_FAIL TRUE` now.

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
  `rust_views_name_parameters_as_the_implementation_does`;
- `rust/node/psinode-config/tests/cpp_log_lines.rs`:
  `every_format_gives_the_line_the_cpp_node_wrote` and
  `every_filter_passes_the_records_the_cpp_node_passed`;
- and, since the Rust node names a claim's code by its whole hash, the 21 tests that read
  a claim out of bytes captured before that. The table below has a row for each file of
  them, and the section "The capture taken again" says what takes their marks out.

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

Sixteen C++ test cases have the tag `[!shouldfail]`: the section "Test cases marked as
known to fail" names each. One entry has `WILL_FAIL TRUE`, a test of the Rust node's UI
events that is no part of this page (`rust/CMakeLists.txt:1295`,
gofractally/psibase#2423).

| Fails | Where | Cause | Mark |
|---|---|---|---|
| The test entries that start a chain on the node program written in C++: NOT KNOWN TO FAIL NOW. `psinode_test_connect` passes (4 tests, on an x86_64 Linux machine at `e6860c3895`); the other 33 had not been run at that commit when this was written. FROM THE TWO STARTING HANDLES ON (gofractally/psibase#3406) EACH OF THEM THAT STARTS A CHAIN FAILS, BY READING, once the packages are built with that change's Rust service library; not run | the entries `psinode_test_...` of `programs/psinode/CMakeLists.txt` (34 entries, `:126-178`) | until merge 2a1bdfbd3c, no table 34: the start's `setEntry` was refused. That cause is gone. The new one: handle 0 is no handle in that program, and the billing service's `init`, which the start of a chain runs, opens its own table beneath it (the rows of the two handles in the table above) | NOT MARKED |
| `IndexBlockVectorsTests`, five of eight cases | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp`; its entry at `libraries/psibase/native/tests/CMakeLists.txt:301` | no deployment root; no table 31; the 8 pages of the limits for proofs | `[!shouldfail]`, each of the five |
| `StorageLayoutTests`: NOT KNOWN TO FAIL NOW. Commit 72c38c08ab named it. It is not among the six entries that were red of the 93 C++ entries run at `e6860c3895` on an x86_64 Linux machine (gofractally/psibase#2599) | `libraries/psibase/native/tests/StorageLayoutTests.cpp` | the 8 pages of the limits for proofs, for a chain that wrote no row | NOT MARKED |
| `test_consensus-deltas`, one case | "delta join: the fallback vector", `libraries/net/test/test_delta_join.cpp` | a stored file of the older form of a code row | `[!shouldfail]` |
| `test_consensus-snapshot-tools`, seven cases | seven of the twelve `[snapshot-tools]` cases of `libraries/net/test/test_snapshot_tools.cpp` | the snapshot tools name a checker by account | `[!shouldfail]`, in a build with the Rust tester alone |
| `VmLimitsTests`, one case | "A module too large for an instance-pool slot is loaded from the artifact store after a restart", `libraries/psibase/native/tests/VmLimitsTests.inc` | the case builds a module "too large for a slot" at the ceiling of a table, which is a slot's length now | `[!shouldfail]` |
| `t-psibase-tests`, one case; `t-Transact-test`, one case | "auth-sig: a claim must name the verifier stored with the account's key", `packages/psibase_tests/test/test_verifier_keys.cpp`; "Test push_transaction: two claims that name two codes", `packages/system/Transact/test/Transact-test.cpp` | each stores a verifier built from its C++ source, which holds a float type | `[!shouldfail]` |
| The index test of the tester written in C++ | `programs/psitest/tests/index.cpp` | no deployment root; the 8 pages | not registered in a build with the Rust tester, so it does not run there; no mark |
| 32 cases under the tester written in C++ | `rust/node/psitest/compare.py:143-179` | no run mode `verify` of `call` | on the list `RUST_ONLY`; they pass under the Rust tester, which every build runs |
| `the_fallback_case_both_nodes_run` | `rust/node/psinode/tests/delta_join.rs:1120` | a recorded file of the older form of a claim (its status row is the first row refused) and of a code row | `#[should_panic]` (merge 1b05a5a655, as the five of the next four rows) |
| `native_rows_decode_as_their_tables` | `rust/node/psinode-difftest/tests/chain.rs:207` | a capture of an older form: claims that name their code by an account (the status row is the first row refused), and code rows from before a row stated its code's size; until the capture is taken again | `#[should_panic]` |
| `captured_state_reads_back_and_hashes_to_the_signed_checksum` | `rust/node/psinode-native/tests/fixture_state.rs:233` | a capture of an older form, until the capture is taken again | `#[should_panic]` |
| `blocks_signed_with_every_kind_of_key` | `rust/node/psinode-prover/tests/node_signatures.rs:107` | a recording of an older form | `#[should_panic]` |
| `rust_and_cpp_declare_the_same_services`, `rust_views_name_parameters_as_the_implementation_does` | `rust/psibase/tests/psio_twins.rs:887`, `:968` | the C++ `setcode` lacks `authEntry`, `holdCode`, `releaseCode`, `setEntry` | `#[should_panic]` |
| `golden_frames_that_hold_a_claim_round_trip`, `signed_preimages_are_the_type_byte_and_the_unsigned_message`, `block_signature_preimage`, `state_signature_preimage`, `bft_proof_commits` | `rust/node/psinode-net/tests/golden.rs:176`, `:280`, `:341`, `:381`, `:458` | the captured frames of `doc/consensus/vectors/peer-messages.json` hold claims that name their code by an account: 13 of its 23 frames, and the signed cases made from them; until the capture is taken again. The 10 frames that hold no claim, and the three cases of an aggregated proof, are read by tests that carry no mark | `#[should_panic]`, each of the five |
| `peer_vectors_are_current` | `rust/node/psinode-difftest/tests/peer_vectors.rs:578` | the same file: what is derived from its captured frames cannot be made from frames of that form; until the capture is taken again | `#[should_panic]` |
| `snapshot_files_round_trip`, `blocks_decode_link_and_hash`, `status_row_matches_the_chain`, `signatures_verify_over_rust_preimages` | `rust/node/psinode-difftest/tests/chain.rs:112`, `:138`, `:398`, `:531` | the stored captures of a running Rust node (`rust/node/psinode-difftest/fixtures`) hold claims that name their code by an account, in a snapshot's footer, in each header that announces a change of consensus, and in the status row; until the capture is taken again | `#[should_panic]`, each of the four |
| `every_frame_round_trips`, `nested_content_round_trips`, `a_tap_receives_the_chain_in_order`, `block_ids_are_the_ids_the_nodes_logged`, `signatures_verify_over_rust_bytes`, `block_confirms_verify`, `log_strings_are_the_ones_cpp_logged`, `message_type_coverage` | `rust/node/psinode-difftest/tests/p2p.rs:87`, `:120`, `:202`, `:305`, `:405`, `:549`, `:617`, `:665` | the same captures: the recorded messages between the nodes hold such claims; until the capture is taken again | `#[should_panic]`, each of the eight |
| `difftest_fixtures_verify` | `rust/node/psinode-prover/tests/node_signatures.rs:235` | the same captures, read by the prover's test; until the capture is taken again | `#[should_panic]` |
| `a_file_whose_rows_do_not_match_its_checksum_is_refused`, `a_failed_load_leaves_the_place_of_the_database_as_it_was_found` | `rust/node/psinode/tests/snapshot.rs:928`, `:948` | the same captures: the reduced snapshot file's block log holds such claims, so the load ends at its reader before the checksum is asked; until the capture is taken again | `#[should_panic]`, each of the two |
| `every_format_gives_the_line_the_cpp_node_wrote`, `every_filter_passes_the_records_the_cpp_node_passed` | `rust/node/psinode-config/tests/cpp_log_lines.rs:213`, `:296` | a recording of the node program written in C++ (`rust/node/psinode-config/fixtures/log`): each record holds its block header as that program wrote it, with a claim's code named by an account. Red from the commit that turned the library's claim (27529a1275); marked since the Rust node's turn. Until that program names the code by its hash and `capture/log_capture.py` is run on it again: NOT the capture of the next section | `#[should_panic]`, each of the two |

The first and the third row carry no mark and need none while nothing of theirs is known
to fail: an entry or a case found red is marked then, and with the two starting handles
every entry that starts a chain is marked from its first run, with
gofractally/psibase#3406 beside the mark. The rows that say `[!shouldfail]` are written
out case by case in the next section.

### The capture taken again: what it needs, the commands, and the marks it takes out

The rows above that say "until the capture is taken again" wait for ONE step. The stored
captures of a running Rust node (`rust/node/psinode-difftest/fixtures/cluster` and
`fixtures/single`, of 25 December 2026), the frames of
`doc/consensus/vectors/peer-messages.json` (of 18 December, its `BlockMessage` of the
25th) hold claims that name their code by an account. Bytes of that form are no claim to this build
(`claims-build.md`, H.2), and a frame is never rewritten: its signature covers the claim's
bytes. So they are taken again, by a node whose packages name code by its whole hash.

WHAT IT NEEDS BUILT: a whole build on the x86-64 Linux machine of a tree in which the
services and their packages are by hash (the Rust node `psinode-rs` and its tools, `psibase`,
`psitest`, and `share/psibase/packages`); and, from `rust/node`,
`cargo build --locked --offline -p psinode-difftest` and
`cargo build --locked --offline --manifest-path psinode-difftest/state-dump/Cargo.toml --target wasm32-wasip1 --release`.
It cannot be done before the services are by hash: the chain of a capture boots from the
packages.

THE FIRST LINE OF THE JOB, on that machine, before anything else:

```sh
python3 -c 'import cryptography'
```

Nothing is installed there. It decides whether `doc/consensus/vectors/delta-attest-rules.json`
turns in this job. That file still names a key's checker by an account, in the member
`claim` of each of its keys; its maker `delta-attest-rules.py` needs that package (43 or
later). No test of the Rust node reads the member: the one reader is
`libraries/psibase/native/tests/DeltaAttestRulesTests.cpp:267`, of the node program
written in C++, which asks `claim["service"]`.

- IF THE LINE PASSES: in the maker, the member `claim` that `key_of` writes becomes
  `verifier`, the hash `checkers.json` gives the account `verify-k1`, and `rawData` as it
  is. The maker is run (`python3 doc/consensus/vectors/delta-attest-rules.py <repository
  root>`) and the file's diff is read: the member `claim` of each key is expected to move
  and nothing else, since no signature of the file covers it. The entries of the file
  and of its maker leave the list of `tools/check-code-by-hash.py`, item 13 of
  `vectors/README.md` loses the file, and the C++ reader above gets a row on this page.
- IF IT FAILS: the file and its maker stay as they are, and the file gets its row on this
  page for the follow-up of the node program written in C++.

THE COMMANDS, from `rust/node`, `<build>` being that build tree and `<out>` a new folder
outside the tree (about 12 minutes and 750 MB):

```sh
perl -e 'alarm 880; exec @ARGV' python3 psinode-difftest/capture/capture_chain.py \
      --build <build> --psinode-rs <build>/rust/release/psinode-rs --out <out> \
      --scenario cluster --time-limit 820
perl -e 'alarm 880; exec @ARGV' python3 psinode-difftest/capture/capture_chain.py \
      --build <build> --psinode-rs <build>/rust/release/psinode-rs --out <out> \
      --scenario single --time-limit 820 --follow-seconds 170
git rm -r -q psinode-difftest/fixtures/single psinode-difftest/fixtures/cluster
python3 psinode-difftest/capture/capture_chain.py --build <build> \
      --out <out> --reduce psinode-difftest/fixtures --reduce-only
```

(`--psinode-rs` names the node wherever the build put it; `rust/CMakeLists.txt` has the
path as `rust_node_tools`.) Then, by hand, as `vectors/README.md` says under
"Regenerating `peer-messages.json`": in each `frame` object of `peer-messages.json` the
members `frame` and `log` are replaced by the first frame of that kind in the new
recordings and the line the node logged for it (`messages-logged.txt` beside them;
`p2p-dump` prints the frames of a recording). Then the rest of the file is derived, and the
readers run:

```sh
PSIBASE_WRITE_PEER_VECTORS=1 cargo test --offline --locked -p psinode-difftest --test peer_vectors
cargo test --offline --locked -p psinode-net -p psinode-difftest -p psinode-prover
cargo test --offline --locked -p psinode-native --test fixture_state
cargo test --offline --locked -p psinode --test snapshot
```

WHAT IT REPLACES: every file under the two fixture folders, and the captured objects of
`peer-messages.json` (its 23 frames and what is derived from them: the 8 signed preimages,
`block-signature`, `state-signature`, `bft-proof`). Not the three `bft-proof-aggregate`
objects, which are made from fixed values and do not move. Not the recording of
`rust/node/psinode-prover/fixtures`: that crate's own capture
(`capture/prover_check.py`) boots its chains with the node program written in C++, so its
recording, and the mark of `blocks_signed_with_every_kind_of_key`, wait for that program.

THE MARKS IT TAKES OUT, each in the commit that lands the capture (a marked test that
passes is red): the five of `psinode-net/tests/golden.rs`, `peer_vectors_are_current`, the
five of `psinode-difftest/tests/chain.rs`, the eight of `psinode-difftest/tests/p2p.rs`,
`difftest_fixtures_verify` of `psinode-prover/tests/node_signatures.rs`, the two of
`psinode/tests/snapshot.rs`,
`captured_state_reads_back_and_hashes_to_the_signed_checksum`, and the mark of the
relay's reader of the same file once it has one. The list `HOLD_A_CLAIM` of `golden.rs`
goes with them: every frame is then read by the one test.
`libraries/net/test/test_vectors.cpp`, the reader of the node program written in C++,
carries no mark (that program is not built): until the capture it reads a file whose
captured cases hold claims of the older form.

### Test cases marked as known to fail

Sixteen cases of six C++ test programs fail on this branch by plan, and each has its mark
in the source: the tag `[!shouldfail]`, and directly above the case a comment of at most
four lines that begins `// KNOWN TO FAIL`, names the issue the case waits for, and ends
"Take this mark out in the commit that lands it: the case then passes and the mark makes
it fail." The marks were written at `e8a1d55e67`, by reading: the cases and their causes
are those of the run of `e6860c3895` on an x86_64 Linux machine that gofractally/psibase#2599
reports. No program with a mark had been compiled or run when this was written.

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

| Program | File | Case | Issue |
|---|---|---|---|
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry the reference of the head's delta` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry the events databases of index threads 1 to 3` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools carry an events database that alone has rows` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `a snapshot file brings no row of the node's own database but the data of its blocks` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `a load that fails leaves the place of the database as it found it` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the snapshot tools count the producers that signed a state` | gofractally/psibase#3275 |
| `test_consensus-snapshot-tools` | `libraries/net/test/test_snapshot_tools.cpp` | `the loader of a snapshot file holds the headers of a change of consensus to L5 and L6` | gofractally/psibase#3275 |
| `test_consensus-deltas` | `libraries/net/test/test_delta_join.cpp` | `delta join: the fallback vector` | gofractally/psibase#3275 |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `The blocks the Rust node recorded are produced here byte for byte` | gofractally/psibase#3374, #3275 |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A node that applies the recorded blocks holds what the file says` | gofractally/psibase#3374, #3275 |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A block that is not the chain's is not indexed` | gofractally/psibase#3374, #3275 |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A block without an index request removes the erased rows of failed events` | gofractally/psibase#3374, #3275 |
| `IndexBlockVectorsTests` | `libraries/psibase/native/tests/IndexBlockVectorsTests.cpp` | `A node that follows holds a block to its record of failed events at the join` | gofractally/psibase#3374, #3275 |
| `VmLimitsTests` | `libraries/psibase/native/tests/VmLimitsTests.inc` | `A module too large for an instance-pool slot is loaded from the artifact store after a restart` | gofractally/psibase#3399 |
| `t-psibase-tests` | `packages/psibase_tests/test/test_verifier_keys.cpp` | `auth-sig: a claim must name the verifier stored with the account's key` | gofractally/psibase#3410 |
| `t-Transact-test` | `packages/system/Transact/test/Transact-test.cpp` | `Test push_transaction: two claims that name two codes` | gofractally/psibase#3410 |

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
`tools/check-known-failures.py` prints the sixteen by name and fails where the table
above and the marks differ: a mark without a row, a row without a mark, other issues, a
mark without its comment. It is run by hand; no test entry runs it yet. By Catch2's code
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
