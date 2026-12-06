# The format of the `ipfs` file store

Two accounts: `ipfs`, the service that holds everything and takes the
actions; and `ipfs+1`, its sub-account, the query service that answers
HTTP (the crate `query-service`, named `r-ipfs` as `profiles+1`'s crate is
`r-profiles`). `ipfs+1` has no tables of its own yet.

Everything else in this package depends on what is written here
(gofractally/psibase#2431, piece 0). The one copy of it in code is
`core/src/lib.rs`; the vectors are in `vectors/`.

## A file's handle

A file's handle is the content id (CID) that the standard IPFS tools
compute for the same bytes with these parameters:

| | |
|---|---|
| CID version | 1 |
| hash | sha2-256 |
| leaves | raw (`--raw-leaves`: a chunk is hashed as it is, codec `raw` 0x55) |
| chunker | fixed size, 1,048,576 bytes (`--chunker=size-1048576`; the tools' own default is 262,144) |
| layout | balanced, at most 174 links a node (the tools' default) |
| node encoding | dag-pb (codec 0x70) holding a UnixFS `File` |
| text form | base32, lower case, no padding, prefix `b` (59 characters) |

    ipfs add --cid-version=1 --raw-leaves --chunker=size-1048576 <file>

- A file of at most 1,048,576 bytes is ONE chunk, and its handle is the id of
  that raw chunk (`bafkrei…`). The empty file is the empty chunk.
- A larger file is cut into chunks of exactly 1,048,576 bytes, the last one
  1 to 1,048,576 bytes. Its handle is the id of the root node of a tree over
  them (`bafybei…`): the chunks are taken 174 at a time under nodes of
  depth 1, those 174 at a time under nodes of depth 2, and so on until one
  node is left.
- A node's bytes (what is hashed), in protobuf wire form:
  for each link, in order, `12 <len> { 0a 24 <the child's 36-byte CID>  12 00  18 <Tsize> }`;
  then `0a <len> { 08 02  18 <file bytes under the node>  (20 <file bytes under link i>)* }`.
  `Tsize` of a chunk is its length; of a node, the length of its own bytes
  plus the `Tsize` of each of its links. Numbers are varints.
- The binary CID is 36 bytes: `01`, the codec (`55` or `70`), `12 20`, the
  32-byte digest.

### What was verified, and against what

`vectors/generate.mjs` makes each input (N bytes of a pattern: byte `i` is
the top byte of `i * 2654435761 mod 2^32`) and asks two real
implementations for its content id: **kubo 0.43.2** (`ipfs add -n`, the Go
reference implementation, run offline) and **ipfs-unixfs-importer 17.1.1**
(the JavaScript one). They agree on all eleven; `vectors/vectors.json` has
the ids. The sizes are 0, 1, 1000, 1,048,575, 1,048,576 (exactly one
chunk), 1,048,577 (one chunk and a byte), 2 MiB, 5 MiB + 1, 174 MiB (174
chunks: one full node), 174 MiB + 1 and 175 MiB (175 chunks: a root over
two nodes).

- `core` computes the same eleven ids (its unit tests).
- The service stores six of them through its actions on a simulated chain
  and the handles it accepts are those ids (0, 1, 1 MiB, 1 MiB + 1,
  5 MiB + 1 and 175 MiB).
- The node's bytes above were compared with the block kubo stores for a
  two-chunk file.

Matched exactly: all of the parameters above, to a tree of depth 2.
NOT verified: a tree of depth 3, which starts at 174 × 174 chunks + 1
(about 30 GiB); the code builds it by the same rule and nothing has
checked it against the tools.

### The same as `x-ipfs`, up to 174 chunks; above that `x-ipfs` differs from the tools

The chunk size is the one the node's file store `x-ipfs` uses
(`packages/local/XIpfs`, `partSize`), so that one id means one file in
every tier. Its format (`IpfsFormat.hpp`, `XIpfs.cpp`, `tools/upload.py`)
was read and its uploader run on the same eleven inputs
(`vectors/xipfs-check.sh`):

- The same in both: CID version 1, sha2-256, raw leaves, 1,048,576-byte
  chunks with only the last one short, the dag-pb bytes of a node (link:
  `Hash`, empty `Name`, `Tsize`; UnixFS `File` with the file's size and a
  size for each link), base32 lower case. **For every input of at most 174
  chunks (174 MiB) its uploader computes the id in `vectors.json`: 9 of 9.**
- **Different above 174 chunks.** `x-ipfs` knows a larger file only as ONE
  node that links every chunk (`partsOf` refuses a node whose links are
  not all raw chunks, and has no limit on their number but the 2 MiB a
  node may be); `upload.py` builds that node. The IPFS tools, and this
  service, put at most 174 links in a node and build a second level. So
  for the two inputs of 175 chunks `upload.py` computes ANOTHER id than
  kubo and the JS importer do (2 of 2 differ), and `x-ipfs` cannot store
  the tree the tools make. Its header says its ids are what
  `ipfs add --chunker=size-1048576` produces: that holds to 174 MiB only.
  This service follows the tools; for one id to mean one file in every
  tier above 174 MiB, `x-ipfs` has to accept the two-level tree (its
  owner's change, not made here).

### Only this shape is stored

The service makes a node itself from the hashes of its children, so a
node's hash is true by construction; and it makes only the shape above:
1 to 174 children, all chunks (depth 1) or all nodes of the depth below,
every child but the last full (a chunk of 1,048,576 bytes; a node of 174
full children), no empty chunk under a node. A file's handle may name a
chunk, or a node of at least two children. So a handle in a folder is
always the id the tools compute for the file's bytes, never another valid
tree over the same bytes.

## The chain's limits, and what was chosen from them

| Limit | Value | Where |
|---|---|---|
| a row's value | 8 MiB (`ConfigRow::maxValueSize`; the storage engine's ceiling is 15 MiB) | `nativeTables.hpp` |
| a row's key | 128 bytes (`maxKeySize`) | same |
| a block's transactions | 4 MiB (`maxBlockSize`); one transaction alone in a block is exempt | same |
| a transaction pushed over HTTP | 5 MiB (`maxPushedTransactionSize`) | `RTransact.cpp` |
| an HTTP request body | 20 MiB (`max_request_size`) | `psinode/main.cpp` |
| events in a block | 8192 UI, 57,344 history | `nativeTables.hpp` |
| services in a transaction | 32 (16 to 64) | same |
| nested calls | 14 | same |

- **A chunk is 1,048,576 bytes** (the owner's decision: one size in every
  tier): a quarter of a block and an eighth of a value. Its bytes are a
  row of their own whose value is the raw bytes and nothing else (key: the
  32-byte hash under `(ipfs, 100)`), so counting a reference rewrites a
  small row, never the bytes, and a reply can be made of these rows as
  they are.
- **At most 2 chunks in one `putChunks` action, and an uploader sends one
  such action in a transaction**: 2 MiB of data, half of a block. One
  chunk is already a quarter of a block; 3 chunks with their transaction
  would leave under 1 MiB of the block for everyone else; 4 do not fit a
  block beside anything and would be included only as a block's single
  transaction (4 fit the 5 MiB limit of a pushed transaction, which is not
  the bound). The service takes 1 or 2; a client that wants to be gentler
  on a busy network sends 1. (Uploading smaller pieces and merging them
  on chain is a later, open item; nothing here does it.)
- **A node has at most 174 links**: its row is under 6 KiB. A
  transaction that finishes an upload carries at most 16 `mkNode` actions
  and the `link`.
- **Names and paths**: a name is 1 to 96 bytes (an entry's key is its
  folder's id and the name, within the 128-byte key), not `.` or `..`,
  without `/` or control characters; a path has at most 16 names; a
  content type or encoding at most 127 bytes.
- **A folder holds at most 512 entries.** A shared folder is copied when
  one of its names changes it, and the copy is done in one action: the
  bound on a folder is the bound on that loop.
- **Events**: each action that changes an account's files emits one
  history event and one UI event (to that account only). `putChunks`,
  `mkNode` and `collect` emit none.
- **Services in a transaction**: an action here calls no other service.

## Folders

Folders are NOT the IPFS directory format: they are rows.

- A folder is a row with an id. Its entries are rows keyed (folder id,
  name): a file by its handle, with its size, content type and encoding;
  or a child folder by its id.
- Each account has one top folder. Opening a path is one read for each
  name.
- A folder is counted by the entries that name it. A copy of a folder is
  one entry naming the same folder. A folder with more than one name is
  never changed: the name that is about to change it gets its own copy
  first (its entries, at most 512), and so does each folder on the way
  down to the change. Everything off that path stays shared.

### A folder's hash

A folder's hash commits to its entries and, through its child folders'
hashes, to everything beneath it. It does not depend on folder ids or on
the order in which things were done.

    entry hash of a file   = sha256( "psibase-ipfs-entry-v1" 00  00
                                     len16(name) name
                                     the handle's 36-byte CID
                                     the file's size, 8 bytes little-endian
                                     len16(content type) content type
                                     len16(encoding) encoding )
    entry hash of a folder = sha256( "psibase-ipfs-entry-v1" 00  01
                                     len16(name) name
                                     the child folder's hash, 32 bytes )
    folder hash            = sha256( "psibase-ipfs-folder-v1" 00
                                     the number of entries, 4 bytes little-endian
                                     the folder's sum, 2048 bytes )

(`len16`: the length in bytes as 2 bytes little-endian.)

The **sum** is what lets one entry change without reading the others: 1024
numbers of 16 bits, little-endian, all zero for an empty folder. An entry
is put in by adding, and taken out by subtracting (each number wrapping),
the 2048 bytes `sha256(entry hash ‖ 0) ‖ sha256(entry hash ‖ 1) ‖ … ‖
sha256(entry hash ‖ 63)`, the counter as 4 bytes little-endian. This is the
construction of LtHash16 with 1024 lanes (Bellare and Micciancio's lattice
hash, as used by Facebook's folly), with SHA-256 in counter mode in place
of its BLAKE2 output; a plain XOR or 256-bit sum of entry hashes would let
an account build two folders with one hash.

When an entry changes, its folder's row is rewritten, and so is the row of
each folder above it (its entry for the folder below is taken out and put
in again with the new hash): one row for each name of the path.

The cost: the sum makes a folder's row a little over 2 KiB.

## Where a chunk's bytes are kept

A file's name, its place in a folder, its tree, and each chunk's hash,
size and count are objective state in `ipfs`, always: naming, sharing,
counting, release and the rule below work the same for every file. Only a
chunk's BYTES are in one of two places, written on its row (`tier`):

| `tier` | Where the bytes are | Who reads them | For |
|---|---|---|---|
| 0 objective | the service database, key the hash under `(ipfs, 100)` | services in transactions, and queries | what a contract reads: service code |
| 1 replicated | the write-only database, the same key | queries on every node; no transaction | an app's pages, its client plugin |

- The uploader says which with each `putChunks(chunks, tier)`. The hash is
  checked in the action before the bytes are written, either way, so the
  objective row's hash and size are true of bytes no transaction can read.
- A chunk that is replicated and is put as objective becomes objective
  (the bytes given are written where transactions read, the write-only
  row is removed). One that is objective and is put as replicated stays
  objective. A handle does not depend on the tier.
- Release removes the bytes from whichever database they are in.
- What the platform allows (checked in `NativeFunctions.cpp`,
  `checkDbAccess`, and on a simulated chain): the write-only database is
  written and removed in transactions and read only in a query; its keys
  begin with the WRITING service's account. So `ipfs` writes these rows,
  under its own account, and `ipfs+1` (the query service) reads them. "The
  replicated tier belongs to `ipfs+1`" is therefore true of who serves it,
  not of whose key space it is in; for the rows to be `ipfs+1`'s own,
  `ipfs` would have to call an action of `ipfs+1` for every chunk.
- What it costs on this branch: an objective byte is billed as any row
  (key and value, to the transaction's sender, refunded to whoever's
  transaction removes it). A WRITE-ONLY BYTE IS NOT BILLED AT ALL:
  `vserver`'s `useDiskSys` returns at once for that database (its comment:
  "TODO: Event billing"). And the platform's own description of that
  database is that a node may expire or wipe it. Both have to be settled
  before the replicated tier holds anything that matters: a price, and
  that nodes keep it.

## What a folder names is there

This is the tier every node holds by consensus, so content a folder names
is not "found or not": it is there.

- If an entry names a file, every node and every chunk of that file is
  stored. `link` refuses a handle unless the whole file is stored, and
  `mkNode` refuses a node unless every child is.
- A count reaches zero only when nothing names the thing (no entry, no
  node, no uploader's hold).
- What waits to be released is looked at again when its turn comes: a
  chunk, or a node whose release has not begun, that something took back
  meanwhile is kept, whole. A node whose release has begun (it has let go
  of a child) can be named by nothing until it is gone; then it can be
  made again.
- So a named file with a missing part is a FAULT of the service. The query
  service fails such a request with an error that names the handle; it
  does not answer "not found".
- "No such content" (HTTP 404 `{"error":"not-found"}`; none from the
  client plugin's `download_open`, `download_open_id`, `estimate_unpin`;
  `found: false` from `open_folder`) is said only of an id or a path that
  nothing names: never stored, or fully unpinned. The provider tier
  (`x-ipfs`), where content may simply not be at this provider, is where
  that answer is ordinary; the client plugin's type is the same for both.

## One answer, one version

A folder's hash changes when anything beneath it changes, and one query
is answered from one block. Every listing carries the listed folder's
hash and each child folder's; `resolve(account, folder, path)` carries
`version`, the hash of `folder` (an account's `site`, say). That is the
hook for a later piece: a reply can be stamped with the version of the
site it is of, and a page already loaded can learn that the site changed
under it. Nothing detects that yet.

## Rows

| Table | Key | Value |
|---|---|---|
| chunk | hash | size, how many hold it, tier |
| chunk bytes | hash, under `(ipfs, 100)`, in the service database (objective) or the write-only database (replicated) | the bytes, raw |
| node | hash of its dag-pb bytes | depth, whether it is full, file bytes, `Tsize`, how many hold it, whether its release has begun, its children's hashes |
| hold | account, codec, hash | an upload in progress holds this chunk or node |
| folder | id | owner, how many name it, number of entries, read policy (0; nothing reads it yet), sum |
| entry | folder id, name | kind, handle, child folder id, size, content type, encoding |
| top folder | account | folder id |
| work | number | something nothing holds, waiting to be released |
