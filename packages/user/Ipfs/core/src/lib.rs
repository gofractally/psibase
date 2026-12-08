//! The format of the `ipfs` file store (`../FORMAT.md`): what a content id
//! is, how a file becomes a tree of chunks, and what a folder's hash
//! commits to. The service, its query service, the client plugin and the
//! tests all use this one copy; it knows nothing of the chain.

use sha2::{Digest as _, Sha256};

/// A chunk is at most this many bytes; every chunk of a file but the last
/// is exactly this many.
pub const CHUNK: usize = 1_048_576;
/// The most links one node of a file's tree holds.
pub const MAX_LINKS: usize = 174;
/// The most chunks one `putChunks` action takes (and so one transaction
/// of an upload): 2 MiB, half of a block's 4 MiB.
pub const MAX_CHUNKS_PER_ACTION: usize = 2;
/// The most bytes of a name in a folder (as most file systems have it).
pub const NAME_MAX: usize = 255;
/// The most names in a path.
pub const MAX_DEPTH: usize = 16;
/// A folder's bound: the sum, over its entries, of the bytes of the name
/// and the 36 bytes of the child's id is at most this. One more and the
/// IPFS tools store the directory in another form (sharded, a HAMT),
/// whose id this store could not give; so it is refused.
pub const MAX_FOLDER_WEIGHT: usize = 262_144;
/// The most entries that bound allows (names of one byte): the bound of
/// the stored map.
pub const MAX_ENTRIES: usize = MAX_FOLDER_WEIGHT / (1 + Cid::BYTES);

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
        Cid { codec: DAG_PB, digest }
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
        if bytes.len() != 36 || bytes[0] != 1 || bytes[2] != 0x12 || bytes[3] != 0x20 || (bytes[1] != RAW && bytes[1] != DAG_PB) {
            return None;
        }
        Some(Cid { codec: bytes[1], digest: bytes[4..].try_into().ok()? })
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
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()).collect()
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
    assert!(!chunks.is_empty(), "a file has at least one chunk (an empty file has one empty chunk)");
    if chunks.len() == 1 {
        return (Cid::raw(chunks[0].0), Vec::new());
    }
    let mut level: Vec<Link> = chunks.iter().map(|(d, n)| Link { cid: Cid::raw(*d), size: *n as u64, tsize: *n as u64 }).collect();
    let mut nodes = Vec::new();
    let mut depth = 1u8;
    loop {
        let mut above = Vec::with_capacity(level.len() / MAX_LINKS + 1);
        for group in level.chunks(MAX_LINKS) {
            let bytes = file_node(group);
            let digest = sha256(&bytes);
            let size = group.iter().map(|l| l.size).sum();
            let tsize = bytes.len() as u64 + group.iter().map(|l| l.tsize).sum::<u64>();
            nodes.push(NodeSpec { digest, depth, children: group.iter().map(|l| l.cid.digest).collect(), size, tsize });
            above.push(Link { cid: Cid::node(digest), size, tsize });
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
    let chunks: Vec<(Digest, u32)> = if bytes.is_empty() { vec![(sha256(&[]), 0)] } else { bytes.chunks(CHUNK).map(|c| (sha256(c), c.len() as u32)).collect() };
    build_tree(&chunks).0
}

// ---- folders ----

/// What an entry of a folder names.
pub const FILE: u8 = 0;
pub const FOLDER: u8 = 1;

/// One entry of a folder: a name, the content id of the file or folder
/// it names, and the bytes of every block under that id, itself included
/// (dag-pb `Tsize`: for a file of one chunk, the file's size).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub cid: Cid,
    pub tsize: u64,
    /// `FILE` or `FOLDER`. Not in the IPFS form: there it is read from
    /// the child. It is a fact about the child, so it is true for
    /// everyone who holds the folder.
    pub kind: u8,
}

