//! The snapshot file format (C++ `programs/snapshot/create-snapshot.cpp`).
//!
//! ```text
//! header:  magic u32 = 0x7388cf00, version u32 = 0
//! rows:    (db u32, key size u32, key, value size u32, value)*
//! ```
//!
//! Integers are in the byte order of the host that wrote the file, which is
//! little-endian on every supported host. Rows come in this order: all of
//! `service`, all of `native`, block log rows, block proof rows, block data
//! rows (`nativeSubjective`), and last the footer, whose rows have
//! `db = 0xffffffff`: the `StateChecksum` under key `(u16 0, u8 0)` and one
//! `StateSignature` per signer under `(u16 1, u8 0, account)`. The file may
//! be gzip-compressed.

use anyhow::{anyhow, bail, Context, Result};
use psibase::snapshot::{SnapshotFooter, SnapshotHeader, SNAPSHOT_FOOTER_ID};
use psibase::{DbId, StateChecksum, StateSignature};
use std::io::{Read, Write};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub db: u32,
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// A whole snapshot file in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotFile {
    pub header: SnapshotHeader,
    /// Every row in file order, the footer rows included.
    pub rows: Vec<Row>,
}

fn read_u32(bytes: &[u8], pos: &mut usize) -> Result<u32> {
    let end = pos
        .checked_add(4)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| anyhow!("snapshot file is truncated at byte {}", *pos))?;
    let value = u32::from_le_bytes(bytes[*pos..end].try_into().unwrap());
    *pos = end;
    Ok(value)
}

fn read_bytes<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8]> {
    let end = pos
        .checked_add(len)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| anyhow!("snapshot file is truncated at byte {}", *pos))?;
    let result = &bytes[*pos..end];
    *pos = end;
    Ok(result)
}

/// Inflates `bytes` if they are gzip.
pub fn maybe_gunzip(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::MultiGzDecoder::new(&bytes[..])
            .read_to_end(&mut out)
            .context("gzip")?;
        Ok(out)
    } else {
        Ok(bytes)
    }
}

