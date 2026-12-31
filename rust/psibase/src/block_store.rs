//! The form a block has in the block log (`DbId::BlockLog`, key the block
//! number): doc/consensus/block-sections.md, section 11.
//!
//! It is not consensus (ids, hashes and signatures are over the block's
//! bytes as section 1 of that file defines them), but it is a format: both
//! nodes write it and every reader of the block log reads it, services
//! among them. This is the one pair of functions for it, [`to_stored`] and
//! [`from_stored`], and [`stored_header`] for a reader that wants the
//! header only and so decompresses nothing.
//!
//! ```text
//! 01                                  the form
//! le32(n) header                      the PSSZ of the BlockHeader, n bytes
//! proofHash                           32 bytes
//! part: transactions                  the PSSZ of vector<nested<Transaction>>
//! part: subjectiveData                the PSSZ of vector<vector<bytes>>
//! part: proofs                        the PSSZ of vector<vector<bytes>>
//! [part: failedEvents                 the record of failed events, `01`, where the block
//!                                     has one (header-v2.md, section 10); `00` where it
//!                                     has none and the next part follows
//!  [part: deltaCommits]]              the PSSZ of vector<DeltaCommit>, always `01`; only
//!                                     where the block has commits
//!                                     (delta-set-attestation.md, section 3)
//!
//! Nothing follows the last part. A row ends after the proofs, after the
//! failed events (`01`), or after the commits; a row that ends with `00`
//! for the failed events is refused, and so is an empty list of commits.
//!
//! part = 00                           absent (the proofs; the failed events before commits)
//!      | 01 le32(n) bytes             as it is, n bytes
//!      | 02 le32(n) le32(m) bytes     deflate (RFC 1951): n bytes when inflated, m bytes here
//! ```

use crate::{Block, BlockHeader, Checksum256};

/// The first byte of a stored block.
pub const STORED_BLOCK_FORM: u8 = 1;
/// The part is not there (the proofs section of a block without it).
pub const PART_ABSENT: u8 = 0;
/// The part's bytes, as they are.
pub const PART_PLAIN: u8 = 1;
/// The part's bytes as a raw deflate stream (RFC 1951: no zlib or gzip
/// wrapper, no checksum).
pub const PART_DEFLATE: u8 = 2;

/// The deflate level this library writes with. It is not in the row: a
/// reader inflates whatever wrote it.
pub const STORED_BLOCK_LEVEL: u32 = 3;

/// What is said of a row of the block log that is not a stored block.
/// One text for every way of being wrong, with the way after it.
pub const NOT_A_STORED_BLOCK: &str = "block log row is not a stored block";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBlockError(pub &'static str);

impl std::fmt::Display for StoredBlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{NOT_A_STORED_BLOCK}: {}", self.0)
    }
}

impl std::error::Error for StoredBlockError {}

fn compress(bytes: &[u8], level: u32) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::DeflateEncoder::new(
        Vec::with_capacity(bytes.len() / 4 + 64),
        flate2::Compression::new(level),
    );
    encoder.write_all(bytes).expect("writing to memory");
    encoder.finish().expect("writing to memory")
}

/// Exactly `n` bytes, or nothing: the stream must end where the part
/// ends, and must not hold more than it said.
fn decompress(bytes: &[u8], n: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    // (What it said is not believed before the bytes are there.)
    let mut out = Vec::with_capacity(n.min(bytes.len().saturating_mul(64)));
    let mut decoder = flate2::read::DeflateDecoder::new(bytes);
    // One byte more than it said would show that it holds more.
    (&mut decoder)
        .take(n as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() == n && decoder.total_in() == bytes.len() as u64).then_some(out)
}

fn le32(n: usize) -> [u8; 4] {
    u32::try_from(n)
        .expect("a part of a block is shorter than 4 GiB")
        .to_le_bytes()
}

/// A part longer than this is probed before it is compressed.
const PROBE_ABOVE: usize = 1024 * 1024;
/// The probe: pieces of this size from the start, the middle and the end.
const PROBE_PIECE: usize = 16 * 1024;

/// Whether a long part is worth compressing: three pieces of it are, by
/// a tenth at least. (Megabytes that do not shrink, a file that is
/// compressed already, cost tens of milliseconds to find out otherwise.)
fn worth_compressing(bytes: &[u8]) -> bool {
    if bytes.len() <= PROBE_ABOVE {
        return true;
    }
    let middle = (bytes.len() - PROBE_PIECE) / 2;
    let end = bytes.len() - PROBE_PIECE;
    let compressed: usize = [0, middle, end]
        .iter()
        .map(|at| compress(&bytes[*at..*at + PROBE_PIECE], 1).len())
        .sum();
    compressed * 10 <= 3 * PROBE_PIECE * 9
}

fn put_plain(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(PART_PLAIN);
    out.extend_from_slice(&le32(bytes.len()));
    out.extend_from_slice(bytes);
}

