# Shared consensus vectors

The C++ node and the Rust node are two implementations of one protocol. A
file in this directory pins a part of that protocol with bytes that both test
suites read, so neither implementation can change a format alone.

| File | Read by (C++) | Read by (Rust) |
|---|---|---|
| `peer-messages.json` | `libraries/net/test/test_vectors.cpp` (target `test_vectors`) | `rust/node/psinode-net/tests/golden.rs` |
| `consensus-record.bin`, `consensus-record.json` | the same file, test case `consensus record: the file the Rust node wrote` | `rust/node/psinode/tests/consensus_record_vector.rs` |
| `consensus-finality.json` | the same file, test case `consensus vectors: the members that say how finality is proved` | `rust/node/psinode-difftest/tests/consensus_vectors.rs` |
| `bls.json`, `bls-published.json` | `packages/system/VerifyBls/test/VerifyBls-test.cpp` (the service's wasm, under psitest; `Producers-test.cpp` takes its keys from it) | `rust/node/psinode-difftest/tests/bls_vectors.rs` |
| `snapshot-signature-threshold.json` | the same file, test case `snapshot vectors: how many producers must have signed a state checksum` (`psibase/SnapshotThreshold.hpp`, which `load-snapshot` uses) | `rust/node/psinode/tests/snapshot_threshold_vector.rs` (the loader, the snapshot writer and the node's `ProducerSet`). One object for each algorithm and each number of producers from 1 to 10: `algorithm`, `producers`, `threshold` (gofractally/psibase#2424) |
| `events-of-block.json` | `libraries/psibase/native/tests/UiEventsTests.cpp` (target `UiEventsTests`), test case `the events message is the packed EventsOfBlock, written without building it` | `rust/node/psinode-native/src/ui_events.rs` (`the_events_message_is_the_packed_events_of_block_written_without_building_it`). Not consensus: the message a node sends a subscribed socket (gofractally/psibase#2659: its last member is the block's time). The hosts that read it use the same file. |
| `leaving.json` | `libraries/net/test/test_vectors.cpp`, test case `leaving vectors: the leave message` (`../leaving.md`) | `rust/node/psinode-net/tests/golden.rs` (`the_leave_message_is_as_the_vectors_say`, which also makes the file). One leave message, native type 46, made with a fixed key |
| `block-header-v2.json` | `libraries/psibase/common/tests/block_header_v2.cpp` (target `psibase-common-tests`), test cases `block header v2: the vectors` and `block header v2: bytes that are not a header are refused`; `exact_pssz.cpp` beside it, its five test cases `exact bytes: ...` (the headers of `cases` and the strings of `refused`, through the check every reader of a header makes; `../header-v2.md`) | `rust/node/psinode-net/tests/block_header_v2.rs` (which also makes the file: `PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1`) and `rust/node/psinode/tests/light_records.rs`. The header's bytes, the bytes its id is the hash of, and the id, in two kinds of case told apart by `use`. `cases` (`"use": "codec"`): the seven headers with each combination of `newConsensus`, `authCode` and `previousDelta` and WITHOUT `deploymentRoot`; each is exactly a packed header with the id given, and no block may carry it: a node refuses a header without `deploymentRoot` wherever it takes one (`../deployment-directory.md`; the Rust node is held to that over these seven by `the_worked_examples_of_the_write_up` of `light_records.rs`). `deploymentCases` (`"use": "rule"`): four headers with the member, one of them with `deltaSet` too, in the form the header of a block has. `refused`: 23 byte strings that are NOT a header (L3 of `../header-v2.md`), held by `bytes_that_are_not_exactly_a_packed_header_are_refused`: eleven where the fifth place, that of `deploymentRoot`, or a place before it at the end holds nothing, or the fifth holds 1, 4, 5, 31 or 33 bytes (a root is 32); ten with a sixth place, which no node knows, holding a number, bytes or nothing, two of them after a root of 32 bytes; one with a single empty place; and one, `producersClaimWithALongerFixedPart`, whose place more is INSIDE the header, in a producer's claim of `newConsensus` (a fixed part of 40 where a claim's is 36): a transaction's claim of that shape is taken, a header's is refused. A producer's claim in these headers names the code its record lists by the 32 bytes of its hash. The node program written in C++ reads the file as a codec's (`block_header_v2.cpp`, `exact_pssz.cpp`); it has no rule of the deployment root yet. The page's reader is `packages/user/Supervisor/ui/src/host/inclusion-proof.test.ts`, and IT IS BEHIND THE FILE (by reading; nothing of it was run for this row): it holds `refused` to twenty-two forms where the file has 23, and its own declaration of a claim is still an account and `rawData` (`inclusion-proof.ts`), so the four cases with a record and its count are red on this file until the browser side follows |
| `deployment-tree.json` | not yet (the node program written in C++ has no deployment tree; `../deployment-directory.md`) | `rust/node/psinode-native/tests/deployment_root.rs` (`the_vectors_are_what_the_rule_gives`, which also makes the file: `PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS=1`, from a model in the test that shares only SHA-256 and the reading of an account's name with the node), `rust/psibase/src/deployments.rs` (`a_leaf_is_as_the_vectors_say`: the eighteen `leaves`, each a code row and a row of code entries with the leaf's row and hash they give, or no leaf) and `rust/node/psinode-native/src/deployments.rs` (`the_trees_are_as_the_vectors_say`: the six `trees`, each a set of leaves with every row of native table 33 and the root). `empty` is the root of a tree without a leaf |
| `block-sections.json` | `libraries/psibase/common/tests/block_sections.cpp` (target `psibase-common-tests`), test cases `block sections: the vectors`, `block sections: the stored block`, `block sections: a member's bytes in a packed block are the member's own packing`, `block sections: the body check of a packed block is the body check of the block` and `block sections: the record of failed events`; `libraries/net/test/test_block_parts.cpp` (target `test_consensus`), test cases `block parts: the InitMessage vectors`, `block parts: the BlockPartsMessage vectors` and `block parts: the record of failed events, the vectors`; `exact_pssz.cpp` of the first target, test case `exact bytes: the guard says what read-pack-compare says` (`blocks`). The `Db` service's test holds a copy of `storedPlain`, `storedPlainWithoutProofs`, `stored` and `notStored` (`packages/system/Db/test/StoredRowVectors.hpp`), which is not read from the file (`../block-sections.md`) | `rust/node/psinode-net/tests/block_sections.rs` (which also makes the file). Three blocks, each with and without its proofs section, the leaves and the root of their trees (`leaves`, `executionRoot`), their hashes and their ids; the two `InitMessage` frames; `failedEvents`: a block with its section of failed events (`../header-v2.md`, section 10) |
| `transaction-tree.json` | `libraries/psibase/common/tests/transaction_tree_vectors.cpp` (target `psibase-common-tests`), test case `transaction tree: the vectors` (`psibase/TransactionTree.hpp`; gofractally/psibase#3278) | `rust/psibase/tests/transaction_tree.rs` (`the_tree_is_as_the_vectors_say`, which also makes the file: `PSIBASE_WRITE_TRANSACTION_TREE_VECTORS=1 cargo test -p psibase --test transaction_tree`). The tree under a header's `trxHash` (`../block-sections.md`, section 2): trees of 0 to 11 leaves and of 812 to 814, on a block and as a chain's first block, with every leaf's inputs, the nodes, the root, `trxHash`, and paths; `folds`: what folding gives for paths that are and are not a leaf's own. Described below |
| `state-deltas.json` | `libraries/psibase/native/tests/StateDeltaTests.cpp` (target `StateDeltaTests`), test case `a block's delta: the canonical bytes and the id` (every case, and the form of `refusedWhenApplied`); `libraries/psibase/native/tests/PsitriDatabaseTests.cpp` (target `PsitriDatabaseTests`), test case `the deltas of the vectors with events0 are refused when they are applied` (`refusedWhenApplied`, applied to a store; `../state-deltas.md`) | `rust/node/psinode-native/src/state_delta.rs` (`tests::the_vectors`, which also makes the file: `PSIBASE_WRITE_STATE_DELTA_VECTORS=1`). For each case the rows a block changed (before and after), the canonical bytes of its delta, the kinds of its records, its size, its id and its content id. `refusedWhenApplied`: deltas of the right form that hold database 2 (`events0`), which a node refuses to apply (`rust/node/psinode-native/tests/state_deltas.rs`, `a_delta_with_events0_is_refused_when_applied`) |
| `state-delta-merge.json` | `libraries/psibase/native/tests/StateDeltaTests.cpp` (target `StateDeltaTests`), test case `the merge: the vectors both nodes read` (`../state-deltas.md`, section 10) | `rust/node/psinode-native/src/state_delta_merge.rs` (`tests::the_vectors`, which also makes the file: `PSIBASE_WRITE_STATE_DELTA_VECTORS=1`). For each case: `inputs`, deltas oldest first; `toBase`; `refused`; and the merged delta's `output` bytes, `size` and `id` (null when refused). The worked examples of the design, every refusal, the cases into the base, and deltas with events databases (numbers 2 to 5). A database number is the delta's: 0 native, 1 service, 2 to 5 events0 to events3 |
| `delta-attest.json` | `libraries/psibase/common/tests/delta_attest.cpp` (target `psibase-common-tests`), test cases `delta attest: a commit, packed`, `delta attest: the commit's hash and what its proof signs`, `delta attest: DeltaSetRef, packed`, `delta attest: headers with deltaSet`, `delta attest: the rows of native`, `delta attest: blocks with commits` and `delta attest: bytes that are not exactly a commit are refused`; `libraries/net/test/test_delta_attest.cpp` (target `test_consensus`), test cases `delta attest: DeltaCommitMessage, the vector` and `delta attest: DeltaRevealMessage, the vector` (the frames of messages 48 and 49); `libraries/net/test/test_exact_bytes.cpp` (the same target), test case `exact bytes: message 48 with a commit that is not exactly one is refused` (`notExact` in message 48); `exact_pssz.cpp` of the first target, test case `exact bytes: the guard says what read-pack-compare says` (`commit`, `notExact`). The `Db` service's test holds a copy of the `stored` rows of `blocks` and of `notStored` (`packages/system/Db/test/StoredRowVectors.hpp`), which is not read from the file (`../delta-set-attestation.md`, section 9) | `rust/node/psinode-net/tests/delta_attest_vectors.rs` (which also makes the file: `PSIBASE_WRITE_DELTA_ATTEST_VECTORS=1`). The commit hash and the bytes a commit's proof signs; the packed `DeltaCommit` and `DeltaSetRef`; headers with `deltaSet` (bytes, the bytes the id is the hash of, the id), one of them without `previousDelta`; blocks with `deltaCommits`, with and without failed events (`leaves`, `executionRoot`, `trxHash`, PSSZ, the row of the block log); three rows that are refused; the keys and rows of `native` tables 25 and 26; the frames of messages 48 and 49. `notExact`: a commit with a second place, as itself, in message 48 and in a stored block row, each refused |
| `snapshot-own-rows.json` | not yet (`rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md`, "Rows of 65: the rule of the format"; gofractally/psibase#2284) | `rust/node/psinode/tests/snapshot_own_rows_vector.rs` (which also makes the file: `PSIBASE_WRITE_SNAPSHOT_OWN_ROWS_VECTORS=1`). Which rows of the node's own database (65) the loader of a snapshot file takes. Each case: `name`, `logIds` (the ids of the blocks of the file's block log, hex), `key`, `value` (hex), `taken`. A file with a row that is not taken is refused whole; `refusal` is the text, which is followed by the key in upper-case hex |
| `state-delta-reference.json` | `libraries/psibase/native/tests/StorageLayoutTests.cpp` (target `StorageLayoutTests`), test case `storage layout: the reference of a block's state delta, as state-delta-reference.json has it` (`../state-deltas.md`, sections 6 and 6a) | `rust/node/psinode-native/tests/state_deltas.rs` (`a_node_loaded_from_a_snapshot_refuses_a_block_that_names_another_delta`, which also makes the file: `PSIBASE_WRITE_STATE_DELTA_VECTORS=1`). Every key of the fork database of a store as a snapshot load leaves it, with the bytes of the head's key and of the reference of the head's delta (`01 <block id> 21`); the same entry on a node that ran the block; what such a store does not have |
| `state-checksum.json` | `libraries/psibase/common/tests/state_checksum.cpp` (target `psibase-common-tests`), test cases `state checksum: the vectors` and `state checksum: the form that is refused` (`../state-deltas.md`, section 6a) | `rust/node/psinode-native/tests/index_vectors.rs` (`index_bytes_vectors`, which also makes the file: `PSINODE_WRITE_INDEX_VECTORS=1`, and reads it back). `StateChecksum` in its four packed forms: one checksum each of the forms of 65 and 107 bytes (no `eventsRoots`), three each of the forms of 162 and 203 bytes (eight in all): the members, `packed`, and `signed` (the 36 bytes a producer signs); `refused`: packed bytes that are not a checksum's one form |
| `claim-without-service.json` | `libraries/net/test/test_claim_without_service.cpp` (target `test_consensus`), its four test cases `claim without service: ...`; `libraries/net/test/test_delta_attest.cpp` (the same target), test case `delta attest: a commit of a producer without a key has the empty proof`; `libraries/net/test/test_snapshot_tools.cpp` (the same target), test case `a snapshot file of a chain whose producer has no key` (the cases of a state signature of a snapshot, on a file `psibase load-snapshot` is given in a psitest process) (`../header-v2.md`, L4) | `rust/node/psinode-native/tests/state_deltas.rs` (`a_block_of_a_producer_without_a_key_has_the_empty_signature`) and `native_functions.rs` (`a_transactions_claim_that_names_no_service_is_refused`). Written by `claim_without_service_vectors.py` beside it, which `tools/check-vector-makers.py` holds the file to: where a proof is held to a claim that names no code, with the proof and whether it is taken |
| `consensus-change.json` | `libraries/net/test/test_consensus_change.cpp` (target `test_consensus`), test case `consensus change: the vectors` (the 18 cases, each through `checkConsensusChange` of `psibase/headerValidation.hpp`, a refusal with its text); the seven test cases `consensus change: ...` after it hold a producer's blocks, a service's writes, the headers a node is sent and a node that joins to the same rule and to L6 (`../header-v2.md`, L5 and L6) | `rust/node/psinode-native/src/header_validation.rs` (`consensus_change_tests::a_change_of_consensus_changes_one_thing`, which also makes the file: `PSIBASE_WRITE_VECTORS=1`, and reads it back). For each case the consensus a header changes from and the one it announces, both packed, whether the header is taken or refused, and the text |
| `storage-billing.json` | `libraries/psibase/native/tests/PsizamTests.cpp` (target `PsizamTests`), test cases `storage billing vectors: sequences` and the case that reads `cost`, `costOfLengths` and `usage` (to be written with the C++ function, gofractally/psibase#2509; until then the C++ cases read the sections of the rule before) | `rust/node/psinode-native/tests/native_functions.rs` (`storage_usage_is_as_the_vectors_say`) and `rust/node/psinode-native/src/native_functions.rs` (`the_storage_cost_is_as_the_vectors_say`); the rule is `../storage-billing.md`. The file is NOT made by a node's tests and not kept by hand: `tools/gen-storage-billing-vectors.py` is a model of the rule written from the document, and writes it (`--check` fails when the file in the tree is not what it writes). `cost`: `n` and what a row of `n` bytes is counted as (0 to 300, then up to 2^64 - 1); `costOfLengths`: the same given the two lengths; `sequences`; `usage` |
| `candidate-key.json` | `libraries/net/test/test_candidate_key.cpp` (target `test_consensus`), test case `the proof of a candidate key is as the vector says and VerifyK1 takes it` (the preimage and the digest of `psibase/candidateKey.hpp`; `VerifyK1` on a chain whose producer has the file's key takes the file's proof and the proofs the node makes, `psibase/proveKey.hpp`, and none for another account; the answers of `POST /native/admin/keys/prove`). Not consensus: an admin call of the node. The Producers service, which takes the proof, reads a copy of the file in its test (`packages/system/Producers/test`) | `rust/node/psinode/tests/consensus_sim/candidate_key.rs` (which also makes the file: `PSIBASE_WRITE_VECTORS=1`). The proof that a node holds a block key, for the account that registers it as a candidate (`POST /native/admin/keys/prove`): the tag, the account, the claim and its packing, the bytes that are hashed, the digest, a test key and its proof |
| `delta-attest-rules.json` | `libraries/psibase/native/tests/DeltaAttestRulesTests.cpp` (target `DeltaAttestRulesTests`), test cases `delta attest rules: the rules as a block is applied` (the 71 cases) and `delta attest rules: the rows of the first blocks of a chain` (`freshChain`); `libraries/net/test/test_delta_attest.cpp` (target `test_consensus`), test case `delta attest: the rows of the first blocks of a chain` (`freshChain`, on running nodes); `libraries/psibase/native/tests/PsizamTests.cpp` (target `PsizamTests`), test case `A service's writes to the rows of attesting are as the vectors say` (`serviceWrites`; `../delta-set-attestation.md`, section 9, "The rules, as a block is applied") | `rust/node/psinode-native/tests/delta_attest_rules.rs` (71 cases: a state, a block, accepted with exactly these rows after or refused; signatures of fixed secp256k1 keys) and `rust/node/psinode-native/tests/state_deltas.rs` (`the_rows_of_attesting_on_a_fresh_chain`: the member `freshChain`) and `rust/node/psinode-native/tests/native_functions.rs` (`a_services_writes_to_the_rows_of_attesting_are_as_the_vectors_say`: the member `serviceWrites`, a service's puts and removes in tables 25 and 26). The file is NOT made by the Rust tests: `delta-attest-rules.py`, beside it, is a model of the rules written from the document, and writes the outcomes |
| `join-fallback.json` | `libraries/net/test/test_delta_join.cpp`, test case `delta join: the fallback vector` (target `test_consensus`). The case before it in that file makes the file: `PSIBASE_TEST_JOIN_FALLBACK_VECTOR=FILE test_consensus "[fallback]"` | a Rust joiner run through it (the path, or `PSIBASE_JOIN_FALLBACK_VECTOR`). A join by state deltas that falls back twice (`../state-deltas.md`, section 12): a chain of 40 blocks whose producers change at blocks 30 and 34, so that the delta sets at blocks 35 and 31 are within a change of consensus and the set at block 27 is not; the trusted block is 38. `trusted`: its id. `steps`: for each request of the joiner in turn, `request` (the text it sends), `frames` (every message a node answers that text with, as hex), `taken` (the messages a join that ended took: it needs no more, and the node sends on to its head; or the messages before the one that is refused, which is message `taken` + 1) and `refused` (the joiner's words, or null). `head`: the number and id of the block the joiner ends at. `state`: how many rows `native` and `service` then have and the SHA-256 over every row of `native`, then of `service`, in key order: the database's number (2, 0), the length of the key, the key, the length of the value, the value, each number as eight bytes, low byte first. The messages hold the services of the build that made the file: another build makes other bytes |
| `service-count.json` | `packages/psibase_tests/test/test_service_count.cpp` (in `psibase-tests.wasm`, under psitest: `t-psibase-tests`) | the same wasm under `psitestr` (`rust-node-service-count`); the rule is `../service-count.md`. It also pins, by name, what the default test chain calls in every transaction, what it calls once `transact` names a billing service (`billed`), and the messages |
| `called-services.json` | not yet (`../service-count.md`, "What a privileged service is told"; `../cpp-follows.md`: the node program written in C++ does not have the host function `getCalledServices`) | `rust/node/psinode-native/tests/native_functions.rs` (`called_services_are_as_the_vectors_say`). What a privileged service is told by the host function `getCalledServices`: `accounts` (number, code, flags), and for each of `cases` the calls of one execution and the bytes the asking service is told (`answer`) or the words it is refused with (`refused`); `texts`, the two refusals. Made by `called_services_vectors.py`, beside it, which works the answers out from the rule and shares no code with a node: `python3 -I called_services_vectors.py .` writes it, `--check` compares; `tools/check-vector-makers.py` holds the file to it |
| `billing-interface.json` | `packages/system/Transact/test/Transact-test.cpp` (in `Transact-test.wasm`, under the tester: `t-Transact-test`), test case `The records of the billing interface are the bytes of the vectors`; the widths, the caps and the first shapes are `static_assert`s of `packages/system/Transact/include/services/system/BillingInterface.hpp`. Written by reading, not run yet | `rust/psibase/tests/billing_interface_cases.rs`: `the_seam_vectors_read_the_same_in_both_languages`, which also writes it (`PSIBASE_WRITE_BILLING_INTERFACE_VECTORS=1 cargo test -p psibase --test billing_interface_cases`: the bytes are the format's packer's), beside `the_records_of_the_seam_keep_their_first_shape` and `an_older_reader_drops_an_appended_member_and_a_newer_one_reads_absent`. The records `transact` hands the service that bills and is answered with (`rust/psibase/src/services/billing.rs`): `records`, the width of each record and of the argument list of its action, and whether it declares a cap (`recordCap`); `cases`, values of each record member by member with the bytes of the record (`packed`) and of the action's argument list (`arguments`); `grown`, packings of a later form of a record, which a reader of today reads as the case each names. How a record grows is the format's rule (pssz-spec.md, section 3.1, "Evolution and width", and sections 7.5 and 7.6) |
| `account-names.json` | not yet (the coder's own pinned rows are in `libraries/psibase/common/tests/name.cpp`) | `rust/psibase_names/src/tests.rs`, test `the_shared_vector_file_is_what_this_coder_gives`, which also writes it (`PSIBASE_WRITE_ACCOUNT_NAME_VECTORS=1 cargo test -p psibase_names`). The browser's coder reads it in `packages/user/Supervisor/ui/src/account-number.test.ts` |
| `signed-transaction.json` | `libraries/psibase/common/tests/claims_vectors.cpp` (target `psibase-common-tests`), the test cases `claims: what a key signs is as the vectors say`, `the header packs to the 13 bytes of the vectors, each way`, `the head a signer reads packs to the 67 bytes of the vectors, each way`, `a sign-in's own data packs to the bytes of the vectors, each way`, `a signed transaction packs to the bytes of the vectors, each way`, `each transaction of the vectors unpacks and packs back to its bytes` and `the block an index names is as the vectors say` (`../claims.md`, sections 2 to 4; gofractally/psibase#3275) | `rust/psibase/tests/claims_vectors.rs` (the id, what a key signs, the block an index names; the `header` cases not yet); written by `claim_vectors.py` in this directory, which packs by itself. THE FILE HOLDS CLAIMS OF 32 BYTES, a claim alone (`claim`), claims with a longer fixed part that are taken (`takenLonger`) and transactions that are refused for their claim (`refused`): the Rust library's test reads the three members (`a_claim_packs_its_32_bytes`, `a_claim_with_a_longer_fixed_part_is_taken_as_its_known_members`, `a_claim_the_reader_of_a_record_does_not_take_is_refused`), and `rust/psibase/tests/claim_shapes.rs` pins what the one reader does with each shape at each door; no other reader reads them yet, and no test of the library written in C++ does (`../cpp-follows.md`); the readers named here still read a claim of 8 and are moved with the width (`../claims-build.md`, H.9; the section for a reader in another language, below) |
| `signing-head.json` | `libraries/psibase/common/tests/claims_vectors.cpp` (target `psibase-common-tests`), test case `claims: a head that gained a member is read, and slots that are not offsets are refused` (the format's reader, `psio::validate_pssz` and `psio::from_pssz`). Written by reading, not built or run yet | `rust/psibase/tests/signing_head_cases.rs`: `the_file_holds_the_cases_as_the_packer_makes_them`, which also writes it (`PSIBASE_WRITE_SIGNING_HEAD_VECTORS=1 cargo test -p psibase --test signing_head_cases`: the bytes are the format's packer's, from a record that is the head's members and one optional after them), and `a_head_that_gained_a_member_is_read_and_slots_that_are_not_offsets_are_refused` (`SigningHead::of_packed`, the reader every Rust signer reads a head with). The node tests' Python helper reads the same file without a node (`programs/psinode/tests/test_psibase_types.py`, `test_signing_head_cases`, through `psibase.unpack_signing_head`). Not consensus: the head a signer reads (`../claims.md`, section 8) as a record that gains a member, by the pSSZ specification, sections 7.2 and 7.3 and pssz-optional-evolution.md, which has the refusal (gofractally/psibase#3481: the three cases a reader by place and a reader of the format read differently) |
| `claim-gas.json` | the same file, the test cases `claims: the budget pattern is as the vectors say`, `the limit in force and when it may change are as the vectors say` and `the sum over a transaction's claims is as the vectors say` (`../claims.md`, section 7) | `rust/psibase/tests/claims_vectors.rs` (every member; of `table` the number, the key, the default record, the row, `puts` for the rule of the record, `changedBy` for the rule of the transaction that changes the pair, and `page`); the node: `rust/node/psinode-native/tests/native_functions.rs` (`a_put_of_the_claim_gas_row_is_as_the_vectors_say`: `table.puts`, `table.removed`, `change`; `a_transactions_proofs_are_held_to_its_budget_as_the_vectors_say`: `budget`, each case that code can make, as a transaction checked by the node; `a_change_of_the_claim_gas_pair_by_a_transaction_is_as_the_vectors_say`: `table.changedBy`) and `tests/state_deltas.rs` (`a_claim_gas_row_in_a_delta_is_held_to_its_form_and_its_key`: `table.rows`, `table.row`); written by `claim_vectors.py` |
| `claim-gas-unit.json` | not yet (`../claims.md`, section 7; `../claims-build.md`, 4.1 and 4.4) | `rust/node/psizam/src/engine/config.rs` (`what_each_cost_table_counts`, `the_count_is_the_same_however_the_engine_is_set`, `a_limit_is_exact_when_the_call_is_given_one_more`, `code_that_never_ends_stops_when_its_gas_is_used`), which also makes the file: `PSIZAM_WRITE_CLAIM_GAS_UNIT_VECTORS=1 cargo test -p psizam --features engine --lib -- engine::config::tests --test-threads=1`. The unit of a claim's gas, which is what the engine counts for a run of verify code under the node's cost table. A case is run in the order a node enters a claim's code: the instance is made, then given its gas, then the function its start section names runs, then its export `start`, then `run`. `counts`: 40 small modules, each with its bytes, the argument its export `run` is called with, what all of that has used when the call ends, and the count by hand. `limits`: four modules with what a call does for each amount of gas around what it uses, one for each place the engine looks at the gas left and one whose start section's function uses part of it. `no_end`: three modules that never end (a loop in the start section's function, in the export `start`, in the call), each failing with nothing left whatever it is given |
| `claim-gas-costs.json` | not yet (`../claims-build.md`, 4.1, "The table, whole") | `rust/node/psizam/src/engine/config.rs` (`the_cost_of_every_operator_is_written_out`), which also makes the file: `PSIZAM_WRITE_CLAIM_GAS_COST_VECTORS=1 cargo test -p psizam --features engine --lib -- the_cost_of_every_operator`. The cost table the node gives the engine for a run of verify code, whole. `operators`: what each operator the engine knows counts where it is executed, by the engine's name for it and in the engine's order (1 for every one but `Else` and `End`, which count nothing, and the 86 that weigh more). `bySize`: what is counted more for each byte, page or element of an operator whose work has a size. `node`: what the node draws from the same gas besides, which the engine does not count: for a call to the node, for a byte it copies, for a byte `sha256` hashes, and the share of a chain's `setup` that each 64 KiB page of an instance's memory costs (`../claims-build.md`, 4.1, "The node's calls" and "Memory"). The test compares the file with the table byte for byte, so an engine whose own table changes cannot change a count unseen |
| `claim-code.json` | not yet (`../claims.md`, section 7; `../claims-build.md`, 4.9: the native node program written in C++ refuses no externref yet) | `rust/node/psizam/tests/claim_code.rs` (`admission_follows_the_vectors`). What the code a claim names may hold: what a service's code may, a float, a vector and an atomic operator among it. `cases`: 117 modules, each with its bytes and what a node says of it where it admits code to run it by its hash: `accept` (101), or `refuse` with the `text` (16, each with `refused_by`: `admission`: admission's own, of every code). Each of the types f32, f64 and v128 as a parameter, a result, a local, a global, the result of a block, of a loop and of an `if`, the type of a `select` that states one, and a parameter of a function type that no function has; each of the three as the type of a group of no locals; the operator of floats at each end of each range of their numbers and the operator just outside each end (0xA7 among them); two operators of the prefix 0xFD and two of the prefix 0xFE; a module of integers alone, with an integer type as a parameter, a result, a local, a global and the result of a block; each of i32 and i64 in each of the other four places, accepted; the reference type funcref in each of the nine places, accepted; the reference type externref wherever a module writes it, refused by admission (16: in each of the nine places; as the type of a group of no locals; a table of it; an element segment that states it and is kept for the code to use, and one that declares, each with one item and with none; `ref.null` of it in a function); funcref where no value type is written (a table of funcref; an element segment that writes that type, with the flags 5, 6 and 7) and the operators of references (`ref.null` of funcref, `ref.is_null`, `ref.func`, `table.get`, `table.set`, each alone and all reached in one module), accepted; the other operators of tables (`table.init`, `elem.drop`, `table.copy`, `table.grow`, `table.size`, `table.fill` and `call_indirect`, each alone and all reached in one module), accepted; a module whose custom section `target_features` names `simd128` and that holds no vector operator and no vector type, accepted (of this section admission reads the name alone). Every module but those 16 is admitted as code under the default limits, asked without the rules for a service and under code version 0. The file is NOT made by the Rust tests: `claim_code_vectors.py`, beside it, puts every module together byte by byte (`python3 -I claim_code_vectors.py --check` writes nothing and fails when the file is not what it writes), and the file is held to be what that program writes by `tools/check-vector-makers.py` (the test `vector-files-are-their-makers` of the build) |
| `claim-code-run.json` | not yet (`../claims.md`, section 7; `../claims-build.md`, 4.9: the native node program written in C++ hands its compiler a module as its author wrote it) | `rust/node/psinode-native/tests/native_functions.rs` (`a_claims_code_is_run_as_the_run_vectors_say`). What a node does with code a claim names where the code holds what admission does not judge, or declares the one-page profile. `cases`: 81 modules, 53 accepted and 28 refused, each with its bytes and what the check of a transaction's one claim that names it comes to: `accept`, with `counted`, what the run used but for what hangs on the pair, or `refuse` with the `text`. Code that accepts, alone (it has no custom section at all) and with each of eleven custom sections after everything it holds and before it (`webidl-bindings` and `wasm-interface-types`, of which the engine's compiler refuses a module; `psizam.stack-costs` of no cost, of one cost for two functions and of 2^30 bytes for each; `psizam.defer-start`, empty and not; `name`; `.debug_info`; `metadata.code.branch_hint`; `target_features`), and code whose start function accepts, alone and with three: every one is accepted and counts what the code without the section counts, since nothing an author writes in a custom section reaches the compiler (27 modules: ten of them hold that the section is left out, those of `webidl-bindings`, of `wasm-interface-types`, of costs of no byte and of one cost for two functions, which the compiler refuses if it is handed them; fifteen hold that the section changes nothing, and the engine as it is would take those handed on as well). And nineteen codes of one page that may never be more, each with a section `psizam.execution` that declares the one-page profile in its two forms (pointers of 16 bits, and of 32) and, for sixteen of them, without the section (54 modules): the address 65,536 read as the byte 0 and 4,294,967,295 written as the byte 65,535; a byte and eight bytes written above the page (the bytes 131,070 to 131,077) and read back, with the bytes 65,534 and 65,535 of the page still zero after the one byte is written through the address 65,535 and the offset 65,535 (the first is what a sum cut to 16 bits would write, the second what a store that added no offset would); those bytes zero as a run begins; a call to the node handed a byte above the page, the byte at the address 65,536, and no bytes at 65,537 and at 65,536; `memory.grow` and `memory.size`; `memory.fill` of one byte at 65,536 and of none at 65,536 and at 65,537; `memory.init` of one byte and of none to 65,536; `memory.copy` from above the page, and of one byte and of none to 65,536; a data segment of one byte at 65,536. The check of every case is made twice and comes to the same. The file is what the table of that test makes, and the test holds it to that (`PSIBASE_WRITE_CLAIM_RUN_VECTORS=1` writes it); each count is stated in the table by the rule's numbers and is read from no run |
| `code-hash.json` | `libraries/psibase/common/tests/claims_vectors.cpp` (in `psibase-common-tests`), the test case `claims: the hash of code is as the vectors say` (`codes`), written and not built or run yet; `entry` not yet (`../claims-build.md`, H.5) | `rust/psibase/tests/claims_vectors.rs` (`the_hash_of_code_is_as_the_vectors_say`: `codes`; `the_entry_to_a_claims_code_is_the_files_bytes`: `entry`); the pages' library (`packages/user/CommonApi/common/packages/common-lib/test/transaction-bytes.test.mjs`: `codes`). What names verify code: the hash of its bytes, all 32, and nothing shorter. `codes`: three codes by their bytes, each with its hash. `entry`: the one action a node enters the code of a claim with, as two values: `action`, as it is entered and as a trace has it (`sender` 0, `service` 0, the data beginning with the 32 bytes of the hash), and `handed`, what the code is handed (the same without the 32 bytes); five cases, one of them a hash whose first eight bytes are zero, which names code as any other does, and the last made from a transaction whose claim has a longer fixed part (`takenLonger` of `signed-transaction.json`; `transaction`, and `carried`, the claim's bytes in it): the arguments hold the claim IN ITS PLAIN FORM, packed from what was read of it, which is what the code is handed whatever the transaction carried (the library's `make_verify_of`). Written by `claim_vectors.py` |
| `code-entries.json` | `libraries/psibase/common/tests/code_entries_vectors.cpp` (in `psibase-common-tests`; the test cases `code entries: every row of the vectors is judged as the file says`: every member but `put` and `sweep`; `code entries: every near neighbour of a row is judged as the vectors say`: `sweep`); the node: `libraries/psibase/native/tests/PsizamTests.cpp` (`A code entries row a service puts is taken or refused as the vectors say`: `rows`, each as a service's put, and `put.cause`) and `PsitriDatabaseTests.cpp` (`a record of native in a delta is held to the write check of its table`: `rows`, each as a put record, and `put.deltaPrefix`); `HostApiConformanceTests.cpp` compares the case `native: code entries row format` of `../host-api-vectors/conformance.json`. Written, not built or run yet (gofractally/psibase#3374) | `rust/psibase/src/native_tables.rs` (`code_entries_tests::every_row_of_the_vectors_is_judged_as_the_file_says`: every member but `put` and `sweep`; `every_near_neighbour_of_a_row_is_judged_as_the_vectors_say`: `sweep`); the node: `rust/node/psinode-native/tests/native_functions.rs` (`a_code_entries_row_that_breaks_a_rule_is_refused_in_the_rules_own_words`: `rows`, each as a service's put, and `put.cause`; `a_privileged_service_writes_an_accounts_code_entries`: the rows with `skipping`) and `tests/state_deltas.rs` (`a_code_entries_row_in_a_delta_is_held_to_its_canonical_form`: `rows`, each as a put record, and `put.deltaPrefix`). The further code entries of an account, one row of native table 34: the key, the packed row, the canonical form a row is held to wherever a node takes one, the order the rules are looked at, the words of each refusal, rows with a member a node does not know (`skipping`: what a reader that skips such members reads from them), and what the check says of every near neighbour of four rows (one of them a row the check refuses); written by `code_entries_vectors.py`, and held to be what that program writes by `tools/check-vector-makers.py` (the test `vector-files-are-their-makers` of the build) |
| `stored-code.json` | `libraries/psibase/native/tests/StoredCodeVectorsTests.cpp` (target `StoredCodeVectorsTests`; `../claims.md`, section 5) | `rust/psibase/tests/claims_vectors.rs` (every member but `rows`) and the node in `rust/node/psinode-native/tests/native_functions.rs` (`a_code_row_is_held_to_the_size_stated_for_it`: `streams`, `stated`, `rows`, `limit`, `row`; `a_code_row_is_counted_as_four_times_what_it_inflates_to`: `counted`, written and removed); the C interface in `rust/psibase_code_c/tests/c_interface.rs` (`streams`, `stated`, `limit`); written by `claim_vectors.py` |
| `code-window.json` | none: the native node program has no compressor of its own and calls the Rust crate through its C interface (`rust/psibase_code_c`), whose test, beside, reads the file | `rust/psibase_code_c/tests/c_interface.rs` (`the_window_a_stream_states_is_the_one_the_vector_file_gives`: every case against `psibase_code::code_window_bits`; the first bits of a stream of the quick setting for every case up to 1 MiB and for the first case of 2^22 and of 2^23, and of the published setting for the cases up to 64 KiB and the two at the edge of 2^18; so every window up to 2^23 is in a real stream that is read back, and 2^24 in none here: the code crate's own test (`rust/psibase_code/src/lib.rs`, `a_stored_module_is_compressed_in_its_own_window_and_comes_back`) compresses each stored module in the widest window as well and checks the first bits of that stream). NOT A RULE OF THE CHAIN: the window the tools' compressor states for a module of a length, at its edges, and the bits a stream begins with for each window. No compressed bytes and no id are in it. Written by `claim_vectors.py` |
| `checkers.json` | `packages/user/CommonApi/test/CommonApi-test.cpp` (in `CommonApi-test.wasm`, under psitest: `t-CommonApi-test`), test case `common-api answers the bytes of doc/consensus/vectors/checkers.json`: what the server answers at `GET /common/checkers` (`../claims-build.md`, 3.4). Written, not built or run yet | `rust/psibase/tests/claim_hashes.rs` (`the_reader_of_the_checkers_takes_and_refuses_what_the_vector_says`: what a READER takes and refuses) and `rust/psibase_checker_list/tests/vector.rs`; the pages' library (`packages/user/CommonApi/common/packages/common-lib/test/checkers.test.mjs`); the node tests' Python signer reads the same file without a node (`programs/psinode/tests/test_psibase_types.py`, `test_signer_claims.py`). THE FILE HAS ONE MAKER, `claim_vectors.py` of this folder, and no other program writes it. THE FILE HOLDS ENTRIES OF 40 BYTES with `codeHash`: the Rust readers, the pages' library, the C++ test and the Python signer named here read that (`../claims-build.md`, H.9) |
| `p256-checkers.json` | `packages/psibase_tests/test/test_verifier_differential.cpp` (in `psibase-tests.wasm`, under psitest: `t-psibase-tests`), test case `P-256 verifiers: coordinates not below the prime and digests of 0 modulo the order`: each case is put to the `verify-r1` the chain holds, to `verify-r1` as built from C++ (`VerifyR1.wasm`) and to `verify-br1`, and each of the three is held to the rule's answer, but `verify-br1` over a digest of 0 modulo the group order: the test names the two cases of a valid signature there and holds it to its refusal | the same wasm under `psitestr`. Not a rule between nodes: what a checker of P-256 answers. Fourteen cases, each a key, a digest and a signature with the rule's answer: a key with a small X or a small Y written as it is and with the field prime added to that coordinate (the same point to arithmetic modulo the prime, and no writing of a key); r of zero; a valid signature of a digest that is 0 modulo the group order, and r of zero over such a digest (no hash gives one: 32 zero bytes, or the bytes of the order). Written by `p256_checker_vectors.py`, beside it, which works the curve and each answer out in whole numbers and shares no code with a checker: `python3 -I p256_checker_vectors.py .` writes it, `--check` compares; `tools/check-vector-makers.py` holds the file to it |
| `tail-calls.json`, `tail-calls/*.wat` | not yet (`../tail-calls.md`, section 10: the native node program written in C++ refuses code version 2 until its half is built) | `rust/node/psizam/tests/tail_calls.rs` (`admission_follows_the_vectors`, `runs_follow_the_vectors`; `the_vectors_file_is_what_the_cases_say` writes the file with `PSIBASE_WRITE_VECTORS=1` from the cases stated in the test and the `.wat` modules). Code version 2: which modules with a tail call are admitted and with which stack costs, the text of each refusal, and what the stack budget does at a tail call, to the byte (`../tail-calls.md`, section 9, says how to read it). The vectors of fuel for version 2 are not here but beside the engine's other vectors of gas, in their form: `rust/node/psizam/tests/engine-data/gas-vectors-tail-calls.txt` (`fuel_follows_the_gas_vectors_of_version_2`; `../tail-calls.md`, section 6) |
| `sub-accounts.json` | `packages/system/Accounts/test/src/Accounts-subaccounts-test.cpp` (in `Accounts-test.wasm`, under psitest: `t-Accounts-test`), test case `accounts: a sub-account's name is as the vectors say, and the query answers by it`: every case of `labels` that is taken, made on the default chain (the Rust build of `accounts`); the C++ readers of an account's row (`numberedName` of `Accounts.hpp`, and the accounts query) are held to the member `numbered`, and the two actions as the test packs them to `calls`. Written, not built or run yet. Nothing else of the file yet: the C++ builds of `accounts` and `setcode` have none of the five actions (`../cpp-follows.md`, gofractally/psibase#3612) | `rust/node/psinode-native/tests/system_services.rs`, on chains that run the stored modules of the two services: `a_sub_accounts_label_is_as_the_vectors_say` (every case of `labels`, and `calls`), `an_accounts_auth_sequence_moves_as_the_vectors_say` (every case of `moves`), `a_move_of_a_primarys_number_ends_what_its_sub_accounts_did_as_it_as_the_vectors_say` (every case of `familyMoves`), `a_sub_account_is_let_act_as_its_primary_as_the_vectors_say` (every case of `actsAs`), `a_sub_accounts_code_and_auth_service_move_its_number_as_the_vectors_say` (`links`); `an_action_sent_as_a_sub_account_is_run_or_refused_as_the_vectors_say` (every case of `sends`, on chains that run the stored module of `transact` too), `a_sub_account_acts_as_its_primary_for_what_each_auth_service_lets_its_own_word_do` (every case of `byAuthService`, on chains that run the stored modules of `transact`, `auth-sig`, `auth-delg`, `auth-multi`, `auth-any`, `auth-none`, `auth-dyn` and `staged-tx`), `who_lets_a_sub_account_act_as_an_account_is_who_controls_the_account` (every case of `setActAsBy`, on the same modules), `the_owners_entry_is_no_way_round_what_set_act_as_asks` (every case of `setActAsByOwner`, on the stored modules of `accounts`, `transact` and `auth-sig`), `the_record_another_auth_service_will_go_by_is_written_by_who_controls_the_account` (every case of `inWaitBy`, and `keptForControl`), `an_account_changes_its_record_in_wait_at_auth_sig_only_with_that_records_owner_key` (every case of `ownRecordInWait`) and `a_control_list_is_kept_where_its_account_acts_for_another_account` (every case of `forAnotherAccount`), the three on the stored modules of `transact`, `auth-sig`, `auth-multi`, `auth-dyn` and `auth-delg`; `texts` is read by those and by `setcode_gives_an_account_stored_code_by_its_hash` and `accounts_is_told_of_changed_code_by_setcode_alone`. Not a rule between nodes: what the `accounts` service does with the name a primary account gives a sub-account, what the `accounts` and `setcode` services do with the number that ends what was signed for an account before (`authSequence`), how a primary account lets a sub-account act as it (`setActAs`) and what ends that, and what `transact` does with an action sent as a sub-account, by the answers of the auth services too. `labels`: nineteen calls of `setSubName`, each with the label the sub-account had and the byte `state` of its row before the call, and after it `fullName` of the row, every row of the index of labels under the primary (key and value) and the two names of the sub-account (`numbered`, the name its number is written with, by which it is found: its primary's name, `+` and its number; `shown`, how it is shown to a person: its primary's name, `/` and the label), or the words the call is `refused` with. `moveSteps`: each move of an account (who sends which action, with what), whether it adds one to the number and what becomes of the two bits of `state`. `moves`: fifty moves of an account whose row has a stated number and `state`, each with the number, the `state` and how often the account is told after it, or the words it is `refused` with; two name an auth service that has no row, which is refused for every row. `familyMoves`: twenty-one moves of a primary account that has sub-accounts, or of one of them, each with the number and the `state` of every row of the family before it and after it, and how often each account is told: a move of the primary's own number takes the bit by which a sub-account acts as it from every sub-account that has it, with that sub-account's number (a sub-account's number at its end is left, and the bit goes all the same); or the words the move is `refused` with. `actsAs`: twenty-five calls of `setActAs`, by which a primary account lets a sub-account act as it, each with who sends it, the account it names, the auth service and the number it names, the `state` of the two rows and what the sub-account's auth service does when it is asked whether it takes it, and after it the number and the `state` of the sub-account's row, or the words it is `refused` with, or that it `fails` in the call of that auth service; the last (B25) is an old word of the primary to clear, which names the row as it was while an earlier bit stood and takes the bit given after it (`a_word_to_clear_that_lay_unsent_takes_a_bit_given_after_it` runs it as an approved proposal of a shared account that is sent late). `links`: two sub-accounts from their making on, with the number after each step. `ways`: the ways an action is sent as an account. `refusedByName` and `privileged`: the services no action of which is run as the primary account of a sub-account that acts as it: `accounts`, and every service whose code holds the privilege, by which it can itself act as another account (the ones the cases name). `ownWords`: what the auth service of a primary account answers when `transact` asks it whether the primary's own word is enough for an action its sub-account sends as it. `sends`: fifty-nine actions sent as a sub-account (one as a primary account), each with the way it is sent, whether the sender has a row, the `state` of the row, what the sender's auth service does when it is asked (in two cases it says yes only where it is asked about the account that sent and the action that was sent), what the sender's primary account is, the service whose action it is and what the primary's auth service says of the primary's own word (`ownWord`), and after it the account the action is run as, or the words it is `refused` with, or that the question was all there was (`asked`). `under`: the auth services a primary account is under in `byAuthService`, and how it stands with each. `byAuthService`: thirty-one actions sent as a sub-account that acts as its primary, whose primary is under `auth-any`, `auth-sig` (paused too), `auth-delg` (of an owner under `auth-sig`, paused too), `auth-none` and `auth-multi`: each with the service and the action, the answer of the primary's auth service about the primary's own word, which the file states and the test holds the service to, and the account the action is run as or the words it is `refused` with, and in `note` what else would refuse the action; Q14 to Q16 are refused because the service holds the privilege: the proposal of a staged transaction of the primary's own `setcode::setCode` (`staged-tx`), `setcode::setCode` for the primary itself, and `setcode::authCode`, the primary's consent to code (a sub-account that acts as its primary can never give the primary code); Q17 is `auth-delg::actAs` for an account the primary owns, which is run as the primary and refuses itself (`refusedBy`), because it asks for the keys of the transaction; Q18 to Q24, with Q03 and Q04, are every action of its own that `auth-sig` keeps for the owner key (eight names), each refused by the answer, and `setKeys`, which asks for no key itself, for a primary under `auth-delg` too (Q18); Q25 to Q31 are the actions by which ANOTHER auth service takes or replaces, on the sender's word alone, the record it will go by for the primary (`auth-sig::setKeys`, `auth-multi::setRecord` and `setDefiner`, `auth-dyn::set_mgmt`, `auth-delg::setOwner`), each for a primary under `auth-sig` or under `auth-multi`, which keep them for the account's control, and each refused by the answer; the sub-account's own auth service is a stand-in of the test in each, and Q15 and Q16 are run again with a sub-account that has a key of its own, which signs (`a_sub_account_that_acts_as_its_primary_gives_the_primary_no_code`). `setActAsBy`: five calls of `setActAs` by a primary account under `auth-sig` or `auth-multi`, each with how it is sent (the active key, the owner key, a staged transaction the active key proposes; the member keys of a send, those of a change of control) and whether it is taken, `refused` with these words, or left staged and not run (the proposal is then there as it was made, and the words a later `execute` of it is refused with are `executeRefused`): the action is kept for who controls the account, which the file states and the test holds each service to. `setActAsByOwner`: three calls of `setActAs` sent through the owner's entry of a primary account (`transact::asOwner`, signed by the key the accounts service keeps as the account's owner and by no other), each with what the sub-account's auth service does with `canActAsSys` and whether the action is taken, `refused` with these words, or `fails` in that call: the entry stands in the place of the word of the primary's auth service, which is not asked, and is no way round what the action asks by itself. `keptForControl`: seven lines, the actions of another auth service that `auth-sig` (four) and `auth-multi` (three) keep for their account's control because the action takes or replaces, on the sender's word alone, the record that service will go by for an account that is not under it (gofractally/psibase#3661); the tests read the two lists from the services' sources and hold these lines to them, name for name. `inWaitBy`: fourteen sends of such an action by an account under `auth-sig` or `auth-multi`, each name of `keptForControl` twice: with the account's ordinary word (the active key; the member keys of a send), `refused` with these words, and with its control (the owner key; the member keys of a change of control), `taken`. `ownRecordInWait`: the seven actions of `auth-sig` besides `setKeys` that change the sender's own record, each sent by an account under `auth-multi` that has a record in wait at `auth-sig`, with the member keys of a send and no claim of that record's owner key: `refused` by `auth-sig` itself with these words, which is why no other auth service's list has them (an action that asks a key of the record already in wait is not kept); and what the same comes to with a claim of that key too (`withItsOwnerKey`). `forAnotherAccount`: three sends of an action that `auth-sig` keeps for the owner key, each put to `auth-sig` about an account that does not send it for its own record: sent as a shared account whose member the account is (the shared account's own `setRecord`, signed with the member's key), sent as an account under `auth-delg` that the account owns (`auth-dyn::set_mgmt`), and sent by the account itself as the manager of another account (`set_mgmt` for that account); each signed with the account's active key and `refused` with these words, and what the same comes to signed with its owner key (`withTheOwnerKey`): a list of control actions goes by service and action, and reads neither whose record an action writes nor as whom it is sent. Made by `sub_account_vectors.py`, beside it, which works the answers out from the rule and shares no code with the services; `tools/check-vector-makers.py` holds the file to it |
| `checksum256-text.json` | `libraries/psibase/common/tests/checksum256_text_vectors.cpp` (in `psibase-common-tests`), test cases `Checksum256 text: every value of the vectors is written and read as the file says` and `Checksum256 text: every text of the vectors that is no value is refused`: the type's own text in plain JSON and in I-JSON, and the text through a schema with `psibase_types()` | `rust/psibase/tests/psio_leaf_types.rs` (`a_checksum256_is_the_text_the_vectors_say`): the type's own text, serde's, the GraphQL scalar's, and the text through a schema with `schema_handlers()`. The text of a hash of 32 bytes (`Checksum256`; gofractally/psibase#3610): 64 hex digits, capitals when written, either case when read, and nothing else is a value. The browser host's table of leaf types is held to the same file (`packages/user/Supervisor/ui/src/host/pql.test.ts`). Written by `checksum256_text_vectors.py`, beside, which reads and writes the text by itself; `tools/check-vector-makers.py` holds the file to it |
| `owner-change.json` | not yet: one form of the `accounts` service is built, the Rust one (`cmake/ServiceForms.cmake`), and this file is the least the C++ form is held to when it catches up (`../cpp-follows.md`, gofractally/psibase#3643) | `rust/node/psinode-native/tests/system_services.rs` (`a_change_of_owner_and_the_owners_freeze_are_as_the_vectors_say`), on chains that run the stored modules of `accounts`, `transact`, `setcode` and `auth-sig`: every step of the 21 cases. A case is one account on a chain of its own; a step is one block of a stated time, a transaction or the administration's hold or release. After each step: whether the transaction was taken or by which refusal it was not (`texts`: a name and words of the Rust service's refusal), the account's row of owners as bytes (table 2 of the service; `checker` stands for the hash of the chain's `verify-k1` code), the byte `state` of its row and whether it runs code, and of each sub-account a case names whether it was made and whether it runs code. What the cases hold a form to: the due time of a request and its edge (put in force in the second of `due`, not in the second before); that the key asked for accepts in a transaction it signs; one pending request, and a number never given twice; that a hold marks a request once and a release moves its due time by the time since the mark; which sends are refused while the account is held, and which once its owner froze it; that a freeze ends the pending request, is refused while the account runs code, and is undone by no action; that code another account sets with a consent the account gave ahead of its freeze, in the transaction that freezes it, is refused with that whole transaction; that an owner's entry is judged when its turn comes, the settle before it; that the freeze reaches every sub-account of the account, one made after it and one never made (nothing is sent as one, the code of one is not changed, and the freeze is refused while one runs code), and that the administration's hold does not (a held account's sub-account sends; its code, which the account alone sets, is given none until the release); that `setcode::removeAllCode`, sent by an account for itself ahead of the freeze, removes what the account and each of its sub-accounts runs, is taken where nothing runs code, and is refused for a sub-account. `order` is the order of the refusals of each action. Made by `owner_change_vectors.py`, beside it, which works the answers out from the rule and shares no code with the service; `tools/check-vector-makers.py` holds the file to it |

## The rule

A vector changes only in a commit that changes both tests, or that leaves
both passing. A change to a message format, to what is signed, or to an id
therefore shows up as a diff of this directory, next to the change of both
implementations.

## Headers here and the rule of the deployment root

Every block's header has `deploymentRoot`, and a node refuses a header
without it wherever it takes one (`../deployment-directory.md`;
`../header-v2.md`). Some files hold headers without it all the same. They
are examples of a packing. Their readers are tests of the packing, and
none gives such a header to a node as the header of a block:

| File | Its headers |
|---|---|
| `block-header-v2.json` | `cases`: without the root, marked `"use": "codec"`. `deploymentCases`: with it, the form a block's header has |
| `block-sections.json`, `consensus-finality.json`, `delta-attest.json` | made by hand from fixed values, without the root |
| `peer-messages.json` | the block of the captured `BlockMessage` frame is of a chain that ran before the rule: without the root |

The same holds of the captures of a running node that are kept beside
the node's tests (`rust/node/psinode-difftest/fixtures`,
`rust/node/psinode-prover/fixtures`): taken before the rule, read by
decoders only.

Files that a node makes by running blocks have the root in every header:
`state-delta-reference.json`, and
`rust/node/psinode-native/tests/data/index-block-vectors.txt`.

## `peer-messages.json`

One JSON array of objects. Every object has a `name` (its own), a `kind` and
a `source`: `captured` (bytes a node sent: the Rust node on 2026-12-18, under the
current account coding; possibly followed by
where in the stored capture) or `constructed` (built by the generator from
fixed values: the three `bft-proof-aggregate` entries). Bytes and checksums are lower-case hex, account
names are text, 64-bit integers are decimal text, smaller integers are JSON
numbers.

### `frame`

One peer message as it travels: the type byte, then the PSSZ of the message,
or of `SignedMessage<T>` for a message with a `signer`.

| Member | |
|---|---|
| `message` | the C++ struct name |
| `type` | the type byte |
| `enveloped` | the frame was the content of a `RoutingEnvelope`: it is decoded with the native dispatch table whatever its type (type 64 is then `WasmProducerMessage`, not the `x-peers` service's `IdMessage`) |
| `signed` | the frame is a `SignedMessage` |
| `frame` | the bytes |
| `log` | the text the C++ node logs for it after "Sending message: "; empty for a message of the `x-peers` service (types 64 to 67 off a socket) |
| `fields` | the decoded members, by their C++ names. A signed message lists the members of the message it carries. A block lists `blockId` (computed), a few members of its header, the number of transactions, `signature` and `auxConsensusData` |
| `signature` | of a signed frame: the signature |

A reader decodes `frame`, encodes it back to the same bytes, and finds
`message`, `type`, `log`, `fields` and `signature`.

### `signed-preimage`

What was signed in a signed frame: one for each distinct signed `frame`
vector, and at least one for each signed message type (`ConfirmMessage` 35,
`RequestVoteRequest` 36, `RequestVoteResponse` 37, `PrepareMessage` 38,
`CommitMessage` 39, `ViewChangeMessage` 40, `WasmProducerMessage` 64).

| Member | |
|---|---|
| `message`, `type`, `frame` | as above |
| `preimage` | the type byte, then the PSSZ of the unsigned message |
| `sha256` | of `preimage`: what the ECDSA signature is over |
| `signer` | the message's `signer` claim: `verifier` (the hash of the code that checks it, 64 hex digits) and `rawData` (for a secp256k1 key, the key's SubjectPublicKeyInfo) |
| `signature` | 64 bytes, `r` then `s` |

A reader builds the preimage from the frame two ways, as the sender does
(the decoded message packed again behind its type byte) and as the receiver
does (the type byte and `data` as carried), requires both to be `preimage`,
checks `sha256`, and verifies `signature` with the key of `signer`.

### `block-signature`

| Member | |
|---|---|
| `header` | the PSSZ of a `BlockHeader` |
| `blockNum`, `producer` | of the header |
| `blockId` | the id of the block |
| `preimage` | `00 ce a8 'B'`, then the id |
| `sha256`, `signer`, `signature` | as above; the signature is the `SignedBlock`'s, the claim is the producer's from the chain's consensus |

### `state-signature`

| Member | |
|---|---|
| `frame` | a `StateChecksumMessage` |
| `blockId`, `serviceRoot`, `nativeRoot`, `account` | its members |
| `state` | the PSSZ of the `StateChecksum` |
| `stateSha256` | its SHA-256 |
| `preimage` | `00 ce a8 'C'`, then `stateSha256` |
| `sha256`, `signer`, `signature` | as above, from the message's `StateSignature` |

### `bft-proof`

An irreversibility proof: the `BlockConfirm` a later block carries in
`auxConsensusData`.

| Member | |
|---|---|
| `auxConsensusData` | the PSSZ of the `BlockConfirm` |
| `header` | the PSSZ of the header of the block the proof is for |
| `blockNum`, `blockId` | of that block |
| `commits` | for each entry of the proof, in its order (ascending producer): `producer`, `signature`, the producer's claim as `signer`, and `preimage` and `sha256` of the `CommitMessage{blockId, producer, signer}` rebuilt for it (type byte 39, then its PSSZ) |
| `nextCommits` | the same for the proof's `nextCommits`, or `null` |

### `bft-proof-aggregate`

An irreversibility proof in its other form (gofractally/psibase#2399): one
signature, the sum of the producers', and a bitmap of who signed. No node has
sent one, so the three vectors are `constructed`, and nothing of them is of a
capture: their block is a header made by the generator from fixed values
(`aggregate_block` of `rust/node/psinode-difftest/tests/peer_vectors.rs`),
and the signatures are of the fixed test keys of
`rust/node/psinode-net/tests/vectors/bls.rs` (a producer's test key is the
IETF KeyGen of `"psibase finality test key: "` and its name padded with
spaces to 32 characters). The commits of `bft-proof-aggregate-next` are made
there too, each with a fixed secp256k1 key. A capture taken again does not
move these three, and the generator holds them by a test of their own
(`the_aggregated_proofs_are_current`).

| Member | |
|---|---|
| `auxConsensusData` | the PSSZ of the `BlockConfirm` |
| `header`, `blockNum`, `blockId` | the header of the block made for these vectors, its number and its id |
| `preimage` | what every producer signs: `00 ce a8 'F'`, then the id (36 bytes; C++ `AggregateCommitInfo`, Rust `aggregate_commit_preimage`) |
| `sha256` | of `preimage`: the 32 bytes handed to the verify service as the message |
| `commits` | the number of entries of the proof's `commits` (the form of one signature each; 0 where the producers prove by one signature) |
| `aggregate` | `null`, or the proof's `aggregate`: `producers`, `signers`, `signature` |
| `nextAggregate` | the same for the proof's `nextAggregate` |

`producers` lists the producers the bitmap is over, in ascending order of
their account numbers. That is the order of the 64-bit VALUE of an
`AccountNumber` (how `ProducerSet` orders producers, and the order a leader
is chosen by), not the order of the names as text. For plain names the two orders are the
same; they differ for sub-accounts (`prod+9` is before `prod+10`), and
`bft-proof-aggregate-ten` has ten producers with two such (and so two bytes of
bitmap). For each: `producer`, its finality claim `finality` (`verifier`
the hash that stands for the code that checks BLS signatures, the SHA-256 of
the text `psibase consensus vector: code of verify-bls`; `rawData` the
48-byte key), `signed`, and `signature`, its own
signature of `sha256` (96 bytes; present whether or not it is in the sum).
`signers` is the bitmap: producer i is bit (i mod 8) of byte (i div 8), the
least significant bit first; exactly ceil(n / 8) bytes, the bits past the last
producer zero. `signature` is the sum of the signatures of the producers
named.

A reader decodes `auxConsensusData` and encodes it back to the same bytes,
rebuilds `preimage` and `sha256` from the header, finds the bitmap to be the
one encoding of the `signed` members, and (the Rust reader, which has the
curve) verifies every producer's signature and the sum against the keys of
the producers named. The C++ node's check of the signatures is the
`verify-bls` service's test, on `bls.json`.

## `consensus-finality.json`

What `Producer::finality` and `Consensus::aggregateFinality` do to the bytes
and the hashes of a consensus (gofractally/psibase#2399). One array of cases;
each lists the members of a consensus and pins what they give:

| Member | |
|---|---|
| `algorithm` | `bft` or `cft` |
| `producers` | `name`, `auth` and `finality` (a claim, or `null`). A claim is `verifier`, the hash of the code that checks it (64 hex digits), and `rawData` |
| `services` | `codeNum`, `codeHash`, `vmType`, `vmVersion`, in ascending order of the accounts' numbers |
| `aggregateFinality` | the hash of the code that checks the one signature (64 hex digits), or `null` |
| `pending` | `null`, or the block number of a pending change to the same consensus |
| `hasMembers` | whether any producer has `finality` or the consensus has `aggregateFinality` |
| `consensus` | the PSSZ of the `Consensus` (the `wasmConfig` is the default one) |
| `jointConsensus` | the PSSZ of `JointConsensus{current, next}` |
| `consensusState` | its SHA-256: what a header's `consensusState` holds |
| `header` | a header that starts the consensus: its `previous`, `blockNum`, `producer`, `term`, `commitNum` (every other member default, `consensusState` as above, `newConsensus` the consensus), `packed` its PSSZ, and `blockId`. THESE ARE BYTES FOR THE CODEC AND FOR THE ID, NOT HEADERS A BLOCK COULD HAVE: none has a `deploymentRoot`, which every block's header has (`../header-v2.md`, rule 6) |

EVERY CLAIM OF A CASE NAMES CODE OF THE CASE'S OWN LIST, so that no case is a
consensus a node refuses (`../header-v2.md`, L5). The two hashes stand for
code and nothing runs them: a block key is under the SHA-256 of the text
`psibase consensus vector: code of verify-k1`, and a finality key and
`aggregateFinality` under that of `psibase consensus vector: code of
verify-bls`. A case with a finality key or with `aggregateFinality` lists
both; the others list the first alone. The Rust reader asks the claims rule
of each case, and of each of the three that list both again without the
second entry, which the rule refuses.

A reader builds each consensus from the members, and finds the bytes, the
state and the id. For a case without the two members it also builds the same
consensus with the declarations as they were before the members existed
(each test keeps a copy) and finds the same bytes and the same state: a chain
that does not use them has the hashes it had.

```sh
cd rust/node
PSIBASE_WRITE_CONSENSUS_VECTORS=1 cargo test --offline --locked --release -p psinode-difftest --test consensus_vectors
cargo test --offline --locked --release -p psinode-difftest --test consensus_vectors
```

## `bls.json`

The `verify-bls` service (BLS signatures on BLS12-381, public keys in G1;
`packages/system/VerifyBls`): keys, messages, signatures, and what the service
must answer. Everything is made from fixed values by the Rust test, with the
Rust interface of blst (the library the service links, at the same version).

| Member | |
|---|---|
| `scheme`, `signatureTag`, `possessionTag` | the IETF ciphersuite and its two domain separation tags |
| `keys` | the test keys `a` to `e`: `secret` (32 bytes, big-endian), `public` (48 bytes), and `possessions`: for each of the accounts the tests register keys under, `account` and `proof` (the key's proof of possession for that account, 96 bytes) |
| `commit` | what producers sign for a block's finality, from `blockId` through `preimage` and `sha256` to each producer's `signature` (`producers`: `producer`, `key`, `signed`, `signature`), the bitmap `signers` and the sum `signature` |
| `cases` | `name`, `method` (`verifySys`, `verifyAgg` or `verifyPop`), `hash` (the 32-byte message; `null` for `verifyPop`), `account` (the account a proof of possession is presented for; `null` otherwise), `keys` (one key, or the keys of `verifyAgg`), `proof`, `valid`, and `why` |

A proof of possession is made for one account: it is the key's signature,
under `possessionTag`, of 56 bytes, the account's number (8 bytes, least
significant first) and then the 48 bytes of the key. It is not the scheme's
own `PopProve`, which signs the key alone and so could be presented by
anybody once it has been used.

A reader puts every case to its verifier and requires `valid`. The C++ test
calls the service's wasm, as a chain does; the Rust test calls blst. The case
`several: a key made from another's` is valid on purpose: it is what a proof
of possession exists to keep out of a set of keys, and the `producers` service
checks that proof before a key can be a producer's.

```sh
cd rust/node
PSIBASE_WRITE_BLS_VECTORS=1 cargo test --offline --locked --release -p psinode-difftest --test bls_vectors
cargo test --offline --locked --release -p psinode-difftest --test bls_vectors
```

## `bls-published.json`

Answers this project did not compute: the published BLS test vectors of the
Ethereum consensus specifications (github.com/ethereum/bls12-381-tests,
release v0.1.2, `bls_tests_json.tar.gz`, CC0-1.0), which are for the same
ciphersuite with 32-byte messages. Every case of its `verify` (29) and
`fast_aggregate_verify` (12) directories, with the `0x` prefixes removed and
nothing else changed; the file's `source` member has the archive's SHA-256.
`bls.json` is blst checked against blst; these are another implementer's
keys, signatures and answers.

| Member | |
|---|---|
| `verify` | `name`, `pubkey`, `message`, `signature`, `output`: put to `verifySys` |
| `fast_aggregate_verify` | `name`, `pubkeys`, `message`, `signature`, `output`: put to `verifyAgg` |

Both readers of `bls.json` read it and require `output` of every case.

## `consensus-record.bin`

A consensus record file (`ConsensusRecord.hpp`,
`rust/node/psinode/src/consensus_record.rs`: what a producer keeps across a
restart), 196,608 bytes, written by the Rust node's store from fixed values
in three updates: both slots hold a state, and the one to read is the one
with the higher sequence number. `consensus-record.json` lists what a reader
must find in it:

| Member | |
|---|---|
| `size`, `sha256` | of the file |
| `headerSize`, `slotSize`, `slotCount` | the constants of the layout |
| `slot`, `sequence` | the slot that holds the state, and its sequence number |
| `payload` | the payload of that slot: what the encoder gives for the state |
| `chain` | the chain id |
| `records` | for each producer: `producer`, `term`, `votedFor`, `bestConfirm` and `bestPrepared` (`term`, `blockNum`, `id`), `prepares` and `nextPrepares` (`producer`, `signature`; `nextPrepares` may be `null`) |
| `inclusion-proof.json` | `libraries/psibase/common/tests/inclusion_proof.cpp` (target `psibase-common-tests`), its three test cases tagged `[inclusion-proof]`. It was the file's maker until a claim came to name its code by the whole hash. IT STILL WRITES THE FILE WHEN TOLD, by the same variable as the maker below and in the form that left (a claim with an account): it is to become a reader with the library written in C++ (`../cpp-follows.md`), and until then NOBODY TELLS IT TO WRITE. A file it wrote is refused by the maker's own test, which holds the file to its text. Until the library written in C++ has that claim, its four cases with a consensus record, and its comparison of the whole file with its own text, fail. THE FILE'S MAKER is `rust/psibase/tests/inclusion_proof_vectors.rs` (`PSIBASE_WRITE_INCLUSION_PROOF_VECTORS=1`), which builds every case as that program did: the tree is hashed in the maker itself, step by step, and the header and the record are packed by the format's packer, the record held to a packing written out byte by byte. For the fourteen blocks without a record and for the first nineteen of `refused` it writes the bytes that program wrote. The page's reader is `packages/user/Supervisor/ui/src/host/inclusion-proof.test.ts`, which is behind the file as the row of `block-header-v2.json` says. The proof that a transaction is in a block (`packages/system/Transact/include/services/system/InclusionProof.hpp`): for each of eighteen blocks (trees of up to 40 leaves; headers with each optional member a hashed header can have) the packed record, the header's bytes, the block's id, the bytes hashed for the leaf, each step of the fold, the root and the bytes hashed to `trxHash`; `refused`: twenty byte strings that prove nothing, ten of them records that are changed, nine bytes that are not exactly a record's packing, and the last a record whose HEADER is not exactly a header's packing INSIDE ITS CONSENSUS RECORD: it is the proof of the case with new producers, one claim of the record has the longer form that a transaction's reader takes (a fixed part of 40), the id given with it is the id of the header's bytes as they are, and every hash of it holds, so nothing but exactness refuses it (`../header-v2.md`, L3; the maker packs that header from the same records declared with one member more in a claim). The record is declared never to change: its packing has no leading length | `rust/psibase/tests/inclusion_proof.rs`, tests `every_record_of_the_vectors_proves_its_block_and_every_step_is_the_files`, `every_refused_record_of_the_vectors_proves_nothing` and `a_proof_whose_header_holds_a_claim_in_a_longer_form_is_refused` (`psibase::inclusion_proof`, the reader the command-line client holds every push's reply to: `rpc.rs`, `check_push_reply_proof`). It reads the file and does not write it; the maker beside it asks nothing of the library's tree |

Each side reads the file with the reader its node uses, compares with the
list, and encodes the state back to `payload`. The Rust test also fails when
the file is not what its store writes today for the same values. To write
the file and the list again:

```sh
cd rust/node
PSIBASE_WRITE_RECORD_VECTOR=1 cargo test --offline --locked --release -p psinode --test consensus_record_vector
cargo test --offline --locked --release -p psinode --test consensus_record_vector
```

## `transaction-tree.json`

The tree under a block header's `trxHash`. The rule is `../block-sections.md`,
section 2; its names (`leaf`, `node`, `list`, `le32`, level, index, place,
path, folding) are used here as they are defined there.

One JSON object with three members: `description` (text), `cases` (a list)
and `folds` (a list).

How values are written, everywhere in the file:

- Bytes are text in lower-case hex, two digits a byte, nothing before or
  between them. The empty text `""` is no bytes.
- A hash is its bytes: 64 digits for a hash of 32 bytes, 32 digits for a
  hash of 16 bytes. Nothing else says which of the two a hash is. A leaf, an
  id, `previous`, `proofHash` and `trxHash` are always 32 bytes. A node is
  always 16 bytes: the first 16 bytes of its SHA-256.
- Numbers (`level`, `index`, `place`, and the numbers of transactions and of
  leaves) are JSON numbers.
- `null` is "not there", which is not the same as no bytes.

### `cases`

One object for each tree. A case is not a whole block: it is what the tree is
made from.

| Member | |
|---|---|
| `name` | text, the case's own |
| `previous` | the header's `previous`, 32 bytes. 64 zeros in the cases named `the first block, ...` |
| `numberOfTransactions` | the number of transactions, `n` |
| `transactions` | for each transaction in order, the inputs of its leaf: `id` (32 bytes), `subjectiveData` (the list of byte strings `S[i]`, each hex; `[]` is the empty list) and `subjectiveDataHash` (`SHA-256( list(S[i]) )`, 32 bytes). Not there in the cases of 812 transactions, whose inputs follow the rule below |
| `failedEvents` | the bytes `F` of the record of failed events, or `null` if the block has none. `""` is a record of no bytes, which has its leaf |
| `deltaCommits` | the bytes `P`, the PSSZ of the list of commits, or `null` if the block has none |
| `numberOfLeaves` | `n`, plus one for each of the two sections that is there |
| `leaves` | the leaves in their order, each 32 bytes: the `n` of the transactions, then that of `failedEvents` if it is there, then that of `deltaCommits` if it is there. Not there in the cases of 812 transactions |
| `nodes` | every node of the tree, ordered by `level` and then by `index` (so the top node is the last): `level`, `index`, `left` and `right` (what the node hashes after `index`, each 32 bytes for a leaf or 16 for a node) and `value` (the node, 16 bytes). `[]` for a tree of no leaf or of one. Not there in the cases of 812 transactions |
| `executionRoot` | the root: `""` for no leaf, the leaf (32 bytes) for one, the top node (16 bytes) for more |
| `proofHash` | 32 bytes; the same in every case (below) |
| `trxHash` | `SHA-256( executionRoot ‖ proofHash )`, 32 bytes: the hash of 32, 64 or 48 bytes |
| `paths` | for a leaf: `place` (its number among the leaves, from 0), `leaf` (the leaf, 32 bytes) and `path`. Every leaf in turn, but in the cases of 812 transactions, which have places 0, 1, 511, 512, 810, 811 and those of the leaves of the sections |

`path` is the list of the other sides, from the leaf up: the first entry is
what the leaf is hashed with in the first node above it, the last is the other
child of the top node. For each node on the way the entry is that node's
`left` if the path comes up on its right, and its `right` otherwise; which of
the two it is follows from `place` and `numberOfLeaves` and is not written. An
entry of 32 bytes is a leaf, one of 16 bytes a node. The path of the one leaf
of a tree is `[]`.

The inputs follow one rule in every case, so that a reader can make those of
the cases of 812 transactions. With the text taken as its ASCII bytes, without
an end mark:

```
id(i)     = SHA-256( "psibase transaction tree vector transaction" ‖ le32(i) )
S[i]      = the empty list                          where i mod 5 = 3
            two items otherwise: the 8 bytes of the number 1000 + i, least
            significant first, and an item of no bytes
proofHash = SHA-256( "psibase transaction tree vector proofs" )
```

No transaction has these ids and no proofs have this hash: the tree takes an
id and a proof hash as they are. `failedEvents` and `deltaCommits` are given
in every case that has them. `previous`, where it is not zeros, is the
SHA-256 of `psibase transaction tree vector` with its first four bytes
replaced by `00 00 00 29`.

The cases: 0 to 9 transactions and 812, each without a section, with
`failedEvents`, with `deltaCommits` and with both; a chain's first block with
0, 1, 2 and 5 transactions; and 2 transactions with a `failedEvents` of no
bytes.

### `folds`

One object for each folding of a path.

| Member | |
|---|---|
| `what` | text: what is folded, and what was changed |
| `of` | the `name` of the case the leaf and the path were taken from; `null` for an entry that is of no case (below) |
| `previous` | the `previous` to fold with, 32 bytes |
| `leaf` | the leaf to fold from, 32 bytes |
| `place`, `numberOfLeaves` | the place and the number of leaves to fold with |
| `path` | the hashes to fold with, as in `paths`. An entry can have the wrong length for its place on purpose |
| `folded` | what folding gives: a hash (32 bytes if `path` is empty, 16 otherwise), or `null` when folding gives no root: `place` is not below `numberOfLeaves`, `path` has another number of entries than a path of that place and number has, or an entry has another length than its place in the path gives |
| `executionRoot` | the root of the case `of`; `null` where `of` is `null` |
| `isTheRoot` | `true` if `folded` is `executionRoot`, else `false` (also when `folded` is `null`, and where `of` is `null`) |

The entries: a leaf's own path; a path folded with another number of leaves,
where the form of the path is the same (it folds to the root) and where it is
not; a path folded at another place; one bit changed in a hash of a path; a
hash of the other length; a hash less and a hash more; another `previous`;
another leaf; and the one leaf of a block, whose path is empty and whose root
does not depend on `previous`.

The last four entries are of no case: `of` and `executionRoot` are `null` and
`isTheRoot` is `false`. Their place and number of leaves need the 32nd bit.
No block has so many leaves, but whoever hands over a path names the two
numbers, and folding gives what the rule gives for any two 32-bit numbers: a
level goes up to 32, and no number on the way may wrap at 32 bits. `place`
and `numberOfLeaves` are JSON numbers up to 4294967295.
`previous` is that of the cases. The leaf and the path are fixed bytes:

```
leaf    = SHA-256( "psibase transaction tree vector fold leaf" )
path[i] = the first 16 or 32 bytes of
          SHA-256( "psibase transaction tree vector fold path" ‖ le32(i) )
```

with `i` from 0, from the leaf up, and the length the form of the path gives
that entry. The four:

| `place` of `numberOfLeaves` | `path` | `folded` |
|---|---|---|
| 2147483648 of 2147483649 (the last leaf of 2^31 + 1) | 1 entry of 16 bytes | the node at level 32, index 0, with `path[0]` on its left and the leaf on its right |
| 4294967294 of 4294967295 (the last leaf of 2^32 - 1) | 31 entries of 16 bytes | the node at level 32, index 0. The nodes on the way are at levels 2 to 32, the node at level `l` at index `2^(32-l) - 1`, each with the entry on its left |
| 0 of 4294967295 | 32 entries: 32 bytes, then 31 of 16 bytes | the node at level 32, index 0. The nodes on the way are at levels 1 to 32, each at index 0, each with the entry on its right |
| 2147483648 of 2147483649 | 2 entries of 16 bytes (`path[0]`, `path[1]`), where the path of that place has one | `null` |

A reader makes every leaf from its inputs, every node from `left`, `right`,
`level`, `index` and the case's `previous`, the root, `trxHash` and every
path, folds every path to the root, and for every entry of `folds` finds
`folded`.

## `signed-transaction.json`, `code-hash.json`, `checkers.json`: for a reader in another language

Fourteen things a reader must know that the bytes alone do not say. Where a
file states one, it is a line of that file's `rule`, written by
`claim_vectors.py`.

1. **The form of a claim, and what a reader takes.** `24000000`, the 32 bytes
   of the hash of the code that checks the claim, `24000000`, then `rawData`
   to the end of the claim (`signed-transaction.json`, `rule`). Both numbers
   are 36 as a u32, least significant byte first: the size of the fixed
   part, and where `rawData` begins. That is the PLAIN form, and the only one
   to FORM. `claim` of that file has a claim alone, member by member and
   packed: in JSON `verifier` is the 32 bytes as 64 hex digits.

   A claim is READ by the format's own reader of a record, and by no reader
   made for it by hand. The rule is PSSZ's (`external/psio` at the pin:
   `docs/pssz-optional-evolution.md`, lines 5 and 9; `docs/pssz-spec.md`, 7.3
   and 7.4). In its words: "Every appended optional occupies one width-sized
   offset slot when present in that region"; "An older reader can therefore
   read unknown suffix slots as offsets without knowing the appended payload
   types. These offsets also delimit its last known variable payload"; "The
   first payload begins at the writer's fixed-region size; offsets are
   monotone, within the enclosing value, and may be equal for empty optional
   payloads. The unknown suffix length is a multiple of the offset width
   relative to the known fixed region"; "A header that cuts through a known
   slot or omits a required field is invalid". The width is 4. For a claim
   that is:

   - the fixed part is 36 OR MORE. UNDER 36 the claim is refused, and it is
     never read as a shorter claim: a size that ends inside a member (12, the
     form before the whole hash; 13; 35), and a size that ends before a
     member begins (0; 32);
   - AT 36 the offset is 36: `rawData` begins at once after the fixed part,
     and every byte after it to the end of the claim is `rawData`;
   - OVER 36 the fixed part grows only by whole places of 4 bytes, each an
     offset, in order. The offset of `rawData` is then the size of the fixed
     part itself, the place after it says where `rawData` ends, and the bytes
     from there on THIS VERSION DROPS. 37, 38 and 39 are refused, and so is a
     place that is no offset in order or that points past the end of the
     claim.

   What follows from it: one claim (the 32 bytes and `rawData`) has more
   than one byte string. The id and the signatures are over the bytes as
   they are sent, so two byte strings are two transactions
   (`../header-v2.md`, "What L3 does not reach"); a claim's code is shown
   the 32 bytes and `rawData`, and never the dropped bytes.

   WHO READS HOW. A signer forms and signs the plain form only, and its
   reader takes nothing else: it would sign bytes it does not show. A reader
   of accepted bytes takes what the node takes. In a header and in a
   proof's record a claim is exact with the bytes around it, and the longer
   shape is refused there (`block-header-v2.json`, `refused`, the last
   form; `inclusion-proof.json`, `refused`, the last case); in a
   transaction the format's reader applies.

   `takenLonger` has four claims with a longer fixed part: `packed` is the
   claim as it is read, `verifier` and `rawData` what is read, `dropped` the
   bytes after `rawData`, `plain` the bytes the claim that was read packs to
   (two byte strings for one claim), and `transaction` the file's first
   transaction with `packed` as its claim. `refused` has seventeen
   transactions a reader must refuse: three with a claim of the form before
   the whole hash (alone; after a claim of 32 bytes; and one whose bytes
   after the size are those of a claim of 32 bytes, which a reader that
   skips the size takes), and fourteen for the shapes above, each of the
   sizes 37, 38 and 39 among them. THE BYTES TO
   REFUSE ARE `transaction`, where it is read as a transaction. `packed` is
   not bytes that are refused as they stand, which `packed` of a refused
   case is in other files of this folder: it is the record that is pushed
   around the transaction, and its own two offsets read well. `words` is
   the text the Rust library's reader refuses with, and that library's test
   compares it; a reader in another language need only refuse.
2. **Where an offset counts from, and what has no size.** An offset counts
   from the start of the fixed part it stands in, which is the byte after
   that part's 4-byte size. So the FIRST thing that follows a fixed part
   stands at the part's own size: 36 in a claim, 28 in an action, 40 in the
   arguments of verify code (`args`), 8 in the record that is pushed. What
   comes after it stands where its own offset says. In a list of records
   each offset counts from the start of the list. A list has no count in
   front: its first offset divided by 4 is the number of its items, a list of
   none is no bytes at all, and an item ends where the next begins or where
   the list ends. Bytes (`rawData`, a proof, the transaction in the record
   that is pushed) have no size of their own: they run to the end of their
   place. The record that is pushed has a fixed part of 8 in these files
   because its third member is absent. The widths of the four members of a
   transaction's header are in `../claims.md`, section 2.
3. **Which bytes a hash is of.** On a chain `codeHash` is SHA-256 of the bytes
   as they are STORED, which is the module compressed, one Brotli stream; it
   is never the hash of the bare module. The `code` of `code-hash.json` is
   NOT compressed, and its hashes are of those bare bytes. A reader that
   compresses first gets other hashes there; one that hashes a bare module on
   a chain gets a hash no node knows. `stored-code.json` holds the compressed
   cases.
4. **The hashes in the claims of `signed-transaction.json` name no stored
   code.** Those of `transactions`, `signedTransaction` and `refused` are two
   of the `codes` of `code-hash.json`. Do not look them up. Two cases of
   `claim` have 32 bytes that are the hash of nothing: a made-up hash, and 32
   zero bytes.
5. **`checkers.json`.** `account` is a whole number of 64 bits as DECIMAL TEXT
   (a number of 53 bits does not hold it), packed least significant byte
   first. The answer is a bare list: no count and no size in front, and zero
   bytes are a valid answer. It is taken whole or refused whole. `why` is for
   a person and is not compared. An account the reader does not know is kept
   as it is and never looked up.
6. **The 64-bit integers of `signed-transaction.json` are decimal text** as
   well.
7. **Numbers of accounts and of methods** are given as packed bytes, least
   significant first, and were typed into the program that wrote the files.
   Names with their numbers are in `account-names.json` here (some accounts)
   and in `doc/method-names/names.csv` (some methods; its `id` has the most
   significant digit first). `credit` and `verifySys` are in that list;
   `loginSys` is not. The checker accounts of `checkers.json` have their
   numbers in that file alone: a reader that packs names can check them.
8. **`entry` of `code-hash.json` gives one action as two values, on purpose.**
   `action` is what a trace shows: `sender` 0, `service` 0, and the hash in
   front of the data. `handed` is what the code receives: the same without
   the 32 bytes. A reader of traces wants the first.
9. **Only 32 zero bytes name no code.** A hash whose first eight bytes are
   zero is a hash like any other. `code-hash.json`, `checkers.json` and
   `claim` of `signed-transaction.json` each have such a case; the first and
   the third have one made-up hash, `checkers.json` another.
10. **The file of the id of code has left the tree**, with its `ids`,
    `codeId`, `binding` and `table`: no node binds code to a shorter name
    (`../claims-build.md`, H.4). `codes` (name, code, `codeHash`) of
    `code-hash.json` stands in its place.
11. **Hex is compared as bytes.** Every hex text of these three files is in
    lower case. A node's library may write upper case in JSON (the Rust
    library does) and reads either. For every member that is hex (`verifier`,
    `rawData`, `packed`, a hash, a proof) compare the bytes and never the
    text.
12. **Two names for the same 32 bytes, and what `why` is.** `verifier` is the
    member of a claim. `codeHash` is the member of a code's row, of a case of
    `codes` and of an entry of the list of checkers. Where a claim names
    code the two hold the same 32 bytes, and each keeps the name its own
    record gives it. `why` in these three files is for a person and is never
    compared. (In `claim-gas.json` and `stored-code.json` it is a node's own
    words, and tests compare it.)
13. **Three files of this folder still hold a claim by account** (a member
    `service`, or the packed bytes of that form). `peer-messages.json`, in
    its captured frames and what is derived from them: a frame is never
    rewritten, so they wait for the capture to be taken again
    (`../cpp-follows.md`, "The capture taken again"). `join-fallback.json`,
    in the status rows of its sets: a test of the node program written in
    C++ writes it. And `delta-attest-rules.json`, in the member `claim` of
    each of its keys, which tells a reader the type of the key and which no
    test of the Rust node reads: its maker needs a Python package the
    standard library does not have, and writes the file again on a machine
    that has it. Of the files that `../claims-build.md` names in H.10, each
    other one that held a claim was made again by the program that writes
    it, and names the claim's code by its whole hash.
14. **What the program's `--check` shows.** `claim_vectors.py --check` runs
    the program again and compares what it writes with the six files, byte
    for byte: it shows a file changed by hand, and a program changed without
    its files. It does not show a program that packs wrongly. That is held
    by the bytes written out by hand in the program (a header, a claim), by
    the tests that read the files, and by a reader built from these notes
    alone.

## Regenerating `peer-messages.json`

The `frame` vectors are captures: their `message`, `enveloped`, `frame` and
`log` members are the input and are edited by hand (a new frame is added as
an object with `name`, `kind`, `source` and those four). Everything else is
derived by the Rust codec, from those frames, from the stored capture
`rust/node/psinode-difftest/fixtures/cluster` and, for `bft-proof-aggregate`,
from fixed values and fixed test keys:

```sh
cd rust/node
PSIBASE_WRITE_PEER_VECTORS=1 cargo test --offline --locked --release -p psinode-difftest --test peer_vectors
```

The frames are of the stored capture of 2026-12-18
(`rust/node/psinode-difftest/fixtures`, made by the Rust node under the
current account coding): one frame of each kind, the first in the order of
the recordings, and for `log` the line the node itself logged for it
(`messages-logged.txt` beside the recordings holds each). The capture of
9 December, of the account coding before, and the two test tables that kept
its numbers are gone. The `BlockMessage` frame is of the capture of
2026-12-25 (the first of the `single` recordings, `tap-a`): its
transaction has the header of 13 bytes, which the frame of 18 December
did not. Never rewrite a signed frame to make its text match:
replace it by another captured one.

Without the variable the same test fails when the file is not what it would
write. Then run both readers:

```sh
cargo test --offline --locked --release -p psinode-net --test golden
cmake --build <build> --target test_vectors && ctest --test-dir <build> -R test_vectors
```

The C++ reader does not write the file. If it disagrees with a file the Rust
side wrote, the two implementations differ: that is a finding to report, not
a file to regenerate.
