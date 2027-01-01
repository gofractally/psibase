//! Merkle receipts: the leaf, the tree, the path and its check
//! (gofractally/psibase#2447, `../RECEIPT-FORMAT.md`).
//!
//! Nothing here reads a chain. The service's query builds a receipt with
//! [`path`]; a wallet, another chain's relay and the tests check one with
//! [`verify`].

use psibase::{AccountNumber, BlockHeader, Checksum256, Merkle};
use serde::{Deserialize, Serialize};

/// The name of the receipt's layout, in every receipt.
pub const FORMAT: &str = "psibase-merkle-receipt/1";

/// The most merkle events one block's tree is folded for here: a path has
/// at most 32 hashes.
pub const MAX_PATH: usize = 32;

/// The longest key an event may have: 64 bytes (events.md PB-E-O28, as the
/// owner settled it).
pub const MAX_KEY: usize = 64;

/// ONE MERKLE EVENT, as it is hashed into its block's tree (events.md
/// PB-E18): the emitting account, set by the merkle service from who
/// called it; the key the sender names the event by; the value, the
/// event's packed bytes. Nothing else: no number, no block, no gas. The
/// sender can compute the leaf before it emits.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Leaf {
    pub emitter: AccountNumber,
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// `sha256(00 || pssz(leaf))`.
pub fn leaf_hash(leaf: &Leaf) -> Checksum256 {
    Merkle::hash_leaf(leaf)
}

/// The root of a block's leaves, in order. No leaves: the zero hash.
pub fn root(leaves: &[Checksum256]) -> Checksum256 {
    match leaves.len() {
        0 => [0u8; 32].into(),
        1 => leaves[0],
        n => {
            let left = split(n);
            Merkle::combine(&root(&leaves[..left]), &root(&leaves[left..]))
        }
    }
}

/// THE ROOT A HEADER CARRIES for a partition whose tree has `count`
/// leaves and root `tree_root`. Today it is the tree's root as it is, and
/// so does not commit to the count (a path then fits more than one
/// place: `tests::a_path_alone_does_not_prove_a_position`). The proposal
/// that it should (events.md PB-E-O30: `sha256(02 || count as u32
/// little-endian || tree root)`) is not decided; adopting it is this
/// function, and nothing else in a receipt changes: the count is already
/// in it.
pub fn partition_root(_count: u64, tree_root: Checksum256) -> Checksum256 {
    tree_root
}

/// Where a tree of `n` leaves (n at least 2) divides: the largest power of
/// two below `n`.
fn split(n: usize) -> usize {
    let mut left = 1;
    while left * 2 < n {
        left *= 2;
    }
    left
}

/// The sibling hashes of leaf `index`, from the leaf up. `None` if there is
/// no such leaf.
pub fn path(leaves: &[Checksum256], index: usize) -> Option<Vec<Checksum256>> {
    if index >= leaves.len() {
        return None;
    }
    let mut out = Vec::new();
    fn walk(leaves: &[Checksum256], index: usize, out: &mut Vec<Checksum256>) {
        if leaves.len() < 2 {
            return;
        }
        let left = split(leaves.len());
        if index < left {
            walk(&leaves[..left], index, out);
            out.push(root(&leaves[left..]));
        } else {
            walk(&leaves[left..], index - left, out);
            out.push(root(&leaves[..left]));
        }
    }
    walk(leaves, index, &mut out);
    Some(out)
}

/// The root a leaf hash folds up to, given its place among `count` leaves
/// and its siblings from the leaf up. `None` when the path does not fit the
/// place: too short, too long, or no such leaf.
pub fn root_from_path(
    leaf: Checksum256,
    index: u64,
    count: u64,
    path: &[Checksum256],
) -> Option<Checksum256> {
    if index >= count || path.len() > MAX_PATH {
        return None;
    }
    // Which side the sibling is on at each level, from the root down.
    let mut sides = Vec::new();
    let (mut index, mut count) = (index, count);
    while count > 1 {
        let mut left = 1u64;
        while left * 2 < count {
            left *= 2;
        }
        if index < left {
            sides.push(false);
            count = left;
        } else {
            sides.push(true);
            index -= left;
            count -= left;
        }
    }
    if sides.len() != path.len() {
        return None;
    }
    let mut hash = leaf;
    for (sibling, sibling_is_left) in path.iter().zip(sides.iter().rev()) {
        hash = if *sibling_is_left {
            Merkle::combine(sibling, &hash)
        } else {
            Merkle::combine(&hash, sibling)
        };
    }
    Some(hash)
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if text.len() % 2 != 0 {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    text.chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

fn unhex32(text: &str) -> Option<Checksum256> {
    unhex(text)?.try_into().ok()
}

/// The leaf of a receipt, as its file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeafJson {
    pub emitter: String,
    /// Hex.
    pub key: String,
    /// Hex: the event's packed bytes.
    pub value: String,
}

/// The block of a receipt, as its file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockJson {
    pub number: u32,
    /// Hex.
    pub id: String,
    /// Hex: the block's header packed, without `authCode` (what the block
    /// id is the hash of).
    pub header: String,
}

/// A RECEIPT, as the file a person keeps: proof that `leaf` is in `block`.
/// (`../RECEIPT-FORMAT.md`.)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub format: String,
    /// Hex: the id of the chain the node that made the receipt follows.
    /// Told, not proven by the receipt.
    pub chain: String,
    pub block: BlockJson,
    pub leaf: LeafJson,
    /// The event's place among its block's merkle events, from 0.
    pub event: u32,
    /// How many merkle events the block has.
    pub count: u32,
    /// Hex, 32 bytes each: the siblings, from the leaf up.
    pub path: Vec<String>,
}

