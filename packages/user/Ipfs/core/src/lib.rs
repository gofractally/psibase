//! The format of the `ipfs` file store (`../FORMAT.md`): what a content id
//! is, how a file becomes a tree of chunks, and what a folder's hash
//! commits to. The service, its query service, the client plugin and the
//! tests all use this one copy; it knows nothing of the chain.

use sha2::{Digest as _, Sha256};

/// A chunk is at most this many bytes; every chunk of a file but the last
/// is exactly this many.
pub const CHUNK: usize = 1_048_576;
/// The most links one node of a file's tree holds: the DAG width of the
/// IPFS profile `unixfs-v1-2025` (IPIP-0499). The ONE place it is set.
pub const MAX_LINKS: usize = 1024;
/// The most chunks one `putChunks` action takes (and so one transaction
/// of an upload): 2 MiB, half of a block's 4 MiB.
pub const MAX_CHUNKS_PER_ACTION: usize = 2;
/// The most bytes of a name in a folder (as most file systems have it).
pub const NAME_MAX: usize = 255;
/// The most names in a path.
pub const MAX_DEPTH: usize = 16;
/// A folder's bound: its one dag-pb node, serialized ([`folder_node`]), is
/// at most this many bytes (the profile's "block-bytes" measure). One byte
/// more and the IPFS tools store the directory in another form (sharded, a
/// HAMT), whose id this store could not give; so it is refused.
pub const MAX_FOLDER_BYTES: usize = 262_144;
/// The bytes of a folder's node that are not links: its UnixFS data.
pub const FOLDER_DATA_BYTES: usize = 4;
/// The least bytes a link of a folder's node is: a name of one byte and a
/// `Tsize` under 128 (2 + 38 for the id, 3 for the name, 2 for the size).
pub const MIN_LINK_BYTES: usize = 45;
/// The most entries that bound allows (5,825): the bound of the stored map.
pub const MAX_ENTRIES: usize = (MAX_FOLDER_BYTES - FOLDER_DATA_BYTES) / MIN_LINK_BYTES;

/// Where a chunk's bytes are kept. Everything else about it (its hash,
/// size and count, the nodes and folders that name it) is objective
/// state either way.
///
/// `OBJECTIVE`: a row a service can read in a transaction (what a
/// contract reads: service code). `REPLICATED`: a row of the write-only
/// database: every node has it, queries read it, no transaction can.
pub const OBJECTIVE: u8 = 0;
pub const REPLICATED: u8 = 1;

/// The multicodec of a raw leaf, and of a dag-pb node.
pub const RAW: u8 = 0x55;
pub const DAG_PB: u8 = 0x70;

pub type Digest = [u8; 32];

pub fn sha256(data: &[u8]) -> Digest {
    Sha256::digest(data).into()
}

/// A content id: CID version 1, sha2-256, of a raw leaf or a dag-pb node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cid {
    pub codec: u8,
    pub digest: Digest,
}

const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

impl Cid {
    pub const BYTES: usize = 36;

    pub fn raw(digest: Digest) -> Cid {
        Cid { codec: RAW, digest }
    }
    pub fn node(digest: Digest) -> Cid {
        Cid {
            codec: DAG_PB,
            digest,
        }
    }
    /// The id of a file that is one chunk.
    pub fn of_chunk(bytes: &[u8]) -> Cid {
        Cid::raw(sha256(bytes))
    }
    pub fn is_raw(&self) -> bool {
        self.codec == RAW
    }

    /// The binary form: version 1, the codec, sha2-256 (0x12), 32, the digest.
    pub fn to_bytes(&self) -> [u8; 36] {
        let mut out = [0u8; 36];
        out[..4].copy_from_slice(&[1, self.codec, 0x12, 0x20]);
        out[4..].copy_from_slice(&self.digest);
        out
    }
    pub fn from_bytes(bytes: &[u8]) -> Option<Cid> {
        if bytes.len() != 36
            || bytes[0] != 1
            || bytes[2] != 0x12
            || bytes[3] != 0x20
            || (bytes[1] != RAW && bytes[1] != DAG_PB)
        {
            return None;
        }
        Some(Cid {
            codec: bytes[1],
            digest: bytes[4..].try_into().ok()?,
        })
    }
    /// The text form: `b`, then base32 in lower case without padding.
    pub fn parse(text: &str) -> Option<Cid> {
        let text = text.as_bytes();
        if text.len() != 59 || text[0] != b'b' {
            return None;
        }
        let mut out = [0u8; 36];
        let (mut acc, mut bits, mut at) = (0u32, 0u32, 0usize);
        for c in &text[1..] {
            let v = BASE32.iter().position(|b| b == c)? as u32;
            acc = (acc << 5) | v;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                out[at] = (acc >> bits) as u8;
                at += 1;
                acc &= (1 << bits) - 1;
            }
        }
        // 58 characters carry 290 bits: the last 2 must be zero.
        if acc != 0 || at != 36 {
            return None;
        }
        Cid::from_bytes(&out)
    }
}

impl std::fmt::Display for Cid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let bytes = self.to_bytes();
        let mut out = String::with_capacity(59);
        out.push('b');
        let (mut acc, mut bits) = (0u32, 0u32);
        for b in bytes {
            acc = (acc << 8) | b as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                out.push(BASE32[((acc >> bits) & 31) as usize] as char);
            }
            acc &= (1 << bits) - 1;
        }
        if bits > 0 {
            out.push(BASE32[((acc << (5 - bits)) & 31) as usize] as char);
        }
        f.write_str(&out)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}
pub fn digest_of_hex(text: &str) -> Option<Digest> {
    unhex(text)?.try_into().ok()
}

/// One link of a node: a chunk or a node below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub cid: Cid,
    /// The bytes of the file under this link.
    pub size: u64,
    /// The bytes of every block under this link, itself included (dag-pb `Tsize`).
    pub tsize: u64,
}

/// The bytes of `v` as a protobuf varint.
const fn varint_len(v: u64) -> usize {
    if v == 0 {
        1
    } else {
        (64 - v.leading_zeros() as usize).div_ceil(7)
    }
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// The bytes of a UnixFS file node over `links`, as kubo writes them:
/// each link (`Hash`, an empty `Name`, `Tsize`), then the UnixFS data
/// (type File, the file's size, the size under each link).
pub fn file_node(links: &[Link]) -> Vec<u8> {
    let mut out = Vec::with_capacity(links.len() * 48 + 16);
    for link in links {
        let mut body = Vec::with_capacity(46);
        body.extend_from_slice(&[0x0a, 36]);
        body.extend_from_slice(&link.cid.to_bytes());
        body.extend_from_slice(&[0x12, 0x00, 0x18]);
        varint(&mut body, link.tsize);
        out.push(0x12);
        varint(&mut out, body.len() as u64);
        out.extend_from_slice(&body);
    }
    let mut data = vec![0x08, 0x02, 0x18];
    varint(&mut data, links.iter().map(|l| l.size).sum());
    for link in links {
        data.push(0x20);
        varint(&mut data, link.size);
    }
    out.push(0x0a);
    varint(&mut out, data.len() as u64);
    out.extend_from_slice(&data);
    out
}

/// A node of a file's tree, as it is made: `depth` 1 links chunks, a
/// deeper one links nodes of the depth below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeSpec {
    pub digest: Digest,
    pub depth: u8,
    pub children: Vec<Digest>,
    pub size: u64,
    pub tsize: u64,
}

/// A file's tree over its chunks, in order: the nodes to make, children
/// before parents, and the file's handle. One chunk: no node, and the
/// handle is the chunk's own id.
pub fn build_tree(chunks: &[(Digest, u32)]) -> (Cid, Vec<NodeSpec>) {
    assert!(
        !chunks.is_empty(),
        "a file has at least one chunk (an empty file has one empty chunk)"
    );
    if chunks.len() == 1 {
        return (Cid::raw(chunks[0].0), Vec::new());
    }
    let mut level: Vec<Link> = chunks
        .iter()
        .map(|(d, n)| Link {
            cid: Cid::raw(*d),
            size: *n as u64,
            tsize: *n as u64,
        })
        .collect();
    let mut nodes = Vec::new();
    let mut depth = 1u8;
    loop {
        let mut above = Vec::with_capacity(level.len() / MAX_LINKS + 1);
        for group in level.chunks(MAX_LINKS) {
            let bytes = file_node(group);
            let digest = sha256(&bytes);
            let size = group.iter().map(|l| l.size).sum();
            let tsize = bytes.len() as u64 + group.iter().map(|l| l.tsize).sum::<u64>();
            nodes.push(NodeSpec {
                digest,
                depth,
                children: group.iter().map(|l| l.cid.digest).collect(),
                size,
                tsize,
            });
            above.push(Link {
                cid: Cid::node(digest),
                size,
                tsize,
            });
        }
        if above.len() == 1 {
            return (above[0].cid, nodes);
        }
        level = above;
        depth += 1;
    }
}

/// The handle of a file of these bytes (which are all in memory: for
/// tests and small files; an uploader hashes chunk by chunk).
pub fn handle_of(bytes: &[u8]) -> Cid {
    let chunks: Vec<(Digest, u32)> = if bytes.is_empty() {
        vec![(sha256(&[]), 0)]
    } else {
        bytes
            .chunks(CHUNK)
            .map(|c| (sha256(c), c.len() as u32))
            .collect()
    };
    build_tree(&chunks).0
}

// ---- folders ----

/// What an entry of a folder names.
pub const FILE: u8 = 0;
pub const FOLDER: u8 = 1;

/// How the stored bytes of a file an entry names are to be read: as they
/// are (`PLAIN`), or as the Brotli stream of the file (`BR`).
pub const PLAIN: u8 = 0;
pub const BR: u8 = 1;
/// What the name of a compressed entry ends in, in the IPFS form of its
/// folder and wherever a name is GIVEN to the store (`setPath`,
/// `putFolder`, a package's archive): `app.js.br` is the Brotli form of
/// `app.js`. ONE RULE: a name that ends in `.br` is the compressed form of
/// the name before it. So the encoding is part of what a folder's id
/// covers, and a folder's id is the id the IPFS tools give the directory
/// in which that file is `app.js.br`.
pub const BR_ENDING: &str = ".br";

/// THE WORDS OF ONE REFUSAL (gofractally/psibase#3098): a conditional
/// write (`setPathIf`, `setAppPathIf`) found at the path something other
/// than what its writer said it read. The service aborts with exactly
/// these words and with them for nothing else, so a writer tells this
/// refusal from every other failure: it reads the file again and decides
/// again. The client plugin reads them here.
pub const CHANGED_SINCE_READ: &str =
    "what is at that path is not what the writer read: read it again";

/// The encoding as a reply's `Content-Encoding` says it; empty: none.
pub fn encoding_name(encoding: u8) -> &'static str {
    if encoding == BR {
        "br"
    } else {
        ""
    }
}

/// One entry of a folder: a name, the content id of the file or folder
/// it names, and the bytes of every block under that id, itself included
/// (dag-pb `Tsize`: for a file of one chunk, the file's size).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name the file is asked for by: `app.js`, whether or not its
    /// stored bytes are compressed.
    pub name: String,
    pub cid: Cid,
    pub tsize: u64,
    /// `FILE` or `FOLDER`. Not in the IPFS form: there it is read from
    /// the child. It is a fact about the child, so it is true for
    /// everyone who holds the folder.
    pub kind: u8,
    /// `PLAIN` or `BR`: what the stored bytes are. `cid` and `tsize` are
    /// of the STORED bytes either way. In the IPFS form it is the end of
    /// the link's name ([`BR_ENDING`]), so the folder's id covers it.
    pub encoding: u8,
}

impl Entry {
    /// The entry a link of the IPFS form is: a FILE whose link is named
    /// `app.js.br` is the entry `app.js`, compressed.
    pub fn of_link(link: &str, cid: Cid, tsize: u64, kind: u8) -> Entry {
        match link.strip_suffix(BR_ENDING).filter(|_| kind == FILE) {
            Some(name) => Entry {
                name: name.to_string(),
                cid,
                tsize,
                kind,
                encoding: BR,
            },
            None => Entry {
                name: link.to_string(),
                cid,
                tsize,
                kind,
                encoding: PLAIN,
            },
        }
    }

    /// The name of this entry's link in the IPFS form of its folder.
    pub fn link_name(&self) -> std::borrow::Cow<'_, str> {
        if self.encoding == BR {
            std::borrow::Cow::Owned(format!("{}{BR_ENDING}", self.name))
        } else {
            std::borrow::Cow::Borrowed(&self.name)
        }
    }

    fn link_len(&self) -> usize {
        self.name.len()
            + if self.encoding == BR {
                BR_ENDING.len()
            } else {
                0
            }
    }
}

/// The bytes of a UnixFS directory node over `entries` (which are in the
/// order of their names' bytes), as kubo and the JS importer write them:
/// each link (`Hash`, `Name`, `Tsize`), then the UnixFS data (type
/// Directory). A folder's content id is the hash of these bytes.
///
/// A compressed entry's link is named with [`BR_ENDING`] after its name,
/// and the links are in the order of THOSE names (which is the order of
/// the entries unless one is compressed: `a.js.br` comes after `a.js.a`).
pub fn folder_node(entries: &[Entry]) -> Vec<u8> {
    let mut links: Vec<(std::borrow::Cow<'_, str>, &Entry)> = entries
        .iter()
        .map(|entry| (entry.link_name(), entry))
        .collect();
    if entries.iter().any(|entry| entry.encoding != PLAIN) {
        links.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    }
    let mut out =
        Vec::with_capacity(links.iter().map(|(name, _)| name.len() + 56).sum::<usize>() + 4);
    for (name, entry) in &links {
        let mut body = Vec::with_capacity(name.len() + 52);
        body.extend_from_slice(&[0x0a, 36]);
        body.extend_from_slice(&entry.cid.to_bytes());
        body.push(0x12);
        varint(&mut body, name.len() as u64);
        body.extend_from_slice(name.as_bytes());
        body.push(0x18);
        varint(&mut body, entry.tsize);
        out.push(0x12);
        varint(&mut out, body.len() as u64);
        out.extend_from_slice(&body);
    }
    out.extend_from_slice(&[0x0a, 0x02, 0x08, 0x01]);
    out
}

/// The bytes one link of a folder's node is, for a link name of `name`
/// bytes and this `Tsize`: what an entry adds to its folder's node.
pub const fn link_bytes(name: usize, tsize: u64) -> usize {
    let body = 2 + Cid::BYTES + 1 + varint_len(name as u64) + name + 1 + varint_len(tsize);
    1 + varint_len(body as u64) + body
}

/// The bytes of [`folder_node`] over these entries, without making it:
/// what the profile measures to decide that a directory is too large to
/// be one node.
pub fn folder_bytes(entries: &[Entry]) -> usize {
    FOLDER_DATA_BYTES
        + entries
            .iter()
            .map(|e| link_bytes(e.link_len(), e.tsize))
            .sum::<usize>()
}

/// A folder's content id, and the bytes of every block under it, itself
/// included: what a link to it says.
pub fn folder_id(entries: &[Entry]) -> (Cid, u64) {
    let bytes = folder_node(entries);
    (
        Cid::node(sha256(&bytes)),
        bytes.len() as u64 + entries.iter().map(|e| e.tsize).sum::<u64>(),
    )
}

/// Puts entries in a folder's order: the bytes of their names, ascending.
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
}

