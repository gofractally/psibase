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
/// The most bytes of a name in a folder.
pub const NAME_MAX: usize = 96;
/// The most names in a path.
pub const MAX_DEPTH: usize = 16;
/// The most entries one folder holds.
pub const MAX_ENTRIES: u32 = 512;
/// The most bytes of a content type or an encoding.
pub const TYPE_MAX: usize = 127;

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

// ---- the folder hash ----

/// The bytes of a folder's running sum: 1024 numbers of 16 bits.
pub const SUM_BYTES: usize = 2048;

/// An entry's hash spread over 2048 bytes: block `i` (0..64) is
/// `sha256(hash ‖ i as u32 LE)`.
fn spread(hash: &Digest) -> [u8; SUM_BYTES] {
    let mut out = [0u8; SUM_BYTES];
    let mut input = [0u8; 36];
    input[..32].copy_from_slice(hash);
    for i in 0..SUM_BYTES / 32 {
        input[32..].copy_from_slice(&(i as u32).to_le_bytes());
        out[i * 32..(i + 1) * 32].copy_from_slice(&sha256(&input));
    }
    out
}

/// Adds (`add`) or takes out an entry's hash: each of the 1024 16-bit
/// little-endian numbers is added or subtracted, wrapping.
pub fn sum_apply(sum: &mut [u8], entry: &Digest, add: bool) {
    assert_eq!(sum.len(), SUM_BYTES);
    let spread = spread(entry);
    for i in 0..SUM_BYTES / 2 {
        let a = u16::from_le_bytes([sum[2 * i], sum[2 * i + 1]]);
        let b = u16::from_le_bytes([spread[2 * i], spread[2 * i + 1]]);
        let c = if add { a.wrapping_add(b) } else { a.wrapping_sub(b) };
        sum[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
    }
}

fn field(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// The hash of a file's entry in a folder.
pub fn file_entry_hash(name: &str, handle: &Cid, size: u64, content_type: &str, encoding: &str) -> Digest {
    let mut bytes = b"psibase-ipfs-entry-v1\0".to_vec();
    bytes.push(0);
    field(&mut bytes, name.as_bytes());
    bytes.extend_from_slice(&handle.to_bytes());
    bytes.extend_from_slice(&size.to_le_bytes());
    field(&mut bytes, content_type.as_bytes());
    field(&mut bytes, encoding.as_bytes());
    sha256(&bytes)
}

/// The hash of a folder's entry in its parent: it commits to the child
/// folder's own hash, so a folder's hash commits to everything beneath it.
pub fn folder_entry_hash(name: &str, child: &Digest) -> Digest {
    let mut bytes = b"psibase-ipfs-entry-v1\0".to_vec();
    bytes.push(1);
    field(&mut bytes, name.as_bytes());
    bytes.extend_from_slice(child);
    sha256(&bytes)
}

/// A folder's hash, from the number of its entries and its running sum.
pub fn folder_hash(count: u32, sum: &[u8]) -> Digest {
    assert_eq!(sum.len(), SUM_BYTES);
    let mut bytes = b"psibase-ipfs-folder-v1\0".to_vec();
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(sum);
    sha256(&bytes)
}

/// Why a name cannot be in a folder; none: it can.
pub fn name_fault(name: &str) -> Option<&'static str> {
    if name.is_empty() || name.len() > NAME_MAX {
        return Some("a name is 1 to 96 bytes");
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

    #[test]
    fn a_folder_sum_does_not_depend_on_the_order_and_taking_out_undoes_adding() {
        let a = file_entry_hash("a.txt", &Cid::of_chunk(b"a"), 1, "text/plain", "");
        let b = folder_entry_hash("b", &folder_hash(0, &[0; SUM_BYTES]));
        let (mut one, mut two) = (vec![0u8; SUM_BYTES], vec![0u8; SUM_BYTES]);
        sum_apply(&mut one, &a, true);
        sum_apply(&mut one, &b, true);
        sum_apply(&mut two, &b, true);
        sum_apply(&mut two, &a, true);
        assert_eq!(one, two);
        assert_ne!(folder_hash(2, &one), folder_hash(0, &[0; SUM_BYTES]));
        sum_apply(&mut one, &a, false);
        sum_apply(&mut one, &b, false);
        assert_eq!(one, vec![0u8; SUM_BYTES]);
        // The same name with another type is another entry.
        assert_ne!(a, file_entry_hash("a.txt", &Cid::of_chunk(b"a"), 1, "text/html", ""));
    }

    #[test]
    fn a_path_is_names_between_slashes() {
        assert_eq!(split_path("/site/css/a.css").unwrap(), vec!["site", "css", "a.css"]);
        assert!(split_path("/").unwrap().is_empty());
        assert!(split_path("/a/../b").is_err());
        assert!(split_path(&"/x".repeat(17)).is_err());
        assert!(split_path(&format!("/{}", "n".repeat(97))).is_err());
    }
}

/// The bytes of the rows the store writes, as storage is billed (a row's
/// key and its value). They are estimates for showing a price before an
/// upload or a refund before an unpin, within a few bytes a row; nothing
/// on chain depends on them, and what is charged is what the rows are.
pub mod cost {
    /// A chunk's two rows: its bytes, and its hash, size and count.
    pub fn chunk_rows(size: u64) -> u64 {
        (42 + size) + chunk_row()
    }
    /// A chunk's row without its bytes: all that is billed of a chunk
    /// whose bytes are replicated (the write-only database is not billed
    /// on this branch).
    pub fn chunk_row() -> u64 {
        43 + 45
    }
    /// A node's row.
    pub fn node_row(children: usize) -> u64 {
        43 + 70 + 32 * children as u64
    }
    /// A folder's row (its running sum is 2048 bytes).
    pub fn folder_row() -> u64 {
        19 + 40 + 2048
    }
    /// An entry's row.
    pub fn entry_row(name: usize, file: bool, types: usize) -> u64 {
        (21 + name as u64) + 60 + name as u64 + if file { 36 } else { 0 } + types as u64
    }
    /// An uploader's hold, written while an upload is in progress and
    /// removed when the file is in a folder.
    pub fn hold_row() -> u64 {
        52 + 45
    }
}
