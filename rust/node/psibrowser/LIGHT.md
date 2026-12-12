# psibrowser, light: the network's apps, checked, without the state

`psibrowser --mode light`. The same window, passkeys, proxy and title as
the full node with a window (`README.md`); what is behind the loopback
listener is different. In `--mode full` it is a node that receives and
executes every block. In `--mode light` it is a **verifying fetcher**: no
node, no database of the chain, no state deltas.

```
one process, --mode light
  main thread     window + web view ── https://<app>.<network>/ ── proxy.rs ──┐
  light listener  (psibrowser-light, light/src/serve.rs)                     ◄┘
      a file of an app's site   checked against the chain, kept, served from here
      anything else             passed to a provider, marked unverified
  follower        the producers' line and the newest proven final block,
                  from a provider's `merkle` service, checked here
```

The design book proposes the same chain of custody for a service worker
(`doc/src/psibase/verified-loading.md` in the book, "Proposed: a service
worker that verifies what it serves", requirements PB-V1 to PB-V8; nothing
of it is built). This is that design in a native program, which removes
the worker's own three limits (its last section: the worker can be
replaced by the provider, the first load is believed, the browser can
evict it). Where this differs from that page it says so.

The owner, 2026-12-12: "we don't have state proofs because the state
deltas are not public, what we can get is the light validation not
dependent upon the web service worker and all static content validated."
And, to the node's session the same day: peers are assumed generally
trusted; no defences against hostile peers beyond checking the producers'
signatures.

## What a client without state can verify on this head

Each line: what, and where it is defined or implemented today.

| | What | Where |
|---|---|---|
| H1 | A header's id is the SHA-256 of its packed bytes without `authCode`, the block number over the first four bytes. The id covers `previous`, `consensusState`, `trxHash`, `eventMerkleRoot`, `newConsensus`, `previousDelta` | `doc/consensus/header-v2.md:27` (the header), `:82` (the id) |
| H2 | The chain id is the id of block 2, whose header names the first producers (`newConsensus`) | `rust/node/psinode-native/LIGHT-RECORDS.md:393`; checked by `relay_core::check_first_block`, `packages/user/Relay/core/src/change.rs:99` |
| H3 | A change of producers is announced by a header (S), is pending until a block E whose `commitNum` reaches S, and every header from S to E names `sha256(pssz(JointConsensus{current, next}))` as `consensusState`. One change at a time, of one side (producers or verify services) | `header-v2.md:390` (L5), `:453` (L6); `LIGHT-RECORDS.md:180` |
| H4 | Out of a BFT set a change is proven by a `BlockConfirm` of a block of the change: commits of more than two thirds of the outgoing set and of the incoming set over that block's id. Out of a crash-tolerant set: by the block signature of E by ONE producer of the outgoing set | `LIGHT-RECORDS.md:97`, `:180`; `change.rs:127` (`check_change`), `change.rs:21` ("the word of that one producer") |
| H5 | A block is final when more than two thirds of the producers its header names committed it or a block that descends from it through headers given (each names the one before) | `packages/user/Relay/core/src/lib.rs:683` (`check_confirm`), `:834` (`check_block`) |
| H6 | A merkle event (emitter, key, value) is in a block: its leaf hash folds up a path to the header's `eventMerkleRoot` | `packages/user/Merkle/RECEIPT-FORMAT.md:16`; `lib.rs:848` (`check_block_events`) |
| H7 | A file or a folder is the one a content id names: SHA-256 of a chunk, of a file's node, of a folder's node (IPFS profile `unixfs-v1-2025`) | `packages/user/Ipfs/FORMAT.md:27`; `ipfs_core::{Cid, file_node, folder_node, build_tree}` |

Every node keeps what H2 to H5 need, outside consensus, and serves it to
anyone with no session: the first block's header, a record for each change
of producers (kept for good), the producers' confirms of recent blocks
(`LIGHT-RECORDS.md:48`), through the `merkle` account's query service
(`packages/user/Merkle/query-service/src/lib.rs`: `identity` `:284`,
`descent` `:443`, `blockProofs` `:637` and `:823`; "ANSWERED WITH NO
SESSION", `:874`).

**The checks are not written again here.** `relay-core`, `merkle-core` and
`ipfs-core` are the chain's own checks "with no chain access" (their
`Cargo.toml` descriptions), written for a relay that proves this chain to
another; this program links them. They do everything but the signatures:
each returns the list of `SignatureCheck { hash, claim, signature }`
(`lib.rs:624`) the caller must verify.