/// Why these entries, in order, cannot be a folder; none: they can.
pub fn folder_fault(entries: &[Entry]) -> Option<&'static str> {
    if folder_bytes(entries) > MAX_FOLDER_BYTES {
        return Some("a folder is too large: as one IPFS directory node it is more than 262144 bytes (make folders inside it)");
    }
    for (i, entry) in entries.iter().enumerate() {
        if let Some(fault) = name_fault(&entry.name) {
            return Some(fault);
        }
        if i > 0 && entries[i - 1].name.as_bytes() >= entry.name.as_bytes() {
            return Some("a name is in a folder once");
        }
        if entry.kind != FILE && entry.kind != FOLDER {
            return Some("an entry is a file or a folder");
        }
        if entry.encoding != PLAIN && entry.encoding != BR {
            return Some("a file's stored bytes are as they are, or Brotli (br)");
        }
        if entry.encoding != PLAIN && entry.kind != FILE {
            return Some("a folder is not compressed");
        }
        // The rule that makes a folder and its IPFS form one and the same:
        // no two entries have the same link.
        if entry.encoding == PLAIN && entry.name.ends_with(BR_ENDING) {
            return Some("a name that ends in .br is the compressed (Brotli) form of the name before it: a folder, or a file that is not compressed, cannot have such a name");
        }
        if entry.link_len() > NAME_MAX {
            return Some("a compressed file's name is at most 252 bytes");
        }
    }
    None
}

/// An entry as a folder's stored form has it, under its name: 46 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView)]
#[psio(definition_will_not_change)]
pub struct Stored {
    /// The 36 bytes of the child's content id.
    pub id: [u8; 36],
    /// The link's `Tsize`.
    pub size: u64,
    /// `FILE` or `FOLDER`.
    pub kind: u8,
    /// `PLAIN` or `BR`: what the stored bytes of a file are.
    pub encoding: u8,
}

/// A folder as it is stored (PSSZ): a map from name to entry, in the order
/// of the names' bytes, and nothing else. No room is declared for later
/// fields. The bound on the number of entries is what [`MAX_FOLDER_BYTES`]
/// allows the least links ([`MAX_ENTRIES`]).
pub type StoredFolder =
    psio::pssz::BoundedMap<psio::pssz::BoundedRawString<NAME_MAX>, Stored, MAX_ENTRIES>;
pub type FolderView<'a> = psio::PsszView<'a, StoredFolder, psio::Pssz>;

/// The stored form of entries that are in order and pass [`folder_fault`].
pub fn folder_pack(entries: &[Entry]) -> Vec<u8> {
    let mut map = StoredFolder::default();
    for entry in entries {
        map.0.insert(
            psio::pssz::BoundedRawString(entry.name.as_bytes().to_vec()),
            Stored {
                id: entry.cid.to_bytes(),
                size: entry.tsize,
                kind: entry.kind,
                encoding: entry.encoding,
            },
        );
    }
    psio::to_pssz(&map)
}

/// A view of a stored folder: nothing is decoded until it is asked for.
/// The bytes are the store's own row (written by `folder_pack`).
pub fn folder_view(bytes: &[u8]) -> FolderView<'_> {
    psio::PsszView::trusted(bytes)
}

/// Entry `i` of a stored folder, in the order of the names.
pub fn entry_at(view: &FolderView<'_>, i: usize) -> Entry {
    let row = view.get(i);
    let name = String::from_utf8_lossy(row.key().bytes()).into_owned();
    let value = row.value();
    let id = value.field::<0>();
    Entry {
        name,
        cid: Cid::from_bytes(id.bytes()).expect("a stored folder's entry is a content id"),
        tsize: value.field::<1>().get(),
        kind: value.field::<2>().get(),
        encoding: value.field::<3>().get(),
    }
}

/// The first entry whose name is not before `name`: a binary search over
/// the view; only the names it compares are looked at.
// TO BE REPLACED by psio's own `lower_bound` on the map view (psio
// fe1b43a, `pssz_assoc_lookup!`) when psibase's pin of psio has it.
pub fn lower_bound(view: &FolderView<'_>, name: &str) -> usize {
    let (mut low, mut high) = (0, view.len());
    while low < high {
        let middle = low + (high - low) / 2;
        if view.get(middle).key().bytes() < name.as_bytes() {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// The index of the entry named `name`, by binary search over the view.
// TO BE REPLACED by psio's own `find` on the map view (same signature:
// name -> Option<index>), as `lower_bound` above: `view.find(name)`.
pub fn find(view: &FolderView<'_>, name: &str) -> Option<usize> {
    let at = lower_bound(view, name);
    (at < view.len() && view.get(at).key().bytes() == name.as_bytes()).then_some(at)
}

/// Every entry of a stored folder.
pub fn folder_unpack(bytes: &[u8]) -> Vec<Entry> {
    let view = folder_view(bytes);
    (0..view.len()).map(|i| entry_at(&view, i)).collect()
}

/// The content type a file is served with: from the end of its name, by a
/// small fixed table (as an IPFS gateway does, and as `x-ipfs` does: its
/// table, and more). A name the table does not know is bytes.
pub fn content_type_of(name: &str) -> &'static str {
    let extension = match name.rsplit_once('.') {
        Some((_, extension)) => extension.to_ascii_lowercase(),
        None => return "application/octet-stream",
    };
    match extension.as_str() {
        "html" | "htm" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" | "map" => "application/json",
        // (A web app's manifest: a site in the file store can be installed as an app.)
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// How a stored file is answered ON THE FILES APP'S OWN ORIGIN
/// (`ipfs.<network>/@<account>/…` and `/ipfs/<id>/…`), where it is
/// somebody's file and never a page or a script of this app
/// (gofractally/psibase#2442). An account's WEBSITE is another origin and
/// another table: `content_type_of`, above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// The reply's `Content-Type`.
    pub content_type: &'static str,
    /// True: a type a browser shows in a tab. False: one it has no way to
    /// show, which it keeps as a download, the tab staying where it was.
    /// (The type alone decides: `Content-Disposition` is not a header the
    /// http service lets a service's reply carry, and none is needed for
    /// these types.)
    pub inline: bool,
}

/// Text and source are sent as this, whatever they are text OF: a stored
/// page or script is shown as its text there and is not run.
pub const SHOWN_TEXT: &str = "text/plain; charset=utf-8";

/// The names that are text without an ending saying so.
const TEXT_NAMES: &[&str] = &[
    "readme",
    "license",
    "licence",
    "copying",
    "notice",
    "authors",
    "contributors",
    "changelog",
    "changes",
    "todo",
    "version",
    "makefile",
    "dockerfile",
    "gemfile",
    "rakefile",
    "procfile",
    "justfile",
];

/// The endings that are text or source: shown as text.
const TEXT_ENDINGS: &[&str] = &[
    // Plain text, documents, data, settings.
    "txt",
    "text",
    "log",
    "md",
    "markdown",
    "rst",
    "adoc",
    "tex",
    "bib",
    "csv",
    "tsv",
    "json",
    "jsonl",
    "ndjson",
    "json5",
    "geojson",
    "map",
    "xml",
    "xsd",
    "xsl",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "properties",
    "env",
    "lock",
    "editorconfig",
    "gitignore",
    "gitattributes",
    "gitmodules",
    "diff",
    "patch",
    "srt",
    "vtt",
    // What a browser would run or lay out if it were given its own type: its text, here.
    "html",
    "htm",
    "xhtml",
    "css",
    "scss",
    "sass",
    "less",
    "js",
    "mjs",
    "cjs",
    "jsx",
    "ts",
    "mts",
    "cts",
    "tsx",
    "vue",
    "svelte",
    // Source.
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "hh",
    "hxx",
    "ipp",
    "inl",
    "m",
    "mm",
    "rs",
    "go",
    "py",
    "pyi",
    "rb",
    "php",
    "pl",
    "pm",
    "java",
    "kt",
    "kts",
    "scala",
    "swift",
    "cs",
    "fs",
    "lua",
    "r",
    "jl",
    "dart",
    "zig",
    "nim",
    "hs",
    "ml",
    "mli",
    "ex",
    "exs",
    "erl",
    "clj",
    "lisp",
    "el",
    "sol",
    "asm",
    "s",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "sql",
    "graphql",
    "gql",
    "proto",
    "wit",
    "wat",
    "cmake",
    "mk",
    "gradle",
    "nix",
    "tf",
];

/// How a file is answered on the Files app's origin, from the end of its
/// name:
///
/// - text and source (`TEXT_ENDINGS`, `TEXT_NAMES`): `text/plain;
///   charset=utf-8`, shown. NEVER `text/html`, a script's or a
///   stylesheet's type: `page.html` and `app.js` are shown as their text;
/// - pictures, PDF, sound and video: their own type, shown;
/// - anything else (a name the table does not know, an archive, a font,
///   a wasm module): its type from `content_type_of`, which no browser
///   shows: a download.
pub fn shown_as(name: &str) -> Shown {
    let lower = name.to_ascii_lowercase();
    let ending = lower.rsplit_once('.').map(|(_, ending)| ending);
    let text = match ending {
        Some(ending) => TEXT_ENDINGS.contains(&ending),
        None => TEXT_NAMES.contains(&lower.as_str()),
    };
    if text {
        return Shown {
            content_type: SHOWN_TEXT,
            inline: true,
        };
    }
    let content_type = match ending.unwrap_or("") {
        "bmp" => "image/bmp",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "opus" => "audio/ogg",
        "mov" => "video/quicktime",
        "m4v" => "video/mp4",
        _ => content_type_of(name),
    };
    let inline = content_type == "application/pdf"
        || ["image/", "audio/", "video/"]
            .iter()
            .any(|kind| content_type.starts_with(kind));
    Shown {
        content_type,
        inline,
    }
}

/// What a link to a file of these chunks says: its handle, and the bytes
/// of every block of it (`Tsize`).
pub fn file_link(chunks: &[(Digest, u32)]) -> (Cid, u64) {
    let (root, nodes) = build_tree(chunks);
    (
        root,
        nodes.last().map_or(chunks[0].1 as u64, |node| node.tsize),
    )
}

/// A folder to be stored: its id, what a link to it says, its entries in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSpec {
    pub cid: Cid,
    pub tsize: u64,
    pub entries: Vec<Entry>,
}

#[derive(Default)]
struct Tree {
    files: std::collections::BTreeMap<String, (Cid, u64)>,
    folders: std::collections::BTreeMap<String, Tree>,
}

impl Tree {
    fn folder(&mut self, names: &[&str]) -> Result<&mut Tree, &'static str> {
        let mut at = self;
        for name in names {
            if at.files.contains_key(*name) {
                return Err("a name is a file and a folder");
            }
            at = at.folders.entry(name.to_string()).or_default();
        }
        Ok(at)
    }

    fn build(&self, out: &mut Vec<FolderSpec>) -> Result<(Cid, u64), &'static str> {
        let mut entries: Vec<Entry> = self
            .files
            .iter()
            .map(|(name, (cid, tsize))| Entry::of_link(name, *cid, *tsize, FILE))
            .collect();
        for (name, tree) in &self.folders {
            let (cid, tsize) = tree.build(out)?;
            entries.push(Entry::of_link(name, cid, tsize, FOLDER));
        }
        sort_entries(&mut entries);
        if let Some(fault) = folder_fault(&entries) {
            return Err(fault);
        }
        let (cid, tsize) = folder_id(&entries);
        if !out.iter().any(|folder| folder.cid == cid) {
            out.push(FolderSpec {
                cid,
                tsize,
                entries,
            });
        }
        Ok((cid, tsize))
    }
}

/// The folders of a whole tree, built where it is (a client, before a
/// byte of them is sent): `files` are (path, handle, `Tsize`), `empty`
/// the paths of folders to make though nothing is in them. A file whose
/// stored bytes are compressed is given with [`BR_ENDING`] after its name
/// (`assets/app.js.br`), as everywhere a name is given to the store. Each folder is
/// there once, every folder after the folders it names; the last is the
/// tree's top.
pub fn build_folders(
    files: &[(String, Cid, u64)],
    empty: &[String],
) -> Result<Vec<FolderSpec>, &'static str> {
    let mut top = Tree::default();
    for path in empty {
        top.folder(&split_path(path)?)?;
    }
    for (path, cid, tsize) in files {
        let names = split_path(path)?;
        let Some((name, above)) = names.split_last() else {
            return Err("a file needs a name");
        };
        let folder = top.folder(above)?;
        if folder.folders.contains_key(*name) {
            return Err("a name is a file and a folder");
        }
        folder.files.insert(name.to_string(), (*cid, *tsize));
    }
    let mut out = Vec::new();
    top.build(&mut out)?;
    Ok(out)
}

/// Why a name cannot be in a folder; none: it can.
pub fn name_fault(name: &str) -> Option<&'static str> {
    if name.is_empty() || name.len() > NAME_MAX {
        return Some("a name is 1 to 255 bytes");
    }
    if name == "." || name == ".." {
        return Some("a name is not . or ..");
    }
    if name.bytes().any(|b| b == b'/' || b < 0x20 || b == 0x7f) {
        return Some("a name has no / and no control character");
    }
    None
}

// ---- an app folder (gofractally/psibase#2482; ../../APP.md) ----

/// The file of a folder that says it is an app folder: its manifest.
pub const APP_MANIFEST: &str = "psibase.json";
/// The sub-folder of an app folder that holds its pages.
pub const APP_PAGES: &str = "site";
/// The names at the top of an app folder that are served from there, as
/// they are: the code by where it runs, the store's listing, the manifest,
/// the profile and the terms of service. Any other path of the app's site is a page, found
/// under `APP_PAGES`; so no page can answer for one of these.
pub const APP_RESERVED: &[&str] = &[
    "server",
    "client",
    "cli",
    "appstore",
    APP_MANIFEST,
    "profile.json",
    APP_TERMS,
];
/// The app's terms of service, at the top of its folder.
pub const APP_TERMS: &str = "terms-of-service.md";

/// A NAME AS IT IS WRITTEN INTO AN ADDRESS: of a file or a folder, or the
/// text of an account. Every byte that is not unreserved in a URL (`A-Z
/// a-z 0-9 - . _ ~`) is `%XX`. A name may have any character but `/` and
/// the control characters ([`name_fault`]), and the text of an account
/// whose name is hashed begins with `#` (gofractally/psibase#2718):
/// written as it is, `#` begins the address's fragment and a browser
/// sends none of what follows, `?` begins its query, and `%` is read as
/// the start of an escape. The page writes the same
/// (`ui/src/lib/words.ts`, `inAddress`); one file holds both to it
/// (`vectors/address-names.json`).
pub fn in_address(name: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
    }
    out
}

/// A path's names as an address has them: `/` and each name by
/// [`in_address`], with `/` between; no names: `/`.
pub fn path_in_address(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|name| in_address(name)).collect();
    format!("/{}", names.join("/"))
}

/// A path's names. `""` and `"/"` are the top folder: no names.
pub fn split_path(path: &str) -> Result<Vec<&str>, &'static str> {
    let names: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if names.len() > MAX_DEPTH {
        return Err("a path has at most 16 names");
    }
    for name in &names {
        if let Some(fault) = name_fault(name) {
            return Err(fault);
        }
    }
    Ok(names)
}

