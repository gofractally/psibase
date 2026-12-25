//! A Merkle-Patricia trie of a block's list (its receipts), built here from
//! the items themselves: its root, and the nodes that prove one item.
//!
//! WHY IT IS BUILT HERE. A person who brings their own deposit over has no
//! proof source: an Ethereum node answers a block's receipts, and whether
//! they are the block's is known only by building the trie and holding its
//! root to the `receiptsRoot` of a header that is itself proven. So what a
//! node said is believed in nothing, and a proof made of it is offered only
//! after its root is the header's.
//!
//! THE FORM is Ethereum's: an item's key is the RLP of its place in the
//! list, a node is a leaf (the rest of a key, a value), an extension (a
//! run of nibbles every key below shares, the node below) or a branch (the
//! node below each of the sixteen nibbles, and a value), and a node is named
//! in its parent by its keccak-256, or written there whole if its RLP is
//! shorter than 32 bytes.
//!
//! This file stands alone (the standard library, and one hash function
//! handed in): the test evidence's generator holds it to `alloy-trie`
//! (`offchain/fixtures/tests/plugin_trie.rs`), which nothing here uses.

/// A hash function of 32 bytes: keccak-256, handed in by the caller.
pub type Hasher = fn(&[u8]) -> [u8; 32];

fn rlp_head(base: u8, length: usize) -> Vec<u8> {
    if length < 56 {
        return vec![base + length as u8];
    }
    let be = length.to_be_bytes();
    let be = &be[be.iter().position(|b| *b != 0).unwrap_or(be.len() - 1)..];
    let mut out = vec![base + 55 + be.len() as u8];
    out.extend_from_slice(be);
    out
}

/// The RLP of a byte string.
pub fn rlp_bytes(bytes: &[u8]) -> Vec<u8> {
    if bytes.len() == 1 && bytes[0] < 0x80 {
        return bytes.to_vec();
    }
    let mut out = rlp_head(0x80, bytes.len());
    out.extend_from_slice(bytes);
    out
}

/// The RLP of a list of items that are already encoded.
pub fn rlp_list(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = rlp_head(0xc0, items.iter().map(Vec::len).sum());
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

/// The key of the item at `index` of a block's list: the RLP of `index`.
pub fn key(index: u64) -> Vec<u8> {
    let be = index.to_be_bytes();
    rlp_bytes(&be[be.iter().position(|b| *b != 0).unwrap_or(8)..])
}

fn nibbles(key: &[u8]) -> Vec<u8> {
    key.iter().flat_map(|byte| [byte >> 4, byte & 15]).collect()
}

/// A run of nibbles as a leaf or an extension writes it (the "hex prefix"
/// form: a flag for which of the two it is and for an odd count).
fn compact(nibbles: &[u8], leaf: bool) -> Vec<u8> {
    let flag = if leaf { 2u8 } else { 0 };
    let mut out = Vec::with_capacity(nibbles.len() / 2 + 1);
    let rest = match nibbles.len() % 2 {
        1 => {
            out.push(((flag | 1) << 4) | nibbles[0]);
            &nibbles[1..]
        }
        _ => {
            out.push(flag << 4);
            nibbles
        }
    };
    for pair in rest.chunks(2) {
        out.push((pair[0] << 4) | pair[1]);
    }
    out
}

/// What was built: the trie's root, and (where an item was to be proven)
/// the nodes from the root down to that item's leaf, each one a parent
/// names by its hash. (A node shorter than 32 bytes is written inside its
/// parent, so it is not listed again; the root always is.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub root: [u8; 32],
    pub nodes: Vec<Vec<u8>>,
}

struct Builder<'a> {
    hash: Hasher,
    /// The nibbles of the key to prove.
    target: Option<Vec<u8>>,
    /// The nodes on the way to it, the deepest first.
    nodes: Vec<Vec<u8>>,
    entries: &'a [(Vec<u8>, &'a [u8])],
}