The node has a second implementation of H3 to H5 for a node that joins
from a snapshot (`rust/node/psinode/src/snapshot.rs:202`
`verify_block_data`, `:265` `light_verify`;
`rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md:233`), which the node's session
asked to be reused. It is not used here, and that is the first open
question below: it takes a `ForkDb` and runs the chain's verify services
as wasm in a database of the node's (`load_snapshot.rs:174`, `:394`), so
using it means opening a node's store in a program whose point is to have
none. `relay-core` is the same rule over the same records with nothing
underneath.

### Signatures

A producer's key is a claim `{service, rawData}`; the chain checks a
signature by running the verify service the claim names, whose code hash
is in the consensus (`header-v2.md:390`, the services side of a
`Consensus`). This program does not run wasm. It checks natively the two
schemes the chain ships:

| Claim's service | Scheme | Chain's definition |
|---|---|---|
| `verify-k1` | ECDSA over secp256k1; the claim is exactly the DER SubjectPublicKeyInfo (compressed or uncompressed point); the proof is 64 bytes r‖s, low-S only; over the 32-byte hash as given | `packages/system/VerifyK1/src/VerifyK1.cpp:18` |
| `verify-r1` | the same over P-256 | `packages/system/VerifyR1/src/VerifyR1.cpp` |

Any other service: the signature is not checked and the proof is refused
("this program cannot check signatures of the verify service X"). A
producer with no key (`service` 0, `header-v2.md:348`, L4) signs nothing:
`relay-core` refuses the chain ("a producer of the chain has no key"), so
**a development chain booted without `--block-key` cannot be followed in
light mode at all.**

What ties the native check to the chain's: the code hashes of the verify
services the producers' keys name (`DescentClaim.verifiers`) are recorded
with the trust anchor on first run and shown; `relay-core` refuses a
change of producers that brings another verify service or another version
of one (`change.rs:216`), and this program then stops following and says
so. That the code under the hash IS ECDSA as implemented here is taken
from the name. A shipped build should carry the hashes of the
`verify-k1` and `verify-r1` it was tested against and refuse others
(open question 3).

## The trust anchor

**The chain id**, 32 bytes: `--chain <hex>` on the first run, kept in
`<data>/light/anchor.json` and never replaced. A later `--chain` that
differs is refused. From it alone:

1. `merkle`'s `descent` gives the first block's header and every change
   of producers since. `relay_core::check_descent` (`lib.rs:931`) holds
   the header to the chain id and each change to the set before it; the
   signatures are checked here. The result is THE LINE (`chain::Line`):
   every consensus the chain has had, each with the first block of its
   time (the block after the change that brought it in).