/// THE CONTENT-SECURITY-POLICY OF ONE REPLY OF A SITE (SITES.md,
/// "Settings"). The one copy of the rule: the store's query service
/// (`query-service/src/site.rs`) and a light client
/// (`rust/node/psibrowser/light/src/site.rs`) both call it, so the header
/// a light client makes from the PROVEN folder is the header the node
/// sends.
///
/// Everything it reads is a file of the site folder, so the developer
/// states it, it changes with the site in the one write that changes it,
/// and the folder's id (what the event of the publish proves: the
/// file store's `SiteSet`) covers it:
///
/// - `_csp`: the policy of the site, as before. One line of text.
/// - `_csp-paths`: the policies of single paths, where they differ from
///   the site's: a JSON object, path to policy. What `sites` calls
///   `setCsp(path, csp)`, where `_csp` is its `setCsp("*", csp)`.
///
///   ```text
///   { "/frame.html": "default-src 'none';frame-ancestors {{root}} *.{{root}};",
///     "/docs/":      "default-src 'self';" }
///   ```
///
///   A key that ends in `/` is every path under it; any other key is
///   that one path. THE PATH IS THAT OF THE FILE SENT, in the site: `/`
///   is `/index.html`, a folder's address is its `index.html`, and the
///   page a single-page site sends for a path that names nothing is
///   `/index.html` (as `sites`, whose policy is the stored file's).
///
/// Which applies: the path's own entry; else the longest `…/` entry it is
/// under; else `_csp`; else the default (`sites`' default, word for word).
///
/// A `_csp-paths` THAT CANNOT BE READ CLOSES THE SITE: every reply gets
/// [`UNREADABLE`] (nothing loads, nothing frames it). The file exists
/// because some page needs a policy of its own; falling back to the
/// site's would quietly give that page a policy its developer did not
/// choose for it.
pub mod site_policy {
    pub const SITE_FILE: &str = "_csp";
    pub const PATHS_FILE: &str = "_csp-paths";
    /// A `_csp` longer than this is not used (as before).
    pub const MAX_SITE: u64 = 4096;
    /// A `_csp-paths` longer than this is not read (and so closes the site).
    pub const MAX_PATHS: u64 = 65_536;
    /// What every reply of a site carries whose `_csp-paths` cannot be read.
    pub const UNREADABLE: &str =
        "default-src 'none';frame-ancestors 'none';base-uri 'none';form-action 'none';";

    /// Whether `text` can be a header's value: printable, on one line.
    pub fn usable(text: &str) -> bool {
        !text.is_empty() && text.chars().all(|c| c == ' ' || c.is_ascii_graphic())
    }

    /// The site's policy from the bytes of its `_csp`, if they are one.
    pub fn site(bytes: &[u8]) -> Option<String> {
        let text = std::str::from_utf8(bytes).ok()?.trim();
        usable(text).then(|| text.to_string())
    }

    /// The policies of single paths, as read from `_csp-paths`.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Paths(std::collections::BTreeMap<String, String>);

    impl Paths {
        /// None: not a JSON object of path to policy, each path beginning
        /// with `/` and each policy a usable header value.
        pub fn read(bytes: &[u8]) -> Option<Paths> {
            let map: std::collections::BTreeMap<String, String> =
                serde_json::from_slice(bytes).ok()?;
            map.iter()
                .all(|(path, policy)| path.starts_with('/') && usable(policy.trim()))
                .then(|| {
                    Paths(
                        map.into_iter()
                            .map(|(path, policy)| (path, policy.trim().to_string()))
                            .collect(),
                    )
                })
        }

        /// The entry for the file at `path` (which begins with `/`).
        pub fn of(&self, path: &str) -> Option<&str> {
            if let Some(policy) = self.0.get(path).filter(|_| !path.ends_with('/')) {
                return Some(policy);
            }
            self.0
                .iter()
                .filter(|(prefix, _)| prefix.ends_with('/') && path.starts_with(prefix.as_str()))
                .max_by_key(|(prefix, _)| prefix.len())
                .map(|(_, policy)| policy.as_str())
        }
    }

    /// The policy of the reply that sends the site's file at `path`, with
    /// `{{root}}` still in it. `paths`: `None` where the site has no
    /// `_csp-paths`; `Some(None)` where it has one that cannot be read.
    /// `site`: the same of `_csp`. EITHER FILE, THERE AND NOT USABLE,
    /// CLOSES THE SITE ([`UNREADABLE`]): a developer who wrote a policy
    /// is never quietly given the default in its place.
    pub fn of(
        path: &str,
        paths: Option<Option<&Paths>>,
        site: Option<Option<&str>>,
        default: &str,
    ) -> String {
        let site = match site {
            Some(None) => return UNREADABLE.to_string(),
            Some(Some(site)) => Some(site),
            None => None,
        };
        match paths {
            Some(None) => UNREADABLE.to_string(),
            Some(Some(paths)) => paths.of(path).or(site).unwrap_or(default).to_string(),
            None => site.unwrap_or(default).to_string(),
        }
    }

    /// THE PATH OF A FILE IN ITS SITE, as a policy's key names it and as a
    /// redirect names it: `/` and the names, each once. Made from the
    /// NAMES a request's path was split into, never from the path as it
    /// was written: `//frame.html`, `/frame.html/` and `/%2Fframe.html`
    /// all find the file `frame.html`, and all must get the policy of
    /// `/frame.html` (and a redirect to `//assets/` would name a host).
    pub fn sent_path(names: &[&str]) -> String {
        format!("/{}", names.join("/"))
    }

    /// WHERE A FOLDER'S ADDRESS WITHOUT ITS LAST `/` IS SENT ON TO (the
    /// `Location` of the redirect): the folder's names, each written as
    /// an address has it (`path_in_address`, of this file), a `/` after them,
    /// and the query as it came. From the NAMES, as [`sent_path`] is
    /// (`//assets/` would name a host); and ESCAPED, as `sent_path` is
    /// not: the names are the decoded ones, and a folder `#box` sent on to
    /// `/#box/` is the site's first page and a fragment.
    pub fn folder_address(names: &[&str], query: Option<&str>) -> String {
        let folder = if names.is_empty() {
            "/".to_string()
        } else {
            format!("{}/", super::path_in_address(names))
        };
        match query {
            Some(query) => format!("{folder}?{query}"),
            None => folder,
        }
    }

    /// Kept by a browser and used again without asking.
    pub const KEEP_FOREVER: &str = "max-age=31536000, immutable";
    /// Kept, and asked about each time.
    pub const REVALIDATE: &str = "no-cache";

    /// Whether a file's name says what it holds, as a bundler writes it:
    /// under an `assets` folder, and before its extension a `-` or `.` and
    /// eight characters of the base64url alphabet with a digit or a
    /// capital among them (`index-B7hKq2Lx.js`). THE SAME RULE as
    /// `hasHashedName` in `packages/user/Sites/src/Sites.cpp`.
    pub fn has_hashed_name(path: &str) -> bool {
        if !path.contains("/assets/") {
            return false;
        }
        let name = path.rsplit('/').next().unwrap_or("");
        let Some((stem, _)) = name.rsplit_once('.') else {
            return false;
        };
        let stem = stem.as_bytes();
        if stem.len() < 10 {
            return false;
        }
        let separator = stem[stem.len() - 9];
        if separator != b'-' && separator != b'.' {
            return false;
        }
        let hash = &stem[stem.len() - 8..];
        hash.iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
            && hash
                .iter()
                .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
    }

    /// Whether the address of a request names the content it is answered
    /// with, so that the answer can be kept without asking again: a
    /// hashed name, for the file stored under that very name (`own_name`;
    /// never the page sent in place of a path that names nothing), or
    /// `?v=<the file's id>` (its ETag). `sent`: the file's path in the
    /// site ([`sent_path`]).
    ///
    /// `?v=` DOES NOT COUNT FOR A DOCUMENT (a file sent as `text/html`).
    /// The id is public, and a page may be framed by any app its policy
    /// lets frame it: an app that framed `frame.html?v=<id>` would keep
    /// its visitors on that copy of the page for a year after it was
    /// replaced. (`sites` has the same `?v=` rule without this exception:
    /// that half is its owners'.)
    ///
    /// A HASHED NAME COUNTS ONLY IF THE SITE'S BUILD LISTED IT (`listed`,
    /// asked only for a name of that shape: the site's `_immutable.txt`,
    /// gofractally/psibase#2315). The shape alone does not say a file is
    /// never replaced under its name: `assets/photo-20240101.jpg` has it.
    pub fn names_content(
        query: Option<&str>,
        sent: &str,
        id: &str,
        own_name: bool,
        listed: impl FnOnce() -> bool,
    ) -> bool {
        let document = super::content_type_of(sent.rsplit('/').next().unwrap_or("")) == "text/html";
        let versioned = !document
            && query.is_some_and(|query| {
                query.split('&').any(|part| {
                    part.strip_prefix("v=")
                        .is_some_and(|v| v.eq_ignore_ascii_case(id))
                })
            });
        versioned || (own_name && has_hashed_name(sent) && listed())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// THE FAULT THIS CATCHES: the redirect of a folder's address
        /// without its last `/` wrote the DECODED names into `Location`,
        /// so `/%23box` was sent on to `/#box/` (the site's first page,
        /// and a fragment), `/a%20b` to an address with a space in it and
        /// `/100%25` to `/100%/`, which is no escape.
        #[test]
        fn a_folder_is_sent_on_to_its_address_with_each_name_escaped() {
            for (written, to) in [
                ("/docs", "/docs/"),
                ("//docs//deep", "/docs/deep/"),
                ("/#box", "/%23box/"),
                ("/to/#lahl5g6q6hxia", "/to/%23lahl5g6q6hxia/"),
                ("/a b", "/a%20b/"),
                ("/100%", "/100%25/"),
                ("/what?/in", "/what%3F/in/"),
            ] {
                assert_eq!(folder_address(&crate_split(written), None), to, "{written}");
            }
            // The query is sent on as it came; the site itself is `/`.
            assert_eq!(
                folder_address(&crate_split("/#box"), Some("a=1&b=%23")),
                "/%23box/?a=1&b=%23"
            );
            assert_eq!(folder_address(&[], None), "/");
            assert_eq!(folder_address(&[], Some("a=1")), "/?a=1");
        }

        #[test]
        fn a_files_path_is_of_its_names_and_a_csp_that_cannot_be_used_closes_the_site() {
            // (`split_path` drops empty names: every spelling of a path is one list of names.)
            for written in [
                "/frame.html",
                "//frame.html",
                "/frame.html/",
                "///frame.html//",
            ] {
                assert_eq!(sent_path(&crate_split(written)), "/frame.html", "{written}");
            }
            assert_eq!(sent_path(&crate_split("//docs//a.html")), "/docs/a.html");
            assert_eq!(sent_path(&[]), "/");
            let paths = Paths::read(br#"{ "/frame.html": "A" }"#).unwrap();
            // `_csp` there and not usable: closed, whatever else the site has.
            assert_eq!(
                of("/frame.html", Some(Some(&paths)), Some(None), "DEFAULT"),
                UNREADABLE
            );
            assert_eq!(of("/index.html", None, Some(None), "DEFAULT"), UNREADABLE);
            assert_eq!(of("/index.html", None, None, "DEFAULT"), "DEFAULT");
        }

        fn crate_split(path: &str) -> Vec<&str> {
            super::super::split_path(path).unwrap()
        }

        #[test]
        fn an_address_that_names_its_content_is_kept_but_never_a_document_by_its_id() {
            assert!(
                has_hashed_name("/assets/index-B7hKq2Lx.js")
                    && !has_hashed_name("/js/index-B7hKq2Lx.js")
                    && !has_hashed_name("/assets/lowercase-abcdefgh.js")
            );
            assert!(names_content(
                None,
                "/assets/index-B7hKq2Lx.js",
                "id",
                true,
                || true
            ));
            // A hashed name the site's build did not list is asked about each time; and the list is
            // not read for a name without the shape.
            assert!(!names_content(
                None,
                "/assets/index-B7hKq2Lx.js",
                "id",
                true,
                || false
            ));
            assert!(!names_content(None, "/js/app.js", "id", true, || panic!(
                "the list was read"
            )));
            assert!(
                !names_content(None, "/assets/index-B7hKq2Lx.js", "id", false, || true),
                "the page sent in place of a path that names nothing"
            );
            assert!(
                names_content(Some("v=ID"), "/module.wasm", "id", true, || true)
                    && names_content(Some("a=1&v=id"), "/app.js", "id", true, || true)
            );
            assert!(!names_content(
                Some("v=other"),
                "/app.js",
                "id",
                true,
                || true
            ));
            // A document is never kept by `?v=`: not by its own name, not as an index page, not as the single page.
            for sent in ["/frame.html", "/index.html", "/docs/index.html", "/old.htm"] {
                assert!(
                    !names_content(Some("v=id"), sent, "id", true, || true),
                    "{sent}"
                );
            }
        }

        #[test]
        fn a_paths_own_policy_then_the_folders_then_the_sites_then_the_default() {
            let paths = Paths::read(br#"{ "/frame.html": "A", "/docs/": "B", "/docs/api/": " C ", "/docs/api/x.html": "D" }"#).unwrap();
            let of = |path: &str| of(path, Some(Some(&paths)), Some(Some("S")), "DEFAULT");
            assert_eq!(of("/frame.html"), "A");
            assert_eq!(of("/docs/index.html"), "B");
            assert_eq!(of("/docs/api/y.html"), "C");
            assert_eq!(of("/docs/api/x.html"), "D");
            assert_eq!(of("/index.html"), "S");
            // A folder's entry is not a file's: `/docs` is no path under `/docs/`.
            assert_eq!(of("/docs"), "S");
            assert_eq!(
                super::of("/index.html", Some(Some(&paths)), None, "DEFAULT"),
                "DEFAULT"
            );
            assert_eq!(
                super::of("/frame.html", None, Some(Some("S")), "DEFAULT"),
                "S"
            );
            assert_eq!(super::of("/frame.html", None, None, "DEFAULT"), "DEFAULT");
        }

        #[test]
        fn a_file_that_cannot_be_read_closes_the_site() {
            for bad in [
                &b"not json"[..],
                br#"["/a"]"#,
                br#"{ "a.html": "x" }"#,
                br#"{ "/a.html": "two\nlines" }"#,
                br#"{ "/a.html": "" }"#,
                br#"{ "/a.html": 3 }"#,
            ] {
                assert!(
                    Paths::read(bad).is_none(),
                    "{}",
                    String::from_utf8_lossy(bad)
                );
            }
            assert_eq!(
                of("/anything", Some(None), Some(Some("S")), "DEFAULT"),
                UNREADABLE
            );
            assert!(Paths::read(b"{}").is_some());
        }

        #[test]
        fn the_sites_policy_is_one_usable_line() {
            assert_eq!(
                site(b" default-src 'self'; \n").as_deref(),
                Some("default-src 'self';")
            );
            assert!(site(b"a\nb").is_none() && site(b"").is_none() && site(&[0xff]).is_none());
        }
    }
}

/// THE PATHS OF A SINGLE-PAGE SITE THAT ARE ITS APP'S TO ROUTE WHATEVER
/// THEIR ENDING (SITES.md, "Settings"; gofractally/psibase#2740). The one
/// copy of the rule, and THE ONE READER of the file: the store's query
/// service (`query-service/src/site.rs`) asks it what a site lists, and
/// whoever else must know whether a site's file is good asks it too,
/// never a rule of their own.
///
/// In single-page mode (`_spa`) a path that names no file is answered
/// with the site's `index.html` only if its last name has no ending: a
/// name with a `.` is taken for a file's, and a file that is not there is
/// "Not found". A site whose app has places that end like a file
/// (`/@auth-multi/new.html`, in the dock's address) says so in `_routes`,
/// a file of its folder like the other settings:
///
/// ```text
/// /@
/// /docs/v1.2/
/// ```
///
/// One prefix a line. A path that names no file and BEGINS WITH A LINE is
/// the app's to route, whatever its last name's ending.
///
/// THE MATCH IS OF THE CHARACTERS, AS WRITTEN: the path as the site has it
/// (`/` and its names, each once, percent-decoded: [`site_policy::sent_path`])
/// begins with the line. A name is no boundary: `/@` is `/@app/new.html`,
/// `/@app/a/b.js` and `/@x.js`, and `/docs` is `/docs.html` too. Who means
/// what is under a folder writes its `/` (`/docs/`).
///
/// THE FILE IS USED WHOLE OR NOT AT ALL ([`site_routes::read`]). Good: at
/// most 4096 bytes ([`site_routes::MAX_BYTES`]), at most 32 lines that are
/// not empty ([`site_routes::MAX_PREFIXES`]), each of them a prefix (it
/// begins with `/`, and a path of a site can begin with it:
/// [`site_routes::prefix_fault`]). Any other file lists NOTHING: the site
/// is answered exactly as one without the file. Never the lines that are
/// good, never the first 32. (Not a closed site, as with a policy that
/// cannot be read: there closing is the safe side; here the safe side is
/// the "Not found" the path had before.)
pub mod site_routes {
    pub const ROUTES_FILE: &str = "_routes";
    /// A `_routes` longer than this lists nothing.
    pub const MAX_BYTES: usize = 4096;
    /// A `_routes` of more prefixes (lines that are not empty) lists nothing.
    pub const MAX_PREFIXES: usize = 32;

    /// Why a `_routes` lists nothing. Lines are counted from 1, the empty
    /// ones too, as an editor numbers them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Fault {
        /// The file's length in bytes, over [`MAX_BYTES`].
        TooLong(usize),
        /// The line of the first prefix over [`MAX_PREFIXES`].
        TooMany(usize),
        /// A line that is not empty and is no prefix, and why.
        NoPrefix(usize, &'static str),
    }

    impl std::fmt::Display for Fault {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Fault::TooLong(bytes) => {
                    write!(f, "it is {bytes} bytes, and at most {MAX_BYTES} are read")
                }
                Fault::TooMany(line) => write!(
                    f,
                    "line {line} is one prefix more than the {MAX_PREFIXES} it may list"
                ),
                Fault::NoPrefix(line, why) => write!(f, "line {line} is no prefix: {why}"),
            }
        }
    }

