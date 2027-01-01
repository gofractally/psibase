//! The tree under a block header's `trxHash`
//! (`doc/consensus/block-sections.md`, section 2; gofractally/psibase#3278).
//!
//! `definition` below is the rule written out as the document gives it:
//! the tree over the leaves `[a, b)`, by recursion. Nothing in it is the
//! library's but SHA-256. The tests hold the library to it.
#![allow(non_snake_case)]

use psibase::{
    fold_transaction_tree_path, sha256, transaction_tree_path, AccountNumber, Action, Block,
    BlockHashes, BlockHeader, Checksum256, Claim, DeltaCommit, MethodNumber, Transaction,
    TransactionTree, TreeHash,
};
use serde_json::{json, Value};

/// The rule, written out.
mod definition {
    use psibase::{sha256, Checksum256};

    // A place and a number of leaves are 32-bit numbers. The rule is
    // written here with `usize`, which holds them and every sum and
    // product the rule makes of them: 2^32 and more.
    const _: () = assert!(usize::BITS >= 64);

    pub fn le32(n: usize) -> [u8; 4] {
        (n as u32).to_le_bytes()
    }

    /// `list(v)`: the number of items, then each item after its length.
    pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = le32(items.len()).to_vec();
        for item in items {
            out.extend_from_slice(&le32(item.len()));
            out.extend_from_slice(item);
        }
        out
    }

    /// `SHA-256( 00 ‖ id of the transaction ‖ SHA-256( list(S) ) )`
    pub fn transaction_leaf(transaction: &[u8], subjective: &[Vec<u8>]) -> Checksum256 {
        let mut bytes = vec![0x00];
        bytes.extend_from_slice(&sha256(transaction)[..]);
        bytes.extend_from_slice(&sha256(&list(subjective))[..]);
        sha256(&bytes)
    }

    /// `SHA-256( 02 ‖ F )`
    pub fn failed_events_leaf(record: &[u8]) -> Checksum256 {
        sha256(&[&[0x02][..], record].concat())
    }

    /// `SHA-256( 03 ‖ P )`
    pub fn delta_commits_leaf(packed: &[u8]) -> Checksum256 {
        sha256(&[&[0x03][..], packed].concat())
    }

    /// The first 16 bytes of
    /// `SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )`
    pub fn node(
        previous: &Checksum256,
        level: usize,
        index: usize,
        left: &[u8],
        right: &[u8],
    ) -> Vec<u8> {
        let mut bytes = vec![0x01];
        bytes.extend_from_slice(&previous[..]);
        bytes.extend_from_slice(&le32(level));
        bytes.extend_from_slice(&le32(index));
        bytes.extend_from_slice(left);
        bytes.extend_from_slice(right);
        sha256(&bytes)[..16].to_vec()
    }

    /// The largest power of two smaller than `n` (`n` at least 2).
    pub fn split(n: usize) -> usize {
        let mut k = 1;
        while k * 2 < n {
            k *= 2;
        }
        k
    }

    /// A node the tree made: where it is, the leaves `[a, b)` it is over,
    /// its two sides and its 16 bytes.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Node {
        pub level: usize,
        pub index: usize,
        pub a: usize,
        pub b: usize,
        pub left: Vec<u8>,
        pub right: Vec<u8>,
        pub value: Vec<u8>,
    }

    /// The tree over the leaves `[a, b)`: the leaf itself if it is one,
    /// else the node of the tree over `[a, a+k)` and the tree over
    /// `[a+k, b)`, with `level = log2(k) + 1` and `index = a / 2^level`.
    /// Every node made is put in `nodes`.
    pub fn tree_and_nodes(
        previous: &Checksum256,
        leaves: &[Checksum256],
        a: usize,
        b: usize,
        nodes: &mut Vec<Node>,
    ) -> Vec<u8> {
        if b - a == 1 {
            return leaves[a].to_vec();
        }
        let k = split(b - a);
        let level = k.trailing_zeros() as usize + 1;
        assert_eq!(a % (1 << level), 0, "a is a multiple of 2^level");
        let left = tree_and_nodes(previous, leaves, a, a + k, nodes);
        let right = tree_and_nodes(previous, leaves, a + k, b, nodes);
        let value = node(previous, level, a >> level, &left, &right);
        nodes.push(Node {
            level,
            index: a >> level,
            a,
            b,
            left,
            right,
            value: value.clone(),
        });
        value
    }

    pub fn tree(previous: &Checksum256, leaves: &[Checksum256], a: usize, b: usize) -> Vec<u8> {
        tree_and_nodes(previous, leaves, a, b, &mut Vec::new())
    }

    /// The nodes of the tree over all the leaves, bottom up: by level,
    /// and by index within a level.
    pub fn nodes(previous: &Checksum256, leaves: &[Checksum256]) -> Vec<Node> {
        let mut nodes = Vec::new();
        if !leaves.is_empty() {
            tree_and_nodes(previous, leaves, 0, leaves.len(), &mut nodes);
        }
        nodes.sort_by_key(|node| (node.level, node.index));
        nodes
    }

    /// One step of a path: the node it makes, the side the path comes
    /// up on, and how long the other side is (32 a lone leaf, 16 a node).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Step {
        pub level: usize,
        pub index: usize,
        pub comes_up_on_the_left: bool,
        pub other: usize,
    }

    /// The form of the path of the leaf at `place` in the tree over
    /// `[a, b)`, from the leaf up: it follows from the place and the
    /// number of leaves alone.
    pub fn form(a: usize, b: usize, place: usize) -> Vec<Step> {
        if b - a == 1 {
            return Vec::new();
        }
        let k = split(b - a);
        let level = k.trailing_zeros() as usize + 1;
        let (mut steps, comes_up_on_the_left, other) = if place < a + k {
            (form(a, a + k, place), true, b - (a + k))
        } else {
            (form(a + k, b, place), false, k)
        };
        steps.push(Step {
            level,
            index: a >> level,
            comes_up_on_the_left,
            other: if other == 1 { 32 } else { 16 },
        });
        steps
    }

    /// The path of the leaf at `place` in the tree over `[a, b)`: the
    /// other side of each node between the leaf and the top, from the
    /// leaf up.
    pub fn path(
        previous: &Checksum256,
        leaves: &[Checksum256],
        a: usize,
        b: usize,
        place: usize,
    ) -> Vec<Vec<u8>> {
        if b - a == 1 {
            return Vec::new();
        }
        let k = split(b - a);
        if place < a + k {
            let mut path = path(previous, leaves, a, a + k, place);
            path.push(tree(previous, leaves, a + k, b));
            path
        } else {
            let mut path = path(previous, leaves, a + k, b, place);
            path.push(tree(previous, leaves, a, a + k));
            path
        }
    }

    /// What a path folds to for a leaf at `place` of `number` leaves: by
    /// the form of that path. No root at all if there is no such place,
    /// or the path has another number of hashes than the form, or one of
    /// another length.
    pub fn fold(
        previous: &Checksum256,
        leaf: &Checksum256,
        place: usize,
        number: usize,
        path: &[Vec<u8>],
    ) -> Option<Vec<u8>> {
        if place >= number {
            return None;
        }
        let form = form(0, number, place);
        if form.len() != path.len() {
            return None;
        }
        let mut tree = leaf.to_vec();
        for (step, other) in form.iter().zip(path) {
            if other.len() != step.other {
                return None;
            }
            tree = if step.comes_up_on_the_left {
                node(previous, step.level, step.index, &tree, other)
            } else {
                node(previous, step.level, step.index, other, &tree)
            };
        }
        Some(tree)
    }

    /// `executionRoot`: no bytes for no leaf, the leaf for one, else the
    /// top node.
    pub fn root(previous: &Checksum256, leaves: &[Checksum256]) -> Vec<u8> {
        if leaves.is_empty() {
            Vec::new()
        } else {
            tree(previous, leaves, 0, leaves.len())
        }
    }

    /// `SHA-256( executionRoot ‖ proofHash )`
    pub fn trx_hash(root: &[u8], proof_hash: &Checksum256) -> Checksum256 {
        sha256(&[root, &proof_hash[..]].concat())
    }
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// The id of a block before: of no meaning but its number.
fn previous() -> Checksum256 {
    let mut id = sha256(b"psibase transaction tree vector");
    id[..4].copy_from_slice(&41u32.to_be_bytes());
    id
}