2. A block is proven UNDER THE CONSENSUS OF ITS OWN TIME. The door
   proves forward only, from the consensus the asker says it knows
   (`changesKnown`), and refuses a block from before it. So a block is
   asked for with the number of changes that had ended before it
   (`Line::at`): a site published before a change is asked for, and
   checked, under the consensus of then. A proof may start from any
   consensus of the line; the changes it carries must be the ones
   followed, or go on from the newest, which is how the line is followed
   forward as a by-product (`Line::stand`). And a consensus vouches for
   blocks of its own time only: a block offered under a later one ("not
   yet in office"), or under an earlier one after its change ("had left
   office"), is refused, however truly signed.

**What counts as a change.** The consensus is the producers AND the code
of every verify service the chain has (H3). Setting the code of ANY
verify service is a change the chain records, whether or not a
producer's key names that service (installing a new build of a package
that has one does it; installing the same build again does not). The
line gains a consensus; the producers may be the same. What this program
checks signatures with does not change by it: it pins, at first run, the
code hashes of the verify services the producers' keys NAME
(`anchor.json`), and checks those schemes natively. A change that gives
one of THOSE services other code, or brings in a producer whose key
names another service, is refused (`relay_core::check_change`: "register
the chain again"), and so is a start against such a chain ("the
network's producers sign with other verify services, or other code of
them ... Nothing is taken from it"): this program cannot know that its
native check still does what the chain's new code does, so it does not
call those signatures checked.

Not offered: starting from a checkpoint or "the producers at sign-up".
The whole line from the first block is a few kilobytes a change and is
kept by every node for good; a later anchor would save nothing and add a
second thing to trust.

What the anchor does not give, said plainly:

- **Every chain begins crash-tolerant**, and a change out of a
  crash-tolerant set rests on one producer's signature (H4). The line is
  as strong as its weakest change. The window says which kind of
  consensus is in force.
- Under crash-tolerant consensus there is no `BlockConfirm` at all
  (`LIGHT-RECORDS.md:161`). A block is then final by ONE producer's
  signed word, which is what such a chain's own nodes go by: the next
  section.
- **A producer without a key signs nothing**, and nothing of its chain
  can be proven to anyone who does not hold the state (next section).
- One aggregated signature (`aggregateFinality`, BLS) is refused by
  `relay-core` ("not accepted yet", `lib.rs:656`) and by the node's own
  light check (`LIGHT-RECORDS.md:504`).

## A crash-tolerant chain

The owner asked why a crash-tolerant (CFT) chain cannot work with proofs
"even if of a slightly different nature". It can, where its producers
have keys. Two causes were mixed in the first refusal, and only the
second is fundamental. The node's owners (rust-d9) confirmed the reading
(2026-12-12).

**1. CFT with keyed producers: proven, by one signature.** A CFT chain
makes no producers' commits, and the followers' acknowledgements
(`ConfirmMessage`) are counted by the leader and kept nowhere
(`rust/node/psinode/src/cft.rs:333-345`). What is recorded and signed is
the leader's statement of them: `commitNum` in a block's header, the
highest block a majority confirmed to it
(`rust/node/psinode-native/src/block_context.rs:604-610`; with one
producer it is the block itself, `:1177-1181`). A node that follows a CFT
chain makes block N irreversible exactly when it accepts a signed block
whose header names `commitNum >= N` (`cft.rs:366-390`), and a snapshot's
light check under CFT verifies the block signature of the producer the
header names and takes `header.commitNum` (`snapshot.rs:333-349`). So the
proof ("leader proof", `relay_core::LeaderProof`) is:

```
the consensus C in force      its bytes; it hashes to what is held, or follows from it by changes
headers N, N+1, …, M          each names the one before;  M.consensusState = sha256(C);  M.commitNum >= N
the block signature of M      by M.producer, a producer of C, with the key C gives that producer
```

`merkle`'s `blockSigned(number, changesKnown)` serves it (the signature
is in database 4, which `db` lets a service read, `Db.cpp:65-69`; no node
change). `chain::leader_final_block` checks it: the kind of consensus is
read from the verified bytes of C, never taken from the provider, so a
BFT chain is never accepted on one signature. A change of producers on
the way is followed header by header as for BFT
(`relay_core::check_change`): the header that announces the new set, then
the block whose `commitNum` reaches it, each change proven under the set
BEFORE it. A change whose last block was signed only by a producer of the
new set is refused TODAY, because nothing else authenticates the header
that announced it; that is a limit, not a wanted rule (below, "A change
that ends in a new producer's block").

**A change that ends in a new producer's block** (gofractally/psibase#2516,
found here running three producers, confirmed by the node's owners). The
live path accepts a block's producer from either set while a change is
pending; the light check accepts only the set before it. So a legitimate
chain whose change is ended by a leader of the new set only has no change
record on any node, and nothing past it can be proven from the chain id.
It is not a one-line fix: the headers from the announcing block S to the
ending block E are authenticated only through E's signature, so taking
"either set" for E would be circular. The node's owners lean (the owner
has not decided) to a proof that also carries S's own signature, S being
always made under the old set alone; E may then be of either set. The
change step here is one function (`chain::leader_change`) with the place
for that check marked; the field would be a trailing optional of
`relay_core::ProducerChange`. Until then: change a crash-tolerant set
only with the outgoing leader up.

**What it means, said as the node's owners put it.** A follower also
executed M and so knows M is a valid block. **The light client knows only
that a producer of the set vouched for it.**

| Chain | The proof | It is false only if |
|---|---|---|
| BFT, keyed | commits of more than two thirds of the producers for N or a descendant | a third or more of the producers sign falsely |
| CFT, keyed | one producer's signed header naming N committed | **any one producer signs falsely** (or its key is taken) |
| either, keyless | none | nothing is checked |

**Exactly what one producer's signature proves** (for the owner, with
commit `e9e51f7b6`). It proves "a producer of the set this program holds
SAYS this block is committed", not "the block is final by the chain's
own rule". The chain's rule is a majority's acknowledgement, which is
recorded nowhere a client can read; the leader's signed `commitNum` is
its statement of it. So ONE dishonest or compromised keyed producer can
make a light client accept:

- **a block that never committed, as final**: it signs a header of its
  own making whose `commitNum` names the block. Nothing else is asked;
- **a forged site root, and so a forged page served as verified**: that
  block's event root is whatever it chose, so a `SiteSet` event naming
  its own folder proves, and every byte of that folder then hashes
  correctly. The title would say `files verified, on one producer's
  signature`: the second half is this caveat;
- **a forged change of producers**: the same one signature ends a change
  out of a crash-tolerant set, to a set of its choosing, after which it
  needs no one;
- an old site as the current one (any provider can do that much: M4).

What it can NOT do:

- **sign for another producer**, or make a BFT chain's finality (the
  kind of consensus is read from bytes that hash to what is held);
- **start from other producers than the client holds**: every proof
  begins at a consensus of the line held, which descends from the chain
  id, and proves only a block of that consensus's own time;
