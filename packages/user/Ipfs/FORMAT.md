# The format of the `ipfs` file store

Two accounts: `ipfs`, the service that holds everything and takes the
actions; and `ipfs+1`, its sub-account, the query service that answers
HTTP (the crate `query-service`, named `r-ipfs` as `profiles+1`'s crate is
`r-profiles`). `ipfs+1` has no tables of its own yet.

Everything else in this package depends on what is written here
(gofractally/psibase#2431, piece 0). The one copy of it in code is
`core/src/lib.rs`; the vectors are in `vectors/`.

Who decided what. The owner's: a folder is the IPFS folder, stored as
PSSZ, keyed by its IPFS content id; counts live in rows of their own,
apart from content; chunks of 1,048,576 bytes; what is named is stored
whole; `ipfs+1` is the query service; one `move`; and that ids follow the
IPFS profile `unixfs-v1-2025` exactly, with nothing kept of the width
before it (1,024 links a node, a folder measured by its serialized node).
Everything else below
about folders (the stored record, the bound, the actions and how counts
follow an edit, the content type read from the name) is the builder's
choice where the owner has not spoken, and is marked "(builder's choice)"
where it is first said. Compressed storage ("Compressed files", below) is
the owner's: the uploader compresses, the download decompresses, no id is
taken on trust and nothing is decompressed on chain; how the entry records
it is the builder's choice.

## A file's handle

A file's handle is the content id (CID) that the standard IPFS tools
compute for the same bytes under the profile **`unixfs-v1-2025`**
([IPIP-0499](https://specs.ipfs.tech/ipips/ipip-0499), sections 3.1 and
4.2). The profile, line by line, and what this store does:

| The profile | | Here |
|---|---|---|
| CID version | CIDv1 | the same |
| hash | sha2-256 | the same |
| chunking | fixed size, 1 MiB (1,048,576 bytes) | the same |
| DAG layout | balanced | the same |
| DAG width | 1,024 children a node | the same (`core::MAX_LINKS`, the one place it is set) |
| leaves | raw (a chunk is hashed as it is, codec `raw` 0x55) | the same |
| PBNode field order | links first | the same |
| HAMT directory threshold | 256 KiB (262,144 bytes) of the directory's full serialized dag-pb node ("block-bytes") | the same measure and number, as the bound of a folder |
| HAMT switch comparison | `>`: a node of exactly 262,144 bytes is still one node | the same: 262,144 is taken, 262,145 is not |
| HAMT directory fanout | 256 | **not followed: no sharded directory is stored.** A folder over the threshold is REFUSED ("make folders inside it"); the tools would shard it |
| empty directories | included | the same: an empty folder is a folder ("Empty folders", below) |
| hidden entities | left out unless asked for | a choice of what an uploader adds, not of how it is hashed: a name that begins with a dot is a name like any other here |
| symlinks | preserved (a UnixFS node of type Symlink) | **not followed: no symlink entries can be stored.** An entry is a file or a folder |
| mode, mtime | left out | the same: neither is stored or hashed |
| node encoding | dag-pb (codec 0x70) holding a UnixFS `File` or `Directory` | the same |
| text form | (not the profile's) | base32, lower case, no padding, prefix `b` (59 characters) |

So, stated plainly: for every file, and for every folder this store
holds, the id is the profile's id. The two things in the profile this
store cannot do are symlinks (there is no such entry) and sharded
directories (a folder too large to be one node is refused, never stored
under another id). Nothing made with another width is accepted or
converted: there is no code for the earlier 174 links a node.

    ipfs config profile apply unixfs-v1-2025
    ipfs add <file>

or, with every option that has a flag given as a flag (kubo's own
defaults are other: 262,144-byte chunks, 174 links, CIDv0):

    ipfs add --cid-version=1 --hash=sha2-256 --raw-leaves --chunker=size-1048576 --max-file-links=1024 <file>

- A file of at most 1,048,576 bytes is ONE chunk, and its handle is the id of
  that raw chunk (`bafkrei…`). The empty file is the empty chunk.
- A larger file is cut into chunks of exactly 1,048,576 bytes, the last one
  1 to 1,048,576 bytes. Its handle is the id of the root node of a tree over
  them (`bafybei…`): the chunks are taken 1,024 at a time under nodes of
  depth 1, those 1,024 at a time under nodes of depth 2, and so on until
  one node is left. (A file of up to 1,024 MiB is one node; of up to
  1 TiB, a root over at most 1,024 nodes.)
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
reference implementation, run offline; the npm package `kubo`) and
**ipfs-unixfs-importer 17.1.1** (the JavaScript one, which Helia uses).
Neither has the profile as its default, so each is set up for it TWICE and
every id is computed four times:

| | |
|---|---|
| kubo, every option | a repository where each `Import.*` option is set one by one (`vectors/setup-explicit.sh`: `CidVersion 1`, `HashFunction sha2-256`, `UnixFSRawLeaves true`, `UnixFSChunker size-1048576`, `UnixFSDAGLayout balanced`, `UnixFSFileMaxLinks 1024`, `UnixFSDirectoryMaxLinks 0`, `UnixFSHAMTDirectoryMaxFanout 256`, `UnixFSHAMTDirectorySizeEstimation block`, `UnixFSHAMTDirectorySizeThreshold 256KiB`, `UnixFSPBNodeFieldOrder links-first`), and `ipfs add -n -Q --cid-version=1 --hash=sha2-256 --raw-leaves --chunker=size-1048576 --max-file-links=1024` (for a folder also `-r -H --empty-dirs=true --max-directory-links=0 --max-hamt-fanout=256`) |
| kubo, the profile | another repository, `ipfs config profile apply unixfs-v1-2025` and nothing else; `ipfs add -n -Q` (for a folder `-r -H`) |
| importer, every option | `cidVersion: 1, rawLeaves: true, leafType: 'file', reduceSingleLeafToSelf: true, layout: balanced({ maxChildrenPerNode: 1024 }), chunker: fixedSize({ chunkSize: 1048576 }), fieldOrder: 'links-first', wrapWithDirectory: false`; for a folder also `shardSplitStrategy: 'block-bytes', shardSplitThresholdBytes: 262144, shardFanoutBits: 8` |
| importer, the profile | `profile: 'unixfs-v1-2025'` (and `wrapWithDirectory: false`) |

(The profile left kubo's `Import` configuration exactly as the options set
one by one; both are recorded in the vector files, under `options`. The
importer's width is an option of its LAYOUT: `maxChildrenPerNode` given
at the top level is ignored, which the generators before this did.)

All four agree on all fourteen; `vectors/vectors.json` has the ids. The
sizes are 0, 1, 1000, 1,048,575, 1,048,576 (exactly one chunk), 1,048,577
(one chunk and a byte), 2 MiB, 5 MiB + 1, 174 MiB, 174 MiB + 1 and 175 MiB
(175 chunks: one node), 1,024 MiB (1,024 chunks: one FULL node),
1,024 MiB + 1 and 1,025 MiB (1,025 chunks: a root over two nodes).

- `core` computes the same fourteen ids (its unit tests; the inputs are
  hashed a chunk at a time).
- The service stores seven of them through its actions on a simulated
  chain and the handles it accepts are those ids (0, 1, 1 MiB, 1 MiB + 1,
  5 MiB + 1, 175 MiB and 1,025 MiB: 1,025 chunks on the test chain).
- The node's bytes above were compared with the block kubo stores for a
  two-chunk file.

**Which ids the profile changed** (from the width of 174 this store had):
every file of more than 174 chunks, and no other file. In the vectors:
174 MiB + 1 and 175 MiB have new ids (they were a root over two nodes and
are one node); the nine sizes up to 174 MiB have the ids they had; the
three of 1,024 MiB and more are new vectors. Small folders are unchanged;
see "What was verified (folders)" for the folder bound.

Matched exactly: all of the parameters above, to a tree of three levels.
`vectors/deep.json` (`vectors/generate-deep.mjs`) has three large inputs
of about 30 GB each (30,277 chunks of zeros, 30,277 and 30,453 chunks of
the pattern: a root over 30 nodes, two levels): kubo 0.43.2 and
ipfs-unixfs-importer 17.1.1, with every option given, agree on each, and
the same three ids are computed by `core`'s `build_tree` (its unit tests).

A tree of THREE levels starts at 1,024 × 1,024 chunks + 1 (1 TiB and a
chunk), and is verified by the two tools for ONE input: the least such
file of zeros (1,099,512,676,352 bytes, 1,048,577 chunks), which both
give `bafybeihridvrm2nvexia4tedgnkw5k4bb3k56ee5v4g62s32fec2j3jodi`. That
run was made apart from the others (hours; nothing kept) and with the
options given one by one only, not with the profile by its name: kubo
0.43.2 `ipfs add -n -Q --cid-version=1 --raw-leaves
--chunker=size-1048576 --max-file-links=1024` on its standard input, and
ipfs-unixfs-importer 17.1.1 with `layout: balanced({ maxChildrenPerNode:
1024 })` and chunks of 1,048,576 bytes; `deep.json` records it in that
case's `made`. `core`'s test builds the same tree from one chunk's hash,
holds its shape (1,024 full nodes and a node of one, under a node of
1,024 and a node of one, under a root of two) and computes that id; so
does `x-ipfs`'s uploader. No input of three levels that is not zeros was
run through the tools.

Not checked: the fixtures the IPIP itself lists (its section 5.3) could
not be fetched from a public gateway when this was written, so the
agreement shown here is with the two tools, not with those fixtures.

### The same as `x-ipfs`, at every size checked

The chunk size is the one the node's file store `x-ipfs` uses
(`packages/local/XIpfs`, `partSize`), so that one id means one file in
every tier. Its format (`IpfsFormat.hpp`, `XIpfs.cpp`, `tools/upload.py`)
was read and its uploader is run on the inputs of `vectors.json` and
`deep.json` (`vectors/xipfs-check.py`; ctest `XIpfs-ids`):

- The same in both: CID version 1, sha2-256, raw leaves, 1,048,576-byte
  chunks with only the last one short, the dag-pb bytes of a node (link:
  `Hash`, empty `Name`, `Tsize`; UnixFS `File` with the file's size and a
  size for each link), base32 lower case.
- **For every input its uploader computes the id the IPFS tools and this
  service compute**, from the empty file to the tree of three levels:
  `x-ipfs` builds 1,024 links a node too and refuses one node over more
  (gofractally/psibase#2433), so one id means one file in every tier at
  every size.

### Only this shape is stored

The service makes a node itself from the hashes of its children, so a
node's hash is true by construction; and it makes only the shape above:
1 to 1,024 children, all chunks (depth 1) or all nodes of the depth below,
every child but the last full (a chunk of 1,048,576 bytes; a node of
1,024 full children), no empty chunk under a node. A file's handle may name a
chunk, or a node of at least two children. So a handle in a folder is
always the id the tools compute for the file's bytes, never another valid
tree over the same bytes (the tree a width of 174 gives a file of 175
chunks is refused: its node of 174 is not full; the service's test). A
node's links are stored as PSSZ too (a list
of 32-byte hashes), under the node's hash, apart from its count.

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
- **A node has at most 1,024 links**: its links are a row of at most
  32,768 bytes (32 a link) under a key of 42. One `mkNode` action carries
  those hashes, and the service reads each child's small row to build the
  node: a transaction that finishes an upload carries at most 3 `mkNode`
  actions (3,072 children at most; with 174 links it was 16 actions,
  2,784), and the `setPath` goes in the last.
- **Names and paths**: a name is 1 to 255 bytes of UTF-8 (as most file
  systems have it; a name is no longer part of a key), not `.` or `..`,
  without `/` or control characters; a path has at most 16 names.
- **A folder's bound** (the profile's threshold; that a folder over it is
  refused is the builder's reading, not yet the owner's word): the
  folder's ONE directory node, serialized as dag-pb ("The canonical
  form", below), is at most **262,144 bytes** (`core::MAX_FOLDER_BYTES`,
  measured by `core::folder_bytes`, which is the length of
  `core::folder_node` without making it). That is exactly where the tools
  under the profile stop writing a directory as one node and write a
  sharded one (a HAMT), whose id this store could not give: at 262,144
  they make one node, at 262,145 a sharded directory (both in
  `vectors/folders.json`, with a node of 262,143). So every folder stored
  here has the id the tools give it, and sharded directories are
  excluded. A larger folder is refused: make folders inside it.
  - What an entry adds to the node: `1 + len + 38 (the id) + 1 + len +
    the name + 1 + Tsize`, where a `len` is one byte under 128 and two
    above, and `Tsize` is 1 to 10 bytes (one for what is under 128 bytes,
    two under 16 KiB, three under 2 MiB, four under 256 MiB). A name of 7
    bytes naming a file of 1 byte: 51. The least: 45 (a name of one byte,
    an empty file). The node has 4 bytes of its own.
  - A compressed file counts as its link is named: `app.js.br`, three
    bytes more than `app.js`.
  - In numbers: the stored map is bounded at **5,825 entries** (262,140 /
    45); with distinct names a folder has at most 5,700 (93 names of one
    byte, the rest of two, each an empty file); 5,139 with names of 7
    bytes naming files of 1 byte (the vector at the bound); about 3,970
    with names of 20 bytes naming files of 100 KiB.
  - Because the measure covers `Tsize`, WHAT an entry names counts, not
    only its name: a folder at the bound refuses a larger file in place
    of a smaller one when the size takes a byte more to write, and a
    change deep in a tree can be refused because a folder ABOVE it,
    already at its bound, would name a larger tree. (With the measure
    before the profile, names and ids only, neither could happen.)
  - **The largest row.** One lookup of a path's name is still one read of
    one row. A stored entry is its name, 46 bytes and 8 of the map: at
    most 10 bytes more than its link. So no folder's row is more than
    262,144 + 10 × 5,825 = 320,394 bytes and 16; the largest that can be
    made (5,700 entries) is **319,107 bytes**, and the vector at the bound
    is 313,530 (5,139 entries; 262,144 as dag-pb). That is a 26th of the
    8 MiB a value may be, and under a third of a chunk.
- **Events**: each action that changes an account's files emits one
  history event (with the id of the account's top folder after it) and
  one UI event (to that account only). `putChunks`, `mkNode`, `putFolder`
  and `collect` emit none.
- **Services in a transaction**: an action here calls no other service.

## Folders

A folder IS the IPFS folder: the UnixFS directory, a dag-pb node. Its id
is the content id the IPFS tools give the directory of the same entries.
It is STORED as PSSZ, under that id.

### The canonical form: what is hashed

The dag-pb bytes of a UnixFS directory over the entries, in the order of
their names' bytes (ascending, a name before any longer name it begins):

    for each entry:  12 <len> { 0a 24 <the child's 36-byte CID>
                                12 <len> <the name>
                                18 <Tsize> }
    then:            0a 02 08 01                      (UnixFS, type Directory)

The name of a link is the entry's name; for a file whose stored bytes are
compressed it is the entry's name with `.br` after it (`app.js.br`), and
the links are in the order of THOSE names ("Compressed files", below).

`Tsize` is the bytes of every block under the child, itself included: a
chunk's length; a file node's `Tsize` (as above); a folder's own dag-pb
bytes plus the `Tsize` of each of its entries. Numbers are varints. The
folder's id is CID version 1, dag-pb (0x70), sha2-256 of these bytes
(`bafybei…`); the empty folder is
`bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354`.

### Empty folders

The profile includes empty directories, and so does the store: a folder
of no entries is a folder like any other. Its node is the four bytes
`0a 02 08 01`, its id the one above (the id every IPFS tool gives the
empty directory), its `Tsize` 4.

- It is MADE by `mkdir` at a path, by `putFolder` with no entries, and by
  naming its id in `setPath` or in a folder that is put; an account whose
  files are all removed has it as its files.
- It is STORED once (one row, counted like any folder), NAMED by an entry
  of kind folder, and LISTED as a folder of no entries, by its path and
  by its id (`count` 0).
- A tree built with empty folders in it (`core::build_folders`, its
  second argument) has the id the tools give the tree with those empty
  directories (`vectors/folders.json`: "nested folders, an empty one…"),
  which is another id than the tree without them.
- What does not carry them: a folder dropped on the Files page or
  published from a list of files (a browser hands over files, not empty
  directories), and a package's site (an archive of files). Those trees
  have the id of the tree without the empty directories, which is the id
  the tools give with `--empty-dirs=false`.

### Symlinks

The profile preserves a symlink as a UnixFS node of type Symlink. **No
symlink entries can be stored here**: an entry is a file or a folder, and
`putFolder` takes only ids of stored files and folders. A directory that
has a symlink in it therefore has no id in this store; an uploader that
meets one has to leave it out or store what it points to (either gives
another id than the tools give the directory with the link in it).

### The stored form (builder's choice within "PSSZ")

The row under the id's 32-byte digest, in `(ipfs, 102)`, is the PSSZ of

    BoundedMap< BoundedRawString<255>,           the name's bytes
                { id: [u8; 36], size: u64, kind: u8, encoding: u8 },   46 bytes, fixed
                5825 >

and nothing else: `id` is the child's CID, `size` its `Tsize`, `kind` 0
for a file and 1 for a folder, `encoding` 0 for stored bytes that are the
file and 1 for stored bytes that are the Brotli stream of the file (`id`
and `size` are of the STORED bytes either way).

- **The two orders are one.** psio keeps a map in the order of the KEY
  encoding of its keys; for a raw string that is its bytes with each
  zero byte followed by 01, ended by two zero bytes: the order of the
  bytes themselves, a prefix first. Canonical dag-pb wants the links in
  the order of the names' bytes. They cannot differ (a name has no zero
  byte in any case). The key type is the raw string because IPFS orders
  names by their bytes, not by any reading of them as text (checked by
  the vector with case, dots, spaces and non-ASCII names; and by
  `a_folder_is_in_the_order_of_its_names_bytes…` in `core`).
- **A name is found without decoding the folder**: a binary search over
  the view of the row (`core::find`, `core::lower_bound`). psio's Rust
  map view has no lookup at the revision psibase pins (ba2c801); these
  two small functions have the signature of psio's own (`find`: name →
  index; psio fe1b43a) and are marked to be replaced by them when the pin
  moves: a one-line change each.
