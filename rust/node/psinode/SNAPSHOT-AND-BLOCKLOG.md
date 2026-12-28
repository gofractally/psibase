# Snapshot files, the block log, and a full store: the contract

What the C++ node and its tools do, read from the source at 797cca2ef, and
what the Rust node does (gap 12 of the parity list,
gofractally/psibase#2389). File and line numbers are the C++'s.

| | C++ | Rust |
|---|---|---|
| Make a snapshot file | `psibase create-snapshot` (`programs/snapshot/create-snapshot.cpp`, a wasm program run by `psitest`) | `psinode-rs-create-snapshot` (`src/create_snapshot.rs`) |
| Load one | `psibase load-snapshot` (`programs/snapshot/load-snapshot.cpp`, `LightValidator.hpp`) | `psinode-rs-load-snapshot` (`src/load_snapshot.rs`, was there before) |
| Truncate the block log | no command: only by starting from a snapshot | the same, and `psinode-rs-truncate-block-log` (`src/truncate_block_log.rs`) |
| A full store | the node stops (`main.cpp` `storage_full_stop`) | the same (`src/storage_full.rs`) |

## 1. The snapshot file

### Format (`create-snapshot.cpp:29-52`, `:218-229`; `SnapshotHeader.hpp`)

```text
header:  magic u32 = 0x7388cf00, version u32 = 0
rows:    (db u32, key size u32, key, value size u32, value)*
```

Integers are written from memory (`stream.write(&value, 4)`): the byte
order of the host, little-endian on every supported one. There is no
length, no row count and no end marker: the file ends where the rows end.
The first byte of a file is therefore `00` (the magic's low byte); a file
that starts with `1f` is taken as gzip (`load-snapshot.cpp:479-493`).

Rows come in this order, and `load-snapshot` refuses a file whose
databases go backwards (`:307-313`):

| # | `db` | Rows | Source |
|---|---|---|---|
| 1 | 0 `service` | every row, in key order | the state of the snapshot block |
| 1a | 1 `writeOnly` | Rust programs only, so far: the bytes of every chunk the state names in the file store's replicated tier, in key order, and no other row ("Rows of 1" below) | the same state: which chunks, from its `service` rows; their bytes, from the node's write-only database |
| 2 | 2 `native` | every row, in key order | the same |
| 3 | 3 `blockLog` | with `--blocks`: every row. Without: the blocks that start, commit and end each consensus change, and every block from the start of a change that had not ended at the snapshot block, **headers only** (`Block{header}` re-encoded, `:119-122`) | the block log of that state, and the node-local `ConsensusChangeRow`s |
| 4 | 4 `blockProof` | with `--blocks`: every row. Without: the proofs of the blocks that end a change (and of every block of an unfinished one), where the node has them | the same state |
| 5 | 65 `nativeSubjective` | one `BlockDataRow` (the BFT `BlockConfirm`) per change, of the last header copied when the change's end was reached, where the node has it | node-local |
| 6 | `0xffffffff` footer | key `00 00 00`: `StateChecksum{serviceRoot, nativeRoot}`. Then one row per signature, key `00 01 00` + the signer's account (u64, big-endian): `StateSignature{account, claim, rawData}` | computed; the node-local `SnapshotRow` |

Included: all of `service` and `native`, and of `writeOnly` the bytes of
the file store's replicated chunks (Rust programs; "Rows of 1" below).
Excluded: every other row of `writeOnly` (a node's history index), the
event databases, every node-local row but the block data rows above (so: no
keys, no node configuration, no usage counters, no consensus record).

**Rows of 1: the rule of the format** (gofractally/psibase#3522; the Rust
programs have it, the C++ programs do not yet: see the end of this part).
The pages of every app, and the client plugins, are files of the file
store's replicated tier (`packages/user/Ipfs/FORMAT.md`). The state names
each chunk of such a file in a small row of `service` (its hash, size,
count and tier), and the chunk's bytes are a row of `writeOnly`, which no
transaction reads. A state without those bytes names pages it cannot
serve: a chain started from a file that left them out answered every page
with an error. So a file holds them, between its rows of `service` and
those of `native`, in key order:

- the bytes of EVERY chunk whose small row in the file's own state says
  the replicated tier, whatever its count (a chunk nothing holds any more
  has its rows until the store releases it, in a later block, on every
  node alike), and
- no other row of that database.

No signature covers database 1 (the signed checksum is of `service`,
`native` and the events databases), and none is needed: the small row is
a row of `service`, under the checksum, and it names the bytes by their
hash. There is one value that passes for each key. The loader takes a row
of 1 only if all of these hold, and refuses the whole file otherwise,
keeping nothing of it:

1. the key is the store's key of a chunk's bytes (42 bytes: the account
   `ipfs`, the number 100, a hash);
2. the file's `service` rows, read before it, hold that chunk's small
   row, and the row says the replicated tier;
3. the value has the length that row gives, and passes the store's own
   check of bytes against their hash (at most 1,048,576 bytes, sha-256
   equal to the hash of the key);
4. the keys ascend, so no key comes twice;
5. when the rows are all read, every chunk the state names in that tier
   has its bytes.

What a chunk's rows are, how the small row is read and the check of
bytes against a hash are the store's own, in one place
(`psibase::files_format::stored_chunk`, the store's source; vectors in
`packages/user/Ipfs/vectors/chunk-rows.json`); the node calls them
(`psinode-native/src/fork_db_snapshot.rs`: `named_write_only_rows` for a
writer, `check_named_write_only_row` and
`first_replicated_chunk_without_bytes` for a loader) and writes none of
it a second time. The refusals:

```text
the snapshot holds a row of the write-only database that is not the bytes of a chunk
  its state names: key <the key, upper-case hex>
the snapshot's bytes for chunk <content id> are not that chunk's: <what is wrong>
the snapshot leaves out the bytes of <n> of the chunks its state names; the first is
  <content id>
Keys must be inserted in increasing order
the state holds, in the file store's table of chunks, a row that is not a chunk's:
  key <the key, upper-case hex>
```

(each on one line; `<what is wrong>` is "the state says it has N bytes
and these are M" or the store's words, "a chunk is at most 1048576 bytes",
"a chunk's bytes do not have the hash given for them"). The last is of a
state no write of the store made: nothing is taken on a guess of what
such a row names.

The loader empties `writeOnly` first, as it always did, so after a load
the database holds the file's rows and no other.

THE HEADER'S VERSION STAYS 0, ON PURPOSE. There is one form of the file,
not two: rows of database 1 are in a file exactly when its state names
chunks in the replicated tier. A file of a chain that keeps no such chunk
is the same from both kinds of program, byte for byte, and a number in the
header would say nothing that the state does not say. The Rust programs
have no option to leave the rows out and no reader for a file without
them: a file an older program made of a chain with pages is refused with
the third line above. Nothing in the header tells a reader what made a
file; it finds out at the first row of database 1, or at the end of the
rows without the ones it needs, and refuses in the words above.

`psinode-rs-create-snapshot` reads the rows at the state of the
snapshot's block, checks each as a loader would, and makes NO FILE of a
node that does not hold the bytes of a chunk its state names, or holds
other bytes there. Every one is read and checked BEFORE THE HEADER IS
WRITTEN, so such a node writes nothing at all: not to a file, and not to
standard output, a pipe or a path that is a link, from which nothing
could be taken back. (The rows are read a second time as they are
written, from the same state.) It says:

```text
the state names chunk <content id> in the file store's replicated tier and this node
  does not have its bytes
this node's bytes for chunk <content id> are not that chunk's: <what is wrong>
```

Its line on success says how many such rows the file has and their
bytes; `psinode-rs-load-snapshot` writes one line of its own, before the
three lines of the C++ program, with the rows, the bytes and the time the
checks took. A row costs its value and 54 bytes.

Tests. The store's rows and its check: the test of the store's format
(`a_chunks_two_rows_and_the_check_of_its_bytes_are_the_vectors`) and the
service's own test under the tester (`a_chunks_two_rows_are_at_the_keys…`),
both on the vectors. The rule: `psinode-native/tests/snapshot_write_only_rows.rs`.
The writer: the tests of `src/create_snapshot.rs` (`a_file_holds_the_bytes_…`,
`no_file_is_made_by_a_node_without_the_bytes_…`), on a store made by hand.
The loader: `tests/light_records.rs` (`a_file_gives_the_bytes_…`,
`a_file_that_does_not_give_exactly_the_bytes_…`), on a file made by hand, each
refusal with its words and the database left as it was. On a chain a node
ran, where a capture is given: `tests/create_snapshot.rs`
(`the_file_of_a_chain_holds_the_bytes_…`) and `tests/snapshot.rs` (the load
test, `a_file_whose_write_only_rows_are_not_those_…`). On real nodes:
`live/image_pages_live.py` (ctest `rust-node-live-image-pages`): a chain
started from a file answers four addresses with the bytes the chain it was
cut from answered, at the block of the file and again after it has produced
a block of its own; a file made of that node is loaded into a third, which
answers the first of them the same.

**The C++ programs do not have this rule yet.** `create-snapshot` writes
no row of 1 and `load-snapshot` refuses any ("Unexpected database id:
1"). Until they do: a file the Rust program makes of a chain with pages
is refused by the C++ loader, and a file the C++ program makes of such a
chain is refused by the Rust loader (the third line above). The tests
that compare the two programs' files (`tests/create_snapshot.rs`) compare
them without the rows of 1, and fail on the day a C++ file holds one, so
that the allowance ends itself. **Not covered here:** a snapshot that
comes from a peer, and a join by state deltas, carry no row of 1 (a part
of database 1 is refused, below), so a node that joined that way has the
small rows and not the bytes; it serves no page of that tier and can make
no file.

**Rows of 65: the rule of the format** (gofractally/psibase#2284; decided
for both nodes). A file holds a row of `nativeSubjective` only if

- its key is the key of the `BlockDataRow` of a block that the file's own
  block log holds (`blockDataKey(id)`: the table, the index, the 32 bytes
  of the block's id), and
- its value is exactly a `BlockDataRow` of that id: it decodes as one with
  nothing left over, its `blockId` is that id, and encoding it again gives
  the same bytes.

No signature covers database 65 (the signed checksum is of `service`,
`native` and the events databases), and it holds what a node runs by its
own word: the code of local services (`CodeRow`, `CodeByHashRow`), the run
queue (`RunRow`), the host configuration, the environment. So the loader
takes nothing else from a file, whoever signed its state: a file with any
other row of 65 is refused whole with

`the snapshot holds a row of the node's own database that is not the data of one of its blocks: key <the key, upper-case hex>`

and nothing of it is kept (as for every refusal). The row is checked
whether or not the node already has a row at that key. "A block the
file's block log holds" is the block the log has at that number once the
file's row is handled: the file's, or the one the node already had (the
loader keeps the node's).

What is done with a row that passes: it is stored, if the node has none
at that key, only if its data is verified in step 5 below: as the
`BlockConfirm` of the header that ends a consensus change (a failure
refuses the file), or as a confirm of a block of a change that is
pending. A row whose data is not verified is dropped (see "The consensus
data of a header" below); it does not refuse the file.

`psinode-rs-create-snapshot` writes only such rows (it always did: one
per change, of a header it copied), and now fails rather than write a
row of its node that is not exactly the data of that block.

**The same rule for a snapshot that comes from a peer**
(`psinode-native/src/fork_db_snapshot.rs`). What that door writes, and
what covers each:

| Database | From | Covered by |
|---|---|---|
| 0 `service`, 2 `native`, 17 to 19 `events1` to `events3` | the parts of the snapshot | the state checksum, which the producers signed; verified before the state becomes the head |
| any other number in a part | | refused: `Wrong database in snapshot`. A part of 65 is refused with the text above and the key of its first row. Nothing of the transfer is kept and the peer is disconnected |
| 3 `blockLog`, 4 `blockProof` | the headers that come before the parts: one row each | not the checksum. A header must carry the `consensusState` the headers before it lead to; the header that ends a change is verified by the producers' signatures (CFT: its signature; BFT: its `BlockConfirm`). The other headers, their signatures and whether they link to one another are not checked (as in the C++: `which_header_signatures_the_light_validator_checks`). The rows are written on the snapshot's state and are kept only if the snapshot is |
| 65 `nativeSubjective` | the same headers | by construction, never a row the peer chose the key of: the `BlockDataRow` of a header that came with consensus data, under the key of that header's id (the rule above, with the headers as the block log), and the `ConsensusChangeRow` of a change the signatures verified. The data is kept only if it was verified (below). These rows are kept with the validator and **written only when the snapshot is verified**; a transfer that is refused leaves none (until gofractally/psibase#2284 they were written as each header came). After that: the `SnapshotRow` and the `LogTruncateRow` the node makes itself |
| 96 to 99, the light records | derived from the same headers | written only when the snapshot is verified, as before |

**Headers that are neighbours are a chain**
([issue 2502](https://github.com/gofractally/psibase/issues/2502)). The
block log and the block proofs are not under the checksum. What is given
with a snapshot is not every block: a file made with `--blocks` has every
block from the start of its log to the head; a file made without, and a
transfer from a peer, have the blocks that start, commit and end each
change of the producers and every block from the start of a change that
is still pending (the capture's file: 2, 50, 52, 64, 66, 96, 98, with the
head at 114); the proof of a join by deltas has those change headers and
then every header from the revealing block to the one that proves it. A
header names the block before it and nothing further back, so:

- wherever two blocks that are given are neighbours (N and N + 1), the
  id of N is the `previous` of N + 1;
- a block given at the number just after one the receiver already has
  (its block log, or the block the validator starts from) builds on
  that one;
- a block given at the number of the snapshot's block is that block, and
  one given just before it is the block the snapshot's block builds on.

A break refuses the file, or ends the transfer and the peer's
connection, with

`a header of the snapshot does not link to the block after it: block <N>`

(N: the block the next one does not build on), and nothing is kept. No
signature is checked for this. It holds a whole `--blocks` file and the
run of a pending change to the snapshot's block, which the signed
checksum covers (the head's id is in the state).

What binds each header that is given, and what is **still open**:

| Header | Bound by |
|---|---|
| a block with a neighbour given, up to the snapshot's block | the chain of ids above, if the run reaches the snapshot's block; otherwise only to its neighbours |
| the end of a change, CFT | its id is signed by a producer of the outgoing set (verified) |
| the block a BFT `BlockConfirm` names | its id is signed by both sets (verified) |
| the end of a change, BFT | **not its id**: only that it carries the consensus state the headers lead to |
| the start of a change | **not its id**: its `newConsensus` and its number, through the consensus state of the headers after it. Its other fields are free |
| any other header of a sparse set (the commit block under CFT) | **not its id**: only its consensus state |

So a made-up header at the start of a completed change, in a file made
without `--blocks` or in a transfer from a peer, is still written to the
block log if it announces the true producers at the true number; and
under BFT so is a made-up end header. Closing that needs the sparse
headers out of the block log or a proof of each (a question for both
nodes; not built).

**The consensus data of a header (its `BlockDataRow`) is kept only if it
was verified** (both doors; decided for both nodes):

| Header | Its data |
|---|---|
| the end of a change | verified as always (under BFT: a `BlockConfirm` of one of the blocks of the change, by the producers before and the producers after); if it fails, the file or the transfer is refused. Kept |
| a header of a change that is pending when it is pushed and that does not end it: the block that announces the change, the block that is committed, and every block up to the snapshot's block of a snapshot taken inside the change (in a file: the snapshot's block too, whose header is the state's) | held to the same check; kept if it passes, dropped if not. A failure refuses nothing |
| any other header | dropped |

Under CFT no data is kept (the end of a change is proven by its
signature). The second row is needed: a block a BFT producer makes
carries the data of the block it commits, which after a snapshot is the
snapshot's block; a node that joins inside the change that makes it a
producer makes the block that ends the change, and without the confirm
that block is refused by every node (`Missing irreversibility proof`).
The row of the commit block of an ended change is kept under the same
rule (it was a header of a pending change when it was pushed), whether
or not its bytes are those the end carries: a node that counted the
commits itself holds its own valid set. Data is dropped when its header
is pushed, so nothing a peer sends is held unverified and what is held
does not grow with the headers it sends. Tests:
`tests/light_records.rs`,
`a_joiner_inside_a_change_keeps_the_confirm_its_next_block_needs` (a
peer) and
`a_file_made_inside_a_change_gives_the_confirms_that_hold_and_no_other_data`
(a file).

The data that is kept also names a block in the header's own range:
from the header's `commitNum` to the header's `blockNum`, the range the
data of a block is held to as it arrives (`validate_aux_consensus_data`,
`blockNum out of range`). Outside it the data is dropped, and for the
header that ends a change the transfer or the file is refused as for
any failed check of the end. (Until this the light path had no such
check: a confirm of any block of the pending change passed.)

**What a peer can make a node hold with headers**
([issue 2503](https://github.com/gofractally/psibase/issues/2503)). A
`BlockHeaderMessage` whose number is above the node's irreversible block
puts the connection into the receiving of a snapshot from any state,
unasked (as in the C++). What follows bounds what that costs:

| rule | text | where |
|---|---|---|
| the block of a `BlockHeaderMessage` is its header and nothing else: `transactions` and `subjectiveData` the empty list, `proofHash` 32 zero bytes, `proofs`, `failedEvents` and `deltaCommits` absent (present and empty is refused too): packed, the block is exactly 48 bytes longer than its header. Both senders send exactly that (the Rust sender: `Block::header_only`, since it was written; `the_sender_sends_the_frames_the_cpp_sender_sent` compares its frames with the C++ sender's byte for byte) | `a header of a snapshot transfer carries a block's body`; the peer is dropped | `ForkDb::push_light_header`: a peer's headers and the headers of the proof of a join by deltas. Not the file loader: the rows of the block log of a file made with `--blocks` are whole blocks by the format |
| what the receiver HOLDS for the headers pushed since the last end of a change that was VERIFIED (from the start of the transfer, before the first) is at most 32 MiB: for each header its packed header (`newConsensus` and `authCode` included), its signature, and its consensus data if that is kept; data that is dropped counts nothing. A verified end sets the count to zero. Headers at or below the block the validator starts from are skipped and not counted | `the headers of this snapshot transfer since the last verified change are more than a transfer may hold`; the peer is dropped | the same place (one validator for a transfer, one for a proof). Not the file loader: a file is the operator's, is read whole before anything is looked at, and has no peer to drop |
| consensus data that did not pass its check is dropped as its header is pushed (above) | | all three doors |
| a peer the node is receiving from (`ReceiveFastForward`, `ReceiveSnapshot`) that sends no header and no part for 30 s is dropped | `the snapshot transfer of this peer stopped` | `snapshot.rs`, `RECEIVE_IDLE` |

What a validator holds for headers nothing has verified (the ids and the
headers of a pending change, in memory; the block log and block proof
rows of its own revision, which is no state of the node until a snapshot
is verified) is what that count counts (and the 36 bytes of an id for
each header of a pending change), so the 32 MiB bound it; when the peer
is dropped the validator goes with it. One true case can pass the bound:
finality that stood still inside a change of the producers, with the
last signed snapshot's block inside that stretch. The sender gives every
header from the one that announces the change to the snapshot's block,
so with headers of some 160 bytes and a signature each that is on the
order of a hundred thousand blocks without finality (the C++ side's
sizes: about 70,000 at 16 MiB; fewer where confirms of many producers
are kept). Every sender gives the same, so such a node cannot join by
that snapshot and joins by the next one signed after the change ended.
The 30 s are
the RECEIVER's idle time: they run from when the handler of the peer's
last header, part or verify message returned, the time the node spends
in any handler of a message is not counted (the snapshot is applied
inside the handler of the verify message, so applying it is never
counted), and nothing runs once the snapshot is applied. Other messages
of the peer do not start the time again. The node's sender waits for
nothing between headers and parts (each is sent when the write of the
one before completes), so the longest pause of a true transfer is one
turn of the sender's thread. The one case that can exceed 30 s: a sender
that is at that moment applying a snapshot or a join by deltas itself.
The receiver then drops the peer and joins again later.

A peer in those states is not sent blocks, and its hellos are ignored;
a block it sends is taken as any block (it does not change the state of
the connection). The states are each connection's own: no other peer's
blocks, headers or parts wait for it, and a snapshot from another peer
is applied while it sits there. Tests: `tests/snapshot.rs`,
`headers_nobody_asked_for_are_bounded_and_leave_nothing` (10,000 headers
with 1 MiB of data each, then silence; the same after a made-up
announcement of a change; headers with a signature of 1 MiB; a header
with a section of a body, with a hash of proofs, with an empty proofs
section) and
`a_true_transfer_with_pauses_under_the_limit_completes`.

Open: headers of a pending change that nothing verifies are held up to
that bound for as long as the peer keeps sending within the 30 s; and
the node parses every header message a peer sends, whatever it then
holds of it.

**The consensus data stored under a block of the node's own chain**
(the same issue). One check (`snapshot.rs`, `verify_block_data`; the
sets are an argument): exactly a `BlockConfirm`; of a block from the
`commitNum` of the row's block to the row's block; signed by the
producers, and the next producers where a change is pending, over the
id the node's chain has at the number the confirm names. For a row the
sets are those of the ROW'S block's own state (a block that ends a
change holds the set before as current and the set after as next, so
the confirm of an earlier block that it came with passes). Under CFT no
data passes.

| when | what happens to the row under the block's id | text, counted in the status (`blockData`) |
|---|---|---|
| the node verified data for the block (its own count of the block's commits, `save_commit_data`; data a later block carried that passed the live check, `validate_aux_consensus_data`) | written, replacing any row (`ForkDb::set_verified_block_data`). A row that differed is nothing to report (two true confirms of one block are rarely the same bytes); a row that does not pass the check is | `the stored consensus data of block <N> was not what this node verified; replaced` (`replaced`) |
| a block that ends a change arrives with data that passed the live check (`keep_block_proof`) | written where no row is; a row that is there stays if it passes the check and is replaced if not | the same |
| a block becomes irreversible (`ForkDb::commit`, `settle_block_data`) and the node did not, in this run, write its row from data it verified (every block below the one a confirm names; one-producer BFT; CFT; any block after a restart) | the row is held to the check: kept if it passes, removed if not | `the stored consensus data of block <N> does not verify; removed` (`removed`) |
| the same, a block that ends a change and has no row | the data the block came with is stored only if it passes the check (until now: whatever it came with) | |
| start (`ForkDb::check_block_data_at_start`): the blocks after the irreversible one are read with their row as their data and are sent from that copy | a row that does not pass is removed and the block is held without it | `... does not verify; removed` |
| any of these checks, and the node could not run it (the engine, a timeout, work put off: a failure of the node's own, `psinode-native/INDEX-THREADS.md`, the closed list) | the row is left as it is, NOT as a row the node verified: no light record takes its confirm, and it is checked again (a block that became irreversible with such a row: at the next commit; a block after the irreversible one: when it becomes irreversible). A failure of the store under the check stops the node as elsewhere (`block N ID: its stored consensus data was not checked`) | `block N ID: its stored consensus data was not checked, this node could not run the check: ...` (a warning; counted, `block_data_checks_put_off`) |
| a block that never became irreversible is let go: a fork that died (`ForkDb::gc`), a block that is erased (`ForkDb::erase`: a block refused after it was held) | the row under its id is removed with it (gofractally/psibase#2469): a row is of a block the node holds or of a block of its chain | |

The light record of a block's confirm (`record_irreversible`) is
written only from a row that passed, by construction: the row of the
block that becomes irreversible in a commit is settled in that commit,
before the block's record is written, and the record takes a confirm
only from a row that is marked as verified in this run (a row the node
wrote from verified data, or one that passed the check when it was
settled). A row the node could not check gives the record its confirm
when it has passed.

A row is checked once. Which rows the node verified is kept in memory
only (no mark on a row), for the blocks at and after the irreversible
one: the mark of the irreversible block itself stays until the next
commit, where its row is looked at once more and stands (`commit`
settles from the block that was irreversible to one below the new one,
and then the new one before its record). In steady state, where each
block comes with the confirm of the block before it, no stored row is
held to the check at all: each was written from data that was verified
as it came. After a restart every row is checked again when its block
becomes irreversible. Rows of blocks at or below the block a snapshot or
a join by deltas starts the node at never become irreversible here and
are not looked at again (they were checked at that door). Tests:
`tests/light_records.rs`,
`a_row_that_does_not_verify_is_removed_when_its_block_becomes_irreversible`,
`the_row_of_a_block_that_ends_a_change_is_kept`,
`verified_data_replaces_the_row_and_reports_only_a_row_that_does_not_verify`,
`a_row_the_node_verified_is_not_checked_again`,
`the_row_of_the_block_that_becomes_irreversible_now_is_settled_before_its_record`,
`a_row_the_node_could_not_check_is_left_and_checked_again`,
`data_the_node_could_not_check_as_its_block_arrives_is_not_bad_data`,
`the_row_of_a_block_on_a_fork_that_dies_goes_with_the_block`; and through
the node's own count of a block's commits,
`tests/consensus_sim/bft.rs`,
`the_nodes_own_count_of_a_blocks_commits_replaces_the_row_and_reports_it`.
The id of the block a confirm names is taken from the checked block's
OWN ancestry (`snapshot.rs`, `ancestor_id`): the states the node holds
are walked back from the block; where the walk falls off at or below the
irreversible block, where every chain the node holds is the same, the id
is the chain's at that number. If a state above the irreversible block
were missing on the way the check fails (`the ancestry of block <N> is
not held`), which is treated as data that does not hold; no block the
node holds is like that (a block is taken only onto a state it holds).

**The consensus data a block ARRIVES with**
([issue 2504](https://github.com/gofractally/psibase/issues/2504);
`bft.rs`, `validate_aux_consensus_data`, `on_accept_block_header`;
`blocknet.rs`, `take_late_proof`). P is the set before a change, Q the
set after; S the block that announces it; E the first block whose
`commitNum` is at or past S (the END: the one block that needs data,
unless its producer is the chain's only one). "Made-up": reads as a
`BlockConfirm` in the range, the signatures do not hold. "Named held":
the node holds the state of the block the data names.

- **L1, the end block:** the data is held to the check above on
  arrival, against E's OWN two sets, whether or not the named block is
  held. Absent: `Missing irreversibility proof`. Failing: the block is
  not taken from this peer (not kept, not marked invalid: the same block
  with true data from another peer is taken) and the peer is dropped.
- **L2, any other block:** first, before anything is unpacked, data over
  1,048,576 bytes fails (`the consensus data of block <N> is larger than
  a node sends on`); then it must be exactly a `BlockConfirm` of a block
  from the carrier's `commitNum` to the carrier (both inclusive). If the
  named block is held: no more signatures than its sets have producers
  (`the consensus data of block <N> has more signatures than the
  producers it is checked against`, before unpacking), and the
  signatures hold against the NAMED block's sets. Data that fails any of
  it is DROPPED: the block is taken, the copy the node holds and sends
  on has no data (the block's and the signature's bytes as they came,
  `psibase::packed_signed_block_without_data`), the peer is not dropped,
  and a debug line says `the consensus data of block <N> does not verify
  and is not used`. If the named block is not held: nothing is used,
  nothing kept, and the block goes on with the data as it came.
- **L3:** nothing is stored from data the node did not check.
- Each failed check is counted against the connection; past 16 the peer
  is dropped: `this peer sent consensus data that does not verify too
  many times`. (Data that could not be checked is not counted.)

| # | the block | its data | taken | peer dropped | stored | sent on |
|---|---|---|---|---|---|---|
| E1 | END | true, named held | yes | no | under E; under the named block, and irreversibility moves | with the data |
| E2 | END | made-up, named held | no | yes | nothing | - |
| E3 | END | made-up, named NOT held | no | yes | nothing | - |
| E4 | END | true, named NOT held | yes | no | under E | with the data |
| E5 | END | a true confirm outside E's `commitNum`..E | no (`blockNum out of range`) | yes | nothing | - |
| E6 | END | absent | no (`Missing irreversibility proof`) | yes | nothing | - |
| O1 | ordinary | true, named held | yes | no | under the NAMED block; irreversibility moves | with the data |
| O2 | ordinary | made-up, named held | yes | no (counted) | nothing | WITHOUT the data |
| O3 | ordinary | any, named NOT held, at most 1 MiB | yes | no | nothing | with the data as it came |
| O4 | ordinary | not a `BlockConfirm`, out of the range, or over 1 MiB | yes | no (counted) | nothing | WITHOUT the data |
| O5 | ordinary | absent | yes | no | nothing | without |
| X1 | inside a change, `commitNum` before S | true confirm of a block before S (by P alone), named held | as O1 (checked against the NAMED block's sets) | | | |
| X2 | after E, `commitNum` at or before E | true confirm of a block from S to E (by P and Q), named held | as O1 | | | |
| X3, X4 | as X1, X2 | named NOT held | as O3 | | | |
| B1, B2 | block 2 (its own set is no one's) | any or none | yes | no | nothing (the data is not looked at) | as it came |
| S1 | one-producer BFT | true | yes | no | under the named block; irreversible by the header's `commitNum` either way | with the data |
| S2 | the same | made-up | yes | no (counted) | nothing; irreversibility still moves by the header | without the data |
| S3 | the same | absent | yes | no | nothing | |
| F1 | through a node that let go of the named block, to one that holds it | true | first node: O3; second: O1, its irreversible block moves | | | |
| F2 | the same | made-up | first node: O3; second: O2, does not drop the first | | | |
| H1 | a block held without data comes again | true | as O1 for the held block | no | under the named block | the held copy now has the data |
| H2 | the same | made-up | the held copy stays as it is | no (counted) | nothing | without |
| H3 | a block held WITH data comes again | any | not looked at | no | nothing | the held copy as it is |

Tests (`tests/light_records.rs`): E3 and E4,
`the_data_of_an_end_block_is_checked_when_the_block_it_names_is_let_go`;
an end block on a fork,
`the_data_of_an_end_block_on_a_fork_names_a_block_of_its_fork`; O2, O4,
the two sizes, H2 and the count,
`an_ordinary_block_is_taken_without_data_that_does_not_hold`; S2,
`a_one_producer_block_is_taken_without_data_that_does_not_hold`; F1 and
F2, `data_a_relay_cannot_check_is_checked_by_the_node_that_can`. The
rows are not a vector file: each is a state of a node and a block, not
bytes in and a verdict out.

**State deltas from a peer** (`psinode-native/src/state_delta.rs`,
`state_deltas.rs`): a delta names a database by one of six numbers,
`native`, `service` and `events0` to `events3`; a reader refuses any
other, so no delta can name 65, the block log or the block proofs, and
the node does not apply `events0`. The five it applies are under the
state checksum the join ends with. The headers of the proof a join comes
with go through the same light validator as a snapshot's: the rows of 65
they give are written only when the proof holds.

Vectors: `doc/consensus/vectors/snapshot-own-rows.json` (each case: the
ids of the log, a key, a value, and whether the row is taken);
`tests/snapshot_own_rows_vector.rs`. Two cases stand side by side: a
byte after a row WITH a proof is one more byte of the proof (the proof
is the row's last member and runs to its end), so the row is taken; a
byte after a row WITHOUT a proof makes it no row, and it is refused.
Whole files: `tests/snapshot.rs`,
`a_file_takes_into_the_nodes_own_database_only_the_data_of_its_blocks`.

**The block that counts.** "One of its blocks" is read from the block
log as it is once the file's rows of the log are handled, not from the
file's bytes: a row of the log is written only where the directory has
no block of that number, and the block the directory had stays. So when
a file is loaded into a directory that has ANOTHER block at a number the
file names, the directory's block is the one that counts, and the file's
row for the data of its own block of that number is refused with the
text above (the key being that of the file's block), the directory left
as it was. The case, for both nodes to build the same
(`tests/snapshot.rs`,
`a_files_block_data_is_refused_where_the_directory_has_another_block_of_that_number`):
take a light file with one row of 65, the data of its block N; make a
directory whose block log has, at N, the file's block N with its time
one microsecond later (another id; a fork of the file's chain at N) and
nothing else; load the file: refused, key = the key of the data of the
FILE's block N; the directory still has its own block at N and no row of
65. The same file into an empty directory is taken, with its row.

The program that makes a file holds the node to the same rule
(`create_snapshot.rs`, `write_block_data`): if the row under the key of
the data of a block it gives is not that block's data it makes no file:
`the node's own database has, under the key of a block's data, a row
that is not the data of that block: key <KEY, upper-case hex>`
(`tests/create_snapshot.rs`,
`a_row_under_the_key_of_a_blocks_data_that_is_not_its_data_makes_no_file`).

### Hashes and signatures

* `serviceRoot`, `nativeRoot`: the `KvMerkle` root of the rows of each
  database as written (`KvMerkle.hpp:13-20`: leaf `sha256(00 ‖ key size u32
  LE ‖ key ‖ value size u32 LE ‖ value)`, inner `sha256(01 ‖ lhs ‖ rhs)`,
  combined by key prefix). `create-snapshot` computes them from what it
  writes and does not compare them with the checksum the producers signed
  (the `SnapshotRow`'s); a state that differs from the signed one makes a
  file that `load-snapshot` then refuses for its signatures.
* What a producer signs (`SnapshotHeader.hpp:39-52`): `sha256` of the 36
  bytes `00 ce a8 'C' ‖ sha256(pssz(StateChecksum))`, with the key of its
  producer claim, verified by that claim's verify service.
* Where the signatures come from: the node. After a block scheduled by
  `transact::setSnapTime` becomes irreversible every node computes the
  checksum, a producer signs it with the key it produces with (its prover:
  in memory or a PKCS #11 token, `ForkDb.hpp:1824-1880`), the signatures
  travel over p2p and each node stores those it receives, in the order they
  arrive, in its `SnapshotRow` (node-local). `create-snapshot` copies that
  list. **Two nodes of one chain therefore write files that differ in the
  order and number of the signature rows**; from one store the file is
  deterministic.
* `-s KEY-FILE` (`create-snapshot.cpp:272-279`, `:380-404`) adds a signature
  made on the spot with an **unencrypted PKCS #8 private key read from a
  file**. **Not ported**: the Rust node keeps no private key in a file. The
  Rust tool refuses the option (status 2) instead of writing a file
  without the signature.

### Which snapshot (`create-snapshot.cpp:282-327`)

The newest `SnapshotRow` (highest block id) that has a checksum and at
least `threshold` signatures, where for the producers of that state
`threshold` is 1 for CFT and `(n + 2) / 3` for BFT. The state of that block
must still be stored (`getFork`); the node keeps the state of every block
that has a `SnapshotRow`. None: `No verified snapshot available`, status 1.

### How a file is verified against the chain's producers (`load-snapshot.cpp:495-602`)

Nothing is kept unless every step passes.

1. Header; database numbers known and in order; every row of 65 is the
   data of a block of the file's block log (the rule above).
2. The roots of the `service` and `native` rows read equal the footer's
   (`Snapshot checksum failed`). A file without a footer checksum is loaded
   with a warning, and then fails at 6 (`Snapshot is not signed`).
3. The chain: into an existing database only of the same `chainId`; into a
   new one only if the first block of the file's block log is the chain id's
   block (or there are no blocks and the head is that block).
4. The state against its own head: the head id is the id of its header,
   `sha256(consensus)` is the header's `consensusState`, the verify services
   in the state are those the consensus names.
5. The producer chain (`LightValidator`): every block-log header below the
   head, in order. A change must be announced by a header whose
   `consensusState` matches and ended by a header proved irreversible under
   the old producers (CFT: the block signature; BFT: a `BlockConfirm` by
   both sets). The producers arrived at must be the state's (`Verification
   of current producers failed`). **This is why a snapshot that does not
   start at genesis loads only into a node that already has the block it
   starts at.**
6. The footer's signatures over the checksum, by the verify services step 5
   established: at least `(n + 2) / 3` (BFT) or 1 (CFT) distinct current
   producers (`psibase/SnapshotThreshold.hpp`; until
   gofractally/psibase#2424 both loaders asked for `n / 3 + 1`). A signature that does not verify refuses the file even when
   enough others do. A good signature by a key that is not a producer's is
   reported and not counted.

Then: the `SnapshotRow` (so the loaded node can re-create and serve the
snapshot), the `LogTruncateRow`, the `ConsensusChangeRow`s, and the state
as the head.

### What the Rust tool does

`psinode-rs-create-snapshot [-b] [-z] DATABASE SNAPSHOT-FILE` reads what
the C++ program reads in its order and **writes the same bytes but for the
rows of database 1**, which only it writes. What is compared today:

- `tests/create_snapshot.rs` compares the two programs' files of one
  directory WITHOUT the rows of database 1, and holds the Rust file's rows
  of database 1 to that file's own state (one for each chunk the state
  names in the replicated tier, in key order, each of the length and hash
  its small row gives).
- The live phases of `live/sync_live.py` that make a snapshot compare the
  two programs' files WHOLE and give each program's file to the other
  program's loader. They were not changed when the Rust programs got this
  rule and have not been run since; they are registered only in a build
  that has the node program written in C++. On a chain whose state names
  replicated chunks (every chain with pages) that comparison and those
  loads fail until the C++ programs have the rule
  (`doc/consensus/cpp-follows.md`).

Differences:

| | C++ | Rust | Why |
|---|---|---|---|
| Rows of 1 `writeOnly` | none written; any is refused on load | the bytes of the file store's replicated chunks, written and required ("Rows of 1" above) | a chain started from a file must serve its pages (gofractally/psibase#3522) |
| `-s KEY-FILE` | signs with a key file | refused, status 2 | no private keys in files |
| `-z` | zlib's deflate | another deflate | the compressed bytes differ, what they inflate to is equal; the gzip header (no name, no time, OS 255) is equal |
| A run that fails | leaves the part it wrote under the file's name | writes beside the file and renames when whole | a partial file must not look like a snapshot |
| A state without a status row or head | prints `No chain` and reads through an empty optional (`:297-301`) | `No chain`, status 1 | undefined behaviour |
| Success | prints nothing | one line on stderr | |
| The file on the disk | written and closed | flushed (`fsync`), renamed, and its directory flushed, before the program says it is done | a machine that stops right after must not leave a name without the whole file |
| A store a node has open | (the engine decides) | refused: the store is locked by its writer | not tried against a running C++ node |

### C++ oddities that the format inherits (kept; logged for review)

* **Two thresholds** (fixed, gofractally/psibase#2424). `create-snapshot`
  and the node's snapshot transfer asked for `(n + 2) / 3` BFT signatures
  and both loaders for `n / 3 + 1`, one more when `n` is a multiple of 3: a
  file the node accepts from a peer was refused by `load-snapshot`. The
  quorum is `n * 2 / 3 + 1`, so `f = ceil(n / 3) - 1` and one honest signer
  is `(n + 2) / 3`: the loaders were wrong and now ask for the same.
  `doc/consensus/vectors/snapshot-signature-threshold.json` pins the number
  for n = 1..10 and both algorithms; `libraries/net/test/test_vectors.cpp`
  (the function `create-snapshot` and `load-snapshot` use, and the node's
  `ProducerSet::weak_threshold`) and
  `tests/snapshot_threshold_vector.rs` (the Rust loader, writer and node)
  read it.
* **The signed checksum is not checked when the file is made**, see above.
* `lastId` is read before it is set if a change's blocks are all at or
  below a block already copied (`:99-100`, `:150`); the Rust uses zeros.
* Row sizes are cast to `u32` without a check (`:45-46`).

## 2. The block log

### What the C++ does

There is **no option that truncates a block log**, in `psinode` or in the
tools. A log is short for one reason: the node started from a snapshot.

* `load-snapshot` writes only the block-log rows of the file, and
  `LogTruncateRow{start}` where `start` is the first block of the run of
  blocks that ends just below the head, or the head itself when the file
  has no such run (`writeLogTruncateRow`, `:446-460`). After loading a file
  made without `--blocks`, `start` is the snapshot block, **which is itself
  not in the log**.
* A snapshot received over p2p sets `logStart` to the snapshot block
  (`ForkDb.hpp:1489-1493`).
* The row is read once, at start (`ForkDb.hpp:2356-2361`).

What a node with a short log serves (`blocknet.hpp:821-834`): a peer whose
hello names a committed block below `logStart` is sent the headers of the
consensus changes, then the newest snapshot that has enough signatures,
then the blocks after it (`:889-919`). The headers are read from the head
state's block log; one that is missing ends the connection (`Missing block
header N`). If the node has no such snapshot, `get_last_snapshot_id`
returns zeros, the state of that id cannot be read
(`get_next_light_header_num`, `ForkDb.hpp:1347-1356`) and the connection
ends with an error each time the peer connects: the peer stays behind
(read from the source, not tried). A peer at or above `logStart` is sent
blocks as usual. Blocks are
read from the head state's log (`ForkDb.hpp:905-975`); a block that is not
there is simply not found, so queries for old blocks return nothing.

The Rust node had all of this already (`fork_db.rs` `log_start`,
`blocknet.rs:265`, `snapshot.rs`).

### What the Rust node adds: `psinode-rs-truncate-block-log`

`psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE`, on a
stopped node. A new command, not a port: it leaves a store in the state a
snapshot start leaves it in, which both nodes read.

* Kept: every block from `BLOCK` to the head, whole; below `BLOCK`, the
  headers (no transactions) and proofs that `create-snapshot` copies, for
  every stored state. `LogTruncateRow.start = BLOCK`.
* Removed: every other block and proof below `BLOCK`, in the log of every
  stored state (the head, the forks, the kept snapshot states: each has its
  own log).
* Not touched: `service`, `native`, events, every other node-local row.

Guarantees, checked before anything is written:

1. `BLOCK` is at most the block of the newest snapshot the node can send:
   a peer behind `BLOCK` gets that snapshot and every block after it. **No
   such snapshot: nothing is truncated.**
2. `BLOCK` is at most the last irreversible block of this store: the
   lower of the head header's `commitNum` and the oldest block the node
   walks back to from its head when it starts (it reads each of those
   blocks from the log and stops at the first that is missing). The
   signatures of a snapshot can reach a node before it has committed the
   snapshot's block, so 1 alone is not enough. The default is the lower of
   1 and 2 (`start_for`).
3. `create-snapshot` without `--blocks` writes the same bytes before and
   after.
4. A `BLOCK` at or below the present start does not move the start (and
   finishes a run that was stopped).

The log below `BLOCK` is walked a row at a time; it is not held in memory.

**Order and durability.** The row first, then one stored state at a time,
the head last (its state under its id, then the published head). A run
that writes opens the store so that every one of these commits is flushed
before the next is made, the row's too (`DatabaseConfig::sync_local`, an
opt-in of the storage adapter that only this tool sets: a node publishes
node-local data without a flush, and such a publication is not made
durable by a later flushed one). A stop at any point, of the process or of
the machine, therefore leaves the row and the first k rewritten states, or
nothing: never a state without blocks that the row says are there. The
command run again finishes (`tests/create_snapshot.rs` kills the program
after the row, after the first state, and between the head's state and
its publication). A power loss itself was not tried. An error before the
row is written says "Nothing was truncated"; one after it says that the
truncation had begun and to run the command again.

The store's file does not shrink; the space is the store's to reuse. The
program is not part of an installation: nothing packages or starts it.

## 3. Storage full

### What the C++ does (`main.cpp:1997-2023`, `:3159-3164`; `psitriStorage.cpp:139-150`)

Two bounds: `database-max-size` (0: none) and `database-min-free-space`
(default 1 GiB, kept free on the filesystem). At start the node logs
`Storage size N MiB, may grow to M MiB (...)`. A write that would pass
either bound is refused by the engine before it changes anything
(`psitri::storage_full`); the caller sees a failed transaction, block or
request, and the node is told through `onStorageFull`:

```text
[critical] The database has reached database-max-size: N MiB of M MiB. Stopping.
[critical] The database cannot grow: the disk has F MiB free and database-min-free-space keeps K MiB of it (database size N MiB). Stopping.
```

(one of the two, once), then a `storage_full_stop` is posted to the chain's
queue; the run loop is left, everything is destroyed in order, the store is
closed, and the last line is

```text
[critical] Stopped because the database is full; see database-max-size and database-min-free-space
```

Exit status 1. The store opens again as it is and the node goes on once
the limit is raised or the disk has room. On a filesystem that does not
reserve blocks the node warns at start that a full disk can end it
abruptly.

### What the Rust node does (`src/storage_full.rs`)

The same lines, severity and status. Deliberate differences:

* **The last line is always "Stopped because the database is full".** In
  the C++ node it is only when the refused write was not a block's. A
  block that has no room is a block that failed; when it is the node's
  only way forward (a follower catching up) the C++ node ends with
  `[critical] [chain] Consensus failure: failed to switch forks, because
  there is no viable head block` and `[critical] Exiting because of
  consensus failure`, the stop it had posted never run (seen in the live
  phase `storage-full`: C++ of 797cca2ef, a follower with a 192 MiB limit).
  The Rust node warns about the block, does not mark it invalid and tries
  no other fork, takes no more messages from peers, and stops. Which block
  that is, is decided by **the block's own error**: the store's refusal is
  a typed error (`psinode-storage` `Error::is_storage_full`,
  `psinode-native` `Error::StorageFull`) that the failure of the block
  carries (`BlockFailure::error`) to `fork_db.rs` `execute_fork`, and only
  that block takes this arm (`Executed::NoRoom`). A block that fails for
  any other reason is invalid as always, whether or not the store is full
  or a write of anything else was ever refused (until the review of
  2026-12-06 the arm read a flag of the store that any refused write on
  any thread set for good). The fork database remembers the block
  (`ForkDb::refused_for_space`) and the node's loop stops on it whether or
  not the store's callback ran (`Watch::block_refused`).
* A block that fails below a block that later headers made irreversible
  before it was executed is executed once; everything on it is invalid and
  the node ends with a consensus failure (`blacklist_subtree`). Before, it
  was executed again without end, in both nodes (gofractally/psibase#2434):
  the C++ `ForkDb::blacklist_subtree` gets the same branch in the same
  push. Only the Rust test builds the case.

* The callback is installed when the store is opened, so a refusal while
  the node starts (reading the head, the start of the HTTP session, the
  usage counters) is reported the same way. The C++ installs it later and
  ends such a start with the engine's text as an ordinary error.
* In both nodes a limit at or below the engine's reserve (4 segments of 32
  MiB) cannot even make a new store: the open itself fails with the
  engine's text (`store full: ... cannot give a write the 1 segment(s) it
  may need ...`) as an ordinary error, status 1 in the C++. Not changed.
* The loop is left at the end of the turn in which the refusal was seen;
  the C++ runs what was queued before the stop first.

The numbers in the line are the engine's (`psitri::big::StorageFull`); the
store's adapter used to fill them from the configuration. They are not the
C++ engine's numbers for the same situation: the C++ store's file already
holds the engine's reserve (4 segments), the Rust store's does not, so
where the C++ node says "192 MiB of 192 MiB" the Rust node says "64 MiB of
192 MiB".

Not done: the start-up line still reports the configured bound and
`database-max-size` as its cause whatever the engine says
(`psitri_storage.rs` `usage()`: `disk_bound` false, `blocks_reserved`
true), so the Rust node never prints the "does not reserve blocks" warning.

### A flush that failed (Rust node; gofractally/psitri#64)

A different stop, with a different exit status. When an `msync`, an `fsync`
or the write protection of a sync fails, what the disk holds is unknown and a
second try proves nothing. The C++ engine ends the process there with exit
status 74. The Rust engine returns `Error::FlushFailed` from that commit,
sync or close and from every later one, reports nothing more as durable and
leaves the store marked open, so that its next read-write open recovers it.

The node ends the process with the same status, 74
(`psinode_storage::flush_failure`, `run.rs` `flush_failed`):

* every engine error that crosses the storage boundary is looked at, and a
  flush failure is remembered for the process;
* the loop asks once a turn and stops in order, with one line at severity
  `critical` that carries the engine's text (the operation, the file, the
  system's error number);
* `main` asks again after the store is closed, because the close is where a
  failure of the compactor's own flush, or of the close's flush, is first
  seen. The status is 74 whatever else the run ended with, and a restart
  asked for through x-admin is not done.

An operator's supervisor can tell the three apart: 0 a stop that was asked
for, 1 an error (a full store among them), 74 a disk that did not take a
flush. After 74 the disk is the thing to look at before the node is started
again.

Tested by unit tests only (the record, the conversion, the line, the exit
status). No test makes a real flush fail under a running node: the engine
has no public way to make one fail, and its own tests cover the engine's
side.

### A clean stop waits for the compactor's segment (gofractally/psitri#69)

When the store is closed, its compactor finishes the segment it is copying,
and the sync that ends it, before its thread ends: a stop in the middle of a
segment used to cost the store one free segment, and on a store at its limit
with one free segment that was the last. So a clean stop of the node can take
that much longer. Measured on the engine alone (psitri `1392ce1f`, fsync
level, an internal SSD, a segment of 229,000 objects of 128 bytes): 74 to
102 ms with the store's files cold, 19 to 34 ms warm. Not measured: a slower
drive, a fuller segment, the store's own node types. Nothing in the node
times a close.

## 4. Tests

See `NOTES.md`, "Gap 12".