fn put_part(out: &mut Vec<u8>, bytes: &[u8], level: Option<u32>) {
    if let Some(level) = level {
        // Nothing of so few bytes gets shorter.
        if bytes.len() > 64 {
            let compressed = compress(bytes, level);
            // Compressed only if that is shorter, the lengths counted.
            if compressed.len() + 4 < bytes.len() {
                out.push(PART_DEFLATE);
                out.extend_from_slice(&le32(bytes.len()));
                out.extend_from_slice(&le32(compressed.len()));
                out.extend_from_slice(&compressed);
                return;
            }
        }
    }
    put_plain(out, bytes);
}

/// The writer's own choice for a part, not in the format: a long part
/// that does not look like it shrinks is stored as it is. (A faster level
/// for parts of megabytes was measured and not taken: on the blocks that
/// boot a chain level 1 took 55 % of the time of level 3 for rows 16 %
/// longer.)
fn put_part_as_this_node_does(out: &mut Vec<u8>, bytes: &[u8]) {
    if !worth_compressing(bytes) {
        return put_plain(out, bytes);
    }
    put_part(out, bytes, Some(STORED_BLOCK_LEVEL));
}

fn put_head(out: &mut Vec<u8>, block: &Block) {
    let header = psio::to_pssz(&block.header);
    out.push(STORED_BLOCK_FORM);
    out.extend_from_slice(&le32(header.len()));
    out.extend_from_slice(&header);
    out.extend_from_slice(&block.proofHash[..]);
}

fn put_proofs(out: &mut Vec<u8>, block: &Block) {
    match &block.proofs {
        // Signatures do not compress: the proofs are stored as they are.
        Some(proofs) => put_plain(out, &psio::to_pssz(proofs)),
        None => out.push(PART_ABSENT),
    }
    // The record of failed events: a fourth part, as it is, where the
    // block has one. The commits to delta sets: a fifth, as it is, where
    // the block has them, after `00` for a record that is not there. A
    // row with neither ends with the proofs.
    match (&block.failedEvents, &block.deltaCommits) {
        (Some(record), _) => put_plain(out, record),
        (None, Some(_)) => out.push(PART_ABSENT),
        (None, None) => {}
    }
    if let Some(commits) = &block.deltaCommits {
        put_plain(out, &psio::to_pssz(commits));
    }
}

/// The block as it is stored, as this library chooses to write it:
/// [`STORED_BLOCK_LEVEL`], and a long part that does not shrink as it is.
pub fn to_stored(block: &Block) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    put_head(&mut out, block);
    put_part_as_this_node_does(&mut out, &psio::to_pssz(&block.transactions));
    put_part_as_this_node_does(&mut out, &psio::to_pssz(&block.subjectiveData));
    put_proofs(&mut out, block);
    out
}

/// The block as it is stored, every part compressed at `level` (the
/// deflate level, 1 to 9) where that is shorter; `None`: every part as it
/// is. Any of them is read by [`from_stored`].
pub fn to_stored_with(block: &Block, level: Option<u32>) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    put_head(&mut out, block);
    put_part(&mut out, &psio::to_pssz(&block.transactions), level);
    put_part(&mut out, &psio::to_pssz(&block.subjectiveData), level);
    put_proofs(&mut out, block);
    out
}