    /// Why no path of a site begins with `line`; none: one can. It begins
    /// with `/`; each name in it that is whole (a `/` follows it) is a name
    /// a path can have ([`super::name_fault`]: so no `//`, no `.` or `..`),
    /// and what follows the last `/` is how a name can begin (nothing, or
    /// at most 255 bytes without a control character); and the path it
    /// begins has at most 16 names ([`super::MAX_DEPTH`]), the one after
    /// its last `/` among them.
    pub fn prefix_fault(line: &str) -> Option<&'static str> {
        let Some(rest) = line.strip_prefix('/') else {
            return Some("it does not begin with /");
        };
        let mut names: Vec<&str> = rest.split('/').collect();
        let begun = names.pop().unwrap_or("");
        if let Some(fault) = names.iter().find_map(|name| super::name_fault(name)) {
            return Some(fault);
        }
        if begun.len() > super::NAME_MAX || begun.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Some("a name is at most 255 bytes and has no control character");
        }
        if names.len() >= super::MAX_DEPTH {
            return Some("a path has at most 16 names");
        }
        None
    }

    /// What a good `_routes` lists.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Routes(Vec<String>);

    /// THE ONE VERDICT on the bytes of a `_routes`: what it lists, or why
    /// it lists nothing. A line ends at `\n`; one `\r` before it is not of
    /// the line; an empty line is skipped.
    pub fn read(bytes: &[u8]) -> Result<Routes, Fault> {
        if bytes.len() > MAX_BYTES {
            return Err(Fault::TooLong(bytes.len()));
        }
        let mut prefixes = Vec::new();
        for (at, line) in bytes.split(|b| *b == b'\n').enumerate() {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            let Ok(line) = std::str::from_utf8(line) else {
                return Err(Fault::NoPrefix(at + 1, "it is not text (UTF-8)"));
            };
            if let Some(why) = prefix_fault(line) {
                return Err(Fault::NoPrefix(at + 1, why));
            }
            if prefixes.len() == MAX_PREFIXES {
                return Err(Fault::TooMany(at + 1));
            }
            prefixes.push(line.to_string());
        }
        Ok(Routes(prefixes))
    }

    impl Routes {
        /// Whether `path` is the app's to route: it begins with a listed
        /// prefix. `path`: as the site has it ([`super::site_policy::sent_path`]).
        pub fn covers(&self, path: &str) -> bool {
            self.0
                .iter()
                .any(|prefix| path.starts_with(prefix.as_str()))
        }

        pub fn prefixes(&self) -> &[String] {
            &self.0
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A line of `n` bytes with its `\n`: a prefix.
        fn line(n: usize) -> String {
            format!("/{}\n", "f".repeat(n - 2))
        }

        fn listed(text: &str) -> Vec<String> {
            read(text.as_bytes()).unwrap().prefixes().to_vec()
        }

        #[test]
        fn a_good_file_lists_its_lines_and_a_path_that_begins_with_one_is_a_route() {
            assert_eq!(listed("/@\n/docs/v1.2/\n"), ["/@", "/docs/v1.2/"]);
            // (No `\n` after the last line; `\r\n`; empty lines.)
            assert_eq!(listed("/@"), ["/@"]);
            assert_eq!(listed("\r\n/@\r\n\n\n/a b/\r\n"), ["/@", "/a b/"]);
            // (A file of nothing is good and lists nothing.)
            assert_eq!(listed(""), Vec::<String>::new());
            assert_eq!(listed("\n\r\n"), Vec::<String>::new());

            let routes = read(b"/@\n/docs/v1.2\n/files/\n").unwrap();
            // AS WRITTEN: a name is no boundary.
            for path in [
                "/@app/new.html",
                "/@app/a/b.js",
                "/@x.js",
                "/@",
                "/docs/v1.2",
                "/docs/v1.2/a.css",
                "/docs/v1.25.html",
                "/files/a.txt",
            ] {
                assert!(routes.covers(path), "{path}");
            }
            for path in [
                "/assets/x.js",
                "/",
                "/x/@app/new.html",
                "/a@.js",
                "/docs/v1.1",
                "/docs/v1.js",
                "/Docs/v1.2",
                // (A line that ends in `/` is what is under the folder, not its own name.)
                "/files",
                "/files.txt",
            ] {
                assert!(!routes.covers(path), "{path}");
            }
            assert!(read(b"/\n").unwrap().covers("/any/thing.js"));
            assert!(!read(b"").unwrap().covers("/any/thing.js"));
        }

        #[test]
        fn a_file_over_either_cap_lists_nothing_and_one_at_the_cap_lists_all_of_it() {
            // BYTES. 32 prefixes in exactly 4096 bytes: good, all 32.
            let full = format!("{}{}/@\n", line(132).repeat(30), line(133));
            assert_eq!(full.len(), MAX_BYTES);
            assert_eq!(listed(&full).len(), MAX_PREFIXES);
            assert!(read(full.as_bytes()).unwrap().covers("/@app/new.html"));
            // One byte more (the same lines): nothing.
            let over = format!("{}{}/@\n", line(132).repeat(30), line(134));
            assert_eq!(over.len(), MAX_BYTES + 1);
            assert_eq!(read(over.as_bytes()), Err(Fault::TooLong(4097)));
            // (Whatever the bytes are: an empty line more is a byte more.)
            assert_eq!(
                read(format!("{full}\n").as_bytes()),
                Err(Fault::TooLong(4097))
            );

            // PREFIXES. 32: good. 33: nothing, not the first 32.
            let most = "/f\n".repeat(MAX_PREFIXES);
            assert_eq!(listed(&most).len(), 32);
            assert_eq!(
                read(format!("{most}/@\n").as_bytes()),
                Err(Fault::TooMany(33))
            );
            // (Empty lines are not prefixes: they are counted as lines, for the report, and no more.)
            assert_eq!(listed(&format!("\n\n{most}\n\n")).len(), 32);
            assert_eq!(
                read(format!("\n\n{most}\n/@\n").as_bytes()),
                Err(Fault::TooMany(36))
            );
        }

        #[test]
        fn one_line_that_is_no_prefix_and_the_file_lists_nothing() {
            for (text, fault) in [
                (
                    "/@\nassets\n/docs/\n",
                    Fault::NoPrefix(2, "it does not begin with /"),
                ),
                ("/@\n\n @\n", Fault::NoPrefix(3, "it does not begin with /")),
                ("@\n", Fault::NoPrefix(1, "it does not begin with /")),
                // (No path of a site begins so: its names are each once, none is `.` or `..`.)
                (
                    "/@\n//docs\n",
                    Fault::NoPrefix(2, "a name is 1 to 255 bytes"),
                ),
                ("/a/../b\n", Fault::NoPrefix(1, "a name is not . or ..")),
                ("/a/./\n", Fault::NoPrefix(1, "a name is not . or ..")),
                (
                    "/@\n/a\tb/c\n",
                    Fault::NoPrefix(2, "a name has no / and no control character"),
                ),
                (
                    "/@\n/a\tb\n",
                    Fault::NoPrefix(
                        2,
                        "a name is at most 255 bytes and has no control character",
                    ),
                ),
                (
                    "/@\r\r\n",
                    Fault::NoPrefix(
                        1,
                        "a name is at most 255 bytes and has no control character",
                    ),
                ),
            ] {
                assert_eq!(read(text.as_bytes()), Err(fault), "{text:?}");
            }
            assert_eq!(
                read(b"/@\n/\xff\n"),
                Err(Fault::NoPrefix(2, "it is not text (UTF-8)"))
            );
            // A name's length, and the names of a path: both sides (the good side: below).
            assert!(read(format!("/{}/\n", "n".repeat(255)).as_bytes()).is_ok());
            assert!(read(format!("/{}\n", "n".repeat(255)).as_bytes()).is_ok());
            assert_eq!(
                read(format!("/{}/\n", "n".repeat(256)).as_bytes()),
                Err(Fault::NoPrefix(1, "a name is 1 to 255 bytes"))
            );
            assert_eq!(
                read(format!("/{}\n", "n".repeat(256)).as_bytes()),
                Err(Fault::NoPrefix(
                    1,
                    "a name is at most 255 bytes and has no control character"
                ))
            );
            let deep = "/n".repeat(15);
            for bad in [format!("{deep}/n/\n"), format!("{deep}/n/n\n")] {
                assert_eq!(
                    read(bad.as_bytes()),
                    Err(Fault::NoPrefix(1, "a path has at most 16 names")),
                    "{bad}"
                );
            }
            // WHAT IS GOOD BEGINS A PATH OF A SITE: with a letter more it is a path `split_path` takes, and
            // that path, as the site has it, is under the line.
            let longest = format!("/{}", "n".repeat(254));
            for good in [
                "/",
                "/@",
                "/.",
                "/..",
                "/.well-known/",
                "/a b/c d",
                "/docs/v1.2",
                &format!("{deep}/"),
                &format!("{deep}/n"),
                &format!("{longest}/"),
                &longest,
            ] {
                assert_eq!(listed(&format!("{good}\n")), [good]);
                let path = format!("{good}x");
                let names =
                    super::super::split_path(&path).unwrap_or_else(|why| panic!("{good}: {why}"));
                let routes = read(good.as_bytes()).unwrap();
                assert!(
                    routes.covers(&super::super::site_policy::sent_path(&names)),
                    "{good}"
                );
            }
        }

        #[test]
        fn a_fault_says_the_line_and_why() {
            assert_eq!(
                Fault::TooLong(4097).to_string(),
                "it is 4097 bytes, and at most 4096 are read"
            );
            assert_eq!(
                Fault::TooMany(36).to_string(),
                "line 36 is one prefix more than the 32 it may list"
            );
            assert_eq!(
                read(b"/@\nassets\n").unwrap_err().to_string(),
                "line 2 is no prefix: it does not begin with /"
            );
        }
    }
}

/// Compressed storage (gofractally/psibase#2430): THE UPLOADER compresses
/// a whole file with Brotli before it is cut into chunks, and what is
/// stored, hashed, named by a content id and billed is the compressed
/// bytes. The chain never decompresses and takes no id on trust: the id of
/// a compressed file is the id of its stored bytes, checked chunk by chunk
/// like any other. Whoever reads the file by its NAME is told
/// `Content-Encoding: br` and decodes; by its id, they get the stored
/// bytes as they are.
///
/// This module is the uploader's side, and the one copy of the rule of
/// what is compressed.
pub mod compress {
    use std::io::Write as _;

