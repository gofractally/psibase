//! A recording of the WebSocket messages of peer connections.
//!
//! ```text
//! file:    "PSIP2P\0\1"  record*
//! record:  kind u8, link u8, dir u8, micros u64 LE, size u32 LE, payload
//! ```
//!
//! `micros` is a monotonic time since the recorder started. `link` numbers
//! the connections of one recording (a relay may carry several). `dir` is
//! [`Dir::ToClient`] for a message sent by the node that accepted the
//! connection and [`Dir::ToServer`] for one sent by the side that opened
//! it. The kinds:
//!
//! * [`Kind::Binary`], [`Kind::Text`]: a WebSocket message; the payload is
//!   the message, a protocol frame (type byte, then body).
//! * [`Kind::Elided`]: a message left out of a stored fixture because it is
//!   large. The payload is its size (`u32` LE), its SHA-256 and its first
//!   byte (the message type).
//! * [`Kind::Note`]: text from the recorder ("open", "close", the request
//!   target).

use anyhow::{bail, Context, Result};
use std::io::{Read, Write};

pub const MAGIC: &[u8; 8] = b"PSIP2P\x00\x01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Note = 0,
    Binary = 1,
    Text = 2,
    Elided = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Dir {
    /// Sent by the accepting node (for `p2p-tap`: received by the tap).
    ToClient = 0,
    /// Sent by the connecting side (for `p2p-tap`: sent by the tap).
    ToServer = 1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    pub link: u8,
    pub dir: Dir,
    pub micros: u64,
    pub payload: Vec<u8>,
}

/// What an elided record keeps of the message it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elided {
    pub size: u32,
    pub sha256: [u8; 32],
    pub type_: u8,
}

impl Record {
    pub fn is_frame(&self) -> bool {
        matches!(self.kind, Kind::Binary | Kind::Text)
    }

    pub fn elided(&self) -> Option<Elided> {
        if self.kind != Kind::Elided || self.payload.len() != 37 {
            return None;
        }
        Some(Elided {
            size: u32::from_le_bytes(self.payload[..4].try_into().unwrap()),
            sha256: self.payload[4..36].try_into().unwrap(),
            type_: self.payload[36],
        })
    }

    /// The record that stands for this frame in a stored fixture.
    pub fn elide(&self) -> Record {
        let mut payload = Vec::with_capacity(37);
        payload.extend_from_slice(&(self.payload.len() as u32).to_le_bytes());
        payload.extend_from_slice(&psibase::sha256(&self.payload)[..]);
        payload.push(self.payload.first().copied().unwrap_or(0));
        Record {
            kind: Kind::Elided,
            link: self.link,
            dir: self.dir,
            micros: self.micros,
            payload,
        }
    }
}

pub struct Writer<W: Write> {
    out: W,
    start: std::time::Instant,
}

impl<W: Write> Writer<W> {
    pub fn new(mut out: W) -> Result<Self> {
        out.write_all(MAGIC)?;
        Ok(Writer {
            out,
            start: std::time::Instant::now(),
        })
    }

    pub fn micros(&self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }

    pub fn write_record(&mut self, record: &Record) -> Result<()> {
        self.out
            .write_all(&[record.kind as u8, record.link, record.dir as u8])?;
        self.out.write_all(&record.micros.to_le_bytes())?;
        self.out
            .write_all(&(record.payload.len() as u32).to_le_bytes())?;
        self.out.write_all(&record.payload)?;
        Ok(())
    }

    pub fn write(&mut self, kind: Kind, link: u8, dir: Dir, payload: &[u8]) -> Result<()> {
        let micros = self.micros();
        self.out.write_all(&[kind as u8, link, dir as u8])?;
        self.out.write_all(&micros.to_le_bytes())?;
        self.out.write_all(&(payload.len() as u32).to_le_bytes())?;
        self.out.write_all(payload)?;
        // A recorder may be killed at any time: keep the file whole.
        self.out.flush()?;
        Ok(())
    }

    pub fn note(&mut self, link: u8, text: &str) -> Result<()> {
        self.write(Kind::Note, link, Dir::ToClient, text.as_bytes())
    }

    pub fn finish(mut self) -> Result<W> {
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Parses a recording. A final record cut short (a recorder that was killed
/// mid-write) is an error.
pub fn parse(bytes: &[u8]) -> Result<Vec<Record>> {
    if bytes.len() < 8 || &bytes[..8] != MAGIC {
        bail!("not a p2p recording");
    }
    let mut pos = 8;
    let mut records = Vec::new();
    while pos != bytes.len() {
        if bytes.len() - pos < 15 {
            bail!("recording is truncated at byte {}", pos);
        }
        let kind = match bytes[pos] {
            0 => Kind::Note,
            1 => Kind::Binary,
            2 => Kind::Text,
            3 => Kind::Elided,
            other => bail!("unknown record kind {} at byte {}", other, pos),
        };
        let link = bytes[pos + 1];
        let dir = match bytes[pos + 2] {
            0 => Dir::ToClient,
            1 => Dir::ToServer,
            other => bail!("unknown direction {} at byte {}", other, pos),
        };
        let micros = u64::from_le_bytes(bytes[pos + 3..pos + 11].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[pos + 11..pos + 15].try_into().unwrap()) as usize;
        pos += 15;
        if bytes.len() - pos < size {
            bail!("recording is truncated at byte {}", pos);
        }
        records.push(Record {
            kind,
            link,
            dir,
            micros,
            payload: bytes[pos..pos + size].to_vec(),
        });
        pos += size;
    }
    Ok(records)
}

/// Reads a recording from a file, gzip or not.
pub fn read(path: &std::path::Path) -> Result<Vec<Record>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .with_context(|| path.display().to_string())?
        .read_to_end(&mut bytes)?;
    let bytes = crate::snapshot_file::maybe_gunzip(bytes)?;
    parse(&bytes).with_context(|| path.display().to_string())
}

pub fn to_bytes(records: &[Record]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new()).unwrap();
    for record in records {
        writer.write_record(record).unwrap();
    }
    writer.finish().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip_and_truncation_is_an_error() {
        let records = vec![
            Record {
                kind: Kind::Note,
                link: 0,
                dir: Dir::ToClient,
                micros: 1,
                payload: b"open".to_vec(),
            },
            Record {
                kind: Kind::Binary,
                link: 3,
                dir: Dir::ToServer,
                micros: 2,
                payload: vec![1, 4, 0, 0, 0, 0],
            },
        ];
        let mut all = records.clone();
        all.push(records[1].elide());
        let bytes = to_bytes(&all);
        assert_eq!(parse(&bytes).unwrap(), all);
        let elided = all[2].elided().unwrap();
        assert_eq!(elided.size, 6);
        assert_eq!(elided.type_, 1);
        assert_eq!(elided.sha256, psibase::sha256(&[1, 4, 0, 0, 0, 0]));
        for len in 0..bytes.len() {
            // Cutting between records leaves a shorter, valid recording.
            if let Ok(parsed) = parse(&bytes[..len]) {
                assert!(parsed.len() < all.len());
                assert_eq!(parsed[..], all[..parsed.len()]);
            }
        }
        assert!(parse(b"not a recording").is_err());
    }
}