/// The row of a block that was received, from the bytes received (those
/// of the packed [`Block`], held to [`crate::exact_pssz`]): the header
/// and every part are the bytes as they came, none is packed again. The
/// same row as [`to_stored_with`] of the block read gives, with no part
/// compressed.
pub fn stored_from_packed(block: &[u8]) -> Result<Vec<u8>, crate::PackedHeaderError> {
    let parts = crate::packed_block_parts(block)?;
    let mut out = Vec::with_capacity(block.len() + 32);
    out.push(STORED_BLOCK_FORM);
    out.extend_from_slice(&le32(parts.header.len()));
    out.extend_from_slice(parts.header);
    out.extend_from_slice(parts.proof_hash);
    put_plain(&mut out, parts.transactions);
    put_plain(&mut out, parts.subjective_data);
    match parts.proofs {
        Some(proofs) => put_plain(&mut out, proofs),
        None => out.push(PART_ABSENT),
    }
    match (parts.failed_events, parts.delta_commits) {
        (Some(record), _) => put_plain(&mut out, record),
        (None, Some(_)) => out.push(PART_ABSENT),
        (None, None) => {}
    }
    if let Some(commits) = parts.delta_commits {
        put_plain(&mut out, commits);
    }
    Ok(out)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], StoredBlockError> {
        if self.0.len() < n {
            return Err(StoredBlockError(what));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn le32(&mut self, what: &'static str) -> Result<usize, StoredBlockError> {
        Ok(u32::from_le_bytes(self.take(4, what)?.try_into().unwrap()) as usize)
    }
    /// `None`: absent.
    fn part(&mut self) -> Result<Option<std::borrow::Cow<'a, [u8]>>, StoredBlockError> {
        match self.take(1, "it ends before a part")?[0] {
            PART_ABSENT => Ok(None),
            PART_PLAIN => {
                let n = self.le32("it ends in a part's length")?;
                Ok(Some(self.take(n, "it ends in a part")?.into()))
            }
            PART_DEFLATE => {
                let n = self.le32("it ends in a part's length")?;
                let m = self.le32("it ends in a part's length")?;
                let bytes = self.take(m, "it ends in a part")?;
                decompress(bytes, n)
                    .map(|b| Some(b.into()))
                    .ok_or(StoredBlockError(
                        "a part does not decompress to the length it says",
                    ))
            }
            _ => Err(StoredBlockError("a part of an unknown kind")),
        }
    }
    /// A part as it is in the row: its kind and its bytes as they are
    /// there (of a deflated part, the stream), with the length it has
    /// when inflated. Nothing is inflated.
    fn raw_part(&mut self) -> Result<(u8, usize, &'a [u8]), StoredBlockError> {
        match self.take(1, "it ends before a part")?[0] {
            PART_ABSENT => Ok((PART_ABSENT, 0, &[])),
            PART_PLAIN => {
                let n = self.le32("it ends in a part's length")?;
                Ok((PART_PLAIN, n, self.take(n, "it ends in a part")?))
            }
            PART_DEFLATE => {
                let n = self.le32("it ends in a part's length")?;
                let m = self.le32("it ends in a part's length")?;
                Ok((PART_DEFLATE, n, self.take(m, "it ends in a part")?))
            }
            _ => Err(StoredBlockError("a part of an unknown kind")),
        }
    }
    /// What follows the proofs part: nothing; or the record of failed
    /// events as it is (`01`); or that record (or `00` for none) and the
    /// commits to delta sets as they are (`01`). Nothing after.
    fn tail(&mut self) -> Result<(Option<&'a [u8]>, Option<&'a [u8]>), StoredBlockError> {
        if self.0.is_empty() {
            return Ok((None, None));
        }
        let record = match self.0[0] {
            PART_PLAIN => Some(self.raw_part()?.2),
            PART_ABSENT => {
                self.0 = &self.0[1..];
                // (`00` there says that a part follows)
                if self.0.is_empty() {
                    return Err(StoredBlockError("it has bytes after its last part"));
                }
                None
            }
            // (anything else there is not a part of the row)
            _ => return Err(StoredBlockError("it has bytes after its last part")),
        };
        if self.0.is_empty() {
            return Ok((record, None));
        }
        if self.0[0] != PART_PLAIN {
            return Err(StoredBlockError("it has bytes after its last part"));
        }
        let (_, _, commits) = self.raw_part()?;
        if !self.0.is_empty() {
            return Err(StoredBlockError("it has bytes after its last part"));
        }
        Ok((record, Some(commits)))
    }
    fn header(&mut self) -> Result<&'a [u8], StoredBlockError> {
        match self.take(1, "it is empty")?[0] {
            STORED_BLOCK_FORM => {}
            _ => return Err(StoredBlockError("its first byte is not 01")),
        }
        let n = self.le32("it ends in the header's length")?;
        self.take(n, "it ends in the header")
    }
}

/// The PSSZ of the header of a stored block: bytes of the row, nothing
/// decompressed.
pub fn stored_header_bytes(row: &[u8]) -> Result<&[u8], StoredBlockError> {
    Reader(row).header()
}

/// P: the id of a stored block, from the header's bytes as they lie in
/// the row. Nothing is decompressed, nothing is packed again.
pub fn stored_block_id(row: &[u8]) -> Result<crate::Checksum256, StoredBlockError> {
    crate::packed_header_block_id(stored_header_bytes(row)?)
        .map_err(|_| StoredBlockError("its header is not a header"))
}

/// The header of a stored block. Nothing is decompressed.
pub fn stored_header(row: &[u8]) -> Result<BlockHeader, StoredBlockError> {
    crate::exact_pssz(stored_header_bytes(row)?)
        .map_err(|_| StoredBlockError("its header is not a header"))
}

/// The kinds of the parts of a row (transactions, subjective data,
/// proofs, failed events, commits to delta sets) and the length each has
/// when inflated. Nothing is inflated, and the parts are not looked into.
/// A row without a part of failed events or of commits has `PART_ABSENT`
/// and 0 for it.
pub fn stored_parts(row: &[u8]) -> Result<[(u8, usize); 5], StoredBlockError> {
    let mut reader = Reader(row);
    reader.header()?;
    reader.take(32, "it ends in proofHash")?;
    let mut parts = [(PART_ABSENT, 0); 5];
    for part in &mut parts[..3] {
        let (kind, n, _) = reader.raw_part()?;
        *part = (kind, n);
    }
    let (record, commits) = reader.tail()?;
    if let Some(record) = record {
        parts[3] = (PART_PLAIN, record.len());
    }
    if let Some(commits) = commits {
        parts[4] = (PART_PLAIN, commits.len());
    }
    Ok(parts)
}