/// Why a receipt is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    /// Not this layout, or a member that is not what it should be.
    Malformed(&'static str),
    /// The path does not fit the place the receipt names.
    Path,
    /// The event and path do not give the root in the header.
    Root,
    /// The header is not the block the receipt names.
    Block,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Invalid::Malformed(what) => write!(f, "this is not a receipt: {what}"),
            Invalid::Path => f.write_str("the receipt's path does not fit the place it names"),
            Invalid::Root => f.write_str("the event is not in the block the receipt names"),
            Invalid::Block => f.write_str("the receipt's header is not the block it names"),
        }
    }
}

/// What a receipt that verifies has shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proven {
    pub leaf: Leaf,
    pub block: u32,
    pub block_id: Checksum256,
    pub header: BlockHeader,
}

impl Receipt {
    /// Puts a receipt together from its parts. `header`: the block's
    /// header as packed bytes, as the block log has them (with or without
    /// `authCode`). The receipt holds the bytes the block's id is the
    /// hash of (`psibase::header_without_auth_code`): the header is not
    /// decoded and packed again here.
    pub fn new(
        chain: &Checksum256,
        header: &[u8],
        leaf: &Leaf,
        event: u32,
        count: u32,
        path: &[Checksum256],
    ) -> Result<Receipt, psibase::PackedHeaderError> {
        let hashed = psibase::header_without_auth_code(header)?;
        Ok(Receipt {
            format: FORMAT.into(),
            chain: hex(&chain[..]),
            block: BlockJson {
                number: psibase::packed_header_block_num(&hashed)?,
                id: hex(&psibase::packed_header_block_id(&hashed)?[..]),
                header: hex(&hashed),
            },
            leaf: LeafJson {
                emitter: leaf.emitter.to_string(),
                key: hex(&leaf.key),
                value: hex(&leaf.value),
            },
            event,
            count,
            path: path.iter().map(|hash| hex(&hash[..])).collect(),
        })
    }

    pub fn from_json(text: &str) -> Result<Receipt, Invalid> {
        serde_json::from_str(text)
            .map_err(|_| Invalid::Malformed("the file is not a receipt's JSON"))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap()
    }
}

/// CHECKS A RECEIPT: the event, folded up its path, is the event root of
/// the header, and the header is the block the receipt names. It does not
/// show that the block is part of any chain or final: that is the chain's
/// finality proof (`../RECEIPT-FORMAT.md`, "What a receipt does not
/// prove").
pub fn verify(receipt: &Receipt) -> Result<Proven, Invalid> {
    if receipt.format != FORMAT {
        return Err(Invalid::Malformed("an unknown format"));
    }
    let emitter = AccountNumber::from_exact(&receipt.leaf.emitter)
        .map_err(|_| Invalid::Malformed("the emitter is not an account name"))?;
    let key = unhex(&receipt.leaf.key)
        .filter(|key| key.len() <= MAX_KEY)
        .ok_or(Invalid::Malformed("the key is not hex of at most 64 bytes"))?;
    let value = unhex(&receipt.leaf.value).ok_or(Invalid::Malformed("the value is not hex"))?;
    let leaf = Leaf {
        emitter,
        key,
        value,
    };
    let path: Vec<Checksum256> = receipt
        .path
        .iter()
        .map(|hash| unhex32(hash))
        .collect::<Option<_>>()
        .ok_or(Invalid::Malformed(
            "a hash of the path is not 32 bytes of hex",
        ))?;
    let stated_id = unhex32(&receipt.block.id)
        .ok_or(Invalid::Malformed("the block id is not 32 bytes of hex"))?;
    let packed = unhex(&receipt.block.header).ok_or(Invalid::Malformed("the header is not hex"))?;
    // One encoding only: the bytes a block's id is the hash of, as they
    // are. (The rule is `psibase::header_without_auth_code`'s; nothing is
    // packed again to compare.)
    match psibase::header_without_auth_code(&packed) {
        Ok(hashed) if hashed.as_ref() == packed.as_slice() => {}
        Ok(_) => {
            return Err(Invalid::Malformed(
                "the header is not packed the one way a block id is made from",
            ))
        }
        Err(_) => return Err(Invalid::Malformed("the header does not unpack")),
    }
    let header: BlockHeader =
        psio::from_pssz(&packed).map_err(|_| Invalid::Malformed("the header does not unpack"))?;
    let (number, id) = match (
        psibase::packed_header_block_num(&packed),
        psibase::packed_header_block_id(&packed),
    ) {
        (Ok(number), Ok(id)) => (number, id),
        _ => return Err(Invalid::Malformed("the header does not unpack")),
    };

    let folded = root_from_path(
        leaf_hash(&leaf),
        receipt.event as u64,
        receipt.count as u64,
        &path,
    )
    .ok_or(Invalid::Path)?;
    if partition_root(receipt.count as u64, folded) != header.eventMerkleRoot {
        return Err(Invalid::Root);
    }
    if number != receipt.block.number || id != stated_id {
        return Err(Invalid::Block);
    }
    Ok(Proven {
        leaf,
        block: number,
        block_id: stated_id,
        header,
    })
}

pub mod index;
pub mod range;

#[cfg(test)]
mod tests;