/// The bytes of a UnixFS directory node over `entries` (which are in the
/// order of their names' bytes), as kubo and the JS importer write them:
/// each link (`Hash`, `Name`, `Tsize`), then the UnixFS data (type
/// Directory). A folder's content id is the hash of these bytes.
pub fn folder_node(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(entries.iter().map(|e| e.name.len() + 56).sum::<usize>() + 4);
    for entry in entries {
        let mut body = Vec::with_capacity(entry.name.len() + 52);
        body.extend_from_slice(&[0x0a, 36]);
        body.extend_from_slice(&entry.cid.to_bytes());
        body.push(0x12);
        varint(&mut body, entry.name.len() as u64);
        body.extend_from_slice(entry.name.as_bytes());
        body.push(0x18);
        varint(&mut body, entry.tsize);
        out.push(0x12);
        varint(&mut out, body.len() as u64);
        out.extend_from_slice(&body);
    }
    out.extend_from_slice(&[0x0a, 0x02, 0x08, 0x01]);
    out
}

/// A folder's content id, and the bytes of every block under it, itself
/// included: what a link to it says.
pub fn folder_id(entries: &[Entry]) -> (Cid, u64) {
    let bytes = folder_node(entries);
    (Cid::node(sha256(&bytes)), bytes.len() as u64 + entries.iter().map(|e| e.tsize).sum::<u64>())
}

/// What the tools count to decide that a directory is too large to be one
/// node: for each entry, the bytes of its name and of its child's id.
pub fn folder_weight(entries: &[Entry]) -> usize {
    entries.iter().map(|e| e.name.len() + Cid::BYTES).sum()
}

/// Puts entries in a folder's order: the bytes of their names, ascending.
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
}

/// Why these entries, in order, cannot be a folder; none: they can.
pub fn folder_fault(entries: &[Entry]) -> Option<&'static str> {
    if folder_weight(entries) > MAX_FOLDER_WEIGHT {
        return Some("a folder is too large: its names and 36 bytes for each entry come to more than 262144 bytes (make folders inside it)");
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
    }
    None
}

/// An entry as a folder's stored form has it, under its name: 45 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView)]
#[psio(definition_will_not_change)]
pub struct Stored {
    /// The 36 bytes of the child's content id.
    pub id: [u8; 36],
    /// The link's `Tsize`.
    pub size: u64,
    /// `FILE` or `FOLDER`.
    pub kind: u8,
}

/// A folder as it is stored (PSSZ): a map from name to entry, in the order
/// of the names' bytes, and nothing else. No room is declared for later
/// fields. The bound on the number of entries is what [`MAX_FOLDER_WEIGHT`]
/// allows names of one byte.
pub type StoredFolder = psio::pssz::BoundedMap<psio::pssz::BoundedRawString<NAME_MAX>, Stored, MAX_ENTRIES>;
pub type FolderView<'a> = psio::PsszView<'a, StoredFolder, psio::Pssz>;