impl Builder<'_> {
    /// How a parent names the node whose RLP is `node`.
    fn named(&self, node: &[u8]) -> Vec<u8> {
        match node.len() < 32 {
            true => node.to_vec(),
            false => rlp_bytes(&(self.hash)(node)),
        }
    }

    /// Whether the key to prove is among `entries[from..to]`, all of which
    /// share their first `depth` nibbles.
    fn on_the_way(&self, from: usize, to: usize, depth: usize) -> bool {
        self.target.as_ref().is_some_and(|target| {
            target.len() >= depth
                && self.entries[from..to]
                    .first()
                    .is_some_and(|(key, _)| key.len() >= depth && key[..depth] == target[..depth])
        })
    }

    fn keep(&mut self, node: &[u8], depth: usize, on_the_way: bool) {
        if on_the_way && (depth == 0 || node.len() >= 32) {
            self.nodes.push(node.to_vec());
        }
    }

    /// The RLP of the node over `entries[from..to]` (sorted, and all
    /// sharing their first `depth` nibbles).
    fn node(&mut self, from: usize, to: usize, depth: usize) -> Vec<u8> {
        let entries = self.entries;
        let on_the_way = self.on_the_way(from, to, depth);
        if to - from == 1 {
            let (key, value) = &entries[from];
            let node = rlp_list(&[rlp_bytes(&compact(&key[depth..], true)), rlp_bytes(value)]);
            // (The leaf is the item's own only where the whole key is.)
            let is_it = on_the_way && self.target.as_deref() == Some(key.as_slice());
            self.keep(&node, depth, is_it);
            return node;
        }
        // What every key here shares beyond `depth`: sorted, so the first
        // and the last differ soonest.
        let (first, last) = (&entries[from].0, &entries[to - 1].0);
        let shared = first[depth..]
            .iter()
            .zip(&last[depth..])
            .take_while(|(a, b)| a == b)
            .count();
        if shared > 0 {
            let below = self.node(from, to, depth + shared);
            let node = rlp_list(&[
                rlp_bytes(&compact(&first[depth..depth + shared], false)),
                self.named(&below),
            ]);
            self.keep(&node, depth, on_the_way);
            return node;
        }
        let mut slots: Vec<Vec<u8>> = Vec::with_capacity(17);
        let mut at = from;
        // (A key that ends here is the branch's own value. No key of a
        // list is the start of another, RLP being what it is: the place is
        // there all the same.)
        let mut value = rlp_bytes(&[]);
        if entries[at].0.len() == depth {
            value = rlp_bytes(entries[at].1);
            at += 1;
        }
        for nibble in 0..16u8 {
            let start = at;
            while at < to && entries[at].0[depth] == nibble {
                at += 1;
            }
            slots.push(match at == start {
                true => rlp_bytes(&[]),
                false => {
                    let below = self.node(start, at, depth + 1);
                    self.named(&below)
                }
            });
        }
        slots.push(value);
        let node = rlp_list(&slots);
        self.keep(&node, depth, on_the_way);
        node
    }
}

/// The trie of a block's list `items` (each as the trie holds it), and,
/// where `prove` names a place in the list, the nodes that prove the item
/// there. `hash` is keccak-256.
pub fn list(items: &[Vec<u8>], prove: Option<usize>, hash: Hasher) -> Built {
    if items.is_empty() {
        // (The empty trie: the hash of the RLP of nothing.)
        return Built {
            root: hash(&rlp_bytes(&[])),
            nodes: vec![],
        };
    }
    let mut entries: Vec<(Vec<u8>, &[u8])> = items
        .iter()
        .enumerate()
        .map(|(index, item)| (nibbles(&key(index as u64)), item.as_slice()))
        .collect();
    entries.sort();
    let mut builder = Builder {
        hash,
        target: prove
            .filter(|index| *index < items.len())
            .map(|index| nibbles(&key(index as u64))),
        nodes: vec![],
        entries: &entries,
    };
    let root = builder.node(0, entries.len(), 0);
    let mut nodes = builder.nodes;
    nodes.reverse();
    Built {
        root: hash(&root),
        nodes,
    }
}