impl SnapshotFile {
    /// Parses the uncompressed bytes of a snapshot file.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut pos = 0;
        let magic = read_u32(bytes, &mut pos)?;
        let version = read_u32(bytes, &mut pos)?;
        if magic != SnapshotHeader::MAGIC {
            bail!("not a snapshot file: magic {:#x}", magic);
        }
        if version != SnapshotHeader::VERSION {
            bail!("snapshot version {} is not known", version);
        }
        let mut rows = Vec::new();
        while pos != bytes.len() {
            let db = read_u32(bytes, &mut pos)?;
            let key_size = read_u32(bytes, &mut pos)? as usize;
            let key = read_bytes(bytes, &mut pos, key_size)?.to_vec();
            let value_size = read_u32(bytes, &mut pos)? as usize;
            let value = read_bytes(bytes, &mut pos, value_size)?.to_vec();
            rows.push(Row { db, key, value });
        }
        Ok(SnapshotFile {
            header: SnapshotHeader { magic, version },
            rows,
        })
    }

    /// Reads a file, gzip or not.
    pub fn read(path: &std::path::Path) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
        Self::parse(&maybe_gunzip(bytes)?).with_context(|| path.display().to_string())
    }

    /// The uncompressed bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let size: usize = 8 + self
            .rows
            .iter()
            .map(|r| 12 + r.key.len() + r.value.len())
            .sum::<usize>();
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(&self.header.magic.to_le_bytes());
        out.extend_from_slice(&self.header.version.to_le_bytes());
        for row in &self.rows {
            out.extend_from_slice(&row.db.to_le_bytes());
            out.extend_from_slice(&(row.key.len() as u32).to_le_bytes());
            out.extend_from_slice(&row.key);
            out.extend_from_slice(&(row.value.len() as u32).to_le_bytes());
            out.extend_from_slice(&row.value);
        }
        out
    }

    pub fn write(&self, path: &std::path::Path, gzip: bool) -> Result<()> {
        let bytes = self.to_bytes();
        let file = std::fs::File::create(path).with_context(|| path.display().to_string())?;
        if gzip {
            let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::best());
            encoder.write_all(&bytes)?;
            encoder.finish()?;
        } else {
            let mut file = file;
            file.write_all(&bytes)?;
        }
        Ok(())
    }

    /// The rows of one database, in file order (which is key order).
    pub fn db(&self, db: DbId) -> impl Iterator<Item = &Row> {
        let db = db as u32;
        self.rows.iter().filter(move |r| r.db == db)
    }

    /// For a dump of a node's databases, whose block log rows are as the
    /// node stored them (doc/consensus/block-sections.md, section 11:
    /// two rows of one block need not be the same bytes, and rows are
    /// not compared as bytes): every row of the block log becomes the
    /// PSSZ of its block, the form a snapshot file has and the Rust
    /// node's own dump writes. Returns the number of rows.
    pub fn blocks_as_pssz(&mut self) -> Result<usize> {
        let mut rows = 0;
        for row in self.rows.iter_mut().filter(|r| r.db == DbId::BlockLog as u32) {
            let block = psibase::from_stored(&row.value)
                .map_err(|e| anyhow!("block log key {}: {}", psio::to_hex(&row.key), e))?;
            row.value = psio::to_pssz(&block);
            rows += 1;
        }
        Ok(rows)
    }

    /// The footer: the state checksum and its signatures.
    pub fn footer(&self) -> Result<SnapshotFooter> {
        let mut footer = SnapshotFooter::default();
        for row in self.rows.iter().filter(|r| r.db == SNAPSHOT_FOOTER_ID) {
            match row.key.as_slice() {
                [0, 0, 0] => {
                    footer.hash = Some(
                        psio::from_pssz::<StateChecksum>(&row.value)
                            .map_err(|e| anyhow!("footer StateChecksum: {}", e))?,
                    )
                }
                [0, 1, 0, ..] => footer.signatures.push(
                    psio::from_pssz::<StateSignature>(&row.value)
                        .map_err(|e| anyhow!("footer StateSignature: {}", e))?,
                ),
                key => bail!("unknown footer key {:02x?}", key),
            }
        }
        Ok(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_of_a_block_log_become_the_blocks() {
        let mut block = psibase::Block::default();
        block.header.blockNum = 7;
        // (Long enough for the row's writer to deflate it.)
        block.transactions = vec![psio::pssz::Nested::new(&psibase::Transaction::default()).unwrap()];
        block.subjectiveData = vec![vec![vec![5u8; 4096]]];
        block.proofs = Some(vec![vec![]]);
        let pssz = psio::to_pssz(&block);
        let other = Row {
            db: DbId::Native as u32,
            key: vec![0, 1, 0],
            value: vec![1; 9],
        };
        let mut rows = Vec::new();
        // The row in two forms: every part as it is, and deflated.
        for level in [None, Some(3)] {
            let stored = psibase::to_stored_with(&block, level);
            assert_eq!(stored[0], 1);
            assert_ne!(stored, pssz);
            rows.push(stored);
        }
        assert_ne!(rows[0], rows[1], "the two rows are the same form");
        for stored in rows {
            let mut file = SnapshotFile {
                header: SnapshotHeader::default(),
                rows: vec![
                    other.clone(),
                    Row {
                        db: DbId::BlockLog as u32,
                        key: psio::to_key(&7u32),
                        value: stored,
                    },
                ],
            };
            assert_eq!(file.blocks_as_pssz().unwrap(), 1);
            assert_eq!(file.rows[0].value, other.value);
            assert_eq!(file.rows[1].value, pssz);
            // A row that is a block's PSSZ is not a stored block.
            assert!(file.blocks_as_pssz().is_err());
        }
    }

    #[test]
    fn rows_round_trip_and_bad_files_are_errors() {
        let file = SnapshotFile {
            header: SnapshotHeader::default(),
            rows: vec![
                Row {
                    db: DbId::Native as u32,
                    key: vec![0, 1, 0],
                    value: vec![9; 5],
                },
                Row {
                    db: SNAPSHOT_FOOTER_ID,
                    key: vec![0, 0, 0],
                    value: psio::to_pssz(&StateChecksum {
                        serviceRoot: [1; 32],
                        nativeRoot: [2; 32],
                        eventsRoots: None,
                        headDelta: None,
                    }),
                },
            ],
        };
        let bytes = file.to_bytes();
        assert_eq!(&bytes[..8], &[0x00, 0xcf, 0x88, 0x73, 0, 0, 0, 0]);
        assert_eq!(SnapshotFile::parse(&bytes).unwrap(), file);
        assert_eq!(file.footer().unwrap().hash.unwrap().nativeRoot, [2; 32]);
        assert_eq!(file.db(DbId::Native).count(), 1);
        for len in 0..bytes.len() {
            if let Ok(parsed) = SnapshotFile::parse(&bytes[..len]) {
                assert!(parsed.rows.len() < file.rows.len());
            }
        }
        let mut wrong = bytes.clone();
        wrong[0] ^= 1;
        assert!(SnapshotFile::parse(&wrong).is_err());
    }
}