/// The stored form of entries that are in order and pass [`folder_fault`].
pub fn folder_pack(entries: &[Entry]) -> Vec<u8> {
    let mut map = StoredFolder::default();
    for entry in entries {
        map.0.insert(psio::pssz::BoundedRawString(entry.name.as_bytes().to_vec()), Stored { id: entry.cid.to_bytes(), size: entry.tsize, kind: entry.kind });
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
    Entry { name, cid: Cid::from_bytes(id.bytes()).expect("a stored folder's entry is a content id"), tsize: value.field::<1>().get(), kind: value.field::<2>().get() }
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
    "readme", "license", "licence", "copying", "notice", "authors", "contributors", "changelog", "changes", "todo", "version", "makefile", "dockerfile", "gemfile", "rakefile", "procfile", "justfile",
];

/// The endings that are text or source: shown as text.
const TEXT_ENDINGS: &[&str] = &[
    // Plain text, documents, data, settings.
    "txt", "text", "log", "md", "markdown", "rst", "adoc", "tex", "bib", "csv", "tsv", "json", "jsonl", "ndjson", "json5", "geojson", "map", "xml", "xsd", "xsl", "yaml", "yml", "toml", "ini", "cfg",
    "conf", "properties", "env", "lock", "editorconfig", "gitignore", "gitattributes", "gitmodules", "diff", "patch", "srt", "vtt",
    // What a browser would run or lay out if it were given its own type: its text, here.
    "html", "htm", "xhtml", "css", "scss", "sass", "less", "js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx", "vue", "svelte",
    // Source.
    "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "hxx", "ipp", "inl", "m", "mm", "rs", "go", "py", "pyi", "rb", "php", "pl", "pm", "java", "kt", "kts", "scala", "swift", "cs", "fs", "lua", "r", "jl",
    "dart", "zig", "nim", "hs", "ml", "mli", "ex", "exs", "erl", "clj", "lisp", "el", "sol", "asm", "s", "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd", "sql", "graphql", "gql", "proto", "wit",
    "wat", "cmake", "mk", "gradle", "nix", "tf",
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
        return Shown { content_type: SHOWN_TEXT, inline: true };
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
    let inline = content_type == "application/pdf" || ["image/", "audio/", "video/"].iter().any(|kind| content_type.starts_with(kind));
    Shown { content_type, inline }
}

/// What a link to a file of these chunks says: its handle, and the bytes
/// of every block of it (`Tsize`).
pub fn file_link(chunks: &[(Digest, u32)]) -> (Cid, u64) {
    let (root, nodes) = build_tree(chunks);
    (root, nodes.last().map_or(chunks[0].1 as u64, |node| node.tsize))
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
        let mut entries: Vec<Entry> = self.files.iter().map(|(name, (cid, tsize))| Entry { name: name.clone(), cid: *cid, tsize: *tsize, kind: FILE }).collect();
        for (name, tree) in &self.folders {
            let (cid, tsize) = tree.build(out)?;
            entries.push(Entry { name: name.clone(), cid, tsize, kind: FOLDER });
        }
        sort_entries(&mut entries);
        if let Some(fault) = folder_fault(&entries) {
            return Err(fault);
        }
        let (cid, tsize) = folder_id(&entries);
        if !out.iter().any(|folder| folder.cid == cid) {
            out.push(FolderSpec { cid, tsize, entries });
        }
        Ok((cid, tsize))
    }
}