- **move a client back**: a site root from a block below the one held
  for that app is refused, and a signed header above the highest block
  taken in a LOWER term is refused (the term, below). A header in a
  higher term is taken: a producer that lies about its term is the same
  dishonest producer;
- change a file under a root already proven: files are fetched by hash;
- anything, without one of the producers' keys: a provider alone can
  only withhold or serve old.

A full node on the same chain is fooled about FINALITY by the same
signature and is not fooled about STATE (it executes). That difference
is the whole of it.

**What the door exposes.** `blockSigned` answers with four things, all of
which the node already publishes for light clients
(gofractally/psibase#2448; `packages/system/Db/src/Db.cpp:63-70`,
`provesBlocks`: "a block's signature (blockProof) and the node's records
(blockConfirm, producerChange, firstBlock)", readable by any service
through `db`): block headers without `authCode`
(`query-service/src/lib.rs`, `packed_header`), the `JointConsensus` a
header names (public: its hash is in every header, its bytes in
`identity` and in every `BlockProof` already), the producer-change
records (`producerChanges`, already a query), and one block signature
(database `blockProof`, key the block number: `block_signature`). It
reads no state of any service, no transaction, no key but the public
claims in the consensus. The one thing no earlier query of `merkle`
returned is the block signature itself; `db` has let services read it
since #2448, and peers receive it with every block.

The CFT line is the chain's own assumption (producers stop, they do not
lie), not one added here. What a full node has more is the state: it
cannot be told a false one. A light client can: a lying CFT producer can
invent a site root. The status line and the window's title say so:
`final by one producer's signature`, `light: files verified, on one
producer's signature`.

**Ran (2026-12-12)** against a scratch chain: one keyed producer
(Forum's six files verified; a provider that changes a byte refused;
followed across a restart of the node, term 1 to 2), then three keyed
producers (the change followed, a block final by a header two blocks
later, each of two nodes asked). And one run where the change could not
be followed at all: open question 2 for the node's owners.

**The term.** `term` is in the signed header and never goes down along a
chain. This program keeps the highest block it took on a leader's word,
with its term (in `chain.json`, beside the line held, so a restart
does not forget it), and refuses a signed header ABOVE that block in a
LOWER term: a deposed leader's late fork. It never refuses an ancestor of
what it holds for its lower term (an older block was made in an older
term), and compares only blocks it was asked to take as final. Confirmed
by the node's owners with those two conditions.