/// A packed transaction; the bytes in it are of no meaning.
fn transaction(n: usize) -> Vec<u8> {
    psio::to_pssz(&Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender: account("alice"),
            service: account("tokens"),
            method: MethodNumber::from("credit"),
            rawData: (n as u32).to_le_bytes().repeat(1 + n % 5),
        }],
        claims: vec![Claim {
            // (A made-up hash: these bytes name no code that is run.)
            verifier: [0x5c; 32].into(),
            rawData: vec![3; 33],
        }],
    })
}

/// What a transaction's subjective calls returned: the time it is billed
/// (8 bytes) and nothing, as a transaction of a chain has them.
fn subjective(n: usize) -> Vec<Vec<u8>> {
    vec![(1000 + n as u64).to_le_bytes().to_vec(), Vec::new()]
}

/// A record of failed events and a list of commits to delta sets, as a
/// block has them after its last transaction.
fn failed_events() -> Vec<u8> {
    vec![0, 12, 0, 0b11, 0b0100_0100, 0b0100]
}
fn delta_commits() -> Vec<DeltaCommit> {
    vec![DeltaCommit {
        producer: account("prod"),
        through: 255,
        commit: sha256(b"a commit"),
        proof: vec![9, 8, 7],
    }]
}

/// A block on `previous` with `n` transactions and the sections asked
/// for. Its header's `trxHash` is not set.
fn block(previous: Checksum256, n: usize, failed: bool, commits: bool) -> Block {
    let proofs: Vec<Vec<Vec<u8>>> = (0..n).map(|i| vec![vec![i as u8; 64]]).collect();
    Block {
        header: BlockHeader {
            previous,
            blockNum: 42,
            ..Default::default()
        },
        transactions: (0..n)
            .map(|i| psio::pssz::Nested::unchecked(transaction(i)))
            .collect(),
        subjectiveData: (0..n).map(subjective).collect(),
        proofHash: psibase::proof_hash(&proofs),
        proofs: Some(proofs),
        failedEvents: failed.then(failed_events),
        deltaCommits: commits.then(delta_commits),
    }
}

/// The leaves of a block's tree, by the definition: its transactions in
/// order, then the record of failed events, then the commits.
fn leaves_of(block: &Block) -> Vec<Checksum256> {
    let mut leaves: Vec<Checksum256> = block
        .transactions
        .iter()
        .zip(&block.subjectiveData)
        .map(|(transaction, subjective)| {
            definition::transaction_leaf(transaction.bytes(), subjective)
        })
        .collect();
    if let Some(record) = &block.failedEvents {
        leaves.push(definition::failed_events_leaf(record));
    }
    if let Some(commits) = &block.deltaCommits {
        leaves.push(definition::delta_commits_leaf(&psio::to_pssz(commits)));
    }
    leaves
}

fn trx_hash_by_definition(block: &Block) -> Checksum256 {
    definition::trx_hash(
        &definition::root(&block.header.previous, &leaves_of(block)),
        &block.proofHash,
    )
}