/// The folders of a whole tree, built where it is (a client, before a
/// byte of them is sent): `files` are (path, handle, `Tsize`), `empty`
/// the paths of folders to make though nothing is in them. Each folder is
/// there once, every folder after the folders it names; the last is the
/// tree's top.
pub fn build_folders(files: &[(String, Cid, u64)], empty: &[String]) -> Result<Vec<FolderSpec>, &'static str> {
    let mut top = Tree::default();
    for path in empty {
        top.folder(&split_path(path)?)?;
    }
    for (path, cid, tsize) in files {
        let names = split_path(path)?;
        let Some((name, above)) = names.split_last() else { return Err("a file needs a name") };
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

/// The test inputs of `vectors/vectors.json`: byte `i` is the top byte of
/// `i * 2654435761` (mod 2^32).
pub fn pattern(size: usize) -> Vec<u8> {
    (0..size).map(|i| ((i as u32).wrapping_mul(0x9e37_79b1) >> 24) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (size, content id) from `vectors/vectors.json`: kubo 0.43.2 and
    /// ipfs-unixfs-importer 17.1.1 agree on every one.
    pub const VECTORS: &[(usize, &str)] = &[
        (0, "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku"),
        (1, "bafkreidogqfzz75tpkmjzjke425xqcrmpcib2p5tg44hnbirumdbpl5adu"),
        (1000, "bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumfm"),
        (1048575, "bafkreier2yx5dueo7mav2tptofagkmdc5pfv55jeeer76ne36uhaxstila"),
        (1048576, "bafkreigkmbztslxhdw6ruljvnq6kuiz7r6bivyl7r6f2qvyo4nerxyjivm"),
        (1048577, "bafybeicazqphgjf4g4qf4skxzdrp4q4ggibd5eun436hnrf7iftnvy4pde"),
        (2097152, "bafybeigud4d2hbjksewzbbxoiveg4w2lqr7khnjuz3bijzytkeg3ulahce"),
        (5242881, "bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4"),
        (182452224, "bafybeidts55gce4zcfzxee57y5lh4ol36gdcnced5w7nosx4vslo7j3n74"),
        (182452225, "bafybeigaqxbciwpfydgqpiedgv5zz64xss4mifd3ewxwrr37yzsoo4h2fe"),
        (183500800, "bafybeiclplpapfzw555wz7dk6n2iy2irhdn3ojcc4sh4sewo3ze6ts4kli"),
    ];

    #[test]
    fn the_vectors_file_and_this_table_are_the_same() {
        let text = include_str!("../../vectors/vectors.json");
        for (size, cid) in VECTORS {
            assert!(text.contains(&format!("\"size\": {size},")) && text.contains(cid), "{size}");
        }
        assert_eq!(text.matches("\"cid\"").count(), VECTORS.len());
    }

    #[test]
    fn a_handle_is_the_content_id_the_ipfs_tools_compute() {
        for (size, cid) in VECTORS {
            assert_eq!(handle_of(&pattern(*size)).to_string(), *cid, "{size} bytes");
        }
    }

    /// `vectors/deep.json`: files whose tree has three levels, which the
    /// same two implementations computed (`vectors/generate-deep.mjs`).
    /// About 30 GB each, and none of it is kept: a chunk of zeros is every
    /// chunk of such a file, and the pattern repeats every 4096 chunks.
    #[test]
    fn a_tree_of_three_levels_has_the_id_the_ipfs_tools_compute() {
        three_levels("zeros");
    }

    /// The same for the inputs that are not zeros: 4096 different chunks
    /// to hash, three minutes unoptimized (`cargo test --release -- --ignored`: seconds).
    #[test]
    #[ignore = "hashes 4 GiB: minutes in an unoptimized build"]
    fn a_tree_of_three_levels_of_the_pattern_has_the_id_the_ipfs_tools_compute() {
        three_levels("pattern");
    }

    fn three_levels(fill: &str) {
        let deep: serde_json::Value = serde_json::from_str(include_str!("../../vectors/deep.json")).unwrap();
        let cases = deep["vectors"].as_array().unwrap();
        assert!(cases.len() >= 3);
        let cases: Vec<_> = cases.iter().filter(|case| case["fill"] == fill).collect();
        assert!(!cases.is_empty());
        let mut of_pattern: Vec<Digest> = Vec::new();
        for case in cases {
            let size = case["size"].as_u64().unwrap();
            let count = size.div_ceil(CHUNK as u64);
            assert_eq!(count, case["chunks"].as_u64().unwrap());
            assert!(count > (MAX_LINKS * MAX_LINKS) as u64, "three levels");
            let zeros = case["fill"] == "zeros";
            if !zeros && of_pattern.is_empty() {
                // (chunk k starts at byte k * 2^20: only k mod 4096 is in the pattern)
                of_pattern = (0..4096u32)
                    .map(|k| sha256(&(0..CHUNK as u32).map(|i| ((k << 20 | i).wrapping_mul(0x9e37_79b1) >> 24) as u8).collect::<Vec<u8>>()))
                    .collect();
            }
            let of_zeros = sha256(&vec![0u8; CHUNK]);
            let tail = (size - (count - 1) * CHUNK as u64) as usize;
            let chunks: Vec<(Digest, u32)> = (0..count)
                .map(|k| {
                    if k + 1 == count && tail != CHUNK {
                        let at = (k as u32 % 4096) << 20;
                        let bytes: Vec<u8> = (0..tail as u32).map(|i| if zeros { 0 } else { ((at | i).wrapping_mul(0x9e37_79b1) >> 24) as u8 }).collect();
                        (sha256(&bytes), tail as u32)
                    } else {
                        (if zeros { of_zeros } else { of_pattern[k as usize % 4096] }, CHUNK as u32)
                    }
                })
                .collect();
            let (root, nodes) = build_tree(&chunks);
            assert_eq!(root.to_string(), case["cid"].as_str().unwrap(), "{} bytes of {}", size, case["fill"]);
            assert_eq!(nodes.last().unwrap().depth, 3);
            assert_eq!(nodes.last().unwrap().size, size);
        }
    }

    #[test]
    fn a_content_id_is_read_back_and_nothing_else_is() {
        for (_, text) in VECTORS {
            assert_eq!(Cid::parse(text).unwrap().to_string(), *text);
        }
        let good = VECTORS[1].1;
        assert!(Cid::parse(&good.to_uppercase()).is_none());
        assert!(Cid::parse(&good[..58]).is_none());
        assert!(Cid::parse(&format!("{}b", &good[..58])).is_none(), "trailing bits");
        assert!(Cid::parse("QmUNLLsPACCz1vLxQVkXqqLX5R1X345qqfHbsf67hvA3Nn").is_none());
        // `echo "hello world" | ipfs add --cid-version=1 --raw-leaves` (the id x-ipfs's test names too).
        assert_eq!(Cid::of_chunk(b"hello world\n").to_string(), "bafkreifjjcie6lypi6ny7amxnfftagclbuxndqonfipmb64f2km2devei4");
    }

    #[test]
    fn a_tree_of_175_chunks_has_two_nodes_under_its_root() {
        let chunks: Vec<(Digest, u32)> = (0..175u32).map(|i| (sha256(&i.to_le_bytes()), CHUNK as u32)).collect();
        let (root, nodes) = build_tree(&chunks);
        assert_eq!(nodes.iter().map(|n| (n.depth, n.children.len())).collect::<Vec<_>>(), vec![(1, 174), (1, 1), (2, 2)]);
        assert_eq!(root, Cid::node(nodes[2].digest));
        assert_eq!(nodes[2].size, 175 * CHUNK as u64);
    }

    fn link_of(size: usize) -> (Cid, u64) {
        let bytes = pattern(size);
        let chunks: Vec<(Digest, u32)> = if bytes.is_empty() { vec![(sha256(&[]), 0)] } else { bytes.chunks(CHUNK).map(|c| (sha256(c), c.len() as u32)).collect() };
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
            files.push(("z".repeat(repeat["last"].as_u64().unwrap() as usize), one.0, one.1));
            return (files, Vec::new());
        }
        for file in case["files"].as_array().unwrap() {
            let (cid, tsize) = link_of(file[1].as_u64().unwrap() as usize);
            files.push((file[0].as_str().unwrap().to_string(), cid, tsize));
        }
        (files, case["folders"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().to_string()).collect())
    }

    #[test]
    fn a_folders_id_is_the_content_id_the_ipfs_tools_compute() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!("../../vectors/folders.json")).unwrap();
        let cases = vectors["folders"].as_array().unwrap();
        assert_eq!(cases.len(), 6);
        for case in cases {
            let (files, empty) = case_tree(case);
            let name = case["name"].as_str().unwrap();
            if case.get("refused").is_some() {
                // One byte more than the bound: the tools make a sharded
                // directory (their id is not the one node's), and it is refused here.
                assert!(build_folders(&files, &empty).unwrap_err().contains("too large"), "{name}");
                let mut entries: Vec<Entry> = files.iter().map(|(name, cid, tsize)| Entry { name: name.clone(), cid: *cid, tsize: *tsize, kind: FILE }).collect();
                sort_entries(&mut entries);
                assert_eq!(folder_weight(&entries), MAX_FOLDER_WEIGHT + 1);
                assert_ne!(folder_id(&entries).0.to_string(), case["cid"].as_str().unwrap(), "{name}");
                continue;
            }
            let folders = build_folders(&files, &empty).unwrap();
            let top = folders.last().unwrap();
            assert_eq!(top.cid.to_string(), case["cid"].as_str().unwrap(), "{name}");
            // Byte for byte the block kubo stores (which is what x-ipfs keeps under the same id).
            if let Some(block) = case.get("block") {
                assert_eq!(hex(&folder_node(&top.entries)), block.as_str().unwrap(), "{name}");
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
                assert_eq!(lower_bound(&view, "\u{10ffff}\u{10ffff}"), folder.entries.len());
            }
            if case.get("repeat").is_some() {
                assert_eq!(folder_weight(&top.entries), MAX_FOLDER_WEIGHT, "{name}");
                println!("a folder at the bound: {} entries, {} bytes as dag-pb, {} bytes stored", top.entries.len(), folder_node(&top.entries).len(), folder_pack(&top.entries).len());
            }
        }
        // The empty folder: the id every IPFS tool gives it.
        assert_eq!(folder_id(&[]).0.to_string(), "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354");
        assert_eq!(folder_node(&[]), [0x0a, 0x02, 0x08, 0x01]);
    }

    #[test]
    fn a_folder_is_in_the_order_of_its_names_bytes_whatever_order_it_was_given_in() {
        let x = Cid::of_chunk(b"x");
        let names = ["b", "a", "B", "\u{e9}", "a.b", "ab", "a-b", "~", "_"];
        let mut entries: Vec<Entry> = names.iter().map(|name| Entry { name: name.to_string(), cid: x, tsize: 1, kind: FILE }).collect();
        // The stored map sorts by psio's key order of the name; the IPFS form by the name's bytes: the same order.
        let stored = folder_unpack(&folder_pack(&entries));
        sort_entries(&mut entries);
        assert_eq!(stored, entries);
        assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["B", "_", "a", "a-b", "a.b", "ab", "b", "~", "\u{e9}"]);
        assert!(folder_fault(&entries).is_none());
        entries.swap(0, 1);
        assert_eq!(folder_fault(&entries), Some("a name is in a folder once"));
        // A prefix sorts before what it is a prefix of, in both orders.
        let mut two = vec![Entry { name: "ab".into(), cid: x, tsize: 1, kind: FILE }, Entry { name: "a".into(), cid: x, tsize: 1, kind: FOLDER }];
        assert_eq!(folder_unpack(&folder_pack(&two))[0].name, "a");
        sort_entries(&mut two);
        assert_eq!((two[0].name.as_str(), two[0].kind), ("a", FOLDER));
        assert!(build_folders(&[("a/b".into(), x, 1), ("a".into(), x, 1)], &[]).is_err(), "a name is a file or a folder, not both");
    }

    #[test]
    fn a_files_type_is_read_from_the_end_of_its_name() {
        assert_eq!(content_type_of("index.html"), "text/html");
        assert_eq!(content_type_of("APP.JS"), "text/javascript");
        assert_eq!(content_type_of("client-plugin.wasm"), "application/wasm");
        assert_eq!(content_type_of("a.tar.unknown"), "application/octet-stream");
        assert_eq!(content_type_of("README"), "application/octet-stream");
    }

    #[test]
    fn on_the_files_origin_text_is_shown_as_text_and_nothing_is_a_page_or_a_script() {
        let text = Shown { content_type: SHOWN_TEXT, inline: true };
        for name in ["hello.cpp", "lib.rs", "main.PY", "notes.md", "data.json", "Cargo.toml", "a.yaml", "a.txt", "README", "Makefile", ".gitignore", "index.html", "app.js", "site.css", "page.xhtml", "feed.xml"] {
            assert_eq!(shown_as(name), text, "{name}");
        }
        for (name, kind) in [("logo.png", "image/png"), ("a.JPG", "image/jpeg"), ("draw.svg", "image/svg+xml"), ("paper.pdf", "application/pdf"), ("song.mp3", "audio/mpeg"), ("clip.mp4", "video/mp4"), ("clip.mov", "video/quicktime")] {
            assert_eq!(shown_as(name), Shown { content_type: kind, inline: true }, "{name}");
        }
        for (name, kind) in [("blob.xyz", "application/octet-stream"), ("", "application/octet-stream"), ("noending", "application/octet-stream"), ("a.zip", "application/zip"), ("m.wasm", "application/wasm"), ("f.woff2", "font/woff2")] {
            assert_eq!(shown_as(name), Shown { content_type: kind, inline: false }, "{name}");
        }
        // Whatever the name: never a type a browser runs or lays out as this origin's page.
        for name in TEXT_ENDINGS.iter().map(|e| format!("x.{e}")).chain(["x.html".to_string(), "x.wasm".to_string(), "x".to_string()]) {
            let kind = shown_as(&name).content_type;
            assert!(!["text/html", "text/javascript", "text/css", "application/xhtml+xml", "application/xml"].contains(&kind), "{name}: {kind}");
        }
    }

    #[test]
    fn a_path_is_names_between_slashes() {
        assert_eq!(split_path("/site/css/a.css").unwrap(), vec!["site", "css", "a.css"]);
        assert!(split_path("/").unwrap().is_empty());
        assert!(split_path("/a/../b").is_err());
        assert!(split_path(&"/x".repeat(17)).is_err());
        assert!(split_path(&format!("/{}", "n".repeat(256))).is_err());
    }
}