    /// Names with these endings are stored as they are: their content is
    /// compressed already, and stored raw a byte range of the file is a
    /// byte range of what is stored (media seeking, resumed downloads).
    pub const NOT_COMPRESSED: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "avif", "mp3", "mp4", "m4v", "webm", "mov", "ogg",
        "opus", "m4a", "flac", "zip", "gz", "br", "zst", "woff", "woff2", "pdf",
    ];
    /// A site's settings (SITES.md) are read by the query service itself,
    /// which does not decompress: stored as they are.
    pub const READ_BY_THE_SERVICE: &[&str] = &[
        "_spa",
        "_csp",
        super::site_policy::PATHS_FILE,
        "_immutable.txt",
        super::site_routes::ROUTES_FILE,
    ];
    /// A file is stored compressed only if that saves at least this much
    /// of it, in percent.
    pub const LEAST_SAVING: u64 = 5;
    /// Brotli's best quality: for a package's site, compressed once where
    /// the package is built.
    pub const BEST: u32 = 11;
    /// The quality of an upload a person waits for (the Files page, `clpsi
    /// ipfs upload`): compressed inside the client plugin, where quality
    /// 11 takes many times longer (FORMAT.md has the measurements).
    pub const INTERACTIVE: u32 = 9;
    /// The window, as a power of two: 4 MiB, Brotli's default and what
    /// every decoder takes.
    pub const WINDOW: u32 = 22;

    /// Whether a file of this name is a candidate at all (its ending is
    /// not in [`NOT_COMPRESSED`], whatever its case, and it is not one of
    /// the settings the service reads).
    pub fn candidate(name: &str) -> bool {
        let name = name.rsplit('/').next().unwrap_or(name);
        if READ_BY_THE_SERVICE.contains(&name) {
            return false;
        }
        match name.rsplit_once('.') {
            Some((_, ending)) => !NOT_COMPRESSED.contains(&ending.to_ascii_lowercase().as_str()),
            None => true,
        }
    }

    /// Whether `compressed` bytes in place of `raw` save at least
    /// [`LEAST_SAVING`] percent.
    pub fn worth(raw: u64, compressed: u64) -> bool {
        (compressed as u128) * 100 <= (raw as u128) * (100 - LEAST_SAVING) as u128
    }

    /// A file being compressed, piece by piece. The result depends only on
    /// the bytes and the quality, not on how they were cut into pieces:
    /// the same file gives the same stored bytes, and so the same id.
    pub struct Compressor(brotli::CompressorWriter<Vec<u8>>);

    impl Compressor {
        pub fn new(quality: u32) -> Compressor {
            Compressor(brotli::CompressorWriter::new(
                Vec::new(),
                1 << 16,
                quality,
                WINDOW,
            ))
        }
        pub fn write(&mut self, bytes: &[u8]) {
            self.0
                .write_all(bytes)
                .expect("writing to memory does not fail");
        }
        /// The compressed bytes so far that are not needed to go on.
        pub fn len(&self) -> usize {
            self.0.get_ref().len()
        }
        pub fn is_empty(&self) -> bool {
            self.len() == 0
        }
        /// The whole Brotli stream.
        pub fn finish(self) -> Vec<u8> {
            self.0.into_inner()
        }
    }

    /// The Brotli stream of `bytes`.
    pub fn compress(bytes: &[u8], quality: u32) -> Vec<u8> {
        let mut compressor = Compressor::new(quality);
        compressor.write(bytes);
        compressor.finish()
    }

    /// The bytes to store for a file of this name in place of its own, if
    /// it is to be stored compressed: it is a candidate, and compression
    /// saves at least 5%. None: it is stored as it is.
    pub fn stored_form(name: &str, bytes: &[u8], quality: u32) -> Option<Vec<u8>> {
        if !candidate(name) || bytes.is_empty() {
            return None;
        }
        Some(compress(bytes, quality))
            .filter(|compressed| worth(bytes.len() as u64, compressed.len() as u64))
    }

    /// A Brotli stream being read back, piece by piece (a download kept
    /// chunk by chunk).
    pub struct Decompressor(brotli::DecompressorWriter<Vec<u8>>);

    impl Decompressor {
        pub fn new() -> Decompressor {
            Decompressor(brotli::DecompressorWriter::new(Vec::new(), 1 << 16))
        }
        /// The file's next bytes, from the stream's next bytes. Err: it is
        /// not a Brotli stream.
        pub fn write(&mut self, bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
            self.0
                .write_all(bytes)
                .map_err(|_| "the stored bytes are not a Brotli stream")?;
            Ok(std::mem::take(self.0.get_mut()))
        }
        /// After the last piece: the bytes that were still to come. Err:
        /// the stream ends before the file does.
        pub fn finish(mut self) -> Result<Vec<u8>, &'static str> {
            self.0
                .close()
                .map_err(|_| "the stored bytes end before the Brotli stream does")?;
            Ok(std::mem::take(self.0.get_mut()))
        }
    }

    impl Default for Decompressor {
        fn default() -> Self {
            Self::new()
        }
    }

    /// Why a stored stream was not decoded.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum NotDecoded {
        /// The file is of more than the bytes allowed.
        TooLarge,
        /// The stored bytes are not a (whole) Brotli stream.
        NotBrotli,
    }

    /// Takes the decoder's output up to `most` bytes and refuses the rest:
    /// the decoder hands it over a buffer at a time, so a small stream of
    /// a very large file never has more than `most` and one buffer of it
    /// in memory. (Counting what `Decompressor::write` returns is not
    /// that: one piece of stream can be of the whole file.)
    struct Capped {
        out: Vec<u8>,
        most: usize,
        over: bool,
    }

    impl std::io::Write for Capped {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.out.len() + bytes.len() > self.most {
                self.over = true;
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "more than the bytes allowed",
                ));
            }
            self.out.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The file a Brotli stream is of, if it is of at most `most` bytes.
    /// Decoding STOPS at `most`.
    pub fn decompress_up_to(stored: &[u8], most: usize) -> Result<Vec<u8>, NotDecoded> {
        let mut decoder = brotli::DecompressorWriter::new(
            Capped {
                out: Vec::new(),
                most,
                over: false,
            },
            1 << 16,
        );
        let why = |decoder: &mut brotli::DecompressorWriter<Capped>| {
            if decoder.get_mut().over {
                NotDecoded::TooLarge
            } else {
                NotDecoded::NotBrotli
            }
        };
        if decoder.write_all(stored).is_err() {
            return Err(why(&mut decoder));
        }
        if decoder.close().is_err() {
            return Err(why(&mut decoder));
        }
        Ok(std::mem::take(&mut decoder.get_mut().out))
    }

    /// The file a Brotli stream is of. None: it is not one, or the file
    /// would be more than `most` bytes.
    pub fn decompress(stored: &[u8], most: usize) -> Option<Vec<u8>> {
        decompress_up_to(stored, most).ok()
    }

    /// Whether a request's `Accept-Encoding` takes Brotli: `br` or `*` is
    /// named and not refused (`;q=0`).
    pub fn accepts_br(accept_encoding: &str) -> bool {
        let mut any = None;
        for part in accept_encoding.split(',') {
            let mut words = part.split(';').map(str::trim);
            let coding = words.next().unwrap_or("").to_ascii_lowercase();
            let refused = words.any(|word| {
                let word = word.to_ascii_lowercase();
                word.strip_prefix("q=")
                    .is_some_and(|q| q.parse::<f32>().map_or(false, |q| q == 0.0))
            });
            match coding.as_str() {
                "br" => return !refused,
                "*" => any = Some(!refused),
                _ => {}
            }
        }
        any.unwrap_or(false)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Text that compresses, and is not all one byte.
        fn text(size: usize) -> Vec<u8> {
            let mut out = Vec::with_capacity(size + 64);
            let mut i = 0u32;
            while out.len() < size {
                out.extend_from_slice(
                    format!(
                        "export const value{i} = compute({}, \"{}\");\n",
                        i.wrapping_mul(2654435761) % 977,
                        i % 13
                    )
                    .as_bytes(),
                );
                i += 1;
            }
            out.truncate(size);
            out
        }

        #[test]
        fn what_is_compressed_already_is_stored_as_it_is() {
            for ending in NOT_COMPRESSED {
                assert!(!candidate(&format!("a.{ending}")), "{ending}");
                assert!(
                    !candidate(&format!("site/media/A.{}", ending.to_uppercase())),
                    "{ending}"
                );
            }
            assert_eq!(NOT_COMPRESSED.len(), 22);
            for name in [
                "index.html",
                "app.js",
                "site.css",
                "client/client-plugin.wasm",
                "data.json",
                "draw.svg",
                "notes.txt",
                "README",
                "font.ttf",
                "a.tar",
                "icon.ico",
                "song.wav",
            ] {
                assert!(candidate(name), "{name}");
            }
            // The settings of a site are read by the service, which does not decompress.
            assert!(!candidate("_csp") && !candidate("/site/_spa") && candidate("_csp.txt"));
            assert!(!candidate("/site/_immutable.txt"));
            assert!(
                !candidate("_routes") && !candidate("/site/_routes") && candidate("_routes.txt")
            );
            // A candidate that does not compress is stored as it is; one that does, compressed.
            let mut seed = 0x2545_f491_4f6c_dd1du64;
            let noise: Vec<u8> = (0..100_000)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed >> 32) as u8
                })
                .collect();
            assert!(stored_form("blob.bin", &noise, BEST).is_none());
            assert!(stored_form("app.js", &text(100_000), BEST).is_some());
            assert!(
                stored_form("app.zip", &text(100_000), BEST).is_none(),
                "the name decides first"
            );
            assert!(stored_form("empty.js", b"", BEST).is_none());
        }

        #[test]
        fn a_file_is_compressed_only_if_that_saves_five_percent() {
            assert!(worth(100, 95));
            assert!(!worth(100, 96));
            assert!(worth(1_000_000, 950_000));
            assert!(!worth(1_000_000, 950_001));
            assert!(!worth(0, 1) && !worth(10, 10));
            assert!(worth(u64::MAX, u64::MAX / 2));
        }

        #[test]
        fn what_is_compressed_comes_back_as_it_was() {
            for size in [1usize, 100, 70_000, 3 * 1_048_576 + 5] {
                for quality in [INTERACTIVE, BEST] {
                    // (quality 11 on megabytes in an unoptimized build is slow: the large one once.)
                    if size > 1_000_000 && quality == BEST {
                        continue;
                    }
                    let file = text(size);
                    let stored = compress(&file, quality);
                    assert_eq!(
                        decompress(&stored, usize::MAX).as_deref(),
                        Some(&file[..]),
                        "{size} at {quality}"
                    );
                    // Piece by piece, as a download reads it: chunk by chunk.
                    let mut reader = Decompressor::new();
                    let mut back = Vec::new();
                    for piece in stored.chunks(4096) {
                        back.extend_from_slice(&reader.write(piece).unwrap());
                    }
                    back.extend_from_slice(&reader.finish().unwrap());
                    assert_eq!(back, file);
                }
            }
            let stored = compress(&text(50_000), BEST);
            assert!(
                decompress(&stored, 49_999).is_none(),
                "more than was allowed"
            );
            assert!(
                decompress(&stored[..stored.len() - 5], usize::MAX).is_none(),
                "cut short"
            );
            assert!(decompress(
                b"this is not a Brotli stream at all, it is a sentence",
                usize::MAX
            )
            .is_none());
        }

        /// What makes an identical second install upload nothing, and the
        /// same file under two names one set of chunks.
        #[test]
        fn the_same_bytes_compress_to_the_same_bytes_however_they_are_given() {
            let file = text(300_000);
            let whole = compress(&file, BEST);
            assert_eq!(compress(&file, BEST), whole);
            assert_eq!(stored_form("a.js", &file, BEST), Some(whole.clone()));
            for piece in [1usize << 20, 65_536, 4096, 4095, 1000, 7] {
                let mut compressor = Compressor::new(BEST);
                for part in file.chunks(piece) {
                    compressor.write(part);
                }
                assert_eq!(compressor.finish(), whole, "in pieces of {piece}");
            }
            assert_eq!(
                super::super::handle_of(&compress(&file, BEST)),
                super::super::handle_of(&whole)
            );
            assert_ne!(
                compress(&file, INTERACTIVE),
                whole,
                "another quality is other bytes (and another id)"
            );
        }

        #[test]
        fn a_request_says_whether_it_takes_brotli() {
            for yes in [
                "br",
                "gzip, deflate, br, zstd",
                "gzip, BR;q=0.8",
                "*",
                "gzip;q=1.0, *;q=0.5",
                "br;q=0.001",
            ] {
                assert!(accepts_br(yes), "{yes}");
            }
            for no in [
                "",
                "gzip",
                "gzip, deflate",
                "identity",
                "br;q=0",
                "br; q=0.0, gzip",
                "*;q=0",
                "brotli",
                "gzip, *;q=0",
            ] {
                assert!(!accepts_br(no), "{no}");
            }
            assert!(!accepts_br("*, br;q=0"), "br is refused by name");
        }
    }
}

/// A chunk as the store keeps it, for whoever reads the store's rows from
/// OUTSIDE the chain's services: a node that writes an image of a chain (a
/// snapshot file) and a node that loads one. WHICH two rows a chunk has,
/// the whole key of each as a database has it, what the small row says,
/// which database the bytes of a tier are in, and the check of bytes
/// against the hash that names them. The service makes the key of a
/// chunk's bytes, picks their database and checks what it is given by
/// these functions.
///
/// THE SMALL ROW IS DECLARED TWICE: here ([`stored_chunk::Row`], which a
/// node reads it by) and by the service's table of chunks (`tables::Chunk`,
/// which gives it its schema, and whose key the table makes). What holds
/// the two together: two conversions in the service's `store.rs`, which
/// do not compile unless the two have the same members by name and type;
/// the service's tests in `service/src/tests/format_row.rs`, which need
/// no chain (the table's row read here member for member, and the other
/// way round; the key the table makes against [`stored_chunk::row_key`]);
/// its test of the rows it writes on a chain; and `vectors/chunk-rows.json`.
///
/// The service's account is given as its number (the value of the
/// chain's `AccountNumber`): this crate does not depend on the chain's.
pub mod stored_chunk {
    use super::{sha256, Digest, CHUNK};

    /// The number of the service's table of chunks: a row for each chunk,
    /// its size, count and tier, under the chunk's hash.
    pub const TABLE: u16 = 1;
    /// The number under which a chunk's bytes are kept, raw, under the
    /// chunk's hash: in the service database ([`super::OBJECTIVE`]) or in
    /// the write-only database ([`super::REPLICATED`]).
    pub const DATA: u16 = 100;
    /// How long the whole key of a chunk's bytes is.
    pub const DATA_KEY_BYTES: usize = 42;

    /// The number of the database a transaction reads and writes
    /// (`service`), as the chain numbers its databases.
    pub const SERVICE_DB: u32 = 0;
    /// The number of the database a transaction writes and cannot read
    /// (`writeOnly`).
    pub const WRITE_ONLY_DB: u32 = 1;

    /// The database the bytes of a chunk of `tier` are kept in, by its
    /// number: [`WRITE_ONLY_DB`] for [`super::REPLICATED`], [`SERVICE_DB`]
    /// for [`super::OBJECTIVE`] (the store takes no other tier). The ONE
    /// place that says so: the service opens its handle on the database
    /// this names, and a node reads and writes a replicated chunk's bytes
    /// in the database this names.
    pub fn data_db(tier: u8) -> u32 {
        if tier == super::REPLICATED {
            WRITE_ONLY_DB
        } else {
            SERVICE_DB
        }
    }

    /// What is said of bytes that are more than a chunk may be.
    pub const TOO_LONG: &str = "a chunk is at most 1048576 bytes";
    /// What is said of bytes whose sha-256 is not the hash that names them.
    pub const WRONG_HASH: &str = "a chunk's bytes do not have the hash given for them";

