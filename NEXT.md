# bytemaster/next: the happy path, basic tests only

This branch is NOT the integration head. It exists so that work which needs the coming changes
of consensus can be built against them now, while the long test runs for landing on
`bytemaster/head` go on beside it.

- It moves forward only, by merges. Nothing on it is rewritten.
- Before a push only the new features' own tests are run. The whole test set, the mixed network
  of both nodes and the browser walks are run for `bytemaster/head`, not here.
- Nothing lands on `bytemaster/head` from here. Every member lands there by its own pull
  request, with the whole test set.
- A chain booted from this branch is thrown away at the next change of bytes. Nothing migrates.

The text below was last brought up to date at `08a7c2b956`; what it says of native table 34
in the node program written in C++ is of `e6860c3895`. Six things it says are no longer so in
the tree it is in. The budget is metered and billed on this line (merge `439f1ff9d4`), where
the text says "not yet". The eighteen stored test modules were stored again (`e8b50d8d76`).
The Files page's own publish is here (merge `0308fba1a0`). The six Rust tests that the text
calls red carry `#[should_panic]` and pass while they wait (merge `1b05a5a655`). The
conformance case "native: code entries row format", which the text calls red, is compared
like every other and passes: the node program written in C++ has the row (merge
`2a1bdfbd3c`), and its test's list of the cases that are not compared is empty
(`libraries/psibase/native/tests/HostApiConformanceTests.cpp:253-258`). A chain has been
started on the node program written in C++ (`psinode_test_connect`; see "Since every header
carries `deploymentRoot`" below), where the text says that none has been run on it. What the
node program written in C++ lacks is listed whole, line by line against the tree, in
`doc/consensus/cpp-follows.md`.

**The node program written in C++ is not built by default any more** (27 December, issue
#3469). One CMake option, `PSIBASE_BUILD_CPP_NODE`, default `OFF`, holds the node program
written in C++, the tester written in C++, the snapshot tools, the native build of
`libraries/psibase` with its tests, `libraries/net` and `libraries/psibase_http`. With it off
none of them is configured, and these test entries do not exist: the 34 `psinode_test_...`,
every native C++ test, the eleven `rust-node-live-...` phases that put both node programs in
one network, and the three entries that compare the Rust tester, admission check and engine
with the C++ ones. `-DPSIBASE_TESTER=cpp` with the option off stops the configure. Services
written in C++, the C++ service library and its wasm tests are built either way. Every
sentence below about a run of `psinode_test_...`, of the tester written in C++ or of a native
C++ test describes a build with the option on; no such build has been made since the option
came, and the tree has not been configured with it on. Two losses to know: the native tests
in which the C++ service library reads the shared vectors run nowhere with the option off
(issue #3477), and nothing compares a new build's own modules with the C++ engine any more.

**Which `psinode-rs` is installed** (27 December, issue #3469). The `psinode-rs` in the build
directory is the test build, with three switches that the environment of the process arms
(`PSINODE_RS_CRASH_AFTER`, `PSINODE_RS_RUN_FAULT`, `PSINODE_RS_STORE_FAULT`). Installing
component `ServerBin` builds the node again without them (target `rust-node-for-install`, not
part of the default build) and installs that program with its six tools. The price: `make
install` and `cpack` build the node a second time. The target has not been built anywhere
yet; the first Linux build of this line does it and compares the two programs' bytes.

## What a builder assumes

`doc/consensus/claims.md`: what a transaction and a claim look like, how verify code is named
by the hash of its code and uploaded, how the budget for a transaction's proofs is stated, what
a key signs, and which of it is fixed and which may still move. The vector files it names are
under `doc/consensus/vectors/`.
`doc/consensus/claims-build.md` is for builders of the nodes and services: the steps, and
where each rule is enforced.

**Build against the Rust node program.** From this tip on, the branch moves when a piece is
built and tested on the Rust side: the Rust node program, the Rust builds of the services,
the Rust tools. The node program written in C++ follows. What it lacks on this branch is
listed below ("What the node program written in C++ lacks"). A chain for work on this
branch is run on the Rust node program.

**What the code on this branch does today (step 2 of five, and the first part of step 3):**
the libraries, both nodes, Transact and the terminal client pack the NEW header (13 bytes:
expiration, flags, the index of the block it names, the budget). A key signs `signedHash`,
the hash over the named block's whole id and the transaction's id, and the node keeps the
record of recent blocks that the index is read from. A signer reads the head as 67 packed
bytes from `GET /common/tapos/head`.

CODE IS STORED COMPRESSED (since `01e6cd7189`). Code is one Brotli stream, and whoever gives
it to the chain states what it inflates to. `setcode`'s `setCode` and `stageCode` take one more
argument, `inflatedSize`; a code row and a service of the first block have the member too
(`doc/consensus/claims.md`, section 5; `vectors/stored-code.json`). The node holds a row to
its stream and its stated size when the row is written, and counts it once, as the larger
of its bytes and 4 times the stated size. The Rust tools compress (the first block, an
install). The C++ package library, the C++ tester and the node's own install store a
module in a stream that holds it not compressed (`codeNotCompressed`; in Rust
`code_not_compressed`), which any caller may do. The node's own page for a service's code
answers the stored stream with `Content-Encoding: br`. Use a new chain and a new node
directory: nothing made before `01e6cd7189` is carried over.

New in this tip: A SIGNER READS THE CHECKER FROM THE ACCOUNT'S RECORD. The browser's sign-in
pages (#3311) and the terminal client (#3316) claim a key an account has stored with the
checker the account's record holds beside that key, read from the node for each signing, in
place of a constant or a choice by the key's curve. A record that gives no checker beside
the key signs nothing and sends nothing. Today the record says the checker as an account's
name; when a claim names the hash of the verify code (the second part of step 3), one
function in each of the two is what changes. A sign-in page packs its own transaction and
asks the node's JSON packer nothing. Also new here: Home's quiet return after the browser
was started again and the sign-in pages' carried key (#3308), and a test that hands a
plugin its answers through the real broker module and the real host (#3305).

**New in this tip: A CLAIM NAMES THE CODE OF ITS CHECKER BY ITS WHOLE HASH** (#3275; decided
27 December 2026). A claim's first member, `verifier`, is the hash of the stored (compressed)
verify code, all 32 bytes. An earlier tip had the first 8 bytes of that hash there, and
before that an account's number: neither is read any more, and nothing binds a shorter name
to code (native table 31 is gone). The node runs the code of that hash, whichever account
holds it. Rules and bytes: `doc/consensus/claims.md`, and `claims-build.md`, "The whole
hash" (H.2 to H.5). What a builder meets:

- Verify code is entered by the action `verifySys`, with sender 0, service 0 and its own
  hash before its arguments, and accepts only by returning `true`.
- `GET /common/checkers` lists this chain's checkers: 40 bytes an entry, an account's number
  and the hash of the code that account holds now.
- The key service's record gives `checker` (32 bytes) beside each key. The member `verifier`
  (an account's name) is gone from its query. A signer names the hash the record holds, read
  for each signing, and never works a hash out from an account's name.
- The node's own call for its keys (`/native/admin/keys`) still answers a KEY: the word of
  its type under `service`, and its bytes. That pair is no claim: whoever forms a producer's
  claim reads the hash of the type's checker from `GET /common/checkers`.
- `setcode` lets an account hold stored code without running it (`holdCode`, `releaseCode`).
  The key services hold the code of every hash they store a key with, so giving a standard
  checker's account other code leaves every stored key checked by the code it was stored
  with.
- A record is read by a prepared query at `POST /pql` (`application/x-pql`): by the
  browser's host, by the terminal client and by the key service's two plugins (the http
  plugin has `post-pql`). Hashes travel as bytes there. The service's text door (`/graphql`)
  still answers; it writes a hash as a list of 32 numbers (#3368): build nothing on that.
- The key service's two plugins read ONE account's record and a recovery partner's two
  lists (the accounts it stands for, the accounts that wait on it), each list whole, page
  by page, or not at all. Added after the package set of this tip was built: a set built
  before it has the plugin that refuses the lists in words, and the key service's page
  then shows "This account could not be read." on its security tab. When the wrong person
  asks for a partner's list the service still aborts (the node answers 500); it becomes an
  answer of the query in a later step.
- A test chain is told of a transaction that its proof check refused (the Rust tester ran
  no `rejectTransaction` callback for it before).

**Not yet true of the code:** the budget a transaction states for its proofs is held at the
door to the setup of its claims, but a check's run is not yet counted against it and
nothing is billed (step 4; built in the Rust node program on its own branch, not here
yet). A signer on a page states one figure for every check; the terminal client states the
library's figure for the checker. The relay's test library still states the old budget, so
its tests and the bridge's are red here (below). `doc/consensus/claims-build.md` has the
steps; the table of steps at its top is behind this page.

**New in this tip: tail calls, for code stored under code version 2** (#2260;
`doc/consensus/tail-calls.md`, vectors in `doc/consensus/vectors/tail-calls.json` and
`vectors/tail-calls/`). They are ON in the Rust node program. Only code stored under code
version 2 may use the tail-call operators; code stored under versions 0 and 1 is admitted,
compiled and run as before, so nothing a chain holds today changes. Verify code cannot be of
version 2: the node refuses such a code row. Every engine, of every version, now has one
limit of native stack for one entry, 160 MiB (it was 128), and a thread maps 288 MiB. What
that limit rests on and what is not shown (ordinary frames within 8 native bytes for a byte
of the budget, #2279; the host's own frames; one guard page) is said plainly in section 5
of the rule text. Read twice by a second reader against the code. Run on macOS: the whole
test set of the Rust node, 1259 passed, the four tests of the old captures red as named
below. The stack measurements ran on aarch64 and on x86_64 Linux and gave the figures the
rule text predicts. NOT run: a whole build with it on the Linux build machine, a chain
that holds code of version 2.

**New in this tip: EVERY BLOCK HEADER CARRIES `deploymentRoot`** (#3374). 32 bytes after the
transaction tree's root: the root of a tree with one leaf for each account that has deployed
something. A leaf is made from two rows the node holds for the account: its code row and its
row of code entries (native table 34: a list of `kind`, `hash`; kind 1 names the folder of
the account's pages and plugins). The rule, with where the Rust node program holds each
part, is `doc/consensus/deployment-directory.md`; the header's bytes are
`doc/consensus/header-v2.md`; the vectors are `vectors/deployment-tree.json`,
`vectors/block-header-v2.json` and `vectors/code-entries.json`. Both texts were read by a
second reader against the code. What a builder meets:

- Every block id, every packed header and every capture of a running chain is new. Use a new
  chain and a new node directory; a node program or a tool of an older tip does not follow a
  chain of this one. There is no switch and no block from which the rule starts: the first
  block has the root.
- `setcode` has two new actions. `setEntry(account, kind, hash)` writes one entry of the
  account's row (an all-zero hash removes it; kind 0 is refused, it is the account's own
  program and is set with `setCode`). `authEntry(account, kind, hash)` lets ANOTHER sender's
  matching `setEntry` through, once. An account's own `setEntry` needs no consent and uses
  none up. A change is told to pages as the UI event `EntryChanged` and kept for proofs as
  the merkle event `EntrySet`.
- New in this tip: THE FILE STORE SERVES WHAT THE ENTRY NAMES. An account's pages and
  plugins are the folder its entry of kind 1 names, and no path. The store serves them only
  while what it holds as published is that folder; `ipfs.followEntry(account)`, which anyone
  may send, makes the store hold what the account's own entry names and nothing else. While
  the two differ the address answers 404 in plain words, never the folder published before.
  So the root can name pages that are not served; pages are never served that the root does
  not name. Two rows are read for a page where two were read before.
- To publish: the path's change (`ipfs.setPath("/site", id)`), the account's own
  `setcode.setEntry(account, 1, <digest of the folder's id>)` and `ipfs.followEntry(account)`
  in one transaction, the follow last. Boot, a package's install, upgrade and removal, the
  test chain, `psibase files upload --to site` and `psibase files deploy` send exactly that,
  as one group that no transaction is cut inside. A shared account publishes by one proposal
  of the three actions.
- Moving `/site` of an account's files by hand (`ipfs.setPath`, `cp`, `mv`, an upload to a
  path below `/site`, or the Files page and its plugin, whose own publish waits for #3385)
  publishes nothing: the address goes on serving the folder published before, or the node's
  not-found if none was. The app store judges a listing by the path and reads its bytes from
  the published folder (#3393), so after such a move it shows a listing as true whose icon,
  text and signer are those of the folder published before. The Files page, the terminal view
  and the default page say that `/site` is where a website's files are KEPT, and the tool says
  after an upload below `/site` that nothing is published by it and how to publish.
- A node started with `PSIBASE_DEPLOYMENT_PROOFS=1` answers `/native/deployments` (the chain
  id, the head's header, the block's signature), `/native/deployments/<account>` (the same
  and the account's proof) and a feed at `/native/deployments/stream`.
- The browser's reader of an inclusion proof takes a header that has the root, and its tests
  read the proof files as they are. A header without the root is refused at `header`.
- New in this tip: a code row and a row of code entries are refused for an account whose
  number is 0 to 255 (a number whose part above its lowest 8 bits is 0 is no account): by
  `setcode`'s two actions, at a put by a privileged service, in a state delta and for the
  first block's services, the same set of numbers at each (a second reader held the doors
  against each other). Such an account has no leaf. A snapshot's rows are not looked at one
  by one (#3379): only the signed hash of the whole state holds such a row out.
- The two places that were held by reading only have tests now: a state of the node's own
  read back damaged (`a_damaged_stored_state_met_while_running_is_the_stores_failure`, and
  the node leaving its loop, `a_node_whose_store_fails_leaves_its_loop_and_says_so_once`),
  and a snapshot file (`a_file_is_held_to_the_deployment_root_and_refused_in_the_plain_words`).
  A head without a root that a node meets in its own store is the store's failure: the node
  stops and lays it to no block. Not yet right: met while the node answers a peer, the same
  damage is first counted as that peer's error, and a store whose head lost its status row
  is taken at start for a store with no chain (#3397). What a node does not yet tell from
  another's fault is listed in `rust/node/psinode-native/tests/deployment_root.rs`.

**What the node program written in C++ lacks on this branch.** Stored code is built in it,
and its tests of stored code pass (the vector file, and the count of a code row written
and written again). New in this tip: the one fault that was known is mended. Where a code row
was written over a row that is there, the count read the old row after its memory was used
again; a new test showed it (a second write of the same row was counted again, 3296 where
1925 is right) and passes with the mend. Still true: NO CHAIN has been run on the node
program written in C++. The own tests of the tester written in C++
(`programs/psitest/tests`) are not built in the tree this branch is built in (it is set up
for the Rust tester), so its stored-block test, edited to the new form of code, has never
been compiled. The captures of a running chain are of the old form of a code row, so four
tests of the Rust node that read them are expected red here
(`the_fallback_case_both_nodes_run`, `native_rows_decode_as_their_tables`,
`captured_state_reads_back_and_hashes_to_the_signed_checksum`,
`blocks_signed_with_every_kind_of_key`), and so is one case of the C++ test
`test_consensus-deltas` (the fallback vector), until the captures are taken again; the
Rust test `psio_twins` is red until the C++ list of twins is written again with the new
member. Tracked in #3275.

Since a claim names code (this tip), of the node program written in C++: it builds, and
the C++ tests of the new form pass on the Linux build machine with the Rust tester
(Transact, AuthSig, XKeys, Producers, XSignup, the general test program). Not in it: the
native rows the Rust node program writes for stored code by id, so its `nativeRoot` differs
from the Rust node program's from the second block on (`IndexBlockVectorsTests` is red) and
the two programs cannot run one chain at this tip. `setcode`'s `holdCode` and `releaseCode`
are in the Rust build of the service only (the packaged one). The tester written in C++ is
not built in this tree, and its host still tells no one of a transaction its proof check
refused. No chain has been run on it.

The node program written in C++ does NOT have tail calls: nothing of section 10 of
`doc/consensus/tail-calls.md` is built in it. It does not admit code of version 2, so it
cannot follow a chain from the first block that stores such code. Its limit of native
stack for one entry is still 128 MiB where the Rust node program's is 160: the two differ
only for a run that meets 128 MiB of native stack before its budget ends, which needs
frames beyond the margin of #2279. Tracked in #2260.

Since every header carries `deploymentRoot` (this tip): the C++ libraries pack and read the
member (its header tests pass). Of the rest of the rule the node program written in C++ has
ONE PART, since merge `2a1bdfbd3c`: native table 34, the row of an account's code entries,
as the Rust node program has it. It has the table's number, the row and its key
(`libraries/psibase/common/include/psibase/nativeTables.hpp:63`, `:509-522`, `:492`) and the
one check of the row's canonical form, `codeEntriesRowRefusal`
(`libraries/psibase/common/src/nativeTables.cpp:60-88`). The check refuses, in this order:
bytes longer than the longest row or not exactly a packed row; a key that is not the key of
the row's account; an account whose number is 0 to 255; a row with no entry; then, entry by
entry, a kind 0, a hash of zeros, a kind not above the one before. It is made where a
service puts a row (`verifyWriteConstrained`,
`libraries/psibase/native/src/NativeFunctions.cpp:809-810`) and of a row in a state delta
(`:1146-1147`), and a service's removal of a row is taken (`:994-1001`). The tests of it
passed on an x86_64 Linux machine at `e6860c3895`: `n-psibase-common-tests`, `PsizamTests`,
`PsitriDatabaseTests`, and `HostApiConformanceTests` with all its 162 cases compared. THAT
PROGRAM STARTS A CHAIN AGAIN: `psinode_test_connect` passed there, 4 tests. The other 33 of
the 34 entries `psinode_test_...` (`programs/psinode/CMakeLists.txt:126-178`) had not been
run at that commit when this was written. STILL NOT in it: it builds no tree (of native
table 33 it has the number, `nativeTables.hpp:59`, and nothing else), puts no root in a
header and does not check a block's root (nothing of that program but the header's codec
names the member, `libraries/psibase/common/include/psibase/block.hpp:547`); and the C++
declaration of `setcode` has no `setEntry` or `authEntry`
(`packages/system/SetCode/include/services/system/SetCode.hpp:244-254`). A header it makes
has no root, and the Rust node program refuses a header without one wherever it takes a
header (`doc/consensus/deployment-directory.md`, section 2). Whether it follows a chain that
the Rust node program makes is NOT SHOWN: no run has put the two on one chain. Table 34
changes nothing of the paragraph on a claim's code above, by which the two programs cannot
run one chain. Its tests have a boot that publishes each site by its entry, written and not
yet compiled; started with the tester written in C++ (`PSIBASE_TESTER=cpp`) that boot failed
while that program had no table 34. The tester links the library that has the table now
(`programs/psitest/CMakeLists.txt:9-21`, the node program's native functions), and no run
under that tester is reported since. Compiled on the Linux build
machine at the tip before this one (no error, no warning in C++); the C++ lines added since
(the refusal of a code row for accounts 0 to 255 with its conformance case, the tools'
publish, one test of a callback's dropped failure brought to this branch's forms) are
compiled for the first time
by this tip's whole build. Expected red there until its twin is built:
`IndexBlockVectorsTests` (3 of 8 cases pass; the recorded blocks have the root) and the
index test of the tester written in C++. The consensus tests' own faults named at the tip
before this one are mended (a sibling block chosen among more candidates; the count of a
root's forms): `test_consensus-bft`, `-record`, `-cft` and `-rest` and the common tests pass
there. Left: one case of `-deltas` (the fallback vector, as before) and seven of
`-snapshot-tools`, whose cause is read: the snapshot loader's validator
(`programs/snapshot/LightValidator.hpp`, `load-snapshot.cpp`) names a claim's checker by its
account where a claim now names code, so the Rust tester answers "the claim names code this
chain does not hold". The C++ declaration of `setcode` lacks `authEntry`, `holdCode`,
`releaseCode` and `setEntry`, so the two `psio_twins` tests are red. Tracked in #3374.

Two database handles open from the start (gofractally/psibase#3406). Both node programs and
both service libraries have it. The node program written in C++ followed in merge
`6d90e6ef1e` (gofractally/psibase#3511): an instance's table starts with the two entries and
refuses to close them (`BucketSet`, the two places an instance is made), and `call` is
refused on an index thread whatever it names. `standardOpen` went with that merge;
`standardOpenRefusal` and its 25 vectors, which nothing read any more, with the commit after
it. The run of that merge: its native test entries on a macOS machine (arm64, the wasmtime
engine, a build with the Rust tester), where `PsizamTests`, `IndexEventVectorsTests`,
`HostApiConformanceTests` and the one unmarked case of `IndexBlockVectorsTests`, red there
for the lack, pass. NOT RUN YET with it: that C++ on Linux, and any chain started on the node
program written in C++ (the entries `psinode_test_...` of `programs/psinode/CMakeLists.txt`),
which before the merge stopped at a service's first open beneath handle 0. The C++ service
library uses the two for a service's own tables (`startingHandle` in
`libraries/psibase/common/include/psibase/Table.hpp`, used in
`libraries/psibase/service/src/Table.cpp`); its chain tests, the cases named "starting
handles: ..." in `packages/psibase_tests/test/test_modes.cpp`, passed on the Linux build
machine at `becb3265e6`. The stored C++ half of the conformance pair, `sdkconform-cpp.wasm`,
is not the file a build of that commit makes (127,960 bytes there, 130,954 stored); the two
tests that read it pass with either file.
The rows are in `doc/consensus/cpp-follows.md`.

Found beside it, and older than this change: the two node programs do not refuse alike a
put or a remove under the prefix of the table of failed events in the write-only database.
The Rust node program refuses it (now with a test); the one written in C++ takes it. The
Rust node program has the rule and the other follows (gofractally/psibase#3464;
`doc/consensus/cpp-follows.md`, the last row of its table).

**The second merge (26 December, evening).** THE TWO TIPS BEFORE THIS ONE, `f980c4e351` AND
`81d4ad999e`, DO NOT BUILD AS A WHOLE. The Linux build machine's first whole build of them
stopped on two Rust compile errors; all the C++ that had never met a compiler compiled, with
no error and no warning. Both node programs, the `psibase` tool and the services build from
those tips; the terminal tool `clpsi` and the plugins do not, so no package set of them exists.
This tip mends both, mends a third red found beside them, and adds no rule of consensus:
- `clpsi` read a head's time that this branch's `Head` no longer has: the merge of the main
  branch had taken one file of the crate from each side, clean by text. `Head` holds the
  block's time again, taken from the events message's own `time` (the node sends a block's
  own event in that block's message, with the block's time), not read out of the event's
  bytes.
- The login plugin handed a plain text where the key service's plugin asks a named text
  type. It hands a `String` now, which the bindings of both versions take. This error does
  not show on macOS: the tree names cargo-component 0.15.0, the Linux build machine has it,
  and a Mac with 0.21.1 is given looser bindings, under which the same source compiles. A
  plugin is proven to compile only by a build with the tree's version.
- One test file of the Supervisor's pages, for a lint rule.
- The broker's list of the plugin lines that say "the user allowed an action" gains the
  Accounts client plugin's `add_entry_for_app`, which came with `set_entry` (#3374). The test
  that holds the list was RED on the two tips before (two cases); the list alone changes.
- `psibase files ls` notes an app folder as "kept at /site", where it said "live": what an
  address shows is what the account published, which the listing does not read.
- The command-line reading as a guest (#3391): where no guest reads the stored keys either,
  each road is told what is true for it; and a guest's token is held in the process for one
  minute, for the node that gave it, so a command that pushes many transactions makes one
  guest sign-in.
- Four node tests of the deployment tree: a node joined by state deltas, by a delta set and
  by a snapshot has the tree and ends the next blocks with its root; a node that leaves a
  fork has the tree of the fork it is on. Tests alone; each was shown red by a planted fault.
- The exchange plugin's tests of `login`. Two of them were RED on the two tips before: they
  played another app sending `login`, a road the plugin library closed (#3385).
- Tests of a transaction that never ends: with a limit set the node cuts it at the limit and
  the block goes on; on a chain with no billing service, or with billing not enabled, nothing
  of the node ends it. Those two cases are in the tree ignored, under #3401.

What was run before this tip went out, on 26 December. On macOS, at the last two merges
under this paragraph's commit: `cargo check --workspace --all-targets` of `rust/` (every crate
but the test crates that are built for wasm alone); the workspace-hack check; `clpsi`'s unit
tests (460 passed, 1 ignored) and its command tests (13); every test program of
`psibase_broker` (117, 3, 13, 13, 13, 1; none failed); the formatting check and the tree's
other quick checks. At the merges before those: the `psibase` tool's tests of the guest
reading and of deploying an app (42); the exchange plugin's and its mock's tests (304, none
failed); on an x86_64 Linux machine the node's `deployment_root` (23) and `system_services`
(64 passed, 4 ignored) test programs. The snapshot test was run by its writer on the same
machine, on the file as it is here. NOT run on this tip when this was written: the whole build
and every C++ test (ordered on the Linux build machine with this tip), a plugin compiled with
the tree's version of the bindings, `clpsi`'s test with the real vault process (it wants the
vault module built beside it), a chain, a browser.

Red on the C++ side on this tip, and known: the host conformance test's case "native: code
entries row format" (the node program written in C++ does not have `setcode`'s entries row
yet, so it refuses the key where the Rust one refuses the row's form; the same cause number,
other words). It was red on the two tips before as well and was not named there.

**Where this tip stands.** This tip joins, on `c52474eb5e`: the main branch with the set being
landed on it (`5d9197d5bc`: thirteen pull requests on `c90480d72f`); the file store's side of
the deployment root and the node's mends of the rule; three mends of the C++ consensus and
header tests; the command-line tools' reading as a guest (#3391); and the pages' and plugins'
branches named in the table under "What is on it". The merge of the main branch was clean by
text and wrong by meaning in three test files: the main branch's new tests of a callback's
dropped failure wrote this branch's rows in the main branch's forms. All three are mended; the
C++ one of them has not been seen by a compiler. What was checked, on 26 December:
(1) An x86-64 Linux machine, Rust only, warnings denied, at `b21dba20e2`: the Rust node
program's whole test set, 153 test programs, 1407 passed, 37 ignored, and the four tests of the
old captures red as before, no other. The Rust library's tests there (`cargo test -p psibase`):
426 passed; 44 schema checks and 2 tests of P-384 want a built tree, and the 2 of `psio_twins`
are red as named below. The two commits after `b21dba20e2` are the four tests of point 2's last
sentence, with one sentence of `doc/consensus/host-api.md`, and this page; the test file they
are in was run there again by itself at the merged commit: its 63 tests passed, and the 20 of
the deployment root's file beside it. A test that needs the build's packages or a capture of a
running chain returns at once on that machine and shows nothing: run once more there with such a
return made a failure (at `7932d75784`, before the last mends of tests and words), 123 of the
tests are of that kind. Among them are the two tests that made a block header by hand without
the root (named under "The tip before this one"); they are mended and were NOT run: the Linux
build machine's entry `rust-node-crates` is their first run.
(2) Three second readers, by commit. The node's side (`c52474eb5e..cac86f33bd`) and the file
store's side (to `6e1a6532f1`) each passed with mends: no door was found where one half refuses
a row for accounts 0 to 255 and the other takes it; no way was found for a peer or a block to
make a node treat its own store as failed; no account can make another account's address serve
anything, and no address goes on serving what its owner's entry no longer names. Their mends are
in this tip: tests and words, no rule changed. One mend found more than it was asked: a store
whose head lost its status row is taken at start for a store with no chain, whatever rows it
still has; by blocks the node then holds its own chain invalid, by state deltas it applies them
over the old rows (run once by hand; #3397; not mended, and no test holds it). The merge of the
main branch: the source is sound; the main branch's marks of an abort and this branch's record
of an open check meet on one road only (a check asked for inside a callback, on a node that
applies a block) and were put back in the right order by reading. Four tests now hold that road,
in eleven ways of ending such a check; they passed on the node as it was, and six faults planted
in the node's source each turned tests red.
(3) Stored test modules: the node's tests run eighteen service modules kept in the tree as files
(a nineteenth, written in C++, is made by the CMake build and was not checked). Built again from
this branch's sources on macOS (at `7932d75784`, the tool `tools/check-stored-modules.py`), two
are byte for byte what is stored (`transact`, `verify-384`) and sixteen are not. In seven of the
sixteen every function has the length it has in the stored file (`accounts`, `asker-rs`,
`auth-any`, `auth-none`, and the three checkers `verify-bls`, `verify-k1`, `verify-r1`, whose
data is some fifty bytes longer); in nine, functions have another length: `auth-delg` 7,
`auth-multi` 1, `auth-sig` 18, `cpu-limit` 1, `credentials` 8, `db` 3, `producers` 49,
`sdkconform-rs` 9, `setcode` 2. What each difference comes from was not looked into. NONE WAS
STORED AGAIN ON THIS TIP: the next join changes those sources once more, and the files are
stored once, there, with the two recorded files that follow from them. Until then a node test
that runs one of the sixteen runs the module as it was stored, not as this tree builds it.
Whether the ids recorded for the three checkers in `doc/consensus/vectors` are those of the
stored files or of a fresh build was not checked.
(4) The builders' own figures at their tips, on macOS: the file store's package tests 72, the
front-page service's 9, the app store's 24, the shared account's 50, the tools' unit tests 47,
all passed, and sixteen faults planted one at a time each failed the tests meant to catch it;
the node's three crates 925 passed with the two of the known four that those crates hold red.
The mends after the second readings were run by their builders test file by test file (the
node's deployment tests 20, the file store's tests of the published folder 6, the tool's 8);
each new test, the node's and the file store's, failed on a fault planted for it.
(5) A browser (Chromium, macOS) on a chain of the tip before this one, final figures: the
sign-in run 68 of 69 twice (one step needs hosts outside the machine); the run of key management
whole with this tip's `psibase` tool, 32 steps, none failed, and in the node's log ONE 401, ONE
guest sign-in and the keys read again; the sign-in flow 20 and 26; the roles run 34 checks; the
key service's account page 16; the signed log and a transfer's proof to step 13 of 17 (the last
four need an app that was not installed); the invite run 13 and 26.
(6) Tree checks at this tip: Rust formatting, no home paths, consensus twins against the tip
before this one, the native tables, the service handles, the section sends, the plugin
workspaces: pass. The workspace-hack check passes again: the generated crate of
`packages/system` was stale on the main branch's set and is made again here. The schema
documents' own test passes again: six line numbers of its source list had fallen behind, four of
them already at the tip before this one.
NOT run on this tip when this was written: the whole build (ordered on the Linux build machine,
with the package set and the named entries); any chain; any browser; the C++ lines never
compiled (the refusal for accounts 0 to 255 and its conformance case, the tools' publish, the
mended test of a callback's dropped failure); the page tests of the Files app, whose words
changed in this tip; the hand-run scripts under `packages/user/Ipfs/live`.

**The tip before this one** (`c52474eb5e`). Its code was `98980d8ae5`'s; the commits after it
are two stored test modules built again, three data files written again by the whole build, one
commit of the Supervisor's tests (`55d3f52c55`: the test bridge for headers with a root is gone)
and this page. It was checked in four places on 26 December. (1) An x86-64 Linux machine, the
Rust node program's whole test set with warnings denied: 1378 passed, 37 ignored, and the four
tests of the old captures red as named above; the same figures before and after the two stored
test modules were built again. The Rust library's tests there (`cargo test -p psibase`, at
`3be24ae0cb`; nothing under `rust/psibase` differs after it): 396 passed, 49 not run to an
answer for want of a built tree (44 schema checks, 2 of P-384, 3 of `psio_twins`). (2) The Linux
build machine: built as a whole (both node programs, every package, warnings denied, 2013
seconds, no error and no warning in C++; the C++ lines of this tip that had never been compiled
compiled as written) and a package set was made of it. Against the set of `6006fb2283`, 64 of
121 packages differ. From that build the two proof vector files
(`doc/consensus/vectors/inclusion-proof.json`, Transact's `tx-proof-vectors.json`) and
`rust-twins.json` were written again by the C++ test programs, every header in them with the
root; before, one case of each failed on the old files, and after, both pass. Its first test
entries on this tip: the consensus tests, 16 entries, 10 passed and 6 red (five named under
"Since every header carries `deploymentRoot`", and `-deltas` as before); the common tests, 100
of 101 cases (the count named there; the case of the inclusion proof green);
`StorageLayoutTests` passed; the key service's tests, its client's and the plugin hosts' passed.
Its later entries: the Rust node program's entry with the captures (`rust-node-crates`), 1381
passed and 6 failed: the four of the old captures, and two tests that made a block header by
hand without the root, mended in the tip after it
(`an_answer_is_stamped_with_the_block_it_was_read_at_and_says_only_if_it_waited` and
`a_true_transfer_with_pauses_under_the_limit_completes`); the capture corpus and the kept
captures passed; the Rust library's tests with a built tree, 443 passed and the two of
`psio_twins` red; the common tests 101 of 101 with the count mended; `rs-test-Ipfs` one red
(mended in the tip after it); the consensus tests as named under "Since every header carries
`deploymentRoot`". (3) macOS: the Rust node program and the `psibase` tool built by cargo from
this tip, and two chains booted one after the other from the Linux build machine's package set,
each in about 92 seconds (the developer set installed, sign-up open). A chain with a
block-signing key answered `/native/deployments` with the head's header (249 bytes, the last 32
the root), the block's signature and the consensus, and `/native/deployments/<account>` with a
proof for `setcode`, `transact` and `tokens`; an account that has deployed nothing got 404. A
chain without a block-signing key answers 503 "Signed deployment proof unavailable", which is
right: there is no signature to give. Asked plainly the answers are JSON; with `Accept:
application/pssz` they are the packed bytes (not asked in this run). (4) A browser (Chromium,
macOS) on a chain started from the same package set. The sign-in run: of 69 steps 68 passed,
none failed and one was skipped (it needs hosts outside the machine). It was run twice, the
second time with the test checker installed: the chain's verify service refused a wrong proof in
the checker's own words and applied the right one. THE RUN OF KEY MANAGEMENT WAS RED AT ITS
THIRD STEP, a fault of that tip mended in this one: on a network that makes visitors sign in,
`psibase login --sign <key file> <account>` cannot sign in
(https://github.com/gofractally/psibase/issues/3391). The tool reads the signer's stored keys
before its login, and the node answers a visitor 401 there. The run's 30 later steps did not
run. A network that lets visitors in is not affected, and a browser is not. The Supervisor's
unit tests at `55d3f52c55`: 3323 passed, 20 skipped, none failed. NOT run on that tip: the whole
test set; a chain on the node program written in C++ (it cannot follow one); WebKit; `setEntry`
on a running chain; the feed at `/native/deployments/stream`; the 14 tests of a snapshot on a
capture that has the root (ordered on the Linux build machine).

Stored test modules: `tools/check-stored-modules.py` found the stored `setcode` and Transact
test modules older than their sources; both were built again from this tree, and the node's
whole test set gave the same figures after. The other sixteen rows of that check were not
checked on this tip.

The tip before this one (`1a85127ac2`) had the code of `6006fb2283`. It was built as a whole
on the Linux build machine on 26 December (both node programs, every package, warnings
denied) and a package set was made of it. Against the set of `78c6020377`, the build before
it, nine packages differ (AuthSig, Chat, Docs, Forum, Home, MultiAuth, Supervisor, Teams,
Vault): the browser pages' branch (#3331, #3365, #3372, #3349, #3354, #3321, #3327) and the
key service's plugins that read a partner's lists. No node source and no service source differs. An
earlier round (`06c997bae7`, the same day) ran one chain on the Rust node program from its
packages, and a sign-up, the admin's sign-in and a sign-in by key passed against it. What
was red in that round and what became of each is in "What was run", last paragraphs.

Two browser runs (Chromium, on macOS) were made on a chain started from the set of
`6006fb2283`. The sign-in run: of 69 steps 68 passed, none failed and one was skipped (it
needs hosts outside the machine). In it a person made an account with a passkey and was
signed in to an app by key (the wallet's page live as that person); three signed
transactions were applied in blocks; the same person entered three more apps by key, signed
out and in again; a second account was made and entered; the key service's record was read
through `/pql`; and a claim with evidence was refused with a wrong proof, in the checker's
own words, and applied with the right one. The invite run (a person arrives by an invitation
and makes an account) passed whole, on a wide view and on a phone's view. A SIGN-IN TOKEN
GIVEN UP BY LOG-OUT IS REFUSED: sent alone to one door, the token was answered before the
log-out; after the log-out and a new sign-in the same token got 401 "sign-in required", as
did no token, and the new sign-in's token was answered. (An earlier take's red step had
expected the host to show the old token; the host renews first and never shows it.) NOT
covered by that, and open as https://github.com/gofractally/psibase/issues/2817: a token
made under a key that is then REPLACED is still answered as the account. Not run in the
browser on this set: WebKit, the steps that need outside hosts, and the runs of key
management. The node programs of the runs were built on macOS at `6651ee0133`, an earlier
commit of this line: the node's sources differ between it and this tip only in the tester
and in tests. The terminal client's walk was run on a chain started from the set of
`78c6020377` and passed. It was run again 34 times, each time with one line's expected value
changed, and each time that line was red: this shows that the run reaches each of those lines
and reads something there. It does NOT show that a fault of the product would be seen (an
earlier text of this file said "34 faults planted"; that was too much). The one fault of the
PRODUCT that the terminal client's tests are shown to catch is the test
`a_single_query_answered_401_or_403_is_told_the_plugin_as_not_signed_in`
(`rust/clpsi/src/driver.rs:12885`). No chain has run on the node program written in C++ since
a claim names code.

Red on this tip, and known:

- `rs-test-Relay` and `rs-test-Bridge`: "the claim names code this chain does not hold" (a
  relay claim names its checker's account; the relay's own checker comes to claims by code
  id in a step of its own). The relay's test library states a budget for its claims as the
  relay's carrier does, by a count of them; while it stated none the two ended earlier, as
  "the budget is under the setup of its claims".
- No longer red: `rs-test-Ipfs` (the stale test of a consent's version is mended; the
  package's 72 tests passed on macOS at the file store's own tip). `schema-docs-unit`: four
  line numbers of its source list were stale at the tip before this one, where it was not
  named; mended here with two more.
- `rs-test-VirtualServer`, 29 tests: they count a code row by its stored length where the
  service counts it as the node does. The tests are mended on the budget's branch.
- `the_sdks_agree` (the Rust node's tests, `rust/node/psinode-native/tests/system_services.rs`),
  with no mark on it. The stored C++ half of the conformance pair,
  `rust/node/psinode-native/tests/data/sdkconform-cpp.wasm`, was built before the claims of
  the chain's record were widened to the 32 bytes of a hash, and reads today's status row in
  the old form: at the step `status` the Rust service answers "status: ok, 13 bytes" and the
  stored C++ module "status: NOT as expected". GREEN WHEN the stored file is the module a
  whole build of this tip makes: the target `SdkConform` of the wasm build
  (`packages/psibase_tests/CMakeLists.txt`, `service(SdkConform ...)`) leaves
  `SdkConform.wasm` at the top of the build folder, and it is copied over the stored file
  (`tools/methods/README.md`, "Refresh the node fixtures"; `tools/check-stored-modules.py`
  names this module as the one it does not build). No build of this tip has made it yet, so
  that the new module agrees is expected and not shown.
- The readers of an account's stored keys, with no mark on them: they take a key's checker
  as the 32 bytes of a hash, and two files of `auth-sig` still hold what the service
  answered when a checker was 8 bytes: `packages/system/AuthSig/schema.bin` and the written
  members of `packages/system/AuthSig/test/vectors/record-pql.json` (its hand-written
  `record` members hold 32 bytes already). Red by that alone:
  `stored_keys_are_asked_and_read_as_auth_sigs_own_vector_has_them`
  (`rust/psibase/tests/stored_keys_vector.rs`); under `AuthSig-client-tests`, 10 tests of
  `auth-sig-record` and 26 of `auth-sig-client-plugin`; under `plugin-components-tests`, 8
  tests of `auth-sig`'s plugin (`helpers::tests`). Every one of these targets compiles; the
  tests fail where they read the file's answers ("a key's checker is not the 32 bytes of a
  hash"). GREEN WHEN the service's own test writes the two files again on a whole build of
  this tip (`t-AuthSig-pql-test` with `PSIO_WRITE_FIXTURES=1`, one writing case a run, five
  runs: the head of `packages/system/AuthSig/test/src/AuthSig-pql-test.cpp` has the order),
  and that test then passes without the variable. Nobody writes those bytes by hand. After
  the files land, the record reader's one maker of a key is narrowed to take 32 bytes and
  nothing else by its type (`packages/system/AuthSig/record/src/lib.rs`, `key`).
- `rs-tests`: two tests of `psio_twins` (the C++ declaration of `setcode` lacks `authEntry`,
  `holdCode`, `releaseCode` and `setEntry`). `rs-test-terminal`: one test of the vault
  process, red on Linux (#2716).
- Of the node program written in C++: `IndexBlockVectorsTests` and the index test of the
  tester written in C++, until the deployment rule's twin is built; one case of
  `test_consensus-deltas` and seven of `-snapshot-tools` (above).
- No longer red: `psibase login --sign`, and a signed push by somebody not signed in, on a
  network that makes visitors sign in (#3391). Where the node answers the read of an
  account's stored keys 401, the tool makes one guest sign-in with a key of its own making
  and reads again as that guest; it opens nothing new to a visitor. The run of key
  management passed whole with the mended tool (32 steps, none failed).
- No longer red: the four unit tests of the Supervisor that the tip before this one named.
  They were tests of a bridge that gave the old proof files' headers a root, and the bridge
  is gone.

- A transaction that names a slot of the record never written is refused in ONE wording, by
  both nodes and both Transacts: "the transaction names a block this chain does not hold".
- The head a signer reads is never cached (`Cache-Control: no-store`), on both nodes.
- The recorded `BlockMessage` frame and the stored captures of a running chain are of the new
  form (taken again from a chain of this branch).
- A plugin is handed the answers of its own actions when its transaction is applied (#3303).
  The two hosts fill them, the browser's (the Supervisor) and the terminal client's. Each
  reads them from the node's reply to the push, only where the transaction is in a block,
  and hands a plugin the answers of the actions that plugin itself added (the broker says
  which) and no other's. Where a host cannot tell, a plugin reads "none given", as before.
- What an upload of code states (`doc/consensus/claims.md`, section 5;
  `vectors/stored-code.json`) is acted on since `01e6cd7189`.
- New in this tip: the browser's sign-in pages and the terminal client take a stored key's
  checker from the account's record ("New in this tip", above).

## Since round 5, for PsiDE

For the agent that owns the branches `codex/pside-next` and `codex/pside-tix31-git`. Written
26 December from a reading of both trees by commit, first at `99a1c33035`. Nothing below was
built or run. Read again the same day at your later tips, `bc434d22e1` (`codex/pside-next`, 48
commits of its own) and `aa4856120b` (`codex/pside-tix31-git`, 86): both part from this branch
at `c0c72ffa6f`, and this branch is 1,284 commits past that point at `f980c4e351`.

**Added at the tip that carries the deployment root (26 December).** The root that the branch
`codex/pside-tix31-git` introduced (read at `19d3af604f`, its consensus part only) is on this
branch in a changed form, by the project lead's word. The same: the header's last member
`deploymentRoot`, which is in the block's id; a row of native table 33 for each account that
has a leaf (account, site, code, vm); the proof addresses `/native/deployments`,
`/native/deployments/<account>` and `/native/deployments/stream`, served when the node's
environment has `PSIBASE_DEPLOYMENT_PROOFS=1`. Changed: a leaf is made from the account's code
row and its row of code entries (native table 34), which only `setcode` writes (`setEntry`);
the node program never reads the file store's tables; every chain has the rule from its first
block, and no setting outside the chain chooses it. Since `f980c4e351` the file store serves
by the entry and boot writes the entries (the section on the deployment root above): a page
is published by the path's change, `setcode.setEntry` for the account and
`ipfs.followEntry(account)` in one transaction, the follow last, and the `site` of the
account's leaf is then the digest of the folder's id. The rule text is
`doc/consensus/deployment-directory.md`.

**A merge of `f980c4e351` into `bc434d22e1` has six files in conflict by text** (a trial
merge, nothing written): Home's `approvals.test.ts` and `main.ts`, the Supervisor's
`host/remote.ts`, `rust/clpsi/src/node.rs`, `rust/psibase/src/main.rs`, and the file store's
service, `packages/user/Ipfs/service/src/lib.rs`. Into `aa4856120b` it has 29: five of those
six (not `node.rs`), 19 files of the deployment rule (the rule is here in its changed form:
take this branch's side for the rule, and carry over by hand whatever else your branch
changed in the same files), two of the billing service and three more of the Supervisor's
sign-in pages. In the file store's service your branches' one change is the action
`releaseSite` (49 lines added, 3 removed); this branch has rewritten that file around the
published folder and has no such action: take this branch's side and bring `releaseSite`
over by hand, to the rule under "Deploy" below.
At your earlier tip `99a1c33035` no file was in conflict by text. Twelve files had changed
on both sides; each was read for its meaning and none was found wrong: Home's `README.md`,
`desk.ts`, `desk.test.ts`, `main.ts`; the Supervisor's `host-entry.ts`; the Vault's
`keystore.ts`; the file store's service `lib.rs`; `driver.rs`, `main.rs` and `vaultd.rs` of
`rust/clpsi`; `rust/Cargo.lock` and `packages/user/Cargo.lock`. Run Home's page tests for
`main.ts`.

To follow now, for what is on this branch today:

- **Two lock files.** Your branch adds `base64` to `rust/psibase_vault/Cargo.toml` and to that
  crate's entry in `rust/Cargo.lock`. The crate's entry in `rust/node/Cargo.lock` and in
  `rust/node/psibrowser/Cargo.lock` does not have it, and the Rust node program is built with
  `--locked` (top `CMakeLists.txt`), so that build is expected to refuse. Add it to
  both. Run `sh tools/check-workspace-hack.sh` too: you added 19 workspace members.
- **Deploy: it changes.** Your path stores files and has the App Store release a folder
  (`releaseSite`), which makes a folder of the owner's files the owner's site through the
  store's own `deploy`. On this tip a folder put at the account's `/site` serves nothing
  new by that alone: an address serves the folder the account's code entry of kind 1 names,
  and only while the file store holds that folder as published. A deploy has to end, in the
  same transaction, with `setcode.setEntry(account, 1, <digest of the folder's id>)` and then
  `ipfs.followEntry(account)`; without them the address goes on serving what was published
  before. `setEntry` is taken from the account itself, or from another sender when the
  account has sent `setcode.authEntry` for exactly that account, kind and digest earlier in
  the transaction (`packages/system/SetCode/service-rs/src/lib.rs`); `followEntry` anyone may
  send. It still sends no code, so `inflatedSize` (code stored as one Brotli stream with a
  stated size) does not reach it.
- **Signing: nothing of yours forms or signs a transaction.** But `ide/source-setup.json` pins
  a built `bin/clpsi`: build it again. The terminal client now takes a stored key's checker
  from the account's record.
- **The test-chain kit.** `test-chain/native/export.py` compares the hash of each package
  module with the chain's `codeHash`. That is now the hash of the COMPRESSED bytes, so a fresh
  capture will stop there: compare the inflated modules. `kit/native.json` has no
  `transactionFormat`, so it is a capture under the old header.
- **The kit's list of plugin calls.** The Accounts plugin's `set_code` has taken
  `inflated_size` since your base (`ide/test/client-api.test.mjs` pins the old form).
- **Templates, the skill, tail calls: nothing.** The first two teach plugin calls and name no
  checker, key or `setCode`. Verify code cannot be stored under code version 2.

A claim names the CODE of its checker: the hash of the stored code, all 32 bytes, where at
your base it is an account's number (`doc/consensus/claims.md` and `claims-build.md`, H.2 to
H.5, in this tree). It requires of your branch:

- `tickets` admits by `c.service == VERIFY_TKT` (`services/tickets.rs`, `tickets_host.rs`).
  The claim's first member is `verifier`, a code's hash: decide by the hash of the code your
  checker's account holds.
- `verify_tkt.rs` compares the claim with its own account, returns nothing, and calls
  `verify-r1` by account. A checker accepts only by returning `true`, is told no name of its
  own, and reaches another checker by the hash of that checker's code.
- `Tickets/verify/Cargo.toml` asks the flag `isVerify`. Only the chain's own authority sets
  it, and code that a claim names does not need it.
- The plugin's `tx.evidence("verify-tkt", ...)` stays as it is: the host writes the id.
- `Chain::signature_budget` will take the verifiers' accounts, not a count
  (`Tickets/tests/tickets.rs`, `test-chain/native/generate.rs` will not compile as they are).
- The test chain takes only a claim that names the account `verify-tkt` (`src/wire.rs`), and it
  embeds `rust/node/psinode-native/tests/data/transact-service.wasm`, which is other bytes
  in that tree. A test chain left as it is would go on passing apps under rules the chain no
  longer has.
- The Tickets example pins `verify-r1`'s `verifySys` with no result; it will return `bool`.
  Tickets' sources are kept three times (also under `ide/examples` and `ide/test`).
- The four artifacts `ide/source-setup.json` pins (`clpsi`, `vault.wasm`, `common-lib.js`,
  `supervisor.wasm`) are all made again then.
- Two conflicts, one import line each, in Home's `main.ts` and `approvals.test.ts`: keep both
  names (`layerBody` and `approvalAddress`). Nine more files change on both sides there and
  merge by text; they have not been read for their meaning yet.

The kit's capture changes again at that move, so capturing it once, after the move, is enough.

You bring your branch up yourself, by merging this branch into yours; nobody else pushes to
your branch. This branch takes PsiDE in by a merge of your branch once it has caught up and its
own tests pass; that merge is made on the project lead's word, not before.

## What is on it

| Member | Pull request | Design | On this branch |
|---|---|---|---|
| The integration head, with the set being landed there (`5d9197d5bc`: `c90480d72f` and thirteen pull requests) | | | merged in at this tip |
| The transaction tree in the block header | #3280 | #3278 | whole |
| The proof of inclusion for the sender | #3289 | #3278 | whole |
| The browser checks the proof and keeps it | #3285 | #3278 | whole |
| Home's settings | #3294 | #3293 | whole |
| The compare tool: lines made anew in every run | #3295 | #3077 | whole |
| The new bytes: document and vector files | to come | #3275, #3274 | whole |
| The new rules as functions of the Rust library (`claims.rs`) | to come | #3275 | whole |
| The new header and `signedHash`: libraries, both nodes, Transact | to come | #3275 | whole |
| The same: terminal client, Vault's and Invite's pages, the admin page | to come | #3275 | whole |
| The same: Transact's plugins that sign; a plugin's GET as bytes | to come | #3275 | whole |
| The same: the Supervisor's own packer and its readers of the head | to come | #3275 | whole |
| Code stored compressed (one Brotli stream, a stated size): rules, vectors, both node programs, `setcode`, the tools | to come | #2480, #3275, #3296 | whole on the Rust node program; in the node program written in C++ built and its tests of it green, no chain run |
| A plugin is handed the answers of its own actions | #3298, #3304 | #3303 | whole: the browser host and the terminal client fill them |
| One wording for a block not held: the browser library, pages, terminal client | #3298, #3302, #3304 | #3275 | whole |
| Tests that sign by hand sign what a key signs; the tester prints byte lists | to come | #3275, #3301 | whole |
| The recorded frame and captures, taken again | to come | #3275 | whole |
| A signer takes a stored key's checker from the account's record: sign-in pages, terminal client | #3311, #3316 | #3275 | whole |
| Home's quiet return after a restart; the sign-in pages' carried key | #3308 | #3208 | whole |
| A plugin's answers through the real broker module and the real host (a test) | #3305 | #3303 | whole |
| Tail calls for code stored under code version 2 | to come | #2260 | whole on the Rust node program; not in the node program written in C++ |
| Claims by the whole hash of the code: both libraries, the Rust node program, the key services, the signers | to come | #3275 | whole in Rust; the node program written in C++ follows (`doc/consensus/cpp-follows.md`) |
| A record read by a prepared query at `/pql`: the browser's host, the terminal client, the key service's plugins | to come | #3275 | whole for one account's record and for a partner's two lists; the refusal of a list as an answer to come |
| The tester tells a test chain of a refused proof check | to come | #3275 | whole (Rust tester) |
| The deployment root in every block header: rule text, vectors, the Rust node program, `setcode`'s entries, the browser's reader | to come | #3374 | whole in the Rust node program and the Rust `setcode`; in the node program written in C++ the row of code entries alone (native table 34, merge `2a1bdfbd3c`): no tree, no root in a header, no check of a root |
| The file store serves the folder an account's entry names; every tool publishes by the entry | to come | #3374 | whole in Rust; the C++ tools' side written, compiled first by this tip's build; the Files page's own publish to come (it waits for #3385) |
| Code rows and code entries refused for accounts 0 to 255; a node's own damaged state is the store's failure | to come | #3374, #3379, #3397 | whole in the Rust node program. In the node program written in C++ both refusals are there, at a service's put and in a state delta: a code row's, and since merge `2a1bdfbd3c` a row of code entries', whose tests passed on an x86_64 Linux machine at `e6860c3895` (`PsizamTests`, `PsitriDatabaseTests`). Not there: the refusal by `setcode`'s two actions, which the C++ declaration does not have, and the store's failure, which is about the tree |
| The command-line tools read a signer's stored keys as a guest where the node asks a sign-in | to come | #3391 | whole |
| A client plugin is handed `login` from the host alone | to come | #3385 | whole |
| The Ex pages and plugin; the terminal client's quiet renewal; the sign-in pages' refusal of node-service names, the recorded prepared query, key roots' askers, the Accounts plugin's `set_entry`, a replaced key said in words | to come | #2599 | whole, each at its builder's tip |
| The key service's plugins answer a partner's lists to the service's own page only | to come | #3383 | whole |
| The browser host says in words that a replaced key ended a sign-in; a plugin's status in one request; `psibase code-hash` | to come | #3275 | whole |
| The budget metered and billed | to come | #3275 | not yet (built in Rust on its own branch) |
| The browser's signers, refusals and edge cases, the whole test set | to come | #3275 | not yet |

## What was run

| State | Built | Tests |
|---|---|---|
| the six members, merged | not yet | workspace-hack check: current; compare self-test: passed |
| + the rules in the Rust library | `psibase` crate, macOS | `claims_vectors`: 8 of 8 passed |
| + step 2, Rust half | Rust library, Rust node, macOS | see below |
| + step 2, C++ half | whole, Linux, warnings denied | see below |
| + step 2, terminal and pages | their crates and pages, macOS | their own unit tests (see below) |
| + the browser core, the library's reader, the upload rule | whole, Linux, warnings denied (`1097d357ed`) | see below |
| + one wording, `no-store` on the head, the follow-ups, two doc pages | whole, Linux, warnings denied (`b3a4ab6d71`) | see below |
| + answers of a plugin's own actions, the browser side's follow-ups, the mended tests, the new captures | whole, Linux, warnings denied (`b4fc945357`) | see below |
| + the two hosts fill the answers | whole, Linux, warnings denied (inside `01e6cd7189`) | see below |
| + code stored compressed | whole, Linux, warnings denied (`01e6cd7189`) | see below |
| + the count mend in the node program written in C++, three test mends, the checker from the record, the restart return | whole, Linux, warnings denied (`1ba28b891d`) | see below |
| + tail calls for code stored under code version 2 | the Rust node, macOS; NOT yet in a whole build on the Linux build machine | the whole test set of the Rust node: 1259 passed, the four tests of the old captures red; the stack measurements on aarch64 and on x86_64 Linux: passed, the figures the rule text predicts |
| + the deployment root in every block header, `setcode`'s entries, the key service's plugins' lists, the host's log-in mend | whole, Linux, warnings denied (`98980d8ae5`) | the whole test set of the Rust node on x86-64 Linux: 1378 passed, the four tests of the old captures red; two chains booted on macOS from the set and asked for the root's proofs (see "The tip before this one") |
| + the main branch with the set being landed, the file store's publish by the entry, the refusal for accounts 0 to 255, the command-line guest reading, the pages' branches | whole build ordered on the Linux build machine at this tip; NOT built as a whole when this was written | the whole test set of the Rust node on x86-64 Linux: 1407 passed, the four tests of the old captures red; the file store's, the app store's and the shared account's package tests on macOS at their builders' tips; the browser runs of the tip before this one (see "Where this tip stands") |

Step 2, Rust half, on macOS at the tip that was merged: library `claims_vectors` 14,
`sign_for_block` 5, unit tests 223; node `system_services` 17, `state_deltas` 14,
`index_threads` 36, `index_vectors` 2, `ui_event_publish` 4, psinode-net `block_sections` 1,
psitest `index` 3, the consensus simulation 127 and `delta_join` 8, all passed.

The whole branch on the Linux build machine, 25 December (tip `692452e4db`, then with the
C++ half's test mends `4d7f768259`): built, no compile error in either language. Its first
pass failed in 6 package steps on files they had just made and passed when run again; the
cause was not found (the machine was short of memory and a job had been stopped in the same
tree). Of the 25 test entries of the new features 20 passed at once; three were tests that
had to follow the tree (mended, then passed: the consensus simulation's BFT set, the storage
layout, Transact's own tests); one is the stale frame; one was two stale headers in the Db
test's copy of the recorded rows (mended in this tip, NOT run yet). The C++ two-fork test of
the named block ran for the first time: 29 assertions passed. Rust there: `claims_vectors` 14,
`psio_twins` 4, `sign_for_block` 5, `state_deltas` 14, `system_services` 17, `block_sections`
1, the simulation's named-block test 1; `golden` 11 of 12 (the stale frame). NOT built there:
the C++ tests of psitest (that tree is set up for the Rust tester).

Step 2, terminal and pages, their builders' figures at their own tips: terminal client 299
passed and 1 more with a vault peer; common-lib 395 of 401 (6 to do); the Supervisor 2,678
passed, 16 skipped; Vault's pages 421; Invite's pages 100; the admin page 293 and its wasm
crate 8; Transact's plugins 32 and 9, the plugins' GET 6. No node and no browser was run.

The whole branch at `1097d357ed` on the Linux build machine, 25 December: built in one pass
(both nodes, every package, warnings denied, no failed step). One chain was booted on each
kind of node from the built packages; each accepted a transaction signed with a key (an
account made with the terminal tool) and refused the same one unsigned. The head a signer
reads answered 67 bytes, `application/octet-stream`, on both. Entries run again because
their inputs had changed: the Db test (the mended headers are right), the common tests, the
psio tests and the storage layout test passed; Rust `claims_vectors` 18, `psio_twins` 4,
`sign_for_block` 5, the library's header tests 7. One entry is red in about one run of four:
the C++ Transact test stops with a length error. The cause is the test runner, which throws
while it prints a passing check of two byte lists (#3301); no code of a node, a service or a
library is in it, and the same stop is in that machine's logs from before this work. It does
not hold this branch. The stale frame is as before.

This tip (the round after `1097d357ed`) adds: one wording for a transaction that names a
block the chain does not hold, in both Transacts; `Cache-Control: no-store` on both answers
of the head a signer reads; the shortest transaction a block can hold counted as 61 bytes;
the browser side's follow-ups (a test script reads the packed head, the browser library no
longer writes keys to the console, one admin-page test); the documentation pages of the
head and of the named block. Its C++ part was built on the Linux build machine on its own
line: the C++ Transact test passed with the new assertion on the head's header, which was
shown red first, and the test of the proof's memory passed. Its Rust part passed the node's
`system_services` 17 on macOS at its own tip. The merged tip had not been built as a whole
when this was written.

The whole branch at `b3a4ab6d71` on the Linux build machine, 25 December: built in one
pass, warnings denied. The C++ Transact test passed; six entries of the new features passed
(the proof's memory, the browser library, the Supervisor's two, the admin page's two); Rust
`system_services` 17, `claims_vectors` 18, the library's unit tests 267. One chain of each
kind of node: a transaction signed with a key accepted, the same one unsigned refused, a
push that names an empty slot refused with the one wording (the same bytes from both), the
head answered 67 bytes with `no-store` on both. NOT run there: the whole test set, the pages'
browser scripts, the documentation build.

One entry outside that short list was RED on that tip: the C++ tests of the tester
(`t-psibase-tests`), 64 failed checks, all in the test of verifier keys. The fault was the
test's own helper, which still signed the transaction's id; no node or service code was
wrong. It is mended in this tip (the helper signs what a key signs; a second test that had
passed for the wrong reason now signs the right hash with the wrong key): 0 failed checks,
on the Linux build machine, at the mend's own tip. The same line mends the test runner's
stop while printing byte lists (#3301): the C++ Transact test then ran 10 times in a row.
With the frame and captures taken again: the peer vectors pass in both languages and the
Rust node's `golden` is 12 of 12.

Browsers, on macOS, from the Linux machine's package sets (the browser session's figures):
at `1097d357ed`, Chromium, production mode: the admin page booted the chain and its checks
passed (26 of 26); a passkey sign-up and a transfer built and signed in the browser were
taken by the node, kept in the signed log, and the transfer's proof read by the client to
its block (13 of 13); the producer's hand-over (33 of 33); and a sign-up and two sends in
Playwright's WebKit (9 of 9, one step not run). The Chromium run was repeated on the
package set of `b3a4ab6d71` (26 of 26, 13 of 13). The terminal client signed in and made one
call against a node in test mode. NOT shown: a real passkey, Safari itself, a phone, the
terminal client in production mode, the hand-over and WebKit on `b3a4ab6d71`.

The whole branch at `b4fc945357` on the Linux build machine, 25 December: built in one
pass, warnings denied. The test hosts that gained the new member of `Applied` all compile
(19 crates). The short list of the new features passed, 9 entries of 9, among them the C++
Transact test and the C++ tests of the tester; Rust: the library's unit tests 267,
`claims_vectors` 18, the plugin library 28, the node's `system_services` 17, `golden` 12
of 12, the compare set. One chain of each kind of node: a transaction signed with a key
accepted, the same one unsigned refused, the head answered 67 bytes with `no-store`, a
push that names an empty slot refused with the one wording. The terminal client's unit
tests: 299 passed, and ONE RED that is not of this branch: its test with a vault peer has
failed on Linux since 20 December (#2716) and passes on macOS. NOT run there: the whole
test set, the tests of the swept hosts, the pages' browser scripts.

A browser on macOS against that package set (the browser session's figures), Chromium,
production mode, the Rust node: the admin page booted the chain and its checks passed (26
of 26); a passkey sign-up and a transfer signed in the browser were taken, kept in the
signed log, and the transfer's proof read to its block (13 of 13). NOT shown on that tip:
WebKit, a phone, the walk's later steps.

This tip (the round after `b4fc945357`) has not been built as a whole. What its builders
ran at their own tips: the Supervisor's tests of the answers (the reader of a push reply,
41, two of them on replies a node sent; the host, 11); the terminal client's walk on a node
holds one answer for each action a plugin added. On the merged tip, on macOS: the broker's
tests 147 passed; the terminal client's unit tests 316 passed (1 ignored) and its test with
a vault peer passed. The Supervisor's own tests were NOT run on the merged tip: the whole
build runs them.

The whole branch at `01e6cd7189` on the Linux build machine, 25 December: built in one
pass, warnings denied (both node programs, every package, the tester). The stored-code
vector test of the node program written in C++ passed, in its first run. One chain on the
Rust node program from the built packages: booted; an account made; a transfer signed with
a key taken, and an unsigned one refused; a `setCode` of a small service through the
chain's own `setcode` taken and its action run; the same `setCode` stating one byte more
refused (`the code is stored with another size than was stated`); a package installed with
the terminal tool and its service run. Run on that tip afterwards, there: the Rust node
program's tests, 1225 passed, 36 ignored, and the 4 expected red ones named above, no
other; the C++ tests of stored code in their last state passed. Of 14 C++ test entries
asked for, 11 passed and 3 were red, each by a fault of a test: a new case of the count
used a module no chain admits; a test of the record of recent blocks put and removed one
key in one delta, which the writer of deltas refuses; and two gas numbers still counted
the header of 15 bytes (the fixture reads its transaction byte by byte, 18 operators a
byte, and the header is 2 bytes shorter since step 2; shown by a check that puts the two
bytes back and gets the old number). All three are mended in the tip after it. NOT run
on that tip: the whole test set, a chain on the node program written in C++, any browser.

The whole branch at `1ba28b891d` on the Linux build machine, 25 December: built in one
pass, warnings denied. Of 32 test entries 30 passed: the stored-code vector test; the C++
tests of the engine, of gas and of the database (the three mended ones); the common tests;
the C++ tests that run in the tester (`t-psibase-tests`); the Db and Transact tests; the
Supervisor's two and the browser library's; the Supervisor's test through the real broker
module; the broker's; and 15 of the 16 net tests. Two were red, both expected. One case of
23 in
`test_consensus-deltas`, the fallback vector, reads a stored file whose code rows are of
the old form (`CodeByHashRow has invalid format`); it is the C++ side of the Rust red
`the_fallback_case_both_nodes_run`. The terminal client's test with a vault peer fails on
Linux as it has since 20 December (#2716); the terminal client's unit tests, 334, passed.
The Rust node program's tests were not run again: the four members change nothing under
`rust/node`, and the figure of `01e6cd7189` stands. One chain on the Rust node program
from the built packages: booted; an account made; an unsigned transfer refused and a
signed one taken; a `setCode` of a small service taken and its action run, and the same
stating one byte more refused; a package installed by the node's own install and its
service used. The terminal client's walk on a node of the same packages: a sign-in under
another key refused; a sign-in taken, the balance answered with the token and refused
without; two transactions applied, and the plugin handed the answer of its action in
each. NOT run there on this tip: the whole test set, a chain on the node program written
in C++, the own tests of the tester written in C++.

A browser on macOS against that package set (the browser session's figures), 25 December:
Chromium, headless, a chain of the production set on the Rust node program, which was
built on macOS from the same tree (only the packages are the Linux build machine's). The
admin page booted the chain; its steps, a sign-up, a restart and an unlock passed (26 of
26). Then the keys walk of pull request #3320 (a draft, not on this branch) to its step
11 (11 of 11): each of the five owner-level actions after one use of the passkey on the
vault's page (the signing key replaced, a pause for two accounts, a freeze, a change of
the recovery partner asked for), the sign-up service's approval that makes a second
account the first one's partner, the keys' panel, the export of the signing key, and the
page's offer for a frozen account. NOT shown: the walk's steps 12 to 19; WebKit; the
`psibase` tool signing with an exported key; the terminal client and the vault program,
which were not started in this run; an account whose name is stored hashed. Open and not
explained: the partner's approval failed once in three tries, on an earlier package set,
and has not failed on this one.

Claims by code id on the Linux build machine, 26 December (`06c997bae7`): built whole in one
pass. One chain on the Rust node program, booted by the `psibase` tool from the built
packages: a sign-up, the admin's sign-in and a sign-in by key each passed against it. Of 73
test entries 59 passed. Not checked there: the node program written in C++ on a chain, the
tester written in C++, a browser. What was red, and what became of it:

- Five entries of C++ tests that sign with a key (Transact's sign-in case, XKeys, AuthSig,
  Producers, the general test program) and XSignup. Two faults of the Rust tester (it gave a
  check's run no budget where a test runs one by hand; it told no one of a transaction its
  proof check refused) and three slips in the tests' own text. All mended; at `9d3c699c79`
  all six pass on that machine (XSignup 21 of 21, the general test program 146 of 146), with
  the tester's own tests (36 passed).
- `rs-test-MultiAuth`, one case that compared a key as hex text, and `rs-test-VerifyP384`:
  mended in this tip, not run again on that machine.
- `rs-test-VirtualServer`, `IndexBlockVectorsTests`, `psio_twins`: red on this tip, as said
  under "Where this tip stands".

This tip on the Linux build machine, 26 December (`78c6020377`): built whole (694 s, no
failed step). By name: `t-AuthSig-test` passed (1,386 assertions); `plugin-components-tests`
passed (the key service's page plugin 15, the http plugin 17, Transact's plugins 13 and
40); `plugin-login-prompt-tests` 16 passed; `AuthSig-client-tests` 21 passed; `rs-tests`
498 passed, the two `psio_twins` tests red; `rs-test-terminal` 505 passed, the one test of
#2716 red. Its package set differs from the round before in five packages (AuthSig, Host,
HostLoginPrompt, Invite, Supervisor). The key service's query vectors were then written
there by its C++ test from the running service (20,508 assertions passed; one planted
byte made it fail). NOT run on this tip: a chain on that machine, the native unit set, the
Python tests, the whole test set of the Rust node.

Each member was built and tested at its own tip before it was merged here; the merged state is
built on the Linux build machine and this table says what that showed.