/// The same block's row with its transactions and its subjective data
/// compressed as [`to_stored`] would have them, made from a row (one whose
/// parts are as they are: what a node writes first, when it has no time).
/// `None`: nothing of it gets shorter, and the row is best left. A part
/// that is deflated already is kept as it is; the proofs are.
pub fn compress_stored(row: &[u8]) -> Result<Option<Vec<u8>>, StoredBlockError> {
    let mut reader = Reader(row);
    reader.header()?;
    reader.take(32, "it ends in proofHash")?;
    let head = row.len() - reader.0.len();
    let mut out = Vec::with_capacity(row.len() / 4 + head);
    out.extend_from_slice(&row[..head]);
    for _ in 0..2 {
        let before = reader.0;
        match reader.raw_part()? {
            (PART_PLAIN, _, bytes) => put_part_as_this_node_does(&mut out, bytes),
            _ => out.extend_from_slice(&before[..before.len() - reader.0.len()]),
        }
    }
    // The proofs and the failed events, as they are, and nothing after.
    let before = reader.0;
    reader.raw_part()?;
    reader.tail()?;
    out.extend_from_slice(before);
    Ok((out.len() < row.len()).then_some(out))
}

/// The same row without its proofs part (`00` in its place): the row of
/// the block without its proofs section. The other parts are the same
/// bytes; nothing is inflated.
pub fn stored_without_proofs(row: &[u8]) -> Result<Vec<u8>, StoredBlockError> {
    let mut reader = Reader(row);
    reader.header()?;
    reader.take(32, "it ends in proofHash")?;
    reader.raw_part()?;
    reader.raw_part()?;
    let kept = row.len() - reader.0.len();
    reader.raw_part()?;
    // (the failed events stay: a node needs them to execute the block)
    let after = reader.0;
    reader.tail()?;
    let mut out = Vec::with_capacity(kept + 1 + after.len());
    out.extend_from_slice(&row[..kept]);
    out.push(PART_ABSENT);
    out.extend_from_slice(after);
    Ok(out)
}

/// [`from_stored`] for a stored block that came from somebody else: it is
/// refused, before anything is inflated, if its parts say they are more
/// than `limit` bytes together when inflated.
pub fn from_stored_within(row: &[u8], limit: usize) -> Result<Block, StoredBlockError> {
    let parts = stored_parts(row)?;
    let said = parts
        .iter()
        .fold(0usize, |sum, (_, n)| sum.saturating_add(*n));
    if said > limit {
        return Err(StoredBlockError(
            "its parts say they are longer than a block may be",
        ));
    }
    from_stored(row)
}