**2. Producers without keys: nothing, and that is fundamental.** A
producer whose claim names no service signs nothing
(`doc/consensus/header-v2.md:372`: "anyone handing on a block of a
producer without a key could put any bytes there"; `change.rs:176`). A
full node copes because it executes every block from the chain id. A
client without state has hashes, and a chain of hashes anyone can extend
says nothing about who extended it. The minimum is producers with keys:
`psinode --key` and `psibase boot --block-key` give a dev chain one.

## Static content: the chain of custody

```
the chain id                                             (the anchor)
  └─ the producers now, by every change since block 2    check_descent + signatures
      └─ block N is final                                check_block + signatures
          └─ N's header: eventMerkleRoot                 (in the id the producers signed)
              └─ the event (ipfs, <account>, SiteSet{account, folder})   check_block_events
                  └─ the folder: its entries hash to `folder`            ipfs_core::folder_id
                      └─ each folder below, the same
                          └─ each file: its chunks hash to its id        Cid::of_chunk, build_tree
                              └─ the bytes served to the page
```

The event exists: `ipfs` emits `SiteSet { account, folder }` through the
`merkle` service every time the folder `/site` of an account's files
becomes another folder (`packages/user/Ipfs/APP.md:321`;
`service/src/store.rs:121` `site_changed`; `service/src/lib.rs:107`). Key:
the account, 8 bytes little-endian. `setcode` emits `CodeSet { account,
codeHash, vmType, vmVersion }` for every change of an account's code
(`packages/system/SetCode/include/services/system/SetCode.hpp:108`).

A site's plugin (`/client/client-plugin.wasm`), terminal view
(`/cli/cli.wasm`), pages, scripts and assets are all files of that one
folder (`APP.md:39`, `:73`), so one event covers everything of an app that
runs on the user's machine.

### What a path names

`light/src/site.rs` is the rule of `packages/user/Ipfs/query-service/src/site.rs:204`
(`serve`) over a folder this program holds: `/` and a folder are its
`index.html`; a folder without the `/` is a 302; `_spa`; `_csp` or the
default policy (`site.rs:70`); an app folder (`psibase.json`) serves pages
from `site/` and the reserved names from its top (`APP.md:39`);
`Content-Encoding: br` for a file stored compressed; the type from the
name (`ipfs_core::content_type_of`); `ETag`, `Psibase-Site-Version`,
`Cache-Control`, the cross-origin headers. Only `GET` and `HEAD`; nothing
under `/common/`.

**The headers are made here, from the verified folder.** A provider has no
part in a verified reply: not its type, not its policy, not a redirect.

It is a second copy of that rule (third of the policy's words). If the two
drift, this program serves a file of the app's own verified folder where
the node would have served another or none; it cannot serve anything that
is not in the folder. Asked of the services' owner: move the rule and the
policy into `ipfs-core` so both link one copy.

### The links that are missing today

| | Missing | Consequence here | Whose |
|---|---|---|---|
| M1 | **Home, Supervisor, Vault, CommonApi (`/common/*`, the shared library every page loads) and most apps keep their site in `sites`**, which emits nothing (`CMakeLists.txt:1487`, `:1504`, `:1747`: `DATA GLOB …/dist/* /` with a dependency on `Sites`). In Files on this head: Tokens, Forum, AppStore, Exchange, Favor, VirtualServer (`site-store = "files"`) | Those origins cannot be verified. They are the ones that hold keys. Light mode refuses them unless started with `--show-unverified`, and then says UNVERIFIED in the title. **Measured (2026-12-12): Forum's own page and every file of its folder verify, and the page then asks for `/common/preferences.js` and `/common/common-lib.js`, which are CommonApi's, in `sites`: refused. So on this head no app RUNS fully verified: the shared library is code in every app's origin and nothing on the chain says what it is. With `--show-unverified` it is let through and the guarantee for that app is gone with it** | services (psibase-ea); the owner's rule already is "Sites is deprecated" |
| M2 | **The path to file rule is the app's server's, not the chain's.** An account with a registered server is answered by it first (`packages/user/Ipfs/SITES.md:9`); it serves its pages by calling `serve_site(&request, "site")` (`SITES.md:38`) but may name another folder or answer a path itself. The event says what `/site` is, not that the server serves it | This program assumes the convention for a path that NAMES A FILE of the verified `/site` folder (or a folder's `index.html`): that file is the answer, and the server is not asked. For a path the folder has nothing at, the server is asked first, as on the node (Forum's is `serve_pql(…).or_else(serve_site)`: a `GET /pql?…` is the server's): data is passed back unverified; where the server offers a page or code, or a 404, the folder's own answer for such a path is sent instead (its `index.html` under `_spa`, else its not-found). So no code reaches a page but from the verified folder, and a server that would have answered a FILE's path itself is not heard. The book's PB-V-O1 is this question | services |
| M3 | **A proof expires.** A merkle event is kept 30 days at most (`service/src/lib.rs:119`, `APP.md:332`; in practice nothing is dropped yet, `packages/user/Merkle/DESIGN.md:116`), and the confirm that makes its block final is dropped after `confirm-retention`, 30 days by default (`LIGHT-RECORDS.md:167`); `block_proven` needs a confirm within 255 blocks of the event's block (`query-service/src/lib.rs:482`) | A site unchanged for longer cannot be proven to a client that starts then. A client that verified it earlier keeps its root. The book's PB-V4 asks for a certificate that "does not expire while the version it certifies is current" | services + node |
| M4 | **Not the latest.** A proof shows that a folder WAS the account's site at block N, not that it still is. `merkle` answers the latest event under a key, on its word | A provider can keep a client on an older version, never move it back: a root from a block below the one held is refused. The book's PB-V3; its sequence number is the block number here |
| M5 | **What a boot set before `events` opened its tree** has no event (`APP.md:343`), nor the code of `merkle` and `events` themselves | Measured on a dev chain: the sites of the boot's packages DID get events (Tokens' and Forum's proved). Whether the first services' code has `CodeSet` events was not measured; nothing here reads code hashes yet |
| M6 | **No door for a stored block as it is hashed.** A folder's entries come as a JSON listing (`GET /ipfs/<id>`) and their `Tsize` from `stat`; the node is checked against the hash only after this program builds the dag-pb node again | Two requests a folder; a listing of more than 200 names is paged. A raw-block door (`?format=raw`, as an IPFS trustless gateway) would be one request and need no builder here | services |
| M7 | **The newest final block cannot be proven unless it has a merkle event**: `block_proven` refuses a block with none, and is reachable only through `blockProofs` for an emitter's keys or `checkpoint`. And a checkpoint block has a range root only if a block of its range had an event (`packages/user/Merkle/core/src/range.rs:14`, RL-O28): measured on a quiet chain, `checkpoint(384)` … `checkpoint(1024)` all answer "that block is not a checkpoint with a range root" | The newest block this program can say is PROVEN final is the newest of: a checkpoint of a range that had events, and the block of an app's site event. On a quiet network that is old, and how far the network has moved since is the provider's word (`identity`). Nothing served depends on it: a site's root is proven at its own block | services |
| M8 | The event root does not commit to the number of events (`RECEIPT-FORMAT.md:73`) | None for this use: what is proven is that the leaf is under the root | undecided there (PB-E-O30) |

## The data path

**A page, a script, a plugin wasm, a terminal view, an asset**
(`GET https://forum.<network>/assets/index-B7hKq2Lx.js`):

1. The web view's connection comes to `proxy.rs`, which joins the
   network's name to this program's listener and nothing else (unchanged).
2. `serve.rs` reads the request. The host's first label is the account.
3. The account's site root: from `<data>/light/sites/<account>.json` if
   held (no network); otherwise `merkle`'s `blockProofs(relay: "ipfs",
   keys: [<account>], changesKnown, blocksHeld)` from a provider, checked
   as above, then kept.
4. `site.rs` walks the path through the folders. A folder or chunk not in
   `<data>/light/blocks/` is fetched from a provider's `ipfs` host by its
   content id, hashed, and only then stored. One that does not hash to its
   id is never stored and never served.
5. The reply is built here and sent. A file of more than one chunk is
   sent chunk by chunk, each checked before it is sent.

**A query** (`POST /graphql`, `POST /pql`, any `GET` of a path the site
folder has nothing at, the events socket): passed to the first provider
that takes the connection, as it came: under the `Host` the window sent
(this program's address for the network, so that every address the node
builds in its answer is this program's: README, "The network's address is
this program's"), with `X-Forwarded-Proto` for the window's scheme, and
the answer passed back unchanged with `Psibase-Light: unverified` and
`X-Content-Type-Options: nosniff`. It is the provider's
word. The owner's ruling (above) is that this is acceptable; no second
provider is asked. A passed-through answer that is a page, a script, a
stylesheet, an SVG, XML or a wasm module is never passed on: where the
app's verified folder has an answer for the path (M2) that is sent, else
the request is **refused**, unless unverified pages are shown: the program
was started with `--show-unverified`, or the person pressed the button of
the refusal page in this run.

**A transaction** (`POST /push_transaction`): passed to the first
provider, whose answer the page gets, and copied to every other provider
(`--peer` more than once). It carries its own signatures; a provider can
drop it and cannot change it. Whether it was applied is the provider's
word (a transaction's inclusion is under `trxHash`, a hash of the whole
body, not a tree: `header-v2.md:55`; there is no proof of one transaction
short of the block's body).

**The follower**: at start `descent` (refused: light mode does not start,
unless a chain was followed before and no provider answers, when it starts
from what is kept). Then every 30 s: `identity` (told, not proven: head,
range); `checkpoint(number: the newest multiple of the range,
changesKnown)` where the provider has one (M7), checked with
`relay_core::check_checkpoint`; and for each app opened in this run,
`blockProofs` again with `blocksHeld` naming the block held. What does not
prove changes nothing that is held.

## What is not verified

- Every answer to a query, and that a transaction was applied.
- That a site is the newest (M4), and anything of a site kept in `sites`
  (M1), including the shared library and the supervisor.
- That the app's own server would serve the same file at the same path (M2).
- That the native signature check equals the chain's wasm (Signatures).
- Liveness: a provider can stop answering.
- State-delta attestations (`doc/consensus/delta-set-attestation.md`) are
  producers' signatures over the state and are checkable without the
  state; nothing here reads them, since no state is read.

## Web, installed web app, light, full

Who can make the user's device run or show something false, and what each
costs. "The provider" is the node the user's requests go to.

| | Web (a browser tab) | Installed web app (PWA) | App, light | App, full |
|---|---|---|---|---|
| Pages, scripts, plugins | the provider, at every load | the provider, at every load the service worker lets through, and by replacing the worker | for an app in Files on a BFT network: nobody short of two thirds of the producers; the provider can only hold an app at an older version. For an app in `sites`: the provider (M1) | nobody short of the producers: the node executes every block |
| Balances, posts, every query | the provider | the provider | the provider | nobody: answered from this machine's own state |
| Who learns what you look at | the provider | the provider | the provider (queries, and which apps' files you fetch) | nobody: no query leaves the machine |
| Keys | derived from the passkey, held by the supervisor's page: whoever serves that page can ask for them | the same | the same passkey, kept by this program's own authenticator in the login keychain (`src/passkeys.rs`); the supervisor's page is verified once it is in Files, and is the provider's until then (M1) | the same authenticator; the supervisor's page comes from the user's own node |
| Transactions | signed on the device; the provider can drop one | the same | the same; sent to every provider named | the same; sent to every peer |
| Availability | needs the provider | the shell opens offline; everything else needs the provider | kept apps open offline from verified files; queries need a provider | reads work with no network; needs peers to stay current |
| Storage | the browser's; cleared with the cache, and after 7 days unused on Safari | the browser's, protected from automatic clean-up where the browser grants it | files of this program in the user's own directory; nothing evicts them | the same, plus the chain's state |
| Bandwidth | pages and queries | the same, less what the worker cached | the same, less every file already held; about 1 kB a checkpoint to follow the chain | every block's transactions and state changes, always |
| Disk | none | megabytes | the apps used: megabytes | the chain's state: grows with the network |
| Start | a page load | faster: the shell is cached | at once from kept files | after catching up with the chain |
| Install | nothing | from the browser | this program | this program, and the time to sync |

## When a check fails

Nothing that failed a check reaches the web view. The reply is a page of
this program's (`text/html` if the request accepts it, `text/plain`
otherwise), status 502, `Psibase-Light: refused`, `Cache-Control:
no-store`, a policy that runs nothing, that says in a sentence what failed
and names the content id and the provider:

- a chunk, a folder or a file's list of chunks that does not hash to its
  id: "The provider 127.0.0.1:8394 sent bytes for bafkrei… that is not
  what the network published. It was not used.";
- a site whose proof does not hold (a leaf not under the root, a block not
  final, a signature that does not verify, a proof from producers not
  followed, an older version than the one held): "The site of forum could
  not be checked against the network. …";
- an app with nothing to check against (M1), with how to show it anyway;
- a passed-through answer that is code;
- a host that is not the network's (421).

The bad bytes are dropped, never stored; a later request asks again
(another provider if more than one is named: they are tried in order). A
file of more than one chunk is sent chunk by chunk: one that fails ends
the reply short of its `Content-Length`, which a browser treats as a
failed load. The follower failing at start (the provider's `descent` does
not lead from the anchor) stops light mode before any page is shown.

## A new release of an app

The client holds one root for each app, with the block it was proven at.
The follower's turn asks `blockProofs` for the apps opened in this run;
`blocksHeld` names the block held, so an unchanged site costs one small
answer. A newer event that proves replaces the root; chunks whose ids did
not change are already held. Pages already open keep running what they
loaded; the next navigation gets the new version. Requests never wait for
this: a held root answers at once (PB-V7).

Not built: telling an open page that its site moved (the book's IP-O11);
`ipfs`' UI event for a changed site goes to the account itself only
(`APP.md`, the table of UI events), so a client cannot subscribe to it.

## Storage

```
<data>/                                   as --mode full: --data, default the user's application data directory
  light/
    anchor.json                           the chain id; the verify services and their code hashes; never rewritten
    chain.json                            the line: each consensus followed (hash, kind, first block of its time); the newest proven final block
    sites/<account>.json                  the app's root: folder id, block number and id it was proven at, when
    blocks/<two of the id>/<id>           a chunk's bytes; `<id>.folder`: a folder's entries (ipfs_core::folder_pack); `<id>.file`: a large file's chunks (pssz)
  tls/  passkeys in the login keychain, the web view's store: unchanged
