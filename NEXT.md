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

**New in this tip: A CLAIM NAMES THE CODE OF ITS CHECKER** (the second part of step 3; #3275).
The 8 bytes of a claim that held an account's number hold the id of the verify code: the
first 8 bytes of the hash of the stored (compressed) code. The node runs that code, whichever
account holds it. Rules and bytes: `doc/consensus/claims.md`, and `claims-build.md` 3.3 and
3.4. What a builder meets:

- Verify code is entered by the action `verifySys` and accepts only by returning `true`.
- `GET /common/checkers` lists this chain's checkers: 16 bytes an entry, an account's number
  and the id of the code that account holds now.
- The key service's record gives `checker` (8 bytes) beside each key. The member `verifier`
  (an account's name) is gone from its query. A signer names the id the record holds, read
  for each signing, and never works an id out from an account's name.
- `setcode` lets an account hold stored code without running it (`holdCode`, `releaseCode`).
  The key services hold the code of every id they store a key with, so giving a standard
  checker's account other code leaves every stored key checked by the code it was stored
  with.
- A record is read by a prepared query at `POST /pql` (`application/x-pql`): by the
  browser's host, by the terminal client and by the key service's two plugins (the http
  plugin has `post-pql`). Ids travel as bytes there. The service's text door (`/graphql`)
  still answers; it writes an id as a list of eight numbers (#3368): build nothing on that.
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
- NOT YET: nothing writes an entry at boot, and the file store does not yet serve by the
  entry. Pages and plugins are served as before this tip. The file store's side (what is
  served is the folder the account's entry names; publishing is the store's path change and
  the account's own `setEntry` in one transaction) is this branch's next move.
- A node started with `PSIBASE_DEPLOYMENT_PROOFS=1` answers `/native/deployments` (the chain
  id, the head's header, the block's signature), `/native/deployments/<account>` (the same
  and the account's proof) and a feed at `/native/deployments/stream`.
- The browser's reader of an inclusion proof takes a header that has the root, and its tests
  read the proof files as they are. A header without the root is refused at `header`.
- Not yet refused: a row for an account that is no account (the rule text says account 0 is
  refused; the code, and the wider rule that every number whose primary part is 0 is no
  account, come with the next move).
- Two of the eleven places that hold the rule are held by reading only, without a test that
  fails when they are broken: a block of a fork read back from the node's own store
  (`fork_db.rs`) and the links of a loaded snapshot (`psinode/src/load_snapshot.rs`).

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
member (its header tests pass), and NOTHING ELSE of the rule is in the node program written
in C++. It builds no tree, does not check a block's root, has no native table 34 and its
`setcode` has no `setEntry` or `authEntry`. It can neither make nor follow a chain of this
tip. It compiles: the whole build of this tip on the Linux build machine had no error and no
warning in C++. Expected red there until its twin is built: `IndexBlockVectorsTests` and the
index test of the tester written in C++ (the recorded blocks have the root). Red for a reason
of the TEST, not the product: 11 cases of `test_consensus-bft` (the same 11 show again in
`-record`), one of `-cft` and one of `-rest`. Their helper needs a sibling block with a
greater id among 19 candidates, and every id changed; the mend is ordered. One case of the
common tests counts 8 forms of a root where there are now 10 (`exact_pssz.cpp:398`; ordered).
Seven cases of `test_consensus-snapshot-tools` are red in the words "the claim names code this
chain does not hold" and "Snapshot is not signed by the block producers"; their cause is not
yet read. Tracked in #3374.

**Where this tip stands.** The code of this tip is `98980d8ae5`'s; the commits after it are
two stored test modules built again, three data files written again by the whole build, one
commit of the Supervisor's tests (`55d3f52c55`: the test bridge for headers with a root is
gone) and this page. It was checked in four places on 26 December.
(1) An x86-64 Linux machine, the Rust node program's whole test set with warnings denied:
1378 passed, 37 ignored, and the four tests of the old captures red as named above; the same
figures before and after the two stored test modules were built again. The Rust library's
tests there (`cargo test -p psibase`, at `3be24ae0cb`; nothing under `rust/psibase` differs
after it): 396 passed, 49 not run to an answer for want of a built tree (44 schema checks, 2
of P-384, 3 of `psio_twins`).
(2) The Linux build machine: built as a whole (both node programs, every package, warnings
denied, 2013 seconds, no error and no warning in C++; the C++ lines of this tip that had
never been compiled compiled as written) and a package set was made of it. Against the set
of `6006fb2283`, 64 of 121 packages differ. From that build the two proof vector files
(`doc/consensus/vectors/inclusion-proof.json`, Transact's `tx-proof-vectors.json`) and
`rust-twins.json` were written again by the C++ test programs, every header in them with the
root; before, one case of each failed on the old files, and after, both pass. Its first
test entries on this tip: the consensus tests, 16 entries, 10 passed and 6 red (five named
under "Since every header carries `deploymentRoot`", and `-deltas` as before); the common
tests, 100 of 101 cases (the count named there; the case of the inclusion proof green);
`StorageLayoutTests` passed; the key service's tests, its client's and the plugin hosts'
passed. Its other entries had not reported when this was written.
(3) macOS: the Rust node program and the `psibase` tool built by cargo from this tip, and two
chains booted one after the other from the Linux build machine's package set, each in about
92 seconds (the developer set installed, sign-up open). A chain with a block-signing key
answered `/native/deployments` with the head's header (249 bytes, the last 32 the root), the
block's signature and the consensus, and `/native/deployments/<account>` with a proof for
`setcode`, `transact` and `tokens`; an account that has deployed nothing got 404. A chain
without a block-signing key answers 503 "Signed deployment proof unavailable", which is
right: there is no signature to give. Asked plainly the answers are JSON; with
`Accept: application/pssz` they are the packed bytes (not asked in this run).
(4) A browser (Chromium, macOS) on a chain started from the same package set. The sign-in
run: of 69 steps 68 passed, none failed and one was skipped (it needs hosts outside the
machine). It was run twice, the second time with the test checker installed: the chain's
verify service refused a wrong proof in the checker's own words and applied the right one.
THE RUN OF KEY MANAGEMENT IS RED AT ITS THIRD STEP, a fault of this tip: on a network that
makes visitors sign in, `psibase login --sign <key file> <account>` cannot sign in
(https://github.com/gofractally/psibase/issues/3391). The tool reads the signer's stored keys
before its login, and the node answers a visitor 401 there. The run's 30 later steps did not
run. A network that lets visitors in is not affected, and a browser is not. The Supervisor's
unit tests at `55d3f52c55`: 3323 passed, 20 skipped, none failed.
NOT run on this tip: the whole test set; a chain on the node program written in C++ (it
cannot follow one); WebKit; `setEntry` on a running chain; the feed at
`/native/deployments/stream`; the 14 tests of a snapshot on a capture that has the root
(ordered on the Linux build machine).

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
PRODUCT that the terminal client's tests are shown to catch is the test at
`rust/clpsi/src/driver.rs:12522`. No chain has run on the node program written in C++ since a
claim names code.

Red on this tip, and known:

- `rs-test-Relay` and `rs-test-Bridge`: "the budget is under the setup of its claims" (the
  relay's test library states the old budget; the relay's own checker comes to claims by
  code id in a step of its own).
- `rs-test-Ipfs`: one test, "no such version" (`Ipfs/service/src/tests/deploy.rs`).
- `rs-test-VirtualServer`, 29 tests: they count a code row by its stored length where the
  service counts it as the node does. The tests are mended on the budget's branch.
- `rs-tests`: two tests of `psio_twins` (the C++ list of twins lacks `holdCode` and
  `releaseCode`). `rs-test-terminal`: one test of the vault process, red on Linux (#2716).
- Of the node program written in C++: `IndexBlockVectorsTests` and the index test of the
  tester written in C++, until the deployment rule's twin is built; of its consensus tests,
  11 cases of `-bft` (again in `-record`), one of `-cft`, one of `-rest` and one of the
  common tests, for the tests' own reasons, and seven of `-snapshot-tools` not yet read
  (above).
- `psibase login --sign`, and a signed push by somebody not signed in, on a network that
  makes visitors sign in: #3391. The mend is being built; it opens nothing new to a visitor.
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
at `c0c72ffa6f`, and this branch is 533 commits past that point.

**Added at the tip that carries the deployment root (26 December).** The root that the branch
`codex/pside-tix31-git` introduced (read at `19d3af604f`, its consensus part only) is on this
branch in a changed form, by the project lead's word. The same: the header's last member
`deploymentRoot`, which is in the block's id; a row of native table 33 for each account that
has a leaf (account, site, code, vm); the proof addresses `/native/deployments`,
`/native/deployments/<account>` and `/native/deployments/stream`, served when the node's
environment has `PSIBASE_DEPLOYMENT_PROOFS=1`. Changed: a leaf is made from the account's code
row and its row of code entries (native table 34), which only `setcode` writes (`setEntry`);
the node program never reads the file store's tables; every chain has the rule from its first
block, and no setting outside the chain chooses it. Not yet on this branch: the file store
serving by the entry, and the entries written at boot. So a page published today changes no
leaf, and the `site` of every leaf is 32 zero bytes. The rule text is
`doc/consensus/deployment-directory.md`.

**A merge of this tip into `bc434d22e1` has five files in conflict by text** (a trial merge,
nothing written): Home's `approvals.test.ts` and `main.ts`, the Supervisor's `host/remote.ts`,
`rust/clpsi/src/node.rs` and `rust/psibase/src/main.rs`. Into `aa4856120b` it has 28: four
of those five (not `node.rs`), 19 files of the deployment rule (the rule is here in its
changed form: take this branch's side for the rule, and carry over by hand whatever else
your branch changed in the same files), two of the billing service and three more of the
Supervisor's sign-in pages.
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
- **Deploy: nothing to change.** Your path stores files and has the App Store release a folder;
  it sends no code, so `inflatedSize` (code stored as one Brotli stream with a stated size)
  does not reach it.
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

At this branch's next move a claim names the CODE of its checker: 8 bytes, the beginning of the
hash of the stored code, where today it is an account's number (`doc/consensus/claims.md` and
`claims-build.md`, 3.3 and 3.4, in that tree). It will require of your branch:

- `tickets` admits by `c.service == VERIFY_TKT` (`services/tickets.rs`, `tickets_host.rs`).
  Those 8 bytes will be a code id: decide by the id of the code your checker's account holds.
- `verify_tkt.rs` compares the claim with its own account, returns nothing, and calls
  `verify-r1` by account. A checker will accept only by returning `true`, and one checker
  reaches another by the id of its code.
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
| The integration head | | | `adacb95564` |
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
| Claims by code id: both libraries, the Rust node program, the key services, the signers | to come | #3275 | whole in Rust; the node program written in C++ builds, its native rows differ (above) |
| A record read by a prepared query at `/pql`: the browser's host, the terminal client, the key service's plugins | to come | #3275 | whole for one account's record and for a partner's two lists; the refusal of a list as an answer to come |
| The tester tells a test chain of a refused proof check | to come | #3275 | whole (Rust tester) |
| The deployment root in every block header: rule text, vectors, the Rust node program, `setcode`'s entries, the browser's reader | to come | #3374 | whole in the Rust node program and the Rust `setcode`; the file store's side and the entries at boot to come; not in the node program written in C++ |
| The key service's plugins answer a partner's lists to the service's own page only | to come | #3383 | whole |
| The browser host says in words that a replaced key ended a sign-in; a plugin's status in one request; `psibase code-id` | to come | #3275 | whole |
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
| + the deployment root in every block header, `setcode`'s entries, the key service's plugins' lists, the host's log-in mend | whole, Linux, warnings denied (`98980d8ae5`) | the whole test set of the Rust node on x86-64 Linux: 1378 passed, the four tests of the old captures red; two chains booted on macOS from the set and asked for the root's proofs (see "Where this tip stands") |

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