/// The block of a row of the block log. The row is all of one stored
/// block, or it is refused; a block as it was stored before (its PSSZ) is
/// refused.
pub fn from_stored(row: &[u8]) -> Result<Block, StoredBlockError> {
    let mut reader = Reader(row);
    let header = crate::exact_pssz(reader.header()?)
        .map_err(|_| StoredBlockError("its header is not a header"))?;
    let proof_hash: Checksum256 = reader.take(32, "it ends in proofHash")?.try_into().unwrap();
    let transactions = reader
        .part()?
        .ok_or(StoredBlockError("it has no transactions part"))?;
    let subjective = reader
        .part()?
        .ok_or(StoredBlockError("it has no subjective data part"))?;
    let proofs = reader.part()?;
    let (failed_events, commits) = reader.tail()?;
    let failed_events = failed_events.map(<[u8]>::to_vec);
    let commits: Option<Vec<crate::DeltaCommit>> = commits
        .map(|c| {
            crate::exact_pssz(c).map_err(|_| {
                StoredBlockError("its part of commits to delta sets is not a list of commits")
            })
        })
        .transpose()?;
    if commits.as_ref().is_some_and(Vec::is_empty) {
        return Err(StoredBlockError(
            "its part of commits to delta sets is an empty list",
        ));
    }
    let block = Block {
        header,
        transactions: crate::exact_pssz(&transactions)
            .map_err(|_| StoredBlockError("its transactions part is not a list of transactions"))?,
        subjectiveData: crate::exact_pssz(&subjective)
            .map_err(|_| StoredBlockError("its subjective data part is not a list of lists"))?,
        proofHash: proof_hash,
        proofs: proofs
            .map(|p| {
                crate::exact_pssz(&p)
                    .map_err(|_| StoredBlockError("its proofs part is not a list of lists"))
            })
            .transpose()?,
        failedEvents: failed_events,
        deltaCommits: commits,
    };
    block
        .check_sections()
        .map_err(|_| StoredBlockError("its parts differ in length"))?;
    Ok(block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sha256, AccountNumber, Action, MethodNumber, SignedTransaction, Transaction};

    fn transaction(data: Vec<u8>) -> SignedTransaction {
        SignedTransaction {
            transaction: psio::pssz::Nested::new(&Transaction {
                tapos: Default::default(),
                actions: vec![Action {
                    sender: AccountNumber::from_exact("alice").unwrap(),
                    service: AccountNumber::from_exact("tokens").unwrap(),
                    method: MethodNumber::from("credit"),
                    rawData: data,
                }],
                claims: Vec::new(),
            })
            .unwrap(),
            proofs: vec![vec![0xee; 64]],
            subjectiveData: Some(vec![vec![7; 8], vec![]]),
        }
    }

    /// Bytes no compressor shortens.
    fn noise(seed: u8, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut hash = sha256(&[seed]);
        while out.len() < n {
            out.extend_from_slice(&hash[..]);
            hash = sha256(&hash[..]);
        }
        out.truncate(n);
        out
    }

    fn block(transactions: Vec<SignedTransaction>) -> Block {
        let mut block = Block {
            proofs: Some(Vec::new()),
            ..Default::default()
        };
        block.header.blockNum = 9;
        block.header.producer = AccountNumber::from_exact("prod").unwrap();
        for trx in transactions {
            block.push(trx);
        }
        block.proofHash = crate::proof_hash(block.proofs.as_ref().unwrap());
        block.header.trxHash = crate::trx_hash(&block).unwrap();
        block
    }

    /// P for the block log row, the body check and `trxHash`'s part of
    /// commits: they are of the bytes received. For every combination of
    /// the sections a block may have, the row made from the block's packed
    /// bytes is the row made from the block read, the members found in the
    /// bytes are the members' packings, and the received body matches its
    /// header. And with a part of commits that is not what packing gives
    /// (a reader that skips reads it; L3 refuses the block, so this is seen
    /// only below L3), the row holds, and the hash is over, the bytes that
    /// came, not the commits packed again.
    #[test]
    fn a_row_and_the_hash_of_the_commits_are_of_the_bytes_received() {
        let commit = |n: u8| crate::DeltaCommit {
            producer: AccountNumber::from_exact("prod").unwrap(),
            through: 255,
            commit: crate::Checksum256::from([n; 32]),
            proof: vec![9, 8, n],
        };
        let mut seen = 0;
        for proofs in [false, true] {
            for failed in [None, Some(vec![]), Some(vec![1, 2, 3])] {
                for commits in [
                    None,
                    Some(vec![commit(1)]),
                    Some(vec![commit(1), commit(2)]),
                ] {
                    for count in [0, 2] {
                        let mut block =
                            block((0..count).map(|n| transaction(vec![n; 9])).collect());
                        if !proofs {
                            block.proofs = None;
                        }
                        block.failedEvents = failed.clone();
                        block.deltaCommits = commits.clone();
                        block.header.trxHash = crate::trx_hash(&block).unwrap();
                        let packed = psio::to_pssz(&block);
                        assert_eq!(crate::exact_pssz::<Block>(&packed).unwrap(), block);
                        let parts = crate::packed_block_parts(&packed).unwrap();
                        assert_eq!(parts.header, psio::to_pssz(&block.header));
                        assert_eq!(
                            parts.header,
                            crate::packed_block_header_bytes(&packed).unwrap()
                        );
                        assert_eq!(parts.transactions, psio::to_pssz(&block.transactions));
                        assert_eq!(parts.subjective_data, psio::to_pssz(&block.subjectiveData));
                        assert_eq!(parts.proof_hash, &block.proofHash[..]);
                        assert_eq!(
                            parts.proofs.map(<[u8]>::to_vec),
                            block.proofs.as_ref().map(|p| psio::to_pssz(p))
                        );
                        assert_eq!(parts.failed_events.map(<[u8]>::to_vec), block.failedEvents);
                        assert_eq!(
                            parts.delta_commits.map(<[u8]>::to_vec),
                            block.deltaCommits.as_ref().map(|c| psio::to_pssz(c))
                        );
                        let row = stored_from_packed(&packed).unwrap();
                        assert_eq!(row, to_stored_with(&block, None));
                        assert_eq!(from_stored(&row).unwrap(), block);
                        assert!(crate::received_body_matches_header(&block, &packed));
                        assert!(crate::body_matches_header(&block));
                        // every cut of the bytes is refused or panics nowhere
                        for cut in 0..packed.len() {
                            let _ = crate::packed_block_parts(&packed[..cut]);
                        }
                        seen += 1;
                    }
                }
            }
        }
        assert_eq!(seen, 36);

        // A part of commits with a place after `proof` that no node knows.
        #[derive(psio::PsszPack, psio::PsszUnpack)]
        struct CommitOfLater {
            producer: AccountNumber,
            through: u32,
            commit: crate::Checksum256,
            proof: Vec<u8>,
            later: Option<u32>,
        }
        let exact = vec![commit(1)];
        let other = psio::to_pssz(&vec![CommitOfLater {
            producer: exact[0].producer,
            through: exact[0].through,
            commit: exact[0].commit,
            proof: exact[0].proof.clone(),
            later: Some(7),
        }]);
        let read: Vec<crate::DeltaCommit> =
            psio::from_pssz(&other).expect("a reader that skips reads it");
        assert_eq!(read, exact);
        let exact_bytes = psio::to_pssz(&exact);
        assert_ne!(other, exact_bytes);
        let mut block = block(vec![transaction(vec![1; 9])]);
        block.deltaCommits = Some(exact);
        // the block's bytes with the other part in place of the exact one:
        // the commits are the last member, so nothing else moves
        let packed = psio::to_pssz(&block);
        let mut received = packed[..packed.len() - exact_bytes.len()].to_vec();
        received.extend_from_slice(&other);
        assert_eq!(
            psio::from_pssz::<Block>(&received).expect("a reader that skips reads it"),
            block
        );
        assert!(
            crate::exact_pssz::<Block>(&received).is_err(),
            "L3 refuses it"
        );
        let parts = crate::packed_block_parts(&received).unwrap();
        assert_eq!(parts.delta_commits, Some(&other[..]));
        // the hash is over the bytes that came
        let of_received = crate::execution_root_with(&block, parts.delta_commits).unwrap();
        let of_repacked = crate::execution_root(&block).unwrap();
        assert_ne!(of_received, of_repacked);
        let mut hashes = crate::BlockHashes::new(block.header.previous);
        hashes.push_transaction(block.transactions[0].bytes(), &block.subjectiveData[0]);
        hashes.push_delta_commits(&other);
        assert_eq!(of_received, hashes.execution_root());
        // a header that names the commits packed again is not matched by
        // the body that came, and the other way round
        block.header.trxHash = crate::trx_hash(&block).unwrap();
        assert!(crate::body_matches_header(&block));
        assert!(!crate::received_body_matches_header(&block, &received));
        block.header.trxHash = crate::trx_hash_of(of_received.as_ref(), &block.proofHash);
        // (the header changed: put the new one in the received bytes; it has
        // the same length)
        let header = psio::to_pssz(&block.header);
        let at = received.len() - other.len() - 1 - {
            let p = crate::packed_block_parts(&received).unwrap();
            p.transactions.len()
                + p.subjective_data.len()
                + p.proofs.map_or(1, |x| x.len() + 1)
                + 1
                + p.header.len()
        };
        received[at..at + header.len()].copy_from_slice(&header);
        assert_eq!(crate::packed_block_parts(&received).unwrap().header, header);
        assert!(crate::received_body_matches_header(&block, &received));
        assert!(!crate::body_matches_header(&block));
        // and the row holds the part as it came
        let row = stored_from_packed(&received).unwrap();
        assert!(row.ends_with(&other));
        assert_ne!(row, to_stored_with(&block, None));
        assert_eq!(
            crate::stored_block_id(&row).unwrap(),
            crate::packed_header_block_id(&header).unwrap()
        );
    }

    /// The kinds of the three parts of a row, in order.
    fn kinds(row: &[u8]) -> Vec<u8> {
        let mut reader = Reader(row);
        reader.header().unwrap();
        reader.take(32, "").unwrap();
        let mut kinds = Vec::new();
        for _ in 0..3 {
            kinds.push(reader.0[0]);
            reader.part().unwrap();
        }
        assert!(reader.0.is_empty());
        kinds
    }

    #[test]
    fn a_block_comes_back_as_it_was_stored() {
        let repeating = block((0..40).map(|i| transaction(vec![i; 100])).collect());
        let row = to_stored(&repeating);
        assert_eq!(
            kinds(&row),
            [PART_DEFLATE, PART_DEFLATE, PART_PLAIN],
            "the proofs are never compressed"
        );
        assert!(row.len() < psio::to_pssz(&repeating).len() / 2);
        assert_eq!(from_stored(&row).unwrap(), repeating);
        // The header is read from the row's own bytes.
        assert_eq!(stored_header(&row).unwrap(), repeating.header);
        assert_eq!(
            stored_header_bytes(&row).unwrap(),
            &psio::to_pssz(&repeating.header)[..]
        );
        assert_eq!(
            &row[5..5 + stored_header_bytes(&row).unwrap().len()],
            stored_header_bytes(&row).unwrap()
        );

        // Whatever level wrote it, and with nothing compressed: the same
        // block, from rows that differ.
        let mut rows = vec![row];
        for level in [None, Some(1), Some(6), Some(9)] {
            let row = to_stored_with(&repeating, level);
            assert_eq!(from_stored(&row).unwrap(), repeating, "{level:?}");
            rows.push(row);
        }
        assert_eq!(kinds(&rows[1]), [PART_PLAIN; 3]);
        rows.sort();
        rows.dedup();
        assert!(
            rows.len() >= 3,
            "rows of one block need not be the same bytes"
        );
    }

    #[test]
    fn a_part_that_does_not_shrink_is_stored_as_it_is() {
        let incompressible = block(vec![transaction(noise(0, 5000))]);
        let row = to_stored(&incompressible);
        // (The subjective data of one transaction is too short to try.)
        assert_eq!(kinds(&row), [PART_PLAIN; 3]);
        assert_eq!(row, to_stored_with(&incompressible, None));
        assert_eq!(from_stored(&row).unwrap(), incompressible);
        // No longer than the block and what the form adds: a byte, the
        // header's length, and a byte and a length for each part, less
        // what PSSZ spent on the same.
        assert!(row.len() <= psio::to_pssz(&incompressible).len() + 20);
        // One part compressed, the other not.
        let mut trx = transaction(noise(1, 5000));
        trx.subjectiveData = Some(vec![vec![7; 8]; 40]);
        let mixed = block(vec![trx]);
        assert_eq!(
            kinds(&to_stored(&mixed)),
            [PART_PLAIN, PART_DEFLATE, PART_PLAIN]
        );
        assert_eq!(from_stored(&to_stored(&mixed)).unwrap(), mixed);
    }

    #[test]
    fn a_long_part_that_does_not_shrink_is_not_compressed_at_all() {
        // Megabytes of noise: stored as it is, and found out from a probe
        // (the whole would be stored as it is too, after compressing it).
        let noisy = block(vec![transaction(noise(2, 1200 * 1024))]);
        let row = to_stored(&noisy);
        assert_eq!(kinds(&row), [PART_PLAIN; 3]);
        assert_eq!(row, to_stored_with(&noisy, None));
        assert_eq!(from_stored(&row).unwrap(), noisy);
        // A long part that shrinks is compressed and comes back.
        for n in [600 * 1024, 1500 * 1024usize] {
            let long = block(vec![transaction((0..n).map(|i| (i / 7) as u8).collect())]);
            let row = to_stored(&long);
            assert_eq!(kinds(&row)[0], PART_DEFLATE, "{n}");
            assert!(row.len() < n / 4, "{n}");
            assert_eq!(from_stored(&row).unwrap(), long, "{n}");
        }
    }

    #[test]
    fn a_row_written_as_it_is_is_compressed_afterwards_to_the_row_written_at_once() {
        for block in [
            block((0..40).map(|i| transaction(vec![i; 100])).collect()),
            block((0..40).map(|i| transaction(vec![i; 100])).collect()).without_proofs(),
        ] {
            let plain = to_stored_with(&block, None);
            assert_eq!(
                stored_parts(&plain).unwrap().map(|p| p.0)[..2],
                [PART_PLAIN; 2]
            );
            let compressed = compress_stored(&plain).unwrap().expect("it shrinks");
            assert_eq!(compressed, to_stored(&block));
            assert_eq!(from_stored(&compressed).unwrap(), block);
            assert_eq!(
                stored_parts(&compressed).unwrap().map(|p| p.0)[..2],
                [PART_DEFLATE; 2]
            );
            assert_eq!(
                stored_parts(&compressed).unwrap().map(|p| p.1),
                stored_parts(&plain).unwrap().map(|p| p.1)
            );
            // Again: nothing more to gain.
            assert_eq!(compress_stored(&compressed).unwrap(), None);
        }
        // Nothing shrinks: the row is left.
        let noisy = to_stored_with(&block(vec![transaction(noise(3, 5000))]), None);
        assert_eq!(compress_stored(&noisy).unwrap(), None);
        let empty = to_stored_with(&block(Vec::new()), None);
        assert_eq!(compress_stored(&empty).unwrap(), None);
        // Not a row: refused as by the reader.
        assert!(compress_stored(&noisy[..noisy.len() - 1]).is_err());
        assert!(stored_parts(&noisy[..noisy.len() - 1]).is_err());
        assert!(compress_stored(&[]).is_err());
    }

    #[test]
    fn a_block_without_proofs_or_without_a_body_is_stored_so() {
        let full = block((0..10).map(|i| transaction(vec![i; 50])).collect());
        let without = full.clone().without_proofs();
        let row = to_stored(&without);
        assert_eq!(kinds(&row)[2], PART_ABSENT);
        assert_eq!(*row.last().unwrap(), PART_ABSENT);
        assert_eq!(from_stored(&row).unwrap(), without);
        assert_eq!(from_stored(&row).unwrap().proofHash, full.proofHash);
        assert!(crate::body_matches_header(&from_stored(&row).unwrap()));

        let header_only = Block::header_only(full.header.clone());
        let row = to_stored(&header_only);
        assert_eq!(from_stored(&row).unwrap(), header_only);
        assert_eq!(stored_header(&row).unwrap(), full.header);

        let empty = block(Vec::new());
        assert_eq!(from_stored(&to_stored(&empty)).unwrap(), empty);
    }

    #[test]
    fn a_row_that_is_not_a_stored_block_is_refused() {
        let good = block((0..40).map(|i| transaction(vec![i; 100])).collect());
        let row = to_stored(&good);
        let refused = |row: &[u8]| {
            let error = from_stored(row).expect_err("refused");
            assert!(error.to_string().starts_with(NOT_A_STORED_BLOCK), "{error}");
            error.0
        };
        assert_eq!(refused(&[]), "it is empty");
        // The block as it was stored before: its PSSZ.
        assert_eq!(refused(&psio::to_pssz(&good)), "its first byte is not 01");
        assert!(stored_header(&psio::to_pssz(&good)).is_err());
        let mut other = row.clone();
        other[0] = 2;
        assert_eq!(refused(&other), "its first byte is not 01");
        // Cut anywhere, it is not a block.
        for n in 0..row.len() {
            refused(&row[..n]);
        }
        let mut longer = row.clone();
        longer.push(0);
        assert_eq!(refused(&longer), "it has bytes after its last part");
        // A part of a kind nobody knows; a missing part.
        let at = 5 + stored_header_bytes(&row).unwrap().len() + 32;
        assert_eq!(row[at], PART_DEFLATE);
        let mut unknown = row.clone();
        unknown[at] = 3;
        assert_eq!(refused(&unknown), "a part of an unknown kind");
        let mut missing = row[..at].to_vec();
        missing.extend_from_slice(&[PART_ABSENT, PART_ABSENT, PART_ABSENT]);
        assert_eq!(refused(&missing), "it has no transactions part");
        // A compressed part that says another length than it has, either way.
        for change in [1u32, u32::MAX] {
            let mut lying = row.clone();
            let said = u32::from_le_bytes(lying[at + 1..at + 5].try_into().unwrap());
            lying[at + 1..at + 5].copy_from_slice(&said.wrapping_add(change).to_le_bytes());
            assert_eq!(
                refused(&lying),
                "a part does not decompress to the length it says"
            );
        }
        // Compressed bytes that are not a stream.
        let mut broken = row.clone();
        for byte in &mut broken[at + 9..at + 20] {
            *byte ^= 0xff;
        }
        refused(&broken);
        // Parts that are not sections, or not of one length.
        let plain = to_stored_with(&good, None);
        let mut uneven = good.clone();
        uneven.subjectiveData.pop();
        assert_eq!(
            refused(&to_stored_with(&uneven, None)),
            "its parts differ in length"
        );
        let mut garbage = plain[..at].to_vec();
        garbage.extend_from_slice(&[
            PART_PLAIN,
            3,
            0,
            0,
            0,
            9,
            9,
            9,
            PART_PLAIN,
            0,
            0,
            0,
            0,
            PART_ABSENT,
        ]);
        assert_eq!(
            refused(&garbage),
            "its transactions part is not a list of transactions"
        );
    }

    #[test]
    fn a_row_loses_its_proofs_part_and_nothing_else() {
        let block = block((0..40).map(|i| transaction(vec![i as u8; 200])).collect());
        for row in [to_stored(&block), to_stored_with(&block, None)] {
            let without = stored_without_proofs(&row).unwrap();
            assert_eq!(without[..without.len() - 1], row[..without.len() - 1]);
            assert_eq!(
                from_stored(&without).unwrap(),
                block.clone().without_proofs()
            );
            assert_eq!(stored_without_proofs(&without).unwrap(), without);
        }
    }

    #[test]
    fn a_row_that_says_it_is_longer_than_the_limit_is_refused_before_it_is_inflated() {
        let block = block((0..40).map(|i| transaction(vec![i as u8; 200])).collect());
        let row = to_stored(&block);
        let said: usize = stored_parts(&row).unwrap().iter().map(|(_, n)| n).sum();
        assert_eq!(from_stored_within(&row, said).unwrap(), block);
        assert_eq!(
            from_stored_within(&row, said - 1),
            Err(StoredBlockError(
                "its parts say they are longer than a block may be"
            ))
        );
        // A part that says 4 GiB and holds a few bytes: nothing is tried.
        let mut bomb = row.clone();
        let at = 1 + 4 + stored_header_bytes(&row).unwrap().len() + 32;
        assert_eq!(bomb[at], PART_DEFLATE);
        bomb[at + 1..at + 5].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            from_stored_within(&bomb, 16 << 20),
            Err(StoredBlockError(
                "its parts say they are longer than a block may be"
            ))
        );
    }
}