```

Files, written to a temporary name and renamed. No database: the store is
content-addressed and every read is hashed again before it is served, so
a file damaged on disk is refused like one damaged on the way. Nothing is
dropped automatically yet; `psibrowser --mode light --forget <account>`
is not built.

## Settings, vault, keys

Unchanged, because nothing here is in their path: the passkey is this
program's own authenticator's (`src/passkeys.rs`), the same PRF secret on
every start; the vault derives from it; settings are sealed files in the
account's own files, read and written through the provider as queries and
transactions. Light mode adds no key and no secret. The files it keeps are
public content and public proofs.

## What is built, and what is not

Built (`light/`, linked by `psibrowser --mode light`; `--headless` runs it
without a window):

- the follower from the chain id (`descent`), block and checkpoint proofs,
  native `verify-k1` / `verify-r1` (`light/src/chain.rs`, `sig.rs`);
- sites from Files: proof, folders, chunks, the path rule, the store
  (`content.rs`, `site.rs`, `store.rs`);
- the listener: verified replies, pass-through, refusal of unverified
  code, transactions to every provider, the refusal page, TLS with the
  data directory's certificate (`serve.rs`, `provider.rs`);
- in the program: `--mode light`, `--chain`, `--show-unverified`, the
  window (the same proxy, certificate and passkeys; the title says
  `light: files verified` or `light: UNVERIFIED, on the provider's word`),
  `--headless` (`src/light.rs`, `src/shell.rs`);