    /// What is wrong with the LENGTH of `bytes` as a chunk: none, or
    /// [`TOO_LONG`]. The ONE rule for how long a chunk may be. [`fault`]
    /// asks it first; `put`, which is given no hash and computes the one
    /// of its bytes, asks it alone, before it hashes anything.
    pub fn length_fault(bytes: &[u8]) -> Option<&'static str> {
        (bytes.len() > CHUNK).then_some(TOO_LONG)
    }

    /// Whether `bytes` are the chunk that `hash` names: none, or what is
    /// wrong with them, in the words the store refuses them with (the
    /// length first: [`length_fault`]). The ONE check of a chunk's bytes:
    /// what `putChunks` asks of what it is given, and what a node asks of
    /// a row of chunk bytes it takes from a file or writes to one.
    pub fn fault(hash: &Digest, bytes: &[u8]) -> Option<&'static str> {
        if let Some(fault) = length_fault(bytes) {
            return Some(fault);
        }
        if sha256(bytes) != *hash {
            return Some(WRONG_HASH);
        }
        None
    }

    /// What the key of every chunk's bytes begins with, 10 bytes: the
    /// account (8 bytes, big-endian), then [`DATA`] (2 bytes, big-endian).
    pub fn data_prefix(service: u64) -> Vec<u8> {
        psio::to_key(&(service, DATA))
    }

    /// The WHOLE key of the row of a chunk's bytes, as the database of
    /// its tier has it ([`DATA_KEY_BYTES`]): [`data_prefix`], then the
    /// sha-256 of the bytes. The row's value is the bytes and nothing else.
    pub fn data_key(service: u64, hash: &Digest) -> Vec<u8> {
        let mut key = data_prefix(service);
        key.extend_from_slice(hash);
        key
    }

    /// The hash of the chunk whose bytes are kept under `key`; none when
    /// `key` is not the whole key of a chunk's bytes of `service`.
    pub fn hash_of_data_key(service: u64, key: &[u8]) -> Option<Digest> {
        key.strip_prefix(data_prefix(service).as_slice())?
            .try_into()
            .ok()
    }

    /// What the key of every chunk's small row begins with, 11 bytes: the
    /// account, then [`TABLE`] (2 bytes, big-endian), then 0 (1 byte: the
    /// table's first index, by the chunk's hash).
    pub fn row_prefix(service: u64) -> Vec<u8> {
        let mut key = psio::to_key(&(service, TABLE));
        key.push(0);
        key
    }

    /// The WHOLE key of a chunk's small row, in the service database:
    /// [`row_prefix`], then the sha-256 of the chunk's bytes.
    pub fn row_key(service: u64, hash: &Digest) -> Vec<u8> {
        let mut key = row_prefix(service);
        key.extend_from_slice(hash);
        key
    }

    /// A chunk's small row, as the service's table of chunks has it.
    ///
    /// ITS BYTES ARE PART OF THE IMAGE FORMAT: a node takes, from its own
    /// state when it writes a snapshot file and from a file when it loads
    /// one, only a row that is exactly this. A change of the row is made
    /// here and in the service's table at once (the service's tests of
    /// `tests/format_row.rs` fail otherwise), and it is a change of every
    /// node that reads images, not of the service alone.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct Row {
        /// The sha-256 of the chunk's bytes.
        pub hash: Digest,
        /// How many bytes it has.
        pub size: u32,
        /// How many nodes, folders and uploaders hold it. 0: it waits to
        /// be released; until it is, its rows are there.
        pub refs: u32,
        /// Where its bytes are: [`super::OBJECTIVE`] or [`super::REPLICATED`].
        pub tier: u8,
    }

    /// The small row whose stored value is `value`; none when `value` is
    /// not exactly one (bytes nobody vouches for: a row of a file).
    pub fn read_row(value: &[u8]) -> Option<Row> {
        let row: Row = psio::from_pssz(value).ok()?;
        (psio::to_pssz(&row) == value).then_some(row)
    }
}

