//! The tree under a block header's `trxHash`
//! (`doc/consensus/block-sections.md`, section 2; gofractally/psibase#3278).
//!
//! `definition` below is the rule written out as the document gives it:
//! the tree over the leaves `[a, b)`, by recursion. Nothing in it is the
//! library's but SHA-256. The tests hold the library to it.
#![allow(non_snake_case)]

use psibase::{
    sha256, AccountNumber, Action, Block, BlockHeader, Checksum256, Claim, DeltaCommit,
    MethodNumber, Transaction,
};

/// The rule, written out.
mod definition {
    use psibase::sha256;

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
    pub fn transaction_leaf(transaction: &[u8], subjective: &[Vec<u8>]) -> [u8; 32] {
        let mut bytes = vec![0x00];
        bytes.extend_from_slice(&sha256(transaction));
        bytes.extend_from_slice(&sha256(&list(subjective)));
        sha256(&bytes)
    }

    /// `SHA-256( 02 ‖ F )`
    pub fn failed_events_leaf(record: &[u8]) -> [u8; 32] {
        sha256(&[&[0x02][..], record].concat())
    }

    /// `SHA-256( 03 ‖ P )`
    pub fn delta_commits_leaf(packed: &[u8]) -> [u8; 32] {
        sha256(&[&[0x03][..], packed].concat())
    }

    /// The first 16 bytes of
    /// `SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )`
    pub fn node(
        previous: &[u8; 32],
        level: usize,
        index: usize,
        left: &[u8],
        right: &[u8],
    ) -> Vec<u8> {
        let mut bytes = vec![0x01];
        bytes.extend_from_slice(previous);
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

    /// The tree over the leaves `[a, b)`: the leaf itself if it is one,
    /// else the node of the tree over `[a, a+k)` and the tree over
    /// `[a+k, b)`, with `level = log2(k) + 1` and `index = a / 2^level`.
    pub fn tree(previous: &[u8; 32], leaves: &[[u8; 32]], a: usize, b: usize) -> Vec<u8> {
        if b - a == 1 {
            return leaves[a].to_vec();
        }
        let k = split(b - a);
        let level = k.trailing_zeros() as usize + 1;
        assert_eq!(a % (1 << level), 0, "a is a multiple of 2^level");
        let left = tree(previous, leaves, a, a + k);
        let right = tree(previous, leaves, a + k, b);
        node(previous, level, a >> level, &left, &right)
    }

    /// `executionRoot`: no bytes for no leaf, the leaf for one, else the
    /// top node.
    pub fn root(previous: &[u8; 32], leaves: &[[u8; 32]]) -> Vec<u8> {
        if leaves.is_empty() {
            Vec::new()
        } else {
            tree(previous, leaves, 0, leaves.len())
        }
    }

    /// `SHA-256( executionRoot ‖ proofHash )`
    pub fn trx_hash(root: &[u8], proof_hash: &[u8; 32]) -> [u8; 32] {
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
            service: account("verify-sig"),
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
fn leaves_of(block: &Block) -> Vec<[u8; 32]> {
    let mut leaves: Vec<[u8; 32]> = block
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
    for before in [previous(), [0; 32]] {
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
    assert_eq!(psibase::trx_hash(&none), Some(sha256(&none.proofHash)));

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
    hashed.extend_from_slice(&before);
    hashed.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
    hashed.extend_from_slice(&leaf);
    hashed.extend_from_slice(&other);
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
    hashed.extend_from_slice(&leaf);
    hashed.extend_from_slice(&record);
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