- a crash-tolerant chain: `chain::leader_final_block`, the term kept
  across restarts, the follower asking `blockSigned` for the block the
  provider says is irreversible; and in `merkle`'s query service the
  `blockSigned` door (`packages/user/Merkle/query-service/src/lib.rs`);
- 35 tests, each check with its inputs changed, on proofs recorded from a
  real BFT chain (`light/tests/data/`), and a provider that lies
  (`light/tests/light.rs`); 8 for a crash-tolerant chain on chains the
  test makes with its own keys (`light/tests/leader.rs`: one producer, a
  later header, a change of producers in the middle and a forged one, a
  BFT chain offered on one signature, a keyless producer, the term, the
  term after a restart) and one against a running chain (`--ignored`);
  `dev/light-walk.py` and `dev/tamper-proxy.py` for the same against a
  running chain. What was run: `README.md`, "Light mode".

Not built: TLS to a provider (plain HTTP only, as `forward.rs` is today);
who is signed in, in the title (only a provider could say); a start page
of this program's own that lists the apps that can be verified (the window
opens the network's home, which on this head is refused: M1); telling an
open page its site moved; the storage monitor and Node Settings (there is
no node); eviction of kept files; the newest head between events on a BFT
chain (M7; on a crash-tolerant chain any block can be asked for); a
download.