/// Every number of transactions a small block has, one large block, and
/// each with and without the two sections.
fn bodies() -> impl Iterator<Item = (usize, bool, bool)> {
    (0..=70).chain([812]).flat_map(|n| {
        [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .map(move |(failed, commits)| (n, failed, commits))
    })
}

/// THE RULE: the header's `trxHash` is the SHA-256 of the root of the
/// tree over the body's leaves and `proofHash`, for a chain's first block
/// (`previous` zero) as for any other.
#[test]
fn the_headers_hash_is_over_the_tree_of_the_body() {
    let mut wrong = Vec::new();
    let mut seen = 0;
    for before in [previous(), [0; 32].into()] {
        for (n, failed, commits) in bodies() {
            let mut block = block(before, n, failed, commits);
            let expected = trx_hash_by_definition(&block);
            seen += 1;
            if psibase::trx_hash(&block) != Some(expected) {
                wrong.push((n, failed, commits));
                continue;
            }
            block.header.trxHash = expected;
            assert!(
                psibase::body_matches_header(&block),
                "{n} {failed} {commits}"
            );
            assert!(
                psibase::received_body_matches_header(&block, &psio::to_pssz(&block)),
                "{n} {failed} {commits}"
            );
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {seen} bodies have another trxHash than the tree's; the first (transactions, \
         failedEvents, deltaCommits): {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

/// What is hashed, spelled out for the three shapes of a root: nothing
/// for no leaf (32 bytes hashed), the leaf for one (64), the top node
/// for more (48).
#[test]
fn the_root_is_nothing_a_leaf_or_a_node() {
    let before = previous();

    let none = block(before, 0, false, false);
    assert_eq!(psibase::trx_hash(&none), Some(sha256(&none.proofHash[..])));

    let one = block(before, 1, false, false);
    let leaf = definition::transaction_leaf(&transaction(0), &subjective(0));
    assert_eq!(
        psibase::trx_hash(&one),
        Some(sha256(&[&leaf[..], &one.proofHash[..]].concat()))
    );

    // Two transactions: one node, at level 1 and index 0, over the two
    // leaves as they are.
    let two = block(before, 2, false, false);
    let other = definition::transaction_leaf(&transaction(1), &subjective(1));
    let mut hashed = vec![0x01];
    hashed.extend_from_slice(&before[..]);
    hashed.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
    hashed.extend_from_slice(&leaf[..]);
    hashed.extend_from_slice(&other[..]);
    assert_eq!(hashed.len(), 1 + 32 + 4 + 4 + 64);
    let node = &sha256(&hashed)[..16];
    assert_eq!(
        psibase::trx_hash(&two),
        Some(sha256(&[node, &two.proofHash[..]].concat()))
    );

    // One transaction and the record of failed events: the same shape,
    // the second leaf the section's.
    let with_record = block(before, 1, true, false);
    let record = sha256(&[&[0x02][..], &failed_events()[..]].concat());
    let mut hashed = hashed[..41].to_vec();
    hashed.extend_from_slice(&leaf[..]);
    hashed.extend_from_slice(&record[..]);
    assert_eq!(
        psibase::trx_hash(&with_record),
        Some(sha256(
            &[&sha256(&hashed)[..16], &with_record.proofHash[..]].concat()
        ))
    );
}

/// Every node is mixed with the id of the block before: the same body on
/// another block has another hash as soon as it has a node (two leaves
/// or more). A body of no leaf or one has no node and the same hash.
#[test]
fn the_block_before_is_in_every_node() {
    let other = sha256(b"another block before");
    for (n, failed, commits) in bodies() {
        let here = psibase::trx_hash(&block(previous(), n, failed, commits));
        let there = psibase::trx_hash(&block(other, n, failed, commits));
        let leaves = n + usize::from(failed) + usize::from(commits);
        assert_eq!(here == there, leaves < 2, "{n} {failed} {commits}");
    }
}

/// The root of the tree that takes `leaves` one after the other, in the
/// block after `previous`.
fn root_over(previous: &Checksum256, leaves: &[Checksum256]) -> Option<TreeHash> {
    let mut tree = TransactionTree::new(*previous);
    for leaf in leaves {
        tree.push(*leaf);
    }
    tree.root()
}

/// The order of a block's leaves is written in two places of the
/// library: where the leaves are listed, for a path
/// (`transaction_tree_leaves`), and where the root is made
/// (`execution_root`), each with a form for a block that was received,
/// given the bytes of its commits as they came (`..._with`). The two say
/// the same: the leaves that are listed are the rule's, in the rule's
/// order (the transactions, the record of failed events, the commits),
/// the tree over them is the block's root, and that root is the one the
/// header is held to. Should one of the two ever be changed without the
/// other, this is where it shows.
#[test]
fn the_leaves_that_are_listed_are_the_leaves_under_the_root() {
    let mut seen = 0;
    for n in [0, 1, 2, 5] {
        for (failed, commits) in [(false, false), (true, false), (false, true), (true, true)] {
            let what = format!("{n} transactions, failedEvents {failed}, deltaCommits {commits}");
            let mut block = block(previous(), n, failed, commits);
            let before = block.header.previous;
            let number = n + usize::from(failed) + usize::from(commits);

            // The block as it is held
            let listed = psibase::transaction_tree_leaves(&block).unwrap();
            assert_eq!(listed, leaves_of(&block), "{what}");
            assert_eq!(listed.len(), number, "{what}");
            let root = root_over(&before, &listed);
            assert_eq!(Ok(root), psibase::execution_root(&block), "{what}");
            assert_eq!(
                bytes_of(root),
                definition::root(&before, &leaves_of(&block)),
                "{what}"
            );
            block.header.trxHash = psibase::trx_hash_of(root.as_ref(), &block.proofHash);
            assert_eq!(
                block.header.trxHash,
                trx_hash_by_definition(&block),
                "{what}"
            );
            assert!(psibase::body_matches_header(&block), "{what}");

            // The block as it was received: the commits' bytes as they
            // lie in its packed bytes.
            let packed = psio::to_pssz(&block);
            let parts = psibase::packed_block_parts(&packed).unwrap();
            assert_eq!(parts.delta_commits.is_some(), commits, "{what}");
            let received =
                psibase::transaction_tree_leaves_with(&block, parts.delta_commits).unwrap();
            assert_eq!(received, listed, "{what}");
            assert_eq!(
                Ok(root_over(&before, &received)),
                psibase::execution_root_with(&block, parts.delta_commits),
                "{what}"
            );
            assert!(
                psibase::received_body_matches_header(&block, &packed),
                "{what}"
            );

            // Whatever bytes the commits came as, also none and bytes
            // that are no packing of commits: the last leaf is of those
            // bytes, and the two forms agree on the tree.
            for bytes in [None, Some(&b""[..]), Some(&b"bytes as they came"[..])] {
                let received = psibase::transaction_tree_leaves_with(&block, bytes).unwrap();
                let without = n + usize::from(failed);
                assert_eq!(received[..without], listed[..without], "{what}");
                assert_eq!(
                    received[without..],
                    bytes
                        .map(definition::delta_commits_leaf)
                        .into_iter()
                        .collect::<Vec<_>>(),
                    "{what}"
                );
                assert_eq!(
                    Ok(root_over(&before, &received)),
                    psibase::execution_root_with(&block, bytes),
                    "{what}"
                );
            }

            // The order is part of the rule wherever there are two
            // leaves: the last two the other way round are another
            // tree, and not the header's.
            if number >= 2 {
                let mut swapped = listed.clone();
                swapped.swap(number - 2, number - 1);
                let other = root_over(&before, &swapped);
                assert_ne!(other, root, "{what}");
                block.header.trxHash = psibase::trx_hash_of(other.as_ref(), &block.proofHash);
                assert!(!psibase::body_matches_header(&block), "{what}");
                assert!(
                    !psibase::received_body_matches_header(&block, &psio::to_pssz(&block)),
                    "{what}"
                );
            }
            seen += 1;
        }
    }
    assert_eq!(seen, 16);
}

// ---------------------------------------------------------------------
// The tree alone: leaves of no meaning.

fn leaf(n: usize) -> Checksum256 {
    sha256(&[&b"a leaf"[..], &(n as u32).to_le_bytes()].concat())
}

fn leaves(n: usize) -> Vec<Checksum256> {
    (0..n).map(leaf).collect()
}

fn bytes_of(root: Option<TreeHash>) -> Vec<u8> {
    root.map_or(Vec::new(), |root| root.as_bytes().to_vec())
}

fn plain(path: &[TreeHash]) -> Vec<Vec<u8>> {
    path.iter().map(|hash| hash.as_bytes().to_vec()).collect()
}

fn typed(path: &[Vec<u8>]) -> Vec<TreeHash> {
    path.iter()
        .map(|hash| TreeHash::from_bytes(hash).expect("32 or 16 bytes"))
        .collect()
}

/// The numbers of leaves the tree is held to the definition for: every
/// one up to 70 and one large one that is no power of two.
fn sizes() -> impl Iterator<Item = usize> {
    (1..=70).chain([812])
}

/// The table of the rule: the nodes of the trees of 2, 3, 5, 6 and 7
/// leaves, bottom up, as `(level, index)` over `[a, b)`; and the three
/// lengths of what a node hashes after `index`.
#[test]
fn the_shape_is_the_one_the_rule_tabulates() {
    let shape = |n: usize| -> Vec<(usize, usize, usize, usize)> {
        definition::nodes(&previous(), &leaves(n))
            .iter()
            .map(|node| (node.level, node.index, node.a, node.b))
            .collect()
    };
    assert!(shape(1).is_empty());
    assert_eq!(shape(2), [(1, 0, 0, 2)]);
    assert_eq!(shape(3), [(1, 0, 0, 2), (2, 0, 0, 3)]);
    assert_eq!(
        shape(5),
        [(1, 0, 0, 2), (1, 1, 2, 4), (2, 0, 0, 4), (3, 0, 0, 5)]
    );
    assert_eq!(
        shape(6),
        [
            (1, 0, 0, 2),
            (1, 1, 2, 4),
            (1, 2, 4, 6),
            (2, 0, 0, 4),
            (3, 0, 0, 6)
        ]
    );
    assert_eq!(
        shape(7),
        [
            (1, 0, 0, 2),
            (1, 1, 2, 4),
            (1, 2, 4, 6),
            (2, 0, 0, 4),
            (2, 1, 4, 7),
            (3, 0, 0, 7)
        ]
    );
    // The right of the top of 3 and of 5 is a lone leaf, of 6 a node; the
    // right of (2, 1) of 7 is the leaf 6.
    let sides = |n: usize, level: usize, index: usize| -> (usize, usize) {
        let nodes = definition::nodes(&previous(), &leaves(n));
        let node = nodes
            .iter()
            .find(|node| (node.level, node.index) == (level, index))
            .unwrap();
        (node.left.len(), node.right.len())
    };
    assert_eq!(sides(3, 1, 0), (32, 32));
    assert_eq!(sides(3, 2, 0), (16, 32));
    assert_eq!(sides(5, 3, 0), (16, 32));
    assert_eq!(sides(6, 3, 0), (16, 16));
    assert_eq!(sides(7, 2, 1), (16, 32));
    assert_eq!(sides(7, 3, 0), (16, 16));
    // No other pair of lengths is ever hashed, and a node at (level,
    // index) is over leaves from index * 2^level on.
    for n in sizes() {
        for node in definition::nodes(&previous(), &leaves(n)) {
            assert!(
                matches!(
                    (node.level, node.left.len(), node.right.len()),
                    (1, 32, 32) | (2.., 16, 16) | (2.., 16, 32)
                ),
                "{n}: {node:?}"
            );
            assert_eq!(node.a, node.index << node.level, "{n}: {node:?}");
            assert_eq!(node.value.len(), 16);
        }
    }
}

/// The tree fed one leaf at a time is the tree of the definition after
/// every leaf, and it keeps one hash for each bit of the number of
/// leaves.
#[test]
fn the_growing_tree_is_the_tree_after_every_leaf() {
    for before in [previous(), [0; 32].into()] {
        let all = leaves(2500);
        let mut tree = TransactionTree::new(before);
        assert_eq!(tree.root(), None);
        assert_eq!(tree.count(), 0);
        for (n, leaf) in all.iter().enumerate() {
            tree.push(*leaf);
            let n = n + 1;
            assert_eq!(tree.count() as usize, n);
            // (every number up to 812, then some)
            if n <= 812 || n % 97 == 0 || n == all.len() {
                let root = tree.root();
                assert_eq!(
                    bytes_of(root),
                    definition::root(&before, &all[..n]),
                    "{n} leaves"
                );
                assert_eq!(root.unwrap().is_leaf(), n == 1, "{n} leaves");
            }
        }
        assert_eq!(tree.previous(), &before);
    }
}

/// Every leaf's path is the definition's, has the form the place and the
/// number give, and folds to the root; by the library's fold and by the
/// definition's.
#[test]
fn every_path_is_the_definitions_and_folds_to_the_root() {
    let before = previous();
    let mut paths = 0;
    for n in sizes() {
        let all = leaves(n);
        let root = definition::root(&before, &all);
        for place in 0..n {
            let path = transaction_tree_path(&all, place as u32, &before).unwrap();
            let by_definition = definition::path(&before, &all, 0, n, place);
            assert_eq!(plain(&path), by_definition, "{place} of {n}");
            let form = definition::form(0, n, place);
            assert_eq!(
                path.iter().map(|h| h.as_bytes().len()).collect::<Vec<_>>(),
                form.iter().map(|step| step.other).collect::<Vec<_>>(),
                "{place} of {n}"
            );
            assert_eq!(
                bytes_of(fold_transaction_tree_path(
                    &all[place],
                    place as u32,
                    n as u32,
                    &path,
                    &before
                )),
                root,
                "{place} of {n}"
            );
            assert_eq!(
                definition::fold(&before, &all[place], place, n, &by_definition),
                Some(root.clone()),
                "{place} of {n}"
            );
            paths += 1;
        }
        assert_eq!(transaction_tree_path(&all, n as u32, &before), None);
    }
    assert_eq!(transaction_tree_path(&[], 0, &before), None);
    assert_eq!(
        transaction_tree_path(&leaves(1), 0, &before),
        Some(Vec::new()),
        "a tree of one leaf has the empty path"
    );
    assert_eq!(paths, (1..=70).sum::<usize>() + 812);
}

/// A path that folds to the root proves the leaf and its place: the same
/// path gives the root for no other place and for no other leaf.
#[test]
fn a_path_folds_to_the_root_for_its_leaf_at_its_place_only() {
    let before = previous();
    for n in sizes() {
        let all = leaves(n);
        let root = definition::root(&before, &all);
        // (every place of a small tree; some of the large one)
        let places: Vec<usize> = if n <= 70 {
            (0..n).collect()
        } else {
            vec![0, 1, 2, 511, 512, 767, 768, 800, 807, 808, 810, 811]
        };
        for &place in &places {
            let path = transaction_tree_path(&all, place as u32, &before).unwrap();
            let by_definition = plain(&path);
            for other in 0..n + 3 {
                let folded =
                    fold_transaction_tree_path(&all[place], other as u32, n as u32, &path, &before);
                assert_eq!(
                    bytes_of(folded),
                    definition::fold(&before, &all[place], other, n, &by_definition)
                        .unwrap_or_default(),
                    "{place} of {n} folded at {other}"
                );
                assert!(folded.is_none() || other < n);
                assert_eq!(
                    bytes_of(folded) == root,
                    other == place,
                    "{place} of {n} folded at {other}"
                );
            }
            // Another leaf at the place.
            let folded =
                fold_transaction_tree_path(&leaf(n + 9), place as u32, n as u32, &path, &before);
            assert_ne!(bytes_of(folded), root, "another leaf at {place} of {n}");
        }
    }
}

/// The number of leaves is held only as far as it changes the form of the
/// path. With another number the path folds to the root if and only if
/// the path of that place has the same form under both numbers; where
/// the forms differ in the number or the lengths of the hashes there is
/// no root at all.
#[test]
fn another_number_of_leaves_folds_to_the_root_only_where_the_form_is_the_same() {
    let before = previous();
    let (mut same, mut different) = (0, 0);
    for n in 1..=70usize {
        let all = leaves(n);
        let root = definition::root(&before, &all);
        for place in 0..n {
            let path = transaction_tree_path(&all, place as u32, &before).unwrap();
            let form = definition::form(0, n, place);
            for other in 0..=75usize {
                let folded = fold_transaction_tree_path(
                    &all[place],
                    place as u32,
                    other as u32,
                    &path,
                    &before,
                );
                assert_eq!(
                    bytes_of(folded),
                    definition::fold(&before, &all[place], place, other, &plain(&path))
                        .unwrap_or_default(),
                    "{place} of {n} folded as of {other}"
                );
                if other <= place {
                    assert_eq!(folded, None, "{place} of {n} folded as of {other}");
                    continue;
                }
                let other_form = definition::form(0, other, place);
                assert_eq!(
                    bytes_of(folded) == root,
                    other_form == form,
                    "{place} of {n} folded as of {other}"
                );
                // No root at all where the hashes are not those the
                // form asks for; another root where only a level, an
                // index or a side differs.
                let lengths = |form: &[definition::Step]| -> Vec<usize> {
                    form.iter().map(|step| step.other).collect()
                };
                assert_eq!(
                    folded.is_some(),
                    lengths(&other_form) == lengths(&form),
                    "{place} of {n} folded as of {other}"
                );
                if other != n {
                    if other_form == form {
                        same += 1
                    } else {
                        different += 1
                    }
                }
            }
        }
    }
    assert!(same > 1000 && different > 1000, "{same} {different}");

    // The three cases the rule names.
    let fold_as = |place: usize, n: usize, other: usize| -> (Vec<u8>, Vec<u8>) {
        let all = leaves(n);
        let path = transaction_tree_path(&all, place as u32, &before).unwrap();
        (
            bytes_of(fold_transaction_tree_path(
                &all[place],
                place as u32,
                other as u32,
                &path,
                &before,
            )),
            definition::root(&before, &all),
        )
    };
    // Leaf 0 of 6 and leaf 0 of 7 have paths of one form.
    assert_eq!(definition::form(0, 6, 0), definition::form(0, 7, 0));
    let (folded, root) = fold_as(0, 6, 7);
    assert_eq!(folded, root);
    let (folded, root) = fold_as(0, 7, 6);
    assert_eq!(folded, root);
    // Leaf 0 of 5 and of 6: the last other side is a lone leaf under 5
    // and a node under 6.
    assert_eq!(
        definition::form(0, 5, 0).last().unwrap().other,
        32,
        "a lone leaf"
    );
    assert_eq!(definition::form(0, 6, 0).last().unwrap().other, 16);
    assert!(fold_as(0, 5, 6).0.is_empty());
    assert!(fold_as(0, 6, 5).0.is_empty());
    // Leaf 4 of 6 and of 7: two hashes and three.
    assert_eq!(
        (
            definition::form(0, 6, 4).len(),
            definition::form(0, 7, 4).len()
        ),
        (2, 3)
    );
    assert!(fold_as(4, 6, 7).0.is_empty());
    assert!(fold_as(4, 7, 6).0.is_empty());
}

/// Folding is strict, and what it folds is every byte it is given: no
/// root at all for a path with a hash too few, a hash too many or a hash
/// of the other length; another root for any hash changed in one bit and
/// for another block before.
#[test]
fn a_path_that_is_changed_does_not_fold_to_the_root() {
    let before = previous();
    let elsewhere = sha256(b"another block before");
    for n in sizes() {
        let all = leaves(n);
        let root = definition::root(&before, &all);
        let places: Vec<usize> = if n <= 70 {
            (0..n).collect()
        } else {
            vec![0, 511, 512, 808, 811]
        };
        for &place in &places {
            let path = transaction_tree_path(&all, place as u32, &before).unwrap();
            let fold = |path: &[TreeHash], previous: &Checksum256| {
                fold_transaction_tree_path(&all[place], place as u32, n as u32, path, previous)
            };
            assert_eq!(bytes_of(fold(&path, &before)), root);
            // Every node is mixed with the block before; a tree of one
            // leaf has no node, and its root is the leaf wherever it is.
            assert_eq!(
                bytes_of(fold(&path, &elsewhere)) == root,
                n == 1,
                "{place} of {n}"
            );
            // A hash too few, a hash too many.
            if let Some((_, shorter)) = path.split_last() {
                assert_eq!(fold(shorter, &before), None, "{place} of {n}");
            }
            for more in [TreeHash::Leaf(leaf(0)), TreeHash::Node([7; 16])] {
                let longer = [&path[..], &[more]].concat();
                assert_eq!(fold(&longer, &before), None, "{place} of {n}");
            }
            for at in 0..path.len() {
                // One bit of the hash changed, at either end of it.
                for bit in [0, path[at].as_bytes().len() * 8 - 1] {
                    let mut bytes = path[at].as_bytes().to_vec();
                    bytes[bit / 8] ^= 1 << (bit % 8);
                    let mut changed = path.clone();
                    changed[at] = TreeHash::from_bytes(&bytes).unwrap();
                    let folded = fold(&changed, &before);
                    assert!(folded.is_some(), "{place} of {n}");
                    assert_ne!(bytes_of(folded), root, "{place} of {n}, hash {at}");
                }
                // The hash in the other length: a node's 16 bytes made
                // 32 with zeros, a leaf's 32 cut to 16.
                let mut changed = path.clone();
                changed[at] = match path[at] {
                    TreeHash::Node(node) => {
                        let mut leaf = [0u8; 32];
                        leaf[..16].copy_from_slice(&node);
                        TreeHash::Leaf(leaf.into())
                    }
                    TreeHash::Leaf(leaf) => TreeHash::Node(leaf[..16].try_into().unwrap()),
                };
                assert_eq!(fold(&changed, &before), None, "{place} of {n}, hash {at}");
            }
        }
    }
    // No place is below no leaves.
    assert_eq!(
        fold_transaction_tree_path(&leaf(0), 0, 0, &[], &before),
        None
    );
    // One leaf: the empty path, and the leaf is the root.
    assert_eq!(
        fold_transaction_tree_path(&leaf(0), 0, 1, &[], &before),
        Some(TreeHash::Leaf(leaf(0)))
    );
    // The largest numbers a place and a number of leaves can be: no
    // panic, and no root from a path that is not theirs.
    assert_eq!(
        fold_transaction_tree_path(&leaf(0), u32::MAX - 1, u32::MAX, &[], &before),
        None
    );
    let long = vec![TreeHash::Node([1; 16]); 40];
    assert_eq!(
        fold_transaction_tree_path(&leaf(0), u32::MAX - 1, u32::MAX, &long, &before),
        None
    );
    assert_eq!(
        fold_transaction_tree_path(&leaf(0), 0, u32::MAX, &long, &before),
        None
    );
}

/// 2^31 and the largest number of leaves, 2^32 - 1.
const HALF: usize = 1 << 31;
const MOST: usize = u32::MAX as usize;

/// A leaf and the hashes of a path for a place and a number of leaves
/// that no block has, but that a proof can name: fixed bytes, the hash
/// at step `i` (from 0, from the leaf up) cut to the length the form of
/// the path gives it.
fn any_leaf() -> Checksum256 {
    sha256(b"psibase transaction tree vector fold leaf")
}
fn any_hash(i: usize, length: usize) -> Vec<u8> {
    let text = b"psibase transaction tree vector fold path";
    sha256(&[&text[..], &definition::le32(i)].concat())[..length].to_vec()
}
fn any_path(place: usize, number: usize) -> Vec<Vec<u8>> {
    definition::form(0, number, place)
        .iter()
        .enumerate()
        .map(|(i, step)| any_hash(i, step.other))
        .collect()
}

/// Whoever hands over a path names the place and the number of leaves
/// to fold it with: any two 32-bit numbers. Above 2^31 leaves the top
/// node is at level 32, a node's first leaf times its size needs more
/// than 32 bits, and the largest power of two below the number is 2^31.
/// Folding gives what the definition gives for every such place and
/// number, or no root for the three faults: never a panic, never a value
/// from a number that wrapped. (Run with and without `--release`: a
/// shift by 32 or a sum past 2^32 panics in the one and wraps in the
/// other.)
#[test]
fn a_path_folds_as_the_definition_says_up_to_the_largest_number_of_leaves() {
    let before = previous();
    let leaf = any_leaf();
    let fold = |place: usize, number: usize, path: &[Vec<u8>]| {
        fold_transaction_tree_path(&leaf, place as u32, number as u32, &typed(path), &before)
            .map(|folded| folded.as_bytes().to_vec())
    };
    let node = |level: usize, index: usize, left: &[u8], right: &[u8]| {
        definition::node(&before, level, index, left, right)
    };

    // By hand. The last leaf of 2^31 + 1: the other side is the tree over
    // the first 2^31 leaves, and the one node is the top, level 32.
    let path = any_path(HALF, HALF + 1);
    assert_eq!(path.iter().map(Vec::len).collect::<Vec<_>>(), [16]);
    assert_eq!(
        fold(HALF, HALF + 1, &path),
        Some(node(32, 0, &path[0], &leaf[..]))
    );
    // Two hashes where that path has one: no root.
    assert_eq!(
        fold(HALF, HALF + 1, &[any_hash(0, 16), any_hash(1, 16)]),
        None
    );

    // Leaf 0 of 2^32 - 1: on the left all the way, 32 nodes, each the
    // first of its level. The other side is leaf 1, then a node.
    let path = any_path(0, MOST);
    let mut lengths = vec![16; 32];
    lengths[0] = 32;
    assert_eq!(path.iter().map(Vec::len).collect::<Vec<_>>(), lengths);
    let mut tree = leaf.to_vec();
    for level in 1..=32 {
        tree = node(level, 0, &tree, &path[level - 1]);
    }
    assert_eq!(fold(0, MOST, &path), Some(tree));

    // The last leaf of 2^32 - 1 (place 2^32 - 2): it has no leaf beside
    // it, so its first node is at level 2, and it is on the right all
    // the way: 31 nodes, each the last of its level, the other side the
    // tree over the 2, 4, ... 2^31 leaves before.
    let path = any_path(MOST - 1, MOST);
    assert_eq!(path.iter().map(Vec::len).collect::<Vec<_>>(), [16; 31]);
    let mut tree = leaf.to_vec();
    for level in 2..=32 {
        tree = node(level, (1 << (32 - level)) - 1, &path[level - 2], &tree);
    }
    assert_eq!(fold(MOST - 1, MOST, &path), Some(tree));

    // And by the definition, for numbers on both sides of 2^31 and up to
    // the largest, at places at both ends, on both sides of each half
    // and scattered.
    let mut checked = 0;
    let mut at_level_32 = 0;
    for number in [
        HALF - 1,
        HALF,
        HALF + 1,
        HALF + 2,
        HALF + 3,
        HALF + (1 << 30),
        HALF + (1 << 30) + 1,
        MOST - 0x1234_5678,
        MOST - 2,
        MOST - 1,
        MOST,
    ] {
        let mut places = vec![
            0,
            1,
            2,
            (1 << 30) - 1,
            1 << 30,
            HALF - 2,
            HALF - 1,
            HALF,
            HALF + 1,
            HALF + (1 << 30) - 1,
            HALF + (1 << 30),
            number / 3,
            number - 3,
            number - 2,
            number - 1,
        ];
        places.extend((1..=40).map(|i| (i * 0x9e37_79b9_usize) % number));
        places.retain(|&place| place < number);
        for place in places {
            let form = definition::form(0, number, place);
            let path = any_path(place, number);
            let expected = definition::fold(&before, &leaf, place, number, &path);
            assert!(expected.is_some(), "{place} of {number}");
            assert_eq!(fold(place, number, &path), expected, "{place} of {number}");
            at_level_32 += usize::from(form.last().unwrap().level == 32);
            // The three faults, at these sizes: a hash too few, a hash
            // too many, each hash in the other length.
            assert_eq!(
                fold(place, number, &path[..path.len() - 1]),
                None,
                "{place} of {number}"
            );
            let longer = [&path[..], &[any_hash(99, 16)]].concat();
            assert_eq!(fold(place, number, &longer), None, "{place} of {number}");
            for at in 0..path.len() {
                let mut changed = path.clone();
                changed[at] = any_hash(at, 48 - path[at].len());
                assert_eq!(
                    fold(place, number, &changed),
                    None,
                    "{place} of {number}, hash {at}"
                );
            }
            checked += 1;
        }
        // No such place.
        assert_eq!(fold(number, number, &any_path(number - 1, number)), None);
    }
    assert!(
        checked > 400 && at_level_32 > 300,
        "{checked} {at_level_32}"
    );
}

// ---------------------------------------------------------------------
// doc/consensus/vectors/transaction-tree.json

fn vector_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../doc/consensus/vectors/transaction-tree.json")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hexes(items: &[Vec<u8>]) -> Value {
    Value::Array(items.iter().map(|i| Value::String(hex(i))).collect())
}

/// The id of transaction `i` of every case of the file: of no
/// transaction, so that a reader can make the ids of the large case.
fn vector_id(i: usize) -> Checksum256 {
    sha256(
        &[
            &b"psibase transaction tree vector transaction"[..],
            &definition::le32(i),
        ]
        .concat(),
    )
}

/// The subjective data of transaction `i` of every case of the file:
/// none where `i mod 5` is 3, else what a transaction of a chain has.
fn vector_subjective(i: usize) -> Vec<Vec<u8>> {
    if i % 5 == 3 {
        Vec::new()
    } else {
        subjective(i)
    }
}

/// What every case of the file has in the place of `proofHash`.
fn vector_proof_hash() -> Checksum256 {
    sha256(b"psibase transaction tree vector proofs")
}

struct Case {
    name: String,
    previous: Checksum256,
    transactions: usize,
    failed: Option<Vec<u8>>,
    commits: Option<Vec<u8>>,
}

impl Case {
    fn leaves(&self) -> Vec<Checksum256> {
        let mut leaves: Vec<Checksum256> = (0..self.transactions)
            .map(|i| {
                let mut bytes = vec![0x00];
                bytes.extend_from_slice(&vector_id(i)[..]);
                bytes.extend_from_slice(&sha256(&definition::list(&vector_subjective(i)))[..]);
                sha256(&bytes)
            })
            .collect();
        if let Some(record) = &self.failed {
            leaves.push(definition::failed_events_leaf(record));
        }
        if let Some(commits) = &self.commits {
            leaves.push(definition::delta_commits_leaf(commits));
        }
        leaves
    }
}

/// The transactions of the large case, and the places its paths are
/// given for among them (those of its sections are given too).
const LARGE: usize = 812;
const LARGE_PLACES: [usize; 6] = [0, 1, 511, 512, 810, 811];

fn cases() -> Vec<Case> {
    let sections = |failed: bool, commits: bool| {
        (
            failed.then(failed_events),
            commits.then(|| psio::to_pssz(&delta_commits())),
        )
    };
    let words = |n: usize, failed: bool, commits: bool| {
        let mut name = match n {
            0 => "no transaction".to_string(),
            1 => "1 transaction".to_string(),
            n => format!("{n} transactions"),
        };
        if failed {
            name += ", failedEvents";
        }
        if commits {
            name += ", deltaCommits";
        }
        name
    };
    let mut cases = Vec::new();
    for n in (0..=9).chain([LARGE]) {
        for (failed, commits) in [(false, false), (true, false), (false, true), (true, true)] {
            let (failed_events, delta_commits) = sections(failed, commits);
            cases.push(Case {
                name: words(n, failed, commits),
                previous: previous(),
                transactions: n,
                failed: failed_events,
                commits: delta_commits,
            });
        }
    }
    // A chain's first block: nothing before it.
    for n in [0, 1, 2, 5] {
        cases.push(Case {
            name: format!("the first block, {}", words(n, false, false)),
            previous: [0; 32].into(),
            transactions: n,
            failed: None,
            commits: None,
        });
    }
    // A section that is there and has no bytes has its leaf.
    cases.push(Case {
        name: "2 transactions, failedEvents of no bytes".to_string(),
        previous: previous(),
        transactions: 2,
        failed: Some(Vec::new()),
        commits: None,
    });
    cases
}

/// The file's member `folds`: what folding gives for inputs that are
/// and are not a leaf's own path. Each is (what, the case's number of
/// transactions, the leaf's place, what is changed).
#[derive(Clone, Copy)]
enum Change {
    Nothing,
    Number(usize),
    Place(usize),
    BitOfHash(usize),
    OtherLength(usize),
    OneHashLess,
    OneHashMore,
    Previous,
    Leaf,
}

fn folds() -> Vec<(&'static str, usize, usize, Change)> {
    use Change::*;
    vec![
        ("leaf 0 of 6, its own path", 6, 0, Nothing),
        (
            "leaf 0 of 6 folded as leaf 0 of 7: the paths have one form, so it folds to the root",
            6,
            0,
            Number(7),
        ),
        (
            "leaf 0 of 6 folded as leaf 0 of 8: one form again",
            6,
            0,
            Number(8),
        ),
        (
            "leaf 0 of 5 folded as leaf 0 of 6: the last hash is a lone leaf's under 5 and would be \
             a node's under 6",
            5,
            0,
            Number(6),
        ),
        (
            "leaf 4 of 6 folded as leaf 4 of 7: two hashes where 7 gives three",
            6,
            4,
            Number(7),
        ),
        (
            "leaf 0 of 6 folded as leaf 0 of 4: three hashes where 4 gives two",
            6,
            0,
            Number(4),
        ),
        (
            "leaf 2 of 6 folded at place 3: the hashes have the lengths place 3 gives, and fold to \
             another value",
            6,
            2,
            Place(3),
        ),
        (
            "leaf 0 of 6 folded at place 4: the path of place 4 has another form",
            6,
            0,
            Place(4),
        ),
        ("leaf 3 of 6 folded at place 6, which 6 leaves do not have", 6, 3, Place(6)),
        ("leaf 5 of 9, one bit of the first hash of its path changed", 9, 5, BitOfHash(0)),
        ("leaf 5 of 9, one bit of the last hash of its path changed", 9, 5, BitOfHash(3)),
        (
            "leaf 5 of 9, the second hash of its path (a node, 16 bytes) made 32 bytes with zeros",
            9,
            5,
            OtherLength(1),
        ),
        (
            "leaf 5 of 9, the first hash of its path (a leaf, 32 bytes) cut to its first 16",
            9,
            5,
            OtherLength(0),
        ),
        ("leaf 5 of 9, its path without its last hash", 9, 5, OneHashLess),
        ("leaf 5 of 9, its path and one hash more", 9, 5, OneHashMore),
        ("leaf 5 of 9 folded for another block before", 9, 5, Previous),
        ("another leaf at place 5 of 9", 9, 5, Leaf),
        ("the one leaf of a block, its own (empty) path", 1, 0, Nothing),
        (
            "the one leaf of a block folded for another block before: no node is made, so it is \
             the root all the same",
            1,
            0,
            Previous,
        ),
        ("the one leaf of a block with a hash in its path", 1, 0, OneHashMore),
        ("leaf 811 of 812, its own path", LARGE, 811, Nothing),
        ("leaf 811 of 812 folded as leaf 811 of 813", LARGE, 811, Number(813)),
        (
            "leaf 0 of 812 folded as leaf 0 of 1024: one form",
            LARGE,
            0,
            Number(1024),
        ),
    ]
}

/// The folds of the file that are of no case: a place and a number of
/// leaves that need the 32nd bit. (what, the place, the number of
/// leaves, the path.) The first three have the path of their form, the
/// last a hash more than its form.
fn folds_of_no_case() -> Vec<(&'static str, usize, usize, Vec<Vec<u8>>)> {
    vec![
        (
            "the last leaf of 2^31 + 1 leaves (place 2^31): one hash, a node; the node made is \
             at level 32, index 0, the hash on its left",
            HALF,
            HALF + 1,
            any_path(HALF, HALF + 1),
        ),
        (
            "the last leaf of 2^32 - 1 leaves (place 2^32 - 2): 31 hashes, each a node; the \
             nodes made are at levels 2 to 32",
            MOST - 1,
            MOST,
            any_path(MOST - 1, MOST),
        ),
        (
            "leaf 0 of 2^32 - 1 leaves: 32 hashes, a leaf and 31 nodes; the nodes made are at \
             levels 1 to 32, each at index 0",
            0,
            MOST,
            any_path(0, MOST),
        ),
        (
            "the last leaf of 2^31 + 1 leaves (place 2^31) with two hashes where its path has one",
            HALF,
            HALF + 1,
            vec![any_hash(0, 16), any_hash(1, 16)],
        ),
    ]
}

fn made() -> Value {
    let all = cases();
    let cases_json: Vec<Value> = all
        .iter()
        .map(|case| {
            let leaves = case.leaves();
            let root = definition::root(&case.previous, &leaves);
            let large = case.transactions == LARGE;
            let mut out = serde_json::Map::new();
            out.insert("name".into(), json!(case.name));
            out.insert("previous".into(), json!(hex(&case.previous[..])));
            out.insert("numberOfTransactions".into(), json!(case.transactions));
            if !large {
                out.insert(
                    "transactions".into(),
                    (0..case.transactions)
                        .map(|i| {
                            json!({
                                "id": hex(&vector_id(i)[..]),
                                "subjectiveData": hexes(&vector_subjective(i)),
                                "subjectiveDataHash":
                                    hex(&sha256(&definition::list(&vector_subjective(i)))[..]),
                            })
                        })
                        .collect(),
                );
            }
            out.insert(
                "failedEvents".into(),
                case.failed.as_ref().map_or(Value::Null, |f| json!(hex(f))),
            );
            out.insert(
                "deltaCommits".into(),
                case.commits.as_ref().map_or(Value::Null, |c| json!(hex(c))),
            );
            out.insert("numberOfLeaves".into(), json!(leaves.len()));
            let places: Vec<usize> = if large {
                LARGE_PLACES
                    .into_iter()
                    .chain(case.transactions..leaves.len())
                    .collect()
            } else {
                out.insert(
                    "leaves".into(),
                    leaves.iter().map(|leaf| json!(hex(&leaf[..]))).collect(),
                );
                out.insert(
                    "nodes".into(),
                    definition::nodes(&case.previous, &leaves)
                        .iter()
                        .map(|node| {
                            json!({
                                "level": node.level,
                                "index": node.index,
                                "left": hex(&node.left),
                                "right": hex(&node.right),
                                "value": hex(&node.value),
                            })
                        })
                        .collect(),
                );
                (0..leaves.len()).collect()
            };
            out.insert("executionRoot".into(), json!(hex(&root)));
            out.insert("proofHash".into(), json!(hex(&vector_proof_hash()[..])));
            out.insert(
                "trxHash".into(),
                json!(hex(&definition::trx_hash(&root, &vector_proof_hash())[..])),
            );
            out.insert(
                "paths".into(),
                places
                    .into_iter()
                    .map(|place| {
                        json!({
                            "place": place,
                            "leaf": hex(&leaves[place][..]),
                            "path": hexes(&definition::path(
                                &case.previous,
                                &leaves,
                                0,
                                leaves.len(),
                                place,
                            )),
                        })
                    })
                    .collect(),
            );
            Value::Object(out)
        })
        .collect();

    let mut folds_json: Vec<Value> = folds()
        .into_iter()
        .map(|(what, transactions, place, change)| {
            let case = all
                .iter()
                .find(|case| {
                    case.transactions == transactions
                        && case.failed.is_none()
                        && case.commits.is_none()
                })
                .unwrap();
            let leaves = case.leaves();
            let root = definition::root(&case.previous, &leaves);
            let mut previous = case.previous;
            let mut leaf = leaves[place];
            let mut at = place;
            let mut number = leaves.len();
            let mut path = definition::path(&case.previous, &leaves, 0, leaves.len(), place);
            match change {
                Change::Nothing => {}
                Change::Number(other) => number = other,
                Change::Place(other) => at = other,
                Change::BitOfHash(hash) => path[hash][5] ^= 0x10,
                Change::OtherLength(hash) => match path[hash].len() {
                    16 => path[hash].resize(32, 0),
                    _ => path[hash].truncate(16),
                },
                Change::OneHashLess => {
                    path.pop();
                }
                Change::OneHashMore => path.push(vec![0x5a; 16]),
                Change::Previous => previous = sha256(b"another block before"),
                Change::Leaf => leaf = sha256(b"another leaf"),
            }
            let folded = definition::fold(&previous, &leaf, at, number, &path);
            json!({
                "what": what,
                "of": case.name,
                "previous": hex(&previous[..]),
                "leaf": hex(&leaf[..]),
                "place": at,
                "numberOfLeaves": number,
                "path": hexes(&path),
                "folded": folded.as_ref().map(|f| hex(f)),
                "executionRoot": hex(&root),
                "isTheRoot": folded.as_ref() == Some(&root),
            })
        })
        .collect();
    folds_json.extend(
        folds_of_no_case()
            .into_iter()
            .map(|(what, place, number, path)| {
                let folded = definition::fold(&previous(), &any_leaf(), place, number, &path);
                json!({
                    "what": what,
                    "of": Value::Null,
                    "previous": hex(&previous()[..]),
                    "leaf": hex(&any_leaf()[..]),
                    "place": place,
                    "numberOfLeaves": number,
                    "path": hexes(&path),
                    "folded": folded.as_ref().map(|f| hex(f)),
                    "executionRoot": Value::Null,
                    "isTheRoot": false,
                })
            }),
    );

    json!({
        "description": "The tree under a block header's trxHash (doc/consensus/block-sections.md, \
                        section 2; the members are described in doc/consensus/vectors/README.md). \
                        Bytes are lower-case hex.",
        "cases": cases_json,
        "folds": folds_json,
    })
}

/// The file is what the definition gives, and the library gives what the
/// file says: every leaf from its inputs, every node, every root and
/// `trxHash`, every path, and every fold. Written again with
/// `PSIBASE_WRITE_TRANSACTION_TREE_VECTORS=1`.
#[test]
fn the_tree_is_as_the_vectors_say() {
    if std::env::var_os("PSIBASE_WRITE_TRANSACTION_TREE_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(vector_path(), text).unwrap();
    }
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(vector_path()).unwrap()).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let bytes = |v: &Value| unhex(v.as_str().unwrap());
    let hash = |v: &Value| -> Checksum256 { unhex(v.as_str().unwrap()).try_into().unwrap() };
    let number = |v: &Value| v.as_u64().unwrap() as usize;
    let list_of = |v: &Value| v.as_array().unwrap().iter().map(&bytes).collect::<Vec<_>>();

    let cases = file["cases"].as_array().unwrap();
    let mut seen_leaves = std::collections::BTreeSet::new();
    let mut roots = std::collections::BTreeSet::new();
    for case in cases {
        let name = text(&case["name"]);
        let previous = hash(&case["previous"]);
        let transactions = number(&case["numberOfTransactions"]);
        let failed = (!case["failedEvents"].is_null()).then(|| bytes(&case["failedEvents"]));
        let commits = (!case["deltaCommits"].is_null()).then(|| bytes(&case["deltaCommits"]));
        let large = case.get("leaves").is_none();
        assert_eq!(large, transactions == LARGE, "{name}");

        // The leaves, from their inputs, as a producer feeds them.
        let mut hashes = BlockHashes::new(previous);
        let mut leaves = Vec::new();
        for i in 0..transactions {
            let (id, subjective) = if large {
                (vector_id(i), vector_subjective(i))
            } else {
                let listed = &case["transactions"][i];
                assert_eq!(
                    hash(&listed["subjectiveDataHash"]),
                    psibase::subjective_data_hash(&list_of(&listed["subjectiveData"])),
                    "{name}, transaction {i}"
                );
                (hash(&listed["id"]), list_of(&listed["subjectiveData"]))
            };
            leaves.push(psibase::transaction_leaf(
                &id,
                &psibase::subjective_data_hash(&subjective),
            ));
            hashes.push_transaction_id(&id, &subjective);
        }
        if let Some(record) = &failed {
            leaves.push(psibase::failed_events_leaf(record));
            hashes.push_failed_events(record);
        }
        if let Some(packed) = &commits {
            leaves.push(psibase::delta_commits_leaf(packed));
            hashes.push_delta_commits(packed);
        }
        assert_eq!(leaves.len(), number(&case["numberOfLeaves"]), "{name}");
        assert_eq!(
            leaves.len(),
            transactions + usize::from(failed.is_some()) + usize::from(commits.is_some())
        );
        seen_leaves.insert(leaves.len());
        if !large {
            assert_eq!(
                leaves.iter().map(|leaf| leaf.to_vec()).collect::<Vec<_>>(),
                list_of(&case["leaves"]),
                "{name}"
            );
            assert_eq!(case["transactions"].as_array().unwrap().len(), transactions);
            // Every node, from its two sides; and no node but these.
            let nodes = case["nodes"].as_array().unwrap();
            assert_eq!(nodes.len(), leaves.len().saturating_sub(1), "{name}");
            for node in nodes {
                let side = |v: &Value| TreeHash::from_bytes(&bytes(v)).unwrap();
                assert_eq!(
                    psibase::tree_node(
                        &previous,
                        number(&node["level"]) as u32,
                        number(&node["index"]) as u32,
                        &side(&node["left"]),
                        &side(&node["right"]),
                    )
                    .to_vec(),
                    bytes(&node["value"]),
                    "{name}: {node}"
                );
            }
            // (the last node is the top one)
            if let Some(top) = nodes.last() {
                assert_eq!(top["value"], case["executionRoot"], "{name}");
            }
        }

        // The root, three ways, and the header's hash.
        let root = bytes(&case["executionRoot"]);
        assert_eq!(
            root.len(),
            match leaves.len() {
                0 => 0,
                1 => 32,
                _ => 16,
            },
            "{name}"
        );
        assert_eq!(bytes_of(hashes.execution_root()), root, "{name}");
        let mut tree = TransactionTree::new(previous);
        for leaf in &leaves {
            tree.push(*leaf);
        }
        assert_eq!(bytes_of(tree.root()), root, "{name}");
        assert_eq!(definition::root(&previous, &leaves), root, "{name}");
        let proof_hash = hash(&case["proofHash"]);
        assert_eq!(
            psibase::trx_hash_of(tree.root().as_ref(), &proof_hash).to_vec(),
            bytes(&case["trxHash"]),
            "{name}"
        );
        assert_eq!(
            sha256(&[&root[..], &proof_hash[..]].concat()).to_vec(),
            bytes(&case["trxHash"]),
            "{name}"
        );
        roots.insert(root.clone());

        // The paths: made, and folded.
        let paths = case["paths"].as_array().unwrap();
        if !large {
            assert_eq!(paths.len(), leaves.len(), "{name}: a path for every leaf");
        }
        for listed in paths {
            let place = number(&listed["place"]);
            assert_eq!(
                hash(&listed["leaf"]),
                leaves[place],
                "{name}, place {place}"
            );
            let path = transaction_tree_path(&leaves, place as u32, &previous).unwrap();
            assert_eq!(
                plain(&path),
                list_of(&listed["path"]),
                "{name}, place {place}"
            );
            assert_eq!(
                bytes_of(fold_transaction_tree_path(
                    &leaves[place],
                    place as u32,
                    leaves.len() as u32,
                    &typed(&list_of(&listed["path"])),
                    &previous,
                )),
                root,
                "{name}, place {place}"
            );
        }
    }
    // 0 to 9 transactions with and without each section, and the large
    // block: every number of leaves from 0 to 11, and 812 to 814.
    assert_eq!(
        seen_leaves.into_iter().collect::<Vec<_>>(),
        (0..=11).chain(LARGE..=LARGE + 2).collect::<Vec<_>>()
    );
    // No two cases have one root, but the first block's of no and of one
    // transaction: a tree without a node is the same after any block.
    assert_eq!(roots.len(), cases.len() - 2);

    // The folds: the library gives what the file says for each, a root
    // or none.
    let folds = file["folds"].as_array().unwrap();
    let (mut roots, mut others, mut none) = (0, 0, 0);
    let mut of_no_case = Vec::new();
    for fold in folds {
        let what = text(&fold["what"]);
        let hashes = list_of(&fold["path"]);
        // A hash that is neither 32 nor 16 bytes is no hash of a path.
        let path: Option<Vec<TreeHash>> = hashes.iter().map(|h| TreeHash::from_bytes(h)).collect();
        let folded = path.and_then(|path| {
            fold_transaction_tree_path(
                &hash(&fold["leaf"]),
                number(&fold["place"]) as u32,
                number(&fold["numberOfLeaves"]) as u32,
                &path,
                &hash(&fold["previous"]),
            )
        });
        let expected = (!fold["folded"].is_null()).then(|| bytes(&fold["folded"]));
        assert_eq!(folded.map(|f| f.as_bytes().to_vec()), expected, "{what}");
        let is_the_root = fold["isTheRoot"].as_bool().unwrap();
        if fold["of"].is_null() {
            // Of no case: a place and a number of leaves no block has.
            // There is no root to hold what it folds to against.
            assert!(fold["executionRoot"].is_null() && !is_the_root, "{what}");
            of_no_case.push((
                number(&fold["place"]),
                number(&fold["numberOfLeaves"]),
                hashes.len(),
                expected.is_some(),
            ));
            continue;
        }
        assert_eq!(
            expected == Some(bytes(&fold["executionRoot"])),
            is_the_root,
            "{what}"
        );
        match (&expected, is_the_root) {
            (Some(_), true) => roots += 1,
            (Some(_), false) => others += 1,
            (None, _) => none += 1,
        }
        // The root named is that of the case named.
        let of = cases
            .iter()
            .find(|case| case["name"] == fold["of"])
            .unwrap();
        assert_eq!(of["executionRoot"], fold["executionRoot"], "{what}");
    }
    assert!(
        roots >= 6 && others >= 5 && none >= 9,
        "{roots} {others} {none}"
    );
    // (the place, the number of leaves, the hashes of the path, whether
    // it folds to a value)
    assert_eq!(
        of_no_case,
        [
            (HALF, HALF + 1, 1, true),
            (MOST - 1, MOST, 31, true),
            (0, MOST, 32, true),
            (HALF, HALF + 1, 2, false),
        ]
    );

    // The file is what this test would write.
    assert_eq!(
        file,
        made(),
        "run with PSIBASE_WRITE_TRANSACTION_TREE_VECTORS=1"
    );
}