/// The test inputs of `vectors/vectors.json`: byte `i` is the top byte of
/// `i * 2654435761` (mod 2^32).
pub fn pattern(size: usize) -> Vec<u8> {
    (0..size)
        .map(|i| ((i as u32).wrapping_mul(0x9e37_79b1) >> 24) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (size, content id) from `vectors/vectors.json`: kubo 0.43.2 and
    /// ipfs-unixfs-importer 17.1.1, each set up for the profile
    /// `unixfs-v1-2025` in two ways, agree on every one.
    pub const VECTORS: &[(usize, &str)] = &[
        (
            0,
            "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku",
        ),
        (
            1,
            "bafkreidogqfzz75tpkmjzjke425xqcrmpcib2p5tg44hnbirumdbpl5adu",
        ),
        (
            1000,
            "bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumfm",
        ),
        (
            1048575,
            "bafkreier2yx5dueo7mav2tptofagkmdc5pfv55jeeer76ne36uhaxstila",
        ),
        (
            1048576,
            "bafkreigkmbztslxhdw6ruljvnq6kuiz7r6bivyl7r6f2qvyo4nerxyjivm",
        ),
        (
            1048577,
            "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde",
        ),
        (
            2097152,
            "bafybeigud4d2hbjksewzbbxoiveg4w2lqr7khnjuz3bijzytkeg3ulahce",
        ),
        (
            5242881,
            "bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4",
        ),
        (
            182452224,
            "bafybeidts55gce4zcfzxee57y5lh4ol36gdcnced5w7nosx4vslo7j3n74",
        ),
        (
            182452225,
            "bafybeiah6mmh5e6vdchrzq7co35vpv6f3dqqltpgynenyurskda2ggotiq",
        ),
        (
            183500800,
            "bafybeiewzr345nx3a2b35fekul3p2jcrnh3ljbyfcf6j7b7eaw7wnwvlqe",
        ),
        (
            1073741824,
            "bafybeibq2vi6j5x77hyqdf4cxtd2lgvb7362l34oxlqqjvjtn5vcv7bvby",
        ),
        (
            1073741825,
            "bafybeictnnqhe7payl7apczmljskej2ks5bvtcbw2uf6j6snyeydxafr5i",
        ),
        (
            1074790400,
            "bafybeiglr6g7k36bgguxa2t4767oyxd5m2wbsm5u7ca5ufymvxsuqo3vmm",
        ),
    ];

    #[test]
    fn the_vectors_file_and_this_table_are_the_same() {
        let text = include_str!("../../vectors/vectors.json");
        for (size, cid) in VECTORS {
            assert!(
                text.contains(&format!("\"size\": {size},")) && text.contains(cid),
                "{size}"
            );
        }
        assert_eq!(text.matches("\"cid\"").count(), VECTORS.len());
    }

    /// The hash of chunk `k` of the pattern, whole. (Chunk k starts at
    /// byte k * 2^20: only k mod 4096 is in the pattern.)
    fn pattern_chunk(k: u32, len: usize) -> Digest {
        let at = (k % 4096) << 20;
        sha256(
            &(0..len as u32)
                .map(|i| ((at | i).wrapping_mul(0x9e37_79b1) >> 24) as u8)
                .collect::<Vec<u8>>(),
        )
    }

    /// The chunks of `size` bytes of a fill, given the hashes of its whole chunks.
    fn chunks_of(size: u64, zeros: bool, whole: &dyn Fn(u64) -> Digest) -> Vec<(Digest, u32)> {
        if size == 0 {
            return vec![(sha256(&[]), 0)];
        }
        let count = size.div_ceil(CHUNK as u64);
        let tail = (size - (count - 1) * CHUNK as u64) as usize;
        (0..count)
            .map(|k| {
                if k + 1 == count && tail != CHUNK {
                    (
                        if zeros {
                            sha256(&vec![0u8; tail])
                        } else {
                            pattern_chunk(k as u32, tail)
                        },
                        tail as u32,
                    )
                } else {
                    (whole(k), CHUNK as u32)
                }
            })
            .collect()
    }

    /// Every vector, the 1,024 MiB ones too: the inputs are hashed a chunk
    /// at a time (1,025 chunks, once) and never held whole. The small ones
    /// also through `handle_of`, which is given the bytes.
    #[test]
    fn a_handle_is_the_content_id_the_ipfs_tools_compute() {
        let most = VECTORS.iter().map(|(size, _)| size / CHUNK).max().unwrap();
        assert_eq!(most, MAX_LINKS + 1);
        let whole: Vec<Digest> = (0..most as u32).map(|k| pattern_chunk(k, CHUNK)).collect();
        let mut shapes = Vec::new();
        for (size, cid) in VECTORS {
            let chunks = chunks_of(*size as u64, false, &|k| whole[k as usize]);
            let (root, nodes) = build_tree(&chunks);
            assert_eq!(root.to_string(), *cid, "{size} bytes");
            if *size <= 6 * CHUNK {
                assert_eq!(handle_of(&pattern(*size)).to_string(), *cid, "{size} bytes");
            }
            shapes.push((
                chunks.len(),
                nodes
                    .iter()
                    .map(|n| (n.depth, n.children.len()))
                    .collect::<Vec<_>>(),
            ));
        }
        // One full node at exactly 1,024 chunks; a root over two nodes at one more.
        assert!(
            shapes.contains(&(175, vec![(1, 175)])),
            "175 chunks are one node"
        );
        assert!(shapes.contains(&(1024, vec![(1, 1024)])));
        assert_eq!(
            shapes
                .iter()
                .filter(|shape| **shape == (1025, vec![(1, 1024), (1, 1), (2, 2)]))
                .count(),
            2,
            "1,024 MiB + 1 and 1,025 MiB"
        );
    }

    /// `vectors/deep.json`: large files, which the same two
    /// implementations computed (`vectors/generate-deep.mjs`). About 30 GB
    /// each, and none of it is kept: a chunk of zeros is every chunk of
    /// such a file, and the pattern repeats every 4096 chunks.
    #[test]
    fn a_large_file_has_the_id_the_ipfs_tools_compute() {
        large("zeros");
    }

    /// The same for the inputs that are not zeros: 4096 different chunks
    /// to hash, three minutes unoptimized (`cargo test --release -- --ignored`: seconds).
    #[test]
    #[ignore = "hashes 4 GiB: minutes in an unoptimized build"]
    fn a_large_file_of_the_pattern_has_the_id_the_ipfs_tools_compute() {
        large("pattern");
    }

    fn levels_of(count: u64) -> u8 {
        let (mut levels, mut covers) = (1, MAX_LINKS as u64);
        while count > covers {
            levels += 1;
            covers *= MAX_LINKS as u64;
        }
        levels
    }

    fn large(fill: &str) {
        let deep: serde_json::Value =
            serde_json::from_str(include_str!("../../vectors/deep.json")).unwrap();
        let cases = deep["vectors"].as_array().unwrap();
        assert!(cases.len() >= 3);
        let cases: Vec<_> = cases.iter().filter(|case| case["fill"] == fill).collect();
        assert!(!cases.is_empty());
        let zeros = fill == "zeros";
        let of_zeros = sha256(&vec![0u8; CHUNK]);
        let of_pattern: Vec<Digest> = if zeros {
            Vec::new()
        } else {
            (0..4096u32).map(|k| pattern_chunk(k, CHUNK)).collect()
        };
        for case in cases {
            let size = case["size"].as_u64().unwrap();
            let chunks = chunks_of(size, zeros, &|k| {
                if zeros {
                    of_zeros
                } else {
                    of_pattern[k as usize % 4096]
                }
            });
            assert_eq!(chunks.len() as u64, case["chunks"].as_u64().unwrap());
            assert!(chunks.len() > MAX_LINKS, "a tree");
            let (root, nodes) = build_tree(&chunks);
            assert_eq!(
                root.to_string(),
                case["cid"].as_str().unwrap(),
                "{} bytes of {}",
                size,
                case["fill"]
            );
            assert_eq!(
                nodes.last().unwrap().depth as u64,
                case["levels"].as_u64().unwrap()
            );
            assert_eq!(nodes.last().unwrap().depth, levels_of(chunks.len() as u64));
            assert_eq!(nodes.last().unwrap().size, size);
        }
    }

    /// A tree of THREE levels starts at 1,024 x 1,024 + 1 chunks (1 TiB and
    /// a chunk). The least such file, of zeros, is a case of
    /// `vectors/deep.json`: both IPFS tools were run on it. Its shape, and
    /// the id.
    #[test]
    fn a_tree_of_three_levels_starts_above_1024_times_1024_chunks() {
        let of_zeros = sha256(&vec![0u8; CHUNK]);
        let two = vec![(of_zeros, CHUNK as u32); MAX_LINKS * MAX_LINKS];
        let (_, nodes) = build_tree(&two);
        assert_eq!(
            (
                nodes.len(),
                nodes.last().unwrap().depth,
                nodes.last().unwrap().children.len()
            ),
            (MAX_LINKS + 1, 2, MAX_LINKS)
        );
        let three = vec![(of_zeros, CHUNK as u32); MAX_LINKS * MAX_LINKS + 1];
        let (root, nodes) = build_tree(&three);
        let shape = |depth: u8| {
            nodes
                .iter()
                .filter(|n| n.depth == depth)
                .map(|n| n.children.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(shape(1).len(), MAX_LINKS + 1);
        assert!(shape(1)[..MAX_LINKS].iter().all(|n| *n == MAX_LINKS) && shape(1)[MAX_LINKS] == 1);
        assert_eq!(shape(2), vec![MAX_LINKS, 1]);
        assert_eq!(shape(3), vec![2]);
        assert_eq!(
            nodes.last().unwrap().size,
            (MAX_LINKS * MAX_LINKS + 1) as u64 * CHUNK as u64
        );
        let deep: serde_json::Value =
            serde_json::from_str(include_str!("../../vectors/deep.json")).unwrap();
        let cases: Vec<_> = deep["vectors"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|case| case["levels"] == 3)
            .collect();
        assert_eq!(cases.len(), 1);
        assert_eq!(
            (cases[0]["fill"].as_str(), cases[0]["chunks"].as_u64()),
            (Some("zeros"), Some((MAX_LINKS * MAX_LINKS + 1) as u64))
        );
        assert_eq!(root.to_string(), cases[0]["cid"].as_str().unwrap());
    }

    #[test]
    fn a_content_id_is_read_back_and_nothing_else_is() {
        for (_, text) in VECTORS {
            assert_eq!(Cid::parse(text).unwrap().to_string(), *text);
        }
        let good = VECTORS[1].1;
        assert!(Cid::parse(&good.to_uppercase()).is_none());
        assert!(Cid::parse(&good[..58]).is_none());
        assert!(
            Cid::parse(&format!("{}b", &good[..58])).is_none(),
            "trailing bits"
        );
        assert!(Cid::parse("QmUNLLsPACCz1vLxQVkXqqLX5R1X345qqfHbsf67hvA3Nn").is_none());
        // `echo "hello world" | ipfs add --cid-version=1 --raw-leaves` (the id x-ipfs's test names too).
        assert_eq!(
            Cid::of_chunk(b"hello world\n").to_string(),
            "bafkreifjjcie6lypi6ny7amxnfftagclbuxndqonfipmb64f2km2devei4"
        );
    }

    #[test]
    fn a_tree_of_1025_chunks_has_two_nodes_under_its_root() {
        let chunks: Vec<(Digest, u32)> = (0..1025u32)
            .map(|i| (sha256(&i.to_le_bytes()), CHUNK as u32))
            .collect();
        let (root, nodes) = build_tree(&chunks[..1024]);
        assert_eq!(
            nodes
                .iter()
                .map(|n| (n.depth, n.children.len()))
                .collect::<Vec<_>>(),
            vec![(1, 1024)],
            "1,024 chunks: one full node"
        );
        assert_eq!(root, Cid::node(nodes[0].digest));
        let (root, nodes) = build_tree(&chunks);
        assert_eq!(
            nodes
                .iter()
                .map(|n| (n.depth, n.children.len()))
                .collect::<Vec<_>>(),
            vec![(1, 1024), (1, 1), (2, 2)]
        );
        assert_eq!(root, Cid::node(nodes[2].digest));
        assert_eq!(nodes[2].size, 1025 * CHUNK as u64);
        // The old width is nothing special: 174 and 175 chunks are one node each.
        for count in [174, 175] {
            assert_eq!(build_tree(&chunks[..count]).1.len(), 1);
        }
    }

    fn link_of(size: usize) -> (Cid, u64) {
        let bytes = pattern(size);
        let chunks: Vec<(Digest, u32)> = if bytes.is_empty() {
            vec![(sha256(&[]), 0)]
        } else {
            bytes
                .chunks(CHUNK)
                .map(|c| (sha256(c), c.len() as u32))
                .collect()
        };
        file_link(&chunks)
    }

    /// The files and empty folders of a case of `vectors/folders.json`.
    pub fn case_tree(case: &serde_json::Value) -> (Vec<(String, Cid, u64)>, Vec<String>) {
        let mut files = Vec::new();
        if let Some(repeat) = case.get("repeat") {
            let one = link_of(1);
            for i in 0..repeat["count"].as_u64().unwrap() {
                files.push((format!("f{i:06}"), one.0, one.1));
            }
            files.push((
                "z".repeat(repeat["last"].as_u64().unwrap() as usize),
                one.0,
                one.1,
            ));
            return (files, Vec::new());
        }
        for file in case["files"].as_array().unwrap() {
            let (cid, tsize) = link_of(file[1].as_u64().unwrap() as usize);
            files.push((file[0].as_str().unwrap().to_string(), cid, tsize));
        }
        (
            files,
            case["folders"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap().to_string())
                .collect(),
        )
    }

    #[test]
    fn a_folders_id_is_the_content_id_the_ipfs_tools_compute() {
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../vectors/folders.json")).unwrap();
        let cases = vectors["folders"].as_array().unwrap();
        assert_eq!(cases.len(), 8);
        assert_eq!(
            cases
                .iter()
                .filter(|case| case.get("refused").is_some())
                .count(),
            2
        );
        assert_eq!(
            cases
                .iter()
                .filter(|case| case.get("repeat").is_some() && case.get("refused").is_none())
                .map(|case| case["bytes"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![262_143, 262_144],
            "one byte under the bound, and at it"
        );
        for case in cases {
            let (files, empty) = case_tree(case);
            let name = case["name"].as_str().unwrap();
            if case.get("refused").is_some() {
                // More than the bound (one byte more, in the first such case): the
                // tools make a sharded directory (the id in the file is theirs,
                // not the one node's), and it is refused here.
                assert!(
                    build_folders(&files, &empty)
                        .unwrap_err()
                        .contains("too large"),
                    "{name}"
                );
                let mut entries: Vec<Entry> = files
                    .iter()
                    .map(|(name, cid, tsize)| Entry {
                        name: name.clone(),
                        cid: *cid,
                        tsize: *tsize,
                        kind: FILE,
                        encoding: PLAIN,
                    })
                    .collect();
                sort_entries(&mut entries);
                assert_eq!(
                    folder_bytes(&entries) as u64,
                    case["bytes"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(folder_node(&entries).len(), folder_bytes(&entries));
                assert!(folder_bytes(&entries) > MAX_FOLDER_BYTES);
                assert_eq!(folder_fault(&entries), Some("a folder is too large: as one IPFS directory node it is more than 262144 bytes (make folders inside it)"));
                assert_ne!(
                    folder_id(&entries).0.to_string(),
                    case["cid"].as_str().unwrap(),
                    "{name}"
                );
                continue;
            }
            let folders = build_folders(&files, &empty).unwrap();
            let top = folders.last().unwrap();
            assert_eq!(top.cid.to_string(), case["cid"].as_str().unwrap(), "{name}");
            // Byte for byte the block kubo stores (which is what x-ipfs keeps under the same id).
            if let Some(block) = case.get("block") {
                assert_eq!(
                    hex(&folder_node(&top.entries)),
                    block.as_str().unwrap(),
                    "{name}"
                );
            }
            // The stored form gives the same entries back, in the same order, and so the same id.
            for folder in &folders {
                let stored = folder_pack(&folder.entries);
                assert_eq!(folder_unpack(&stored), folder.entries, "{name}");
                assert_eq!(folder_id(&folder_unpack(&stored)).0, folder.cid);
                let view = folder_view(&stored);
                for (i, entry) in folder.entries.iter().enumerate() {
                    assert_eq!(find(&view, &entry.name), Some(i), "{name}: {}", entry.name);
                }
                assert_eq!(find(&view, "not there"), None);
                assert_eq!(lower_bound(&view, ""), 0);
                assert_eq!(
                    lower_bound(&view, "\u{10ffff}\u{10ffff}"),
                    folder.entries.len()
                );
            }
            if case.get("repeat").is_some() {
                assert_eq!(
                    folder_bytes(&top.entries) as u64,
                    case["bytes"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(
                    folder_node(&top.entries).len(),
                    folder_bytes(&top.entries),
                    "{name}"
                );
                assert!(folder_bytes(&top.entries) <= MAX_FOLDER_BYTES);
                println!(
                    "{name}: {} entries, {} bytes as dag-pb, {} bytes stored",
                    top.entries.len(),
                    folder_node(&top.entries).len(),
                    folder_pack(&top.entries).len()
                );
            }
        }
        // The empty folder: the id every IPFS tool gives it.
        assert_eq!(
            folder_id(&[]).0.to_string(),
            "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354"
        );
        assert_eq!(folder_node(&[]), [0x0a, 0x02, 0x08, 0x01]);
    }

    /// The bound is on the serialized node, whatever is in it: the size of
    /// what a link names (`Tsize`, 1 to 10 bytes) and the length of a name
    /// count as they are written. And the most a folder's stored row can be.
    #[test]
    fn a_folders_bound_is_the_bytes_of_its_node() {
        let x = Cid::of_chunk(b"x");
        let entry = |name: String, tsize: u64, encoding: u8| Entry {
            name,
            cid: x,
            tsize,
            kind: FILE,
            encoding,
        };
        assert_eq!(link_bytes(1, 0), MIN_LINK_BYTES);
        assert_eq!(MAX_ENTRIES, 5825);
        for (name, tsize) in [
            (1usize, 0u64),
            (1, 127),
            (1, 128),
            (7, 1),
            (85, 1),
            (86, 1),
            (127, 1),
            (128, 1),
            (255, u64::MAX),
            (40, 1 << 40),
        ] {
            let one = [entry("n".repeat(name), tsize, PLAIN)];
            assert_eq!(
                folder_node(&one).len(),
                FOLDER_DATA_BYTES + link_bytes(name, tsize),
                "{name} {tsize}"
            );
            assert_eq!(folder_bytes(&one), folder_node(&one).len());
        }
        // The same names and ids under or over the bound by what the links NAME: a larger Tsize is a longer link.
        let names = |count: usize, tsize: u64, last: usize| {
            let mut entries: Vec<Entry> = (0..count)
                .map(|i| entry(format!("f{i:06}"), tsize, PLAIN))
                .collect();
            entries.push(entry("z".repeat(last), tsize, PLAIN));
            entries
        };
        let at = names(5138, 1, 58);
        assert_eq!(
            (folder_bytes(&at), folder_fault(&at)),
            (MAX_FOLDER_BYTES, None)
        );
        let mut larger = at.clone();
        larger[0].tsize = 128;
        assert_eq!(folder_bytes(&larger), MAX_FOLDER_BYTES + 1);
        assert!(folder_fault(&larger).unwrap().contains("too large"));
        // A compressed file's link is three bytes longer than its name.
        let mut compressed = names(5138, 1, 55);
        compressed.last_mut().unwrap().encoding = BR;
        assert_eq!(
            (folder_bytes(&compressed), folder_fault(&compressed)),
            (MAX_FOLDER_BYTES, None)
        );
        compressed[0].encoding = BR;
        assert_eq!(folder_bytes(&compressed), MAX_FOLDER_BYTES + 3);
        assert!(folder_fault(&compressed).is_some());

        // The most entries a folder can have: every name of one byte there
        // is (93), then names of two, each naming an empty file (the least
        // link). Its stored row is the largest row a folder can be.
        let mut most: Vec<Entry> = (0x20u8..0x7f)
            .filter(|b| *b != b'/' && *b != b'.')
            .map(|b| entry((b as char).to_string(), 0, PLAIN))
            .collect();
        assert_eq!(most.len(), 93);
        'full: for a in 0x21u8..0x7f {
            for b in 0x21u8..0x7f {
                if a == b'/' || b == b'/' || (a == b'.' && b == b'.') {
                    continue;
                }
                if folder_bytes(&most) + link_bytes(2, 0) > MAX_FOLDER_BYTES {
                    break 'full;
                }
                most.push(entry(format!("{}{}", a as char, b as char), 0, PLAIN));
            }
        }
        sort_entries(&mut most);
        assert_eq!(folder_fault(&most), None);
        let stored = folder_pack(&most);
        println!("the most entries a folder can have: {} (the stored map's bound: {MAX_ENTRIES}); its node is {} bytes, its stored row {} bytes", most.len(), folder_bytes(&most), stored.len());
        assert_eq!(most.len(), 5700);
        assert!(most.len() <= MAX_ENTRIES);
        assert_eq!(folder_unpack(&stored), most);
        // An entry is at most 10 bytes more in the row than in the node:
        // no folder's row is more than the node's bound and that.
        assert!(stored.len() <= MAX_FOLDER_BYTES + 10 * MAX_ENTRIES + 16);
        assert!(
            MAX_FOLDER_BYTES + 10 * MAX_ENTRIES + 16 < 8 * 1024 * 1024 / 26,
            "a 26th of the 8 MiB a value may be"
        );
    }

    #[test]
    fn a_folder_is_in_the_order_of_its_names_bytes_whatever_order_it_was_given_in() {
        let x = Cid::of_chunk(b"x");
        let names = ["b", "a", "B", "\u{e9}", "a.b", "ab", "a-b", "~", "_"];
        let mut entries: Vec<Entry> = names
            .iter()
            .map(|name| Entry {
                name: name.to_string(),
                cid: x,
                tsize: 1,
                kind: FILE,
                encoding: PLAIN,
            })
            .collect();
        // The stored map sorts by psio's key order of the name; the IPFS form by the name's bytes: the same order.
        let stored = folder_unpack(&folder_pack(&entries));
        sort_entries(&mut entries);
        assert_eq!(stored, entries);
        assert_eq!(
            entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["B", "_", "a", "a-b", "a.b", "ab", "b", "~", "\u{e9}"]
        );
        assert!(folder_fault(&entries).is_none());
        entries.swap(0, 1);
        assert_eq!(folder_fault(&entries), Some("a name is in a folder once"));
        // A prefix sorts before what it is a prefix of, in both orders.
        let mut two = vec![
            Entry {
                name: "ab".into(),
                cid: x,
                tsize: 1,
                kind: FILE,
                encoding: PLAIN,
            },
            Entry {
                name: "a".into(),
                cid: x,
                tsize: 1,
                kind: FOLDER,
                encoding: PLAIN,
            },
        ];
        assert_eq!(folder_unpack(&folder_pack(&two))[0].name, "a");
        sort_entries(&mut two);
        assert_eq!((two[0].name.as_str(), two[0].kind), ("a", FOLDER));
        assert!(
            build_folders(&[("a/b".into(), x, 1), ("a".into(), x, 1)], &[]).is_err(),
            "a name is a file or a folder, not both"
        );
    }

    /// To the IPFS tools a compressed file is a file named `app.js.br`
    /// (they know nothing of encodings): this store holds the entry
    /// `app.js`, compressed, and hashes the directory in which it is
    /// `app.js.br`, in the order of those names. That such a directory's
    /// bytes are the tools' is what `vectors/folders.json` holds for any
    /// names; no new vector was needed, and none was made.
    #[test]
    fn a_folder_with_a_compressed_file_has_the_id_the_ipfs_tools_give_it_with_br_after_the_name() {
        let x = Cid::of_chunk(b"x");
        let y = Cid::of_chunk(b"yy");
        // As it is given to the store: by the names of the IPFS form.
        let folders = build_folders(
            &[
                ("app.js.br".into(), x, 1),
                ("app.js.a".into(), y, 2),
                ("app.css".into(), y, 2),
                ("img/logo.png".into(), x, 1),
            ],
            &[],
        )
        .unwrap();
        let top = folders.last().unwrap();
        let named: Vec<(&str, u8)> = top
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.encoding))
            .collect();
        assert_eq!(
            named,
            vec![
                ("app.css", PLAIN),
                ("app.js", BR),
                ("app.js.a", PLAIN),
                ("img", PLAIN)
            ],
            "stored under the name it is asked for by"
        );
        // The IPFS form: the same directory with the compressed file named app.js.br, in the order of THOSE names.
        let as_ipfs = |links: &[(&str, Cid, u64, u8)]| {
            let plain: Vec<Entry> = links
                .iter()
                .map(|(name, cid, tsize, kind)| Entry {
                    name: name.to_string(),
                    cid: *cid,
                    tsize: *tsize,
                    kind: *kind,
                    encoding: PLAIN,
                })
                .collect();
            folder_node(&plain)
        };
        let img = &folders[0];
        assert_eq!(
            folder_node(&top.entries),
            as_ipfs(&[
                ("app.css", y, 2, FILE),
                ("app.js.a", y, 2, FILE),
                ("app.js.br", x, 1, FILE),
                ("img", img.cid, img.tsize, FOLDER)
            ])
        );
        // A compressed file counts in the node as its link is named: `app.js.br`, 9 bytes.
        assert_eq!(folder_bytes(&top.entries), folder_node(&top.entries).len());
        assert_eq!(
            folder_bytes(&top.entries),
            FOLDER_DATA_BYTES
                + link_bytes(7, 2)
                + link_bytes(8, 2)
                + link_bytes(9, 1)
                + link_bytes(3, img.tsize)
        );
        // The stored form gives the entries back, encoding and all, and so the same id.
        let stored = folder_pack(&top.entries);
        assert_eq!(folder_unpack(&stored), top.entries);
        assert_eq!(folder_id(&folder_unpack(&stored)).0, top.cid);
        let view = folder_view(&stored);
        assert_eq!(
            find(&view, "app.js").map(|at| entry_at(&view, at).encoding),
            Some(BR)
        );
        assert_eq!(find(&view, "app.js.br"), None);
        // The encoding is part of what the id covers: the same name and id, not compressed, is another folder.
        let plain = build_folders(
            &[
                ("app.js".into(), x, 1),
                ("app.js.a".into(), y, 2),
                ("app.css".into(), y, 2),
                ("img/logo.png".into(), x, 1),
            ],
            &[],
        )
        .unwrap();
        assert_ne!(plain.last().unwrap().cid, top.cid);

        // ONE entry for one link, and one link for one entry: nothing else can be `app.js.br`.
        let entry = |name: &str, kind: u8, encoding: u8| Entry {
            name: name.into(),
            cid: x,
            tsize: 1,
            kind,
            encoding,
        };
        assert!(folder_fault(&[entry("app.js.br", FILE, PLAIN)])
            .unwrap()
            .contains("ends in .br"));
        assert!(folder_fault(&[entry("old.br", FOLDER, PLAIN)])
            .unwrap()
            .contains("ends in .br"));
        assert_eq!(
            folder_fault(&[entry("docs", FOLDER, BR)]),
            Some("a folder is not compressed")
        );
        assert!(folder_fault(&[entry("a", FILE, 2)]).is_some());
        assert!(
            folder_fault(&[entry("a.br", FILE, BR)]).is_none(),
            "the compressed form of a file named a.br: its link is a.br.br"
        );
        assert_eq!(
            Entry::of_link("a.br.br", x, 1, FILE),
            entry("a.br", FILE, BR)
        );
        assert_eq!(
            Entry::of_link("old.br", x, 1, FOLDER),
            entry("old.br", FOLDER, PLAIN),
            "a folder's name is its name (and such a folder is refused)"
        );
        assert!(folder_fault(&[entry(&"n".repeat(252), FILE, BR)]).is_none());
        assert!(folder_fault(&[entry(&"n".repeat(253), FILE, BR)]).is_some());
        // The same name twice, once compressed: refused, as any name twice.
        assert!(build_folders(&[("a.js".into(), x, 1), ("a.js.br".into(), y, 2)], &[]).is_err());
        assert!(build_folders(&[("x.br/a".into(), x, 1)], &[]).is_err());
        assert_eq!(encoding_name(BR), "br");
        assert_eq!(encoding_name(PLAIN), "");
    }

    #[test]
    fn a_files_type_is_read_from_the_end_of_its_name() {
        assert_eq!(content_type_of("index.html"), "text/html");
        assert_eq!(content_type_of("APP.JS"), "text/javascript");
        assert_eq!(
            content_type_of("client/client-plugin.wasm"),
            "application/wasm"
        );
        assert_eq!(
            content_type_of("manifest.webmanifest"),
            "application/manifest+json"
        );
        assert_eq!(content_type_of("sw.js"), "text/javascript");
        assert_eq!(content_type_of("a.tar.unknown"), "application/octet-stream");
        assert_eq!(content_type_of("README"), "application/octet-stream");
    }

    #[test]
    fn on_the_files_origin_text_is_shown_as_text_and_nothing_is_a_page_or_a_script() {
        let text = Shown {
            content_type: SHOWN_TEXT,
            inline: true,
        };
        for name in [
            "hello.cpp",
            "lib.rs",
            "main.PY",
            "notes.md",
            "data.json",
            "Cargo.toml",
            "a.yaml",
            "a.txt",
            "README",
            "Makefile",
            ".gitignore",
            "index.html",
            "app.js",
            "site.css",
            "page.xhtml",
            "feed.xml",
        ] {
            assert_eq!(shown_as(name), text, "{name}");
        }
        for (name, kind) in [
            ("logo.png", "image/png"),
            ("a.JPG", "image/jpeg"),
            ("draw.svg", "image/svg+xml"),
            ("paper.pdf", "application/pdf"),
            ("song.mp3", "audio/mpeg"),
            ("clip.mp4", "video/mp4"),
            ("clip.mov", "video/quicktime"),
        ] {
            assert_eq!(
                shown_as(name),
                Shown {
                    content_type: kind,
                    inline: true
                },
                "{name}"
            );
        }
        for (name, kind) in [
            ("blob.xyz", "application/octet-stream"),
            ("", "application/octet-stream"),
            ("noending", "application/octet-stream"),
            ("a.zip", "application/zip"),
            ("m.wasm", "application/wasm"),
            ("f.woff2", "font/woff2"),
        ] {
            assert_eq!(
                shown_as(name),
                Shown {
                    content_type: kind,
                    inline: false
                },
                "{name}"
            );
        }
        // Whatever the name: never a type a browser runs or lays out as this origin's page.
        for name in TEXT_ENDINGS.iter().map(|e| format!("x.{e}")).chain([
            "x.html".to_string(),
            "x.wasm".to_string(),
            "x".to_string(),
        ]) {
            let kind = shown_as(&name).content_type;
            assert!(
                ![
                    "text/html",
                    "text/javascript",
                    "text/css",
                    "application/xhtml+xml",
                    "application/xml"
                ]
                .contains(&kind),
                "{name}: {kind}"
            );
        }
    }

    #[test]
    fn a_path_is_names_between_slashes() {
        assert_eq!(
            split_path("/site/css/a.css").unwrap(),
            vec!["site", "css", "a.css"]
        );
        assert!(split_path("/").unwrap().is_empty());
        assert!(split_path("/a/../b").is_err());
        assert!(split_path(&"/x".repeat(17)).is_err());
        assert!(split_path(&format!("/{}", "n".repeat(256))).is_err());
    }

    /// `vectors/address-names.json`: the page's `inAddress` is held to
    /// the same file (`ui/src/lib/words.test.ts`).
    #[test]
    fn a_name_is_written_into_an_address_with_all_but_the_unreserved_characters_escaped() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../vectors/address-names.json")).unwrap();
        let names = json["names"].as_array().unwrap();
        assert!(names.len() >= 10);
        for pair in names {
            let (name, written) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert_eq!(in_address(name), written, "{name}");
        }
        assert_eq!(path_in_address(&[]), "/");
        assert_eq!(path_in_address(&["to", "#box", "a b"]), "/to/%23box/a%20b");
    }

    /// A name that begins with `#` (the text of an account's number where
    /// its name is hashed: `#` and 13 characters) or has one in it is a
    /// name like any other HERE: the rule for a name, a path's names, a
    /// tree's folders and a folder's stored form take it as it is. (`#`
    /// begins a URL's fragment: it is whoever writes a name INTO AN
    /// ADDRESS that must escape it. `site_policy::sent_path` does not: it
    /// is a policy's key and is made of the names as they are.)
    #[test]
    fn a_name_that_begins_with_a_hash_sign_or_has_one_in_it_is_a_name() {
        let names = ["#lahl5g6q6hxia", "a#b", "#", "##"];
        for name in names {
            assert_eq!(name_fault(name), None, "{name}");
            let path = format!("/to/{name}");
            assert_eq!(split_path(&path).unwrap(), vec!["to", name], "{name}");
            assert_eq!(
                site_policy::sent_path(&split_path(&path).unwrap()),
                path,
                "{name}"
            );
            // Its type is read from its end, as any name's.
            assert_eq!(content_type_of(name), "application/octet-stream");
        }
        // A tree with such files, and a folder of such a name: `to` names them all, in the order of their bytes.
        let x = Cid::of_chunk(b"x");
        let files: Vec<(String, Cid, u64)> = ["/to/a#b", "/to/#lahl5g6q6hxia", "/to/#box/inner"]
            .iter()
            .map(|path| (path.to_string(), x, 1))
            .collect();
        let folders = build_folders(&files, &[]).unwrap();
        let to = folders
            .iter()
            .find(|folder| folder.entries.iter().any(|e| e.name == "a#b"))
            .unwrap();
        assert_eq!(
            to.entries
                .iter()
                .map(|e| (e.name.as_str(), e.kind))
                .collect::<Vec<_>>(),
            vec![("#box", FOLDER), ("#lahl5g6q6hxia", FILE), ("a#b", FILE)]
        );
        assert_eq!(folder_fault(&to.entries), None);
        // Stored and read back, and each found by its name.
        let stored = folder_pack(&to.entries);
        assert_eq!(folder_unpack(&stored), to.entries);
        let view = folder_view(&stored);
        for (i, name) in ["#box", "#lahl5g6q6hxia", "a#b"].iter().enumerate() {
            assert_eq!(find(&view, name), Some(i), "{name}");
        }
        assert_eq!(find(&view, "lahl5g6q6hxia"), None);
        // The IPFS form of the folder (what its id is of) has the names as they are.
        assert_eq!(to.cid, folder_id(&to.entries).0);
    }

    /// `vectors/chunk-rows.json`: the whole keys of a chunk's two rows, its
    /// small row, and the check of bytes against the hash that names them.
    /// The service's test reads the same file and holds the rows the
    /// service writes on a chain to it (`service/src/tests.rs`).
    #[test]
    fn a_chunks_two_rows_and_the_check_of_its_bytes_are_the_vectors() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../vectors/chunk-rows.json")).unwrap();
        let service = u64::from_str_radix(json["serviceNumberHex"].as_str().unwrap(), 16).unwrap();
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_string();
        let bytes_of = |case: &serde_json::Value| match case["pattern"].as_u64() {
            Some(size) => pattern(size as usize),
            None => text(&case["text"]).into_bytes(),
        };
        let stored = json["stored"].as_array().unwrap();
        assert_eq!(stored.len(), 3);
        for case in stored {
            let name = text(&case["name"]);
            let bytes = bytes_of(case);
            let hash = sha256(&bytes);
            assert_eq!(hex(&hash), text(&case["hash"]), "{name}");
            // The keys: 42 bytes and 43.
            let data_key = stored_chunk::data_key(service, &hash);
            let row_key = stored_chunk::row_key(service, &hash);
            assert_eq!(hex(&data_key), text(&case["dataKey"]), "{name}");
            assert_eq!(hex(&row_key), text(&case["rowKey"]), "{name}");
            assert_eq!(
                (data_key.len(), row_key.len()),
                (stored_chunk::DATA_KEY_BYTES, 43)
            );
            assert!(data_key.starts_with(&stored_chunk::data_prefix(service)));
            assert!(row_key.starts_with(&stored_chunk::row_prefix(service)));
            // A key of a chunk's bytes names its chunk; no other key does.
            assert_eq!(
                stored_chunk::hash_of_data_key(service, &data_key),
                Some(hash)
            );
            assert_eq!(stored_chunk::hash_of_data_key(service, &row_key), None);
            assert_eq!(stored_chunk::hash_of_data_key(service + 1, &data_key), None);
            assert_eq!(
                stored_chunk::hash_of_data_key(service, &data_key[..41]),
                None
            );
            assert_eq!(
                stored_chunk::hash_of_data_key(service, &[&data_key[..], &[0]].concat()),
                None
            );
            // The small row: read, and written again, it is the vector's.
            let row = unhex(&text(&case["row"])).unwrap();
            let read = stored_chunk::read_row(&row).expect("a chunk's small row");
            assert_eq!(
                (
                    read.hash,
                    read.size as u64,
                    read.refs as u64,
                    read.tier as u64
                ),
                (
                    hash,
                    bytes.len() as u64,
                    case["refs"].as_u64().unwrap(),
                    case["tier"].as_u64().unwrap()
                ),
                "{name}"
            );
            assert_eq!(psio::to_pssz(&read), row, "{name}");
            // Cut short, or with a byte more, it is not a chunk's small row.
            assert_eq!(stored_chunk::read_row(&row[..row.len() - 1]), None);
            assert_eq!(stored_chunk::read_row(&[&row[..], &[0]].concat()), None);
            assert_eq!(stored_chunk::read_row(&[]), None);
            assert_eq!(stored_chunk::fault(&hash, &bytes), None, "{name}");
        }
        // What the check passes at the two ends of a chunk's length: no
        // bytes, and the most a chunk may be. Both are there, and they
        // are those lengths.
        let accepted = json["accepted"].as_array().unwrap();
        assert_eq!(
            accepted
                .iter()
                .map(|case| bytes_of(case).len())
                .collect::<Vec<_>>(),
            [0, CHUNK]
        );
        for case in accepted {
            let hash = digest_of_hex(&text(&case["hash"])).unwrap();
            assert_eq!(
                stored_chunk::fault(&hash, &bytes_of(case)),
                None,
                "{}",
                case["name"]
            );
        }
        let refused = json["refused"].as_array().unwrap();
        assert_eq!(refused.len(), 3);
        for case in refused {
            let hash = digest_of_hex(&text(&case["hash"])).unwrap();
            assert_eq!(
                stored_chunk::fault(&hash, &bytes_of(case)),
                Some(text(&case["says"]).as_str()),
                "{}",
                case["name"]
            );
        }
        // The length rule alone, which `fault` asks first: the most a
        // chunk may be passes, a byte more does not, whatever the hash.
        assert_eq!(stored_chunk::length_fault(&pattern(CHUNK)), None);
        assert_eq!(
            stored_chunk::length_fault(&pattern(CHUNK + 1)),
            Some(stored_chunk::TOO_LONG)
        );
        // Which database the bytes of a tier are in, by its number.
        assert_eq!(
            (
                stored_chunk::data_db(OBJECTIVE),
                stored_chunk::data_db(REPLICATED)
            ),
            (stored_chunk::SERVICE_DB, stored_chunk::WRITE_ONLY_DB)
        );
        assert_eq!(
            (stored_chunk::SERVICE_DB, stored_chunk::WRITE_ONLY_DB),
            (0, 1)
        );
        // The two refusals are these words, and the length is the one of `CHUNK`.
        assert_eq!(
            stored_chunk::TOO_LONG,
            format!("a chunk is at most {CHUNK} bytes")
        );
        assert_eq!(
            stored_chunk::WRONG_HASH,
            "a chunk's bytes do not have the hash given for them"
        );
    }
}

/// The rows the store writes, as storage is billed: WHICH rows, and how
/// long the key and value of each are. What a row of that length is
/// billed as is the node's rule (gofractally/psibase#2509), which is not
/// written here: whoever uses this gives the function
/// (`psibase::storage_cost`; this crate does not depend on the chain's).
/// The network bills a
/// transaction once, for the net of what its rows added and removed. The
/// keys and fixed values here were MEASURED on a live node where the row
/// does not depend on its content; nothing on chain depends on them, and
/// what is charged is what the rows are. They are for showing an
/// estimated cost before an upload and an estimated refund before an
/// unpin.
pub mod cost {
    /// What a stored row is billed as: the node's rule, a function of
    /// the lengths of the row's key and value (`psibase::storage_cost`).
    #[derive(Clone, Copy)]
    pub struct Rows {
        /// The billed bytes of a row with a key and a value that long.
        pub cost: fn(u64, u64) -> u64,
    }

    impl Rows {
        /// One row whose key and value are `bytes` together. (The rule
        /// counts the two together, so the lengths here are their sums.)
        pub fn row(&self, bytes: u64) -> u64 {
            (self.cost)(0, bytes)
        }
        /// A chunk's two rows: its bytes, and its size, count and tier.
        pub fn chunk_rows(&self, size: u64) -> u64 {
            self.row(42 + size) + self.chunk_row()
        }
        /// A chunk's row without its bytes: all that is billed of a chunk
        /// whose bytes are replicated (the write-only database is counted
        /// by the node and charged to nobody).
        pub fn chunk_row(&self) -> u64 {
            self.row(85)
        }
        /// A node's two rows: its links, and its sizes and count.
        pub fn node_rows(&self, children: usize) -> u64 {
            self.row(42 + 32 * children as u64) + self.row(101)
        }
        /// A folder's two rows: its stored form (`stored`: its bytes), and
        /// its size and count.
        pub fn folder_rows(&self, stored: u64) -> u64 {
            self.row(42 + stored) + self.row(93)
        }
        /// An uploader's hold, written while an upload is in progress and
        /// removed, in a later transaction, when a folder names what it
        /// held: charged when written, and refunded less the network's
        /// refund fee when removed.
        pub fn hold_row(&self) -> u64 {
            self.row(94)
        }
    }

    /// What one more entry adds to its folder's stored form: its name,
    /// its 46 bytes, and its place in the map (8). (A folder's row grows
    /// by this, and so do its billed bytes where the row is over 178
    /// bytes; a smaller row is billed up to 2.4 times its growth, which
    /// this estimate leaves out.)
    pub fn entry(name: usize) -> u64 {
        name as u64 + 46 + 8
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_rows_are_these_lengths_under_the_rule_given() {
            // No rule of the node's here: a row is its bytes, so each
            // figure is the lengths of the rows.
            let plain = Rows {
                cost: |key, value| key + value,
            };
            assert_eq!(plain.row(0), 0);
            assert_eq!(plain.chunk_row(), 85);
            assert_eq!(plain.hold_row(), 94);
            assert_eq!(plain.chunk_rows(1000), 1042 + 85);
            assert_eq!(plain.node_rows(3), 138 + 101);
            assert_eq!(plain.folder_rows(10), 52 + 93);
            // Whatever the rule is, it is asked once for each row.
            let each = Rows { cost: |_, _| 1 };
            assert_eq!(
                (
                    each.chunk_rows(1000),
                    each.chunk_row(),
                    each.node_rows(3),
                    each.folder_rows(10),
                    each.hold_row()
                ),
                (2, 1, 2, 2, 1)
            );
        }
    }
}