- **`kind` is the one thing stored that the IPFS form does not have.**
  It is not a property a holder chooses: it is which of the store's
  tables the child is in, written by the service, and so true for
  everyone who holds the folder. It saves a read per entry in a listing.
- **`encoding` IS in the IPFS form, as the end of the link's name.** A
  folder is shared by everyone who holds its id, so nothing may be stored
  in it that the id does not cover: a field beside the hashed form would
  be one account's word about another account's file (whoever stored the
  folder first would decide whether everyone's `app.js` is read as
  Brotli). So the stored entry `app.js` with `encoding` 1 is the link
  `app.js.br` of the hashed form, and the two forms still give each other
  back exactly. See "Compressed files".
- **No other field, and no room for one** (builder's choice). The id
  covers only what the IPFS form holds; a field beyond it would be shared
  by every holder of that id without being part of what the id names, so
  one account's content type would be another's. The entry is declared
  `definition_will_not_change`: no reserved space.
- **What that drops from the first version**: the per-entry content
  type. See "What a file is served as".

### Compressed files

(gofractally/psibase#2430.) THE UPLOADER COMPRESSES, AND THE DOWNLOAD
DECOMPRESSES. The chain does neither.

- **What is stored.** The uploader compresses the WHOLE file with Brotli
  and then stores the compressed bytes as any file is stored: cut into
  chunks of 1,048,576 bytes, each chunk hashed and checked by the chain
  as it arrives, a tree over them. The file's id is the id of the STORED
  (compressed) bytes: no id is taken on trust, and what is billed is what
  is stored. Nothing on chain decompresses anything.
- **How the entry says so: ONE RULE.** A name that ends in `.br` is the
  Brotli form of the name before it.
  - Wherever a name is GIVEN to the store (`setPath`, `putFolder`, a
    package's archive) the compressed file is given as `app.js.br`.
  - The store keeps it as the entry `app.js` with `encoding` 1, so a path
    is found by one search of one row, under the name it is asked for by,
    and a later file put at `app.js` (compressed or not) replaces it.
  - In the hashed form its link is named `app.js.br`. The links are
    sorted by those names (`a.js.br` comes after `a.js.a`; the stored map
    is in the order of the entries' own names), and the folder's bound
    counts those names.
  - So that every folder has exactly one stored form and one hashed
    form: an entry that is NOT compressed, and any folder, cannot have a
    name ending in `.br` (`a name that ends in .br is the compressed
    (Brotli) form of the name before it`); a compressed file's name is at
    most 252 bytes; a folder is never compressed. A compressed file may
    be named `x.br` (its link is `x.br.br`). A file that is itself a
    `.br` file is given as what it is, `data.br`, and is the entry `data`,
    compressed: asked for as `data` it is sent as Brotli.
- **Two things a person can meet.** A file you upload that is already
  named `x.br` is listed and served as `x`. And a page that is stored
  compressed cannot be shown over plain http, or to any client that does
  not ask for Brotli: it gets `406`.
- **What that does to a folder's id.** It is the content id the IPFS
  tools give the directory in which the compressed file is a file named
  `app.js.br` holding the compressed bytes: which is what that directory
  is to any tool that knows nothing of this store (fetched through an
  IPFS gateway, `app.js.br` is a file `brotli -d` reads). The agreement
  with the tools "for the same names and ids" holds with those names; a
  folder without a compressed file is hashed exactly as before. Not
  verified against kubo anew: the vectors already hold that a directory
  of any names is hashed as the tools hash it (`vectors/folders.json`),
  and `core`'s test holds the bytes of a folder with a compressed entry
  equal to the bytes of the plain directory with `.br` after that name.
- **Nothing is checked, and nothing needs to be.** Whether the stored
  bytes really are a Brotli stream is not looked at. A file that is not
  what its name says is its owner's broken file, as a `.png` that is no
  picture is; since the name is under the folder's id, nobody can say it
  of somebody else's file.
- **The real size is not stored.** The store knows the stored size. A
  size beside it would be a number the id does not cover (the IPFS form
  has no place for it), so a listing shows the stored size and says that
  it is the stored size.
- **Served by name** (`ipfs.<network>/@account/path`, `/ipfs/<folder
  id>/path`, an account's website): the stored bytes as they are, with
  `Content-Encoding: br`, `Vary: Accept-Encoding`, and the content type
  the NAME says (`app.js`: a script). One chunk: an ordinary reply. More:
  the rows of the chunks, which the node sends in order ("A file of more
  than one chunk, as a reply"); chunks of a Brotli stream sent in order
  are the stream. `ETag` is the id of the stored bytes. A request whose
  `Accept-Encoding` does not take `br` (or `*`) is answered `406` with a
  sentence saying so and where the stored bytes are: neither the service
  nor the node decompresses. (Browsers ask for `br` over https and, most
  of them, NOT over plain http: a network reached over plain http cannot
  show pages that are stored compressed.) A byte range of such a file is
  a range of the stored bytes.
- **Fetched by id** (`/ipfs/<file id>`, a chunk by `?chunks=`): the stored
  bytes as they are, with no `Content-Encoding`: that is what the id
  names. Anyone can check them against the id, and decompress them.
- **What is compressed, and by whom** (`core::compress`, the one copy of
  the rule). NOT compressed: a name ending in png, jpg, jpeg, gif, webp,
  avif, mp3, mp4, m4v, webm, mov, ogg, opus, m4a, flac, zip, gz, br, zst,
  woff, woff2 or pdf (compressed already; and stored as they are, a byte
  range of the file is a byte range of what is stored, so media seeking
  works); a site's settings `_spa` and `_csp` (the query service reads
  them, and it does not decompress); and any file that Brotli makes less
  than 5% smaller. Zstandard is not used (older Safari on iOS lacks it,
  and Brotli was 4 to 7% smaller on the wallet's files).
  - A PACKAGE's site (`site-store = "files"`) is compressed where the
    package is BUILT (`cargo psibase package`), at quality 11, and carried
    in the archive as `site/<account>/<path>.br`. An install stores those
    bytes as they are, so the ids of a package's site are the same
    wherever and however often it is installed, and an identical second
    install uploads nothing.
  - The FILES PAGE and `clpsi ipfs upload`/`publish` compress in the
    client plugin, in the pass that hashes the file, at quality 9 (see
    the measurements below), and only a file kept "for pages and apps"
    (the replicated tier): a file kept where contracts read it is stored
    as it is, since nothing on chain decompresses. The plugin holds the
    compressed bytes until they are stored (they exist nowhere else), so
    a file of more than 64 MiB, or one that would take what it holds past
    256 MiB, is stored as it is. The cost shown before an upload is of
    the compressed chunks.
  - The same bytes at the same quality give the same compressed bytes
    from the same build of the compressor (`core`'s test, also when the
    file is given in pieces of any size), so the same file uploaded twice
    is one set of chunks. Another quality gives other bytes and another
    id (a file a person uploaded and the same file in a package are
    stored twice), and so may another build at quality 11 (below).
- **Measured** (an Apple-silicon Mac under load; Chromium 159; the
  compressor built as the plugin is built, `opt-level = "s"` with LTO;
  5 MiB of the wallet's own site files, wasm and script):

  | quality | stored bytes | of the file | time inside wasm, in the browser |
  |---|---|---|---|
  | 5 | 983,330 | 18.8% | 0.1 s |
  | 7 | 956,812 | 18.2% | 0.2 s |
  | 9 | 945,264 | 18.0% | 0.3 s |
  | 10 | 861,011 | 16.4% | 4.4 s |
  | 11 | 834,714 | 15.9% | 6.5 s |

  Quality 11 is 1.3 s for each MiB there (and as long natively on the
  same machine: 6.7 s), in which the plugin answers nothing: an upload a
  person waits for is compressed at 9 (`compress::INTERACTIVE`), which
  stores 13% more than 11 would. A package is compressed once, where it
  is built, at 11. Quality 9 gave THE SAME BYTES in wasm and natively;
  quality 11 did NOT (834,714 bytes in wasm, 833,980 natively: its cost
  model is in floating point). So the bytes of a package's site are made
  once and carried, never made again by each installer.
  The wallet's site: 5,307,099 bytes of files, 1,001,658 stored (18.9%,
  13 chunks). The exchange's: 2,444,348, stored 436,571 (17.9%, 9 chunks).
  What the compressor costs the Files app: its client plugin went from
  910,068 bytes to 2,196,824 (as it is sent, Brotli: from 182,626 to
  534,510). The service and the query service did not grow: they
  decompress nothing and compress nothing.
- **Readers that are not browsers** ask for Brotli and decode: `clpsi`
  for an app's `/client/client-plugin.wasm` and `/cli/cli.wasm` (and it keeps
  and compares what it runs by the hash of the DECODED file, which is
  what a browser's `fetch` hands the web terminal: both hosts run, and
  compare, the same bytes); the client plugin for a download (`clpsi ipfs
  download`, the Files page's Download), which fetches the stored chunks
  by their ids, checks each, and hands out the file itself.

### Checked when it is written

`putFolder(entries)` takes names and child ids, and nothing else (a
compressed file's name ends in `.br`). The
service looks each child up in its own rows (so it is stored, whole, and
not being released; its `Tsize` and kind are the store's word, not the
sender's), sorts, refuses a name twice and a folder over the bound,
encodes the canonical dag-pb, hashes it, and stores the PSSZ under that
hash. So a folder's id is true by construction, as a node's is, and a
folder exists only when everything it names does: folders are put from
the bottom of a tree up. A folder that is stored already is not stored
again: the call costs its own execution and, the first time for that
sender, one small row (the hold).

### An account's files

ONE small row for each account: the 32-byte digest of the id of its top
folder. Nothing else is kept per account.

Every change (`setPath`, `mkdir`, `mv`, `cp`, `unpin`) is done the same
way, in one action: the folder that changes and each folder above it, up
to the top, is made anew (each names the new one below it), and the
account's row is set. A reader of any block sees the tree before or the
tree after. `setPath("/", id)` sets the row itself.

- **A write that is refused when the path changed since it was read**
  (gofractally/psibase#3098): `setPathIf(path, id, was)` is `setPath`
  that takes what its writer read at the path (`was`: a content id in
  text, or none where nothing was there) and sets the path only if what
  is there now is exactly that; with none it creates, and is refused
  where something is there. A refusal is an abort in fixed words
  (`ipfs_core::CHANGED_SINCE_READ`: the words of no other failure), and
  nothing is changed. What is compared is the entry of the folder the
  write reads to change it (for `/`, the account's row): nothing more is
  read. `setAppPathIf(app, path, id, was)` is the same for an app's
  folder (README.md, "An app's folder").
- **A service that holds a file's bytes in its own action** stores them
  with one call (gofractally/psibase#2592): `put(path, bytes, tier)` is
  `putChunks` of one chunk and `setPath` of its id, and answers that id
  in text. The hash is computed in the action instead of checked, by the
  same code that stores a chunk for `putChunks`, so the id is the one
  `putChunks` + `setPath` give the same bytes and the one the IPFS tools
  give them. At most one chunk (1,048,576 bytes; more is refused: a
  larger file is put as its chunks); no bytes is the empty file. The
  path is in the SENDER's files, as every path is: a service that calls
  `put` writes its own files. What was at the path is replaced, and
  released when nothing else names it, as `setPath` does it; the folder
  above the path must be there (`mkdir`). Taking the file out again is
  `unpin(path)`.
- **What is stored under an id, asked inside a transaction**:
  `stat(ids)` answers, for at most 64 content ids (in text) and in the
  order asked, `{ kind, size, tier }` or nothing. `kind`: 0 file, 1
  folder. `size`: a file's bytes, all of them (of a file of many chunks,
  the whole; of a file stored compressed, the stored bytes); a folder: 0.
  `tier`: of a file of one chunk, that chunk's (0 objective, 1
  replicated); of a file of more than one chunk and of a folder, 0, which
  is where ITS rows are: the chunks of such a file each have their own
  tier, said by the `stat` of each chunk's id. Nothing: no row is under
  that id, or nothing holds it, or its release has begun, or the text is
  no content id. Only the small rows are read (at most three reads an
  id), never content, and those rows are objective for both tiers: the
  size and tier of a replicated file are known inside a transaction; its
  bytes are not readable there. It is the query service's `stat`, from
  the same function (`store::stored_whole`). An id says nothing of what
  the bytes are.
- **The type a name is served with**: `contentType(name)` answers
  `core::content_type_of(name)`, the one table of "What a file is served
  as", below.
- **A copy is free**: the same id under one more name. Nothing beneath it
  is written, at the copy or ever after; a later change in one of the
  two makes new folders on ITS path, and the other names what it named.
- **Publishing a tree** is `putFolder` for each of its folders, bottom
  up, over as many transactions as it takes (each folder is held by its
  uploader until something names it), and then ONE `setPath(path, id)`.
  Each folder is written once; the switch is the row and the folders
  above `path`. Changing one file later rewrites only the folders on its
  path.
- **How counts follow an edit** (builder's choice). A folder is counted
  by the folders that name it (once for each entry), the top rows that
  name it, and uploaders' holds. When a folder on the path is made anew:
  if the new folder is stored already, only its count changes; if the
  old one is named by nothing but this path (the top row, then one
  folder after another, each counted once), it is REPLACED: what both
  name stays as it is, what only the new one names is counted once more,
  what only the old one named once less, and the old folder's rows are
  removed in the same action; otherwise the new folder counts everything
  it names and the old one keeps its other names. So a change of one
  file in a folder of 6000 writes that folder's row and two counts, not
  6000 counts.

### What a file is served as

By name (`/@account/path`, `/ipfs/<folder id>/path`, `resolve`): the
content type is read from the end of the file's name by a small fixed
table (`core::content_type_of`: html, js, mjs, css, json, map, wasm, svg,
png, jpg, jpeg, gif, webp, avif, ico, txt, md, csv, xml, pdf, woff2, woff,
ttf, otf, mp4, webm, mp3, ogg, wav, zip; anything else
`application/octet-stream`), as IPFS gateways do and as `x-ipfs` does
(its table is the first fourteen of these). By id alone (`/ipfs/<file
id>`): `application/octet-stream`. That table is what `resolve`, a
listing, an account's WEBSITE (SITES.md) and the action
`contentType(name)` use.

**By id, with a name** (`/ipfs/<file id>?filename=<name>`, as IPFS
gateways take it): the file is answered exactly as a file of that name in
a folder is (`/ipfs/<folder id>/<name>`): the same code with the name
given, so the same type (the table just below, on this origin), the same
headers and the same confinement, and it may be read from any origin as
any file asked by its id may. There is no type to be had this way that a
folder naming the same bytes so would not give, and anyone can store such
a folder. The name is one name (percent-escaped where it must be); one
with `/` in it is refused (400). The bytes sent are the stored bytes: no
encoding is read from the name. Without `filename`, as before.

**On the Files app's own origin** (`ipfs.<network>/@account/path`,
`/ipfs/<id>/path`) a file is somebody's file and never a page of the app,
and how it is SENT is another table (`core::shown_as`,
gofractally/psibase#2442), so that an address typed into a browser shows
the file where a browser can show it safely:

| The name says | Sent as | In a tab |
|---|---|---|
| text or source: txt, log, md, rst, tex, csv, tsv, json, jsonl, json5, map, xml, yaml, yml, toml, ini, cfg, conf, env, lock, diff, patch; html, htm, xhtml, css, scss, less, js, mjs, cjs, jsx, ts, tsx, vue, svelte; c, h, cc, cpp, cxx, hpp, hh, m, mm, rs, go, py, rb, php, pl, java, kt, scala, swift, cs, lua, r, jl, dart, zig, hs, ml, ex, erl, clj, sol, asm, s, sh, bash, zsh, ps1, bat, sql, graphql, proto, wit, wat, cmake, mk, gradle, nix, tf (the whole list: `TEXT_ENDINGS`); and with no ending: README, LICENSE, COPYING, NOTICE, AUTHORS, CHANGELOG, Makefile, Dockerfile and the like (`TEXT_NAMES`) | `text/plain; charset=utf-8` | shown as text. A stored page, script or stylesheet is its TEXT here: nothing is ever sent as `text/html`, a script's or a stylesheet's type on this origin |
| a picture (png, jpg, jpeg, gif, webp, avif, ico, bmp, svg), `pdf`, sound (mp3, ogg, opus, wav, m4a, flac), video (mp4, m4v, webm, mov) | its own type | shown |
| anything else: no ending, an ending the tables lack, an archive, a font, a wasm module; and a file asked by its id alone | its type from `content_type_of` (`application/octet-stream` where it knows none) | a download (no browser shows these types); the tab stays where it was |

Every one of them keeps `Content-Security-Policy: sandbox; default-src
'none'` and `X-Content-Type-Options: nosniff`. A path that names nothing
is `404` to a request and, to a page load, the Files page, which says so.

What was lost with the per-entry content type of the first version:

- **A type its name does not say.** A file without an extension, or with
  one the table lacks, is served as bytes. The cure is the name, or the
  table.

A file stored compressed is sent with `Content-Encoding: br` and the type
of its name: "Compressed files", above.

### The same folder in `x-ipfs`

`x-ipfs` keeps real IPFS directories: a directory is put as its dag-pb
bytes and stored under the hash of those bytes, and read back with its
own parser (`IpfsFormat.hpp`). `vectors/xipfs-folders-check.sh` gives
that parser the blocks of `folders.json` (the bytes kubo stores, which
`core`'s test holds equal to what this service hashes): it reads each as
a directory with the same names, ids and sizes. So the same folder has
the same id in both, and a folder of this store, converted to the IPFS
form, can be put to `x-ipfs` as it is (its largest is under the 2 MiB
`x-ipfs` allows a node). The differences, none of which changes an id:

- `x-ipfs` stores whatever directory bytes it is given: links in any
  order, any `Tsize` (its own test writes 0), entries that are not
  stored ("missing block" when asked for). This store makes only the
  canonical bytes, of stored children.
- `x-ipfs` answers a directory with its `index.html` ("a directory
  stands for its index.html"); `ipfs+1` answers a folder with its
  listing as JSON; index pages are for an account's website, at the
  account's own address (SITES.md).
- `x-ipfs` accepts a sharded directory's bytes but refuses to serve it;
  this store never makes one.
- Its content-type table matches the extension as written; this one
  ignores case, and knows more extensions.

### What was verified, and against what (folders)

`vectors/generate-folders.mjs` builds eight trees and asks **kubo
0.43.2** and **ipfs-unixfs-importer 17.1.1** for the id of each, each
tool set up for the profile twice as for files (the table under "A file's
handle"; a folder's bound and its measure have no flag in kubo: they are
the repository's `Import.UnixFSHAMTDirectorySizeThreshold` = `256KiB`
and `Import.UnixFSHAMTDirectorySizeEstimation` = `block`). All four agree
on all eight (`vectors/folders.json`):

- the empty folder; one file; eighteen names that need care in sorting
  (case, dots, spaces, a prefix and its extensions, two- three- and
  four-byte UTF-8); nested folders with empty ones, an empty file and a
  file of two chunks. These four have the ids they had before the
  profile.
- a folder whose node is **262,143** bytes (5,138 files `f000000`… of one
  byte and one named by 57 `z`): one node;
- a folder whose node is exactly **262,144** bytes (the last name 58
  `z`): one node;
- a folder whose node would be **262,145** bytes (59 `z`): all four make
  a sharded directory. Its id in the file is "what the tools do"; here it
  is refused;
- the folder that was at the bound before the profile (6,096 entries
  whose names and ids come to 262,144; its node would be 310,916 bytes):
  one node then, sharded by all four now, refused here.

The IPIP notes that implementations disagreed at this threshold before
kubo 0.40 (names and ids against the serialized node; `>=` against `>`):
the three vectors around 262,144 are the check that these two tools, as
set up, and this store agree on both.

- Which flags matter to a folder's id: `--cid-version=1` (the id's form);
  `-H` (without it kubo leaves out names that begin with a dot);
  `--raw-leaves`, `--chunker` and `--max-file-links` only through the ids
  and sizes of the files inside; the two `Import` options above for
  where a directory stops being one node.
- `core` computes the same six ids, refuses the other two and shows that
  its one-node encoding of each is NOT the tools' id and is more than
  262,144 bytes; for the four small cases its bytes equal the block kubo
  stores, byte for byte. `core::folder_bytes` equals the length of the
  node for each.
- The service, on a simulated chain, stores all six through `putFolder`
  and answers those ids; the other two are refused. A folder at the bound
  refuses one more entry, and a file of 128 bytes in place of one of 1
  byte (a link one byte longer).
- Not verified: a case-insensitive file system cannot hold `a` and `A`
  together, so the kubo run has no pair of names differing only in case
  (the JS importer has no such limit; the order is by bytes either way).

## Where a chunk's bytes are kept

A file's name, the folders, a file's tree, and each chunk's hash,
size and count are objective state in `ipfs`, always: naming, sharing,
counting, release and the rule below work the same for every file. Only a
chunk's BYTES are in one of two places, written on its row (`tier`):

| `tier` | Where the bytes are | Who reads them | For |
|---|---|---|---|
| 0 objective | the service database, key the hash under `(ipfs, 100)` | services in transactions, and queries | what a contract reads: service code |
| 1 replicated | the write-only database, the same key | queries on every node; no transaction | an app's pages, its client plugin |

**The row of a chunk's bytes, exactly.** In either database the WHOLE key
(what a raw read of that database takes; a service's handle prefix and the
key passed with it, joined) is the same 42 bytes, and the value is the
chunk's bytes, raw, with nothing before or after them:

| Bytes | What | For the account `ipfs` |
|---|---|---|
| 0 to 7 | the account `ipfs` (the service that WRITES the row, in both databases: not `ipfs+1`, which reads it), a 64-bit number, big-endian | `17 5a e3 dc 00 00 00 00` |
| 8 to 9 | 100 (`CHUNK_DATA`), a 16-bit number, big-endian | `00 64` |
| 10 to 41 | the sha-256 of the chunk's bytes | |

| `tier` | Database (`DbId`, as a number) | Key |
|---|---|---|
| 0 objective | `service` (0) | the 42 bytes above |
| 1 replicated | `writeOnly` (1) | the same 42 bytes |

So the chunk with hash `67e9…8f08` is the row
`175ae3dc00000000 0064 67e9b72c…a2818f08` of database 0 or of database 1,
and never of both: which one is `tier` in the chunk's small row (table 1
of `ipfs`, key the hash). In code: `ipfs::store::chunk_row(service, hash)`
answers the database, the whole key and the chunk's size;
`chunk_data_key` is the key alone. The test
`the_store_says_which_database_and_whole_key_hold_a_chunks_bytes…` writes
a chunk in each tier through `putChunks`, reads the row from outside any
service by that database and key alone, and holds its value equal to the
chunk's bytes. The key of a chunk never changes and its value never
changes while the row is there; a chunk put again as objective MOVES (the
row leaves database 1 and appears in database 0 in one transaction), and a
released chunk's row is removed.

**A chunk's two rows, for whoever is not the service.** A chunk has two
rows: the small one in `service` (table 1, which says its size, its count
and its tier) and the row of its bytes above. `core::stored_chunk` says
what they are, for a node as for the service: the key of a chunk's bytes,
the database of a tier (`data_db`), the one rule for a chunk's length and
the check of bytes against a hash are written there once, and the service,
the query service and a node call them.

THE SMALL ROW IS DECLARED IN TWO PLACES. The service keeps it through its
table (`tables::Chunk`: the table gives the row its schema and makes its
key), and a node reads it through the format (`stored_chunk::Row`,
`row_key`), which a crate outside the chain can depend on. Three things
hold the two together, and nothing else does: two conversions in the
service's `store.rs`, which do not compile unless the two have the same
members by name and type; the service's tests in
`service/src/tests/format_row.rs`, which boot no chain (a row the table
packs is read by the format member for member, and the other way round;
the key the table makes for a hash is `row_key` byte for byte); and the
vectors below, which the format's test and the service's chain test both
read. THE ROW'S BYTES ARE PART OF THE IMAGE FORMAT: a node reads every
row of that table when it writes an image and when it loads one, and takes
none that is not exactly this row. So a change of the row (a member more,
another order, another width) is a change of every node's reader, to be
made in both places at once, and not a change of the service alone:

| | |
|---|---|
| the small row's whole key | 43 bytes: the account, `00 01` (the table), `00` (its primary index), the hash. `row_key`; `row_prefix` is the first 11 |
| the small row's value | 42 bytes: `29` (41, the size of what follows), the hash, the size and the count (each a 32-bit number, little-endian), the tier (one byte). `read_row` reads it, and takes no value that is not exactly this |
| the key of the bytes | the 42 bytes of the table above. `data_key`; `hash_of_data_key` reads a key back and takes no key that is not exactly this |
| the check of bytes against a hash | at most 1,048,576 bytes, and their sha-256 is the hash. `fault` answers what is wrong, in the words `putChunks` refuses with |

`vectors/chunk-rows.json` pins all of it for a port: the rows of three
stored chunks byte for byte, bytes the check passes and bytes it refuses.
The test `a_chunks_two_rows_are_at_the_keys_the_format_gives…` puts those
chunks through `putChunks` and holds the rows the service wrote equal to
the vectors.

**What an image holds** (gofractally/psibase#3522). A node that followed
the chain from its first block, or was started from an image (a snapshot
file), holds the replicated tier whole, so a chain started from an image
serves the pages the chain it was cut from served. (OPEN: a snapshot that
comes from a peer, and a join by state deltas, carry none of these bytes
yet; a node that joined that way has the small rows and not the bytes.
And what follows is the rule of the Rust programs so far: the snapshot
programs written in C++ neither write these rows nor take them,
`doc/consensus/cpp-follows.md`.) The image carries, as
rows of database 1 between its rows of `service` and those of `native`,
the bytes of EVERY chunk whose small row in the image's own state says
tier 1, whatever its count (a chunk nothing holds any more has its rows
until `collect` releases it), and no other row of that database. They are
under no signed root, and need none: the small row is state, under the
checksum the producers sign, and the loader takes a row only as the bytes
of a chunk such a row names, of the size the row gives and with the hash
of its key. An image whose state names a replicated chunk and does not
hold its bytes is refused; so is one with any other row of database 1. A
node that does not hold the bytes of a chunk its state names makes no
image. (`rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md`, "Rows of 1".)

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
- What it costs: the network settles storage for each action of a
  transaction, for the NET of what the action's rows added and removed
  (gofractally/psibase#2437, gofractally/psibase#2445,
  `doc/consensus/storage-billing.md`). A row is billed as the node counts
  it (gofractally/psibase#2509): with `n = key + value`,
  `n + 12 + n*n/256` up to 178 bytes and `n + 136` above
  (`psibase::storage_cost`, the same on every chain), to the
  transaction's payer. A net increase
  uses the payer's reserved disk first and buys the rest from the
  market; a net decrease returns the bytes to the payer's reserved disk,
  up to what the payer has itself paid for, and pays no tokens. A
  WRITE-ONLY BYTE IS COUNTED AND NOT CHARGED:
  the write-only database has no price yet. That has to be settled
  before the replicated tier holds anything that matters. That nodes keep
  the tier is settled (gofractally/psibase#3522): a node that followed the
  chain from its first block, or was started from an image, holds the
  bytes of every replicated chunk; an image carries them and a load checks
  them ("What an image holds", above, which says what is open). What a
  node may still drop from that database is what is its own: its history
  index.

## A file of more than one chunk, as a reply

A query answers with at most a few MiB, and a file may be many chunks. So
for a file of more than one chunk `ipfs+1` does not answer with the bytes:
it answers WHERE they are, and the node sends them (piece 2 of
gofractally/psibase#2431; the node's part is `psinode-http`, `rows.rs`).

The reply is an ordinary one: status 200, the content type and every
header of the whole file (`ETag: "<the file's id>"`, `Cache-Control`, the
policy, `nosniff`; on an account's site also the site's version and its
cross-origin headers), and ONE more header, `X-Psibase-Send-Rows: 1`. Its
body is the PSSZ of `psibase::HttpRows`:

    { size: u64,           the file's bytes
      rowSize: u64,        1,048,576: every row but the last holds exactly this many
      rows: [ { db: u32,   0 `service` or 1 `writeOnly`: the chunk's tier
                key } ] }  the WHOLE 42-byte key of the chunk's bytes there (above)

- The rows are the file's chunks in order, read from its tree (a node's
  links 1,024 at a time, depth first: `read::file_rows`); for each chunk its
  small row is read (its tier and size), and none of its bytes.
- `ipfs+1` holds the record to the store's own rule before giving it out:
  every chunk but the last is 1,048,576 bytes, the last at least one, and
  they come to the file's size; so `rows` has `ceil(size / rowSize)`
  entries. Anything else is a FAULT of the store and fails the request.
- The node takes the header off, sends the rows' values one after the
  other as the body, sets `Content-Length`, and answers `Range`,
  `If-Range`, `If-None-Match` and `HEAD` itself. It reads each row when
  it is about to send it: a chunk's row never changes while it is there,
  but a file unpinned and released (or a replicated chunk made objective)
  while it is being sent ends that reply short.
- A file of one chunk, and the empty file, are answered with their bytes
  as before: no header, no record.
- A file stored compressed and asked for by name is answered the same
  way, with `Content-Encoding: br` and `Vary: Accept-Encoding` among its
  headers: the record names the rows of the STORED chunks, `size` is the
  stored size, and the node sends them untouched (its length, ranges and
  `HEAD` are of the stored bytes).
- The record is 58 bytes for each chunk and 24 more (5 MiB + 1: 372
  bytes; 175 MiB: 10,174; 1,025 MiB: 59,474). The node takes at most 65,536 rows (64 GiB, a
  record of 3.6 MiB); a larger file is answered `500
  {"error":"too-many-chunks"}` with where its chunks are listed, and is
  read chunk by chunk.
- The header is one the `http` service lets a service set
  (`allowedHeaders` in `HttpServer.cpp`); any service may answer this way
  for rows of the `service` and `writeOnly` databases, which a query can
  read anyway.

## What it costs

`live/boot.sh` boots one Rust node (psinode-rs) with TestDefault and this
package; `live/live.py` does what an uploader and a reader do, over the
node's own doors, and `live/live.py … billing` switches billing on and
compares the store's estimates with what the billing service settled.
The key and value of each row (`core::cost` has these figures, and bills
each as the network's two numbers say):

| Row | Key and value, bytes |
|---|---|
| a chunk's bytes | 42 + its size (counted for the write-only database too, where it is not charged) |
| a chunk's size, count and tier | 85 |
| a node's links | 42 + 32 for each link |
| a node's sizes and count | 101 |
| a folder's entries | 42 + for each entry: its name + 54 |
| a folder's size and count | 93 |
| an uploader's hold | 94 |
| a piece of waiting work | 65 |

- **Everything shown before signing is an estimate, and is worded as
  one** ("estimated cost", "about"). A transaction is settled at the
  price of storage when it is applied; what other accounts store between
  the signing and then moves that price, and an account that has
  reserved disk uses that first. The figure is the billing service's own
  quote at the time of asking (`get_disk_cost`: the curve's price and
  the network's surge fee). NO TOKENS ARE REFUNDED for storage released:
  it returns to the account's reserved disk.
- **An upload's estimate** (`uploadPrice(kept, held)`): the price of the
  billed bytes that stay (`kept`: the rows of the chunks and nodes the
  store lacks, and the entry) and of the uploader's holds (`held`). A
  hold is written by the transaction that stores a chunk or node and
  removed by the later one that names it in a folder: it is paid for
  when written and returns to the uploader's reserved disk when removed,
  where the next upload uses it first; where a removal meets additions
  in the same action only the net is settled and the estimate is that
  much high.
- **A change of an account's files** removes the folders on its path and
  writes them anew in one transaction: billed by its net, the entry.
  Replacing a file by another of the same size is a net of about nothing.
- **An unpin's estimate** (`unpinEstimate`): the billed bytes of the rows
  it would release. They return to the account's reserved disk; the
  `refund` it answers is 0.
- **A file stored compressed** is billed as what is stored: its
  compressed chunks.
- **Measured** (`live/live.py … billing`, psinode-rs, the default row
  numbers, under the refund of tokens that gofractally/psibase#2445
  replaced; before an entry had its `encoding` byte: an
  entry is one byte more now): a file of 5000 bytes at a new name, estimate
  5499 billed bytes, charged 5499 net over its two transactions (+5682,
  then -183), at 0.65% under the estimated price; a file of 2 MiB + 77
  (3 chunks, 4 transactions), estimate 2,099,109, charged 2,099,109, the
  price within 0.02%; its unpin, 2,099,109 released and the refund the
  one quoted.

## What a folder names is there

This is the tier every node holds by consensus, so content a folder names
is not "found or not": it is there. That is true of both tiers' bytes on
a node that followed the chain from its first block and on a node started
from an image, which carries the replicated bytes ("What an image holds",
above).

- If a folder is stored, every file and folder it names is stored, and
  so is everything under those: `putFolder` and every edit refuse a
  child that is not stored, and `mkNode` refuses a node unless every
  child is. An account's row names only a stored folder.
- A count reaches zero only when nothing names the thing (no folder
  entry, no node, no top row, no uploader's hold).
- What waits to be released is looked at again when its turn comes: a
  chunk, or a node or folder whose release has not begun, that something
  took back meanwhile is kept, whole. A node or folder whose release has
  begun (it has let go of a child) can be named by nothing until it is
  gone; then it can be made again.
- Release is in bounded steps (`collect`, and the first 400 steps inside
  the action that let go): a folder's entries are let go of in the order
  of their names, as many as the call has steps for, from a cursor kept
  in the waiting-work row; the folder's row is read once a call and only
  those entries are decoded.
- So a named file with a missing part is a FAULT of the service. The query
  service fails such a request with an error that names the handle; it
  does not answer "not found".
- "No such content" (HTTP 404 `{"error":"not-found"}`; none from the
  client plugin's `download_open`, `download_open_id`, `estimate_unpin`;
  `found: false` from `open_folder`) is said only of an id or a path that
  nothing names: never stored, or fully unpinned. The provider tier
  (`x-ipfs`), where content may simply not be at this provider, is where
  that answer is ordinary; the client plugin's type is the same for both.

The tests look at this row by row after every step of a long release
with other accounts' actions in between (`everything_named_is_whole`),
and, whenever nothing waits, that every count is exactly the number of
entries, links, top rows and holds that name the row
(`every_count_is_exact`).

## One answer, one version

A folder's id is the hash of everything in it, and one query is answered
from one block. Every listing carries the listed folder's id;
`resolve(account, folder, path)` carries `version`, the id of `folder`
(an account's `site`, say), and `root`, the id of the account's top
folder. That is the hook for a later piece: a reply can be stamped with
the version of the site it is of, and a page already loaded can learn
that the site changed under it. Every reply of an account's website
carries it as `Psibase-Site-Version` (SITES.md); nothing detects a change
yet. A file of an
old version is still there by `/ipfs/<the old version's id>/path` for as
long as something keeps that folder.

## Rows

Content and counts are different rows. The storage engine keeps a value
of more than about 128 bytes (key suffix and value) as a node of its own,
rewritten whole on any change; so nothing that changes is in a row with
content, and every row that changes is small.

CONTENT: written once under its hash, never rewritten, removed when
released. Key: the 32-byte hash under `(ipfs, index)`.

| Row | Index | Value |
|---|---|---|
| chunk bytes | 100, in the service database (objective) or the write-only database (replicated) | the bytes, raw |
| node links | 101 | the children's hashes in order (PSSZ: a list of 32-byte hashes) |
| folder entries | 102 | PSSZ: the map of name to id, size, kind, encoding |

SMALL ROWS THAT CHANGE (tables; key and value together under 128 bytes):

| Table | Key | Value | What changes |
|---|---|---|---|
| chunk | hash | size, count, tier | the count; the tier, once, if a replicated chunk is put as objective |
| node | hash of its dag-pb bytes | depth, whether it is full, number of links, file bytes, `Tsize`, count, whether its release has begun | the count and the flag |
| folder | hash of its dag-pb bytes | `Tsize`, number of entries, count, whether its release has begun | the count and the flag |
| hold | account, codec, hash | an upload in progress holds this chunk, node or folder | written and removed |
| top folder | account | the folder's hash | set by every change of the account's files |
| work | number | kind, hash, how many children were let go of | the cursor |
| settings | (one row) | the next work number | |

The first version's node row held its links and its count together (up
to 5.6 KiB rewritten for every count), its folder row a 2 KiB sum with
its count, and a folder's entries were a row each: all three are gone.
A chunk's bytes were already apart from its count. A node's and a
folder's sizes are in the small row beside the count (they never change,
and are read whenever the count is).