/// The billed bytes of the rows the store writes. The network bills a
/// row as `overhead + max(key + value, min_object)` (the two numbers of
/// the chain's configuration, gofractally/psibase#2437), and bills a
/// transaction once, for the net of what its rows added and removed. The
/// keys and fixed values here were MEASURED on a live node where the row
/// does not depend on its content; nothing on chain depends on them, and
/// what is charged is what the rows are. They are for showing an
/// estimated cost before an upload and an estimated refund before an
/// unpin.
pub mod cost {
    /// What a stored row is billed as on this network: the chain's two
    /// numbers, as the resource service tells them (`get_storage_cost`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Rows {
        /// The fixed bytes billed for each row.
        pub overhead: u64,
        /// The least a row's key and value are billed as.
        pub min_object: u64,
    }

    impl Rows {
        /// One row whose key and value are `bytes` together.
        pub fn row(&self, bytes: u64) -> u64 {
            self.overhead + bytes.max(self.min_object)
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
    /// its 45 bytes, and its place in the map (8). (A folder's row grows
    /// by this; a folder whose row is under the least a row is billed as
    /// is billed no more for it.)
    pub fn entry(name: usize) -> u64 {
        name as u64 + 45 + 8
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_row_is_billed_its_overhead_and_at_least_the_least_object() {
            let rows = Rows { overhead: 128, min_object: 128 };
            assert_eq!(rows.row(0), 256);
            assert_eq!(rows.row(128), 256);
            assert_eq!(rows.row(129), 257);
            assert_eq!(rows.chunk_row(), 256);
            assert_eq!(rows.hold_row(), 256);
            assert_eq!(rows.chunk_rows(1000), (128 + 1042) + 256);
            assert_eq!(rows.node_rows(3), (128 + 138) + 256);
            assert_eq!(rows.folder_rows(10), 256 + 256);
            let plain = Rows { overhead: 0, min_object: 0 };
            assert_eq!(plain.chunk_rows(1000), 1042 + 85);
        }
    }
}