## Alternatives not taken

- **State proofs for queries.** The state deltas are not public (the
  owner). Not designed.
- **Ask two providers and compare.** The owner's ruling: peers are
  generally trusted; no machinery against a lying provider beyond the
  producers' signatures.
- **The node's own light validator** (`verify_block_data`,
  `push_light_header`). See "The checks are not written again here" and
  question 1.
- **Run the chain's verify services as wasm.** It is the complete answer
  to "which signatures can be checked" and needs an engine and a store;
  native ECDSA covers every chain that exists.
- **A majority's word on a crash-tolerant chain.** It would need the
  followers' signed `ConfirmMessage`s kept and served, by both kinds of
  node. The node's owners will not keep them: confirms are routed to
  producers only, so a node that is not a producer never sees most of
  them and could not serve them. One producer's word it is.
- **Follow every header.** Nothing is gained: a header between two proven
  ones is not itself proven by being received, and what is needed of a
  block (its event root) comes with its proof.
- **Check a provider's reply instead of building one** (take the node's
  reply for the URL and hash its body against the folder). It leaves the
  type, the policy, cookies and redirects to the provider.
- **A flag on `--mode full` that skips execution.** A node that does not
  execute is not a node; light is a different back end behind the same
  window, not a setting of the node.
- **Keeping the name `--light` for "do not verify transaction proofs".**
  Renamed `--skip-transaction-proofs`; no alias (two things called light
  is a trap, and the owner's rule is no compatibility shims).

## Open questions

For the node's owners (rust-d9):

1. `relay-core` is linked here in place of `verify_block_data`. Is one of
   the two to become the other? A `verify_block_data` that takes its
   producers and a signature checker as arguments, with no `ForkDb`,
   would serve both.
2. (Answered 2026-12-12: a crash-tolerant chain with keyed producers is
   proven by its leader's signature, "A crash-tolerant chain"; no node
   change. The followers' confirms will not be kept.)
   NEW, found running three producers: a change of a crash-tolerant
   set can end in a block made by a producer of the NEW set only (a
   leader elected while the change was pending). The node then writes no
   record of the change ("the block's light records were not written: …
   is not a producer at block …", `fork_db.rs:3470`), and nothing past it
   can be proven from the chain id, to a light client or a relay. With
   the outgoing leader up through the change the record is written and
   followed. Bar a pending-only producer from leading, or let the record
   be made from a later block of an outgoing producer?
3. Should a build embed the code hashes of the verify services it checks
   natively, or run the wasm?
4. `confirm-retention` (30 days) decides how old a site can be and still
   be proven to a new client (M3). Keep for good the confirm of a block
   that holds a `SiteSet` or `CodeSet` event?

For the services' owner (psibase-ea):

5. M1: Home, Supervisor, Vault and CommonApi in Files. Until then light
   mode cannot verify the origins that matter most, and because every
   app's page loads the shared library from `/common/`, no app runs fully
   verified. CommonApi is the first to move: `/common/*` is answered on
   every host, so its proof would be one event (key: `common-api`) that
   every host's `/common/` path is checked against.
6. M2 / PB-V-O1: where a site's version lives, so that the event names
   what is served and not what `/site` is.
7. M3 / PB-V4: a certificate that does not expire: `ipfs.attestSite(account)`
   (anyone may call and pay) to emit the current root again, or the node
   keeping the newest event and its confirm for each key.
8. M6: a raw-block door. M7: `blockFinal(number, changesKnown)` for any
   final block the node holds a confirm at or after (today only a block
   with a merkle event, or a checkpoint of a range that had one, can be
   proven: a quiet network's head cannot).
9. The path rule and the default policy in `ipfs-core`, one copy.
