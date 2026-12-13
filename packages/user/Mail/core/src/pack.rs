//! COMPRESSED, THEN SEALED. Every message is compressed before it is
//! sealed (headers and body: the whole packed [`crate::wire::Mail`]), and
//! an attachment's chunks are too unless the file's type is one that is
//! compressed already ([`already_compressed`]). There is ONE format and
//! no flag for a message: schema version 2 says it.
//!
//! Brotli (the tree's compressor: the `brotli` crate, as Files uses it),
//! which runs in the client plugin's wasm and natively. Its built-in
//! dictionary of common words is what makes a SHORT message smaller at
//! all. LEVEL 11 for a message of up to 32 KiB (nearly every message:
//! measured in this module's test, 60 bytes of text are 50 at level 11
//! and 60 at level 9; 4 KiB are 966 against 1058), LEVEL 9 above that
//! (level 11 is several times slower and a long message would be felt in
//! wasm, for 8%). Level 5 for an attachment's chunk (1 MiB at a time, on
//! a phone). The level is the sender's choice only: every level opens
//! the same way.
//!
//! OPENING IS BOUNDED TWICE, before anything is believed: never more than
//! the caller's cap of bytes out (the largest message: 128 KiB), and
//! never more than [`MAX_RATIO`] times the bytes in (with a floor, so that
//! a short message is not refused).
//! Output is produced into a buffer that stops at the bound: a message
//! made to blow up costs its reader at most the bound.

use std::io::{Read, Write};

/// The most a message may grow on opening: 1024 times. (English text
/// is about 3 to 5 times; a long thread quoted in full, about 20; one
/// sentence repeated for 50 KiB, about 500. Only kilobytes of one
/// repeated byte go beyond, and [`squeeze`] refuses to make such a
/// message, so that a sender never seals what a reader would refuse.)
pub const MAX_RATIO: usize = 1024;
/// What may always come out, whatever the ratio.
pub const RATIO_FLOOR: usize = 4096;
pub const LEVEL_MESSAGE: u32 = 11;
/// Above this many bytes a message is compressed at [`LEVEL_LONG`].
pub const LONG: usize = 32 * 1024;
pub const LEVEL_LONG: u32 = 9;
pub const LEVEL_CHUNK: u32 = 5;
/// The window: 256 KiB covers a whole message.
const WINDOW_MESSAGE: u32 = 18;
const WINDOW_CHUNK: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackError {
    /// More bytes than the cap, or than the ratio allows.
    TooLarge,
    /// Not what [`squeeze`] makes.
    Malformed,
}

fn compress(plain: &[u8], level: u32, window: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(plain.len() / 2 + 64);
    {
        let mut writer = brotli::CompressorWriter::new(&mut out, 4096, level, window);
        writer.write_all(plain).expect("writing to memory");
    }
    out
}

/// The most bytes that may come out of `packed` bytes by the ratio.
fn by_ratio(packed: usize) -> usize {
    packed.saturating_mul(MAX_RATIO).max(RATIO_FLOOR)
}

/// A packed message, compressed. None: it shrinks by more than
/// [`MAX_RATIO`], which no reader opens.
pub fn squeeze(plain: &[u8]) -> Option<Vec<u8>> {
    let packed = compress(plain, if plain.len() > LONG { LEVEL_LONG } else { LEVEL_MESSAGE }, WINDOW_MESSAGE);
    (plain.len() <= by_ratio(packed.len())).then_some(packed)
}

/// A slice of a file, compressed.
pub fn squeeze_chunk(plain: &[u8]) -> Vec<u8> {
    compress(plain, LEVEL_CHUNK, WINDOW_CHUNK)
}

/// What was compressed, if it is at most `max` bytes and at most
/// [`MAX_RATIO`] times what came in.
pub fn unsqueeze(packed: &[u8], max: usize) -> Result<Vec<u8>, PackError> {
    let bound = max.min(by_ratio(packed.len()));
    let mut out = Vec::new();
    let mut reader = brotli::Decompressor::new(packed, 4096).take(bound as u64 + 1);
    reader.read_to_end(&mut out).map_err(|_| PackError::Malformed)?;
    if out.len() > bound {
        return Err(PackError::TooLarge);
    }
    Ok(out)
}

/// A slice of a file opened: at most `max` bytes. (No ratio here: a file
/// of zeros is a file somebody may send, and the bound is one chunk.)
pub fn unsqueeze_chunk(packed: &[u8], max: usize) -> Result<Vec<u8>, PackError> {
    let mut out = Vec::new();
    brotli::Decompressor::new(packed, 4096).take(max as u64 + 1).read_to_end(&mut out).map_err(|_| PackError::Malformed)?;
    if out.len() > max {
        return Err(PackError::TooLarge);
    }
    Ok(out)
}

/// THE RULE for an attachment: its chunks are compressed unless the file
/// is of a type that is compressed already (compressing it again costs
/// time and saves nothing). By the type the sender's device gave; where
/// it gave none, by the name's ending.
pub fn already_compressed(mime: &str, name: &str) -> bool {
    let mime = mime.trim().to_ascii_lowercase();
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
    const TYPES: [&str; 16] = [
        "application/zip",
        "application/gzip",
        "application/x-gzip",
        "application/x-7z-compressed",
        "application/x-rar-compressed",
        "application/vnd.rar",
        "application/x-xz",
        "application/x-bzip2",
        "application/zstd",
        "application/x-brotli",
        "application/pdf",
        "application/epub+zip",
        "application/java-archive",
        "font/woff",
        "font/woff2",
        "application/vnd.android.package-archive",
    ];
    const ENDINGS: [&str; 36] = [
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "mp3", "m4a", "aac", "ogg", "opus", "flac", "mp4", "m4v", "mov", "webm", "mkv", "avi", "zip", "gz", "tgz", "7z", "rar", "xz", "bz2", "zst", "br", "pdf", "epub", "jar", "docx", "xlsx", "pptx",
        "woff2",
    ];
    if mime.is_empty() || mime == "application/octet-stream" {
        return ENDINGS.contains(&ending.as_str());
    }
    let plain_image = matches!(mime.as_str(), "image/svg+xml" | "image/bmp" | "image/tiff" | "image/x-icon" | "image/vnd.microsoft.icon");
    let plain_audio = matches!(mime.as_str(), "audio/wav" | "audio/x-wav" | "audio/aiff" | "audio/x-aiff");
    (mime.starts_with("image/") && !plain_image) || (mime.starts_with("audio/") && !plain_audio) || mime.starts_with("video/") || mime.starts_with("application/vnd.openxmlformats-") || mime.starts_with("application/vnd.oasis.opendocument.") || TYPES.contains(&mime.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: usize) -> Vec<u8> {
        const WORDS: [&str; 24] = ["the", "meeting", "on", "Friday", "is", "moved", "to", "noon", "because", "council", "passed", "a", "budget", "that", "nobody", "expected", "and", "we", "need", "figures", "before", "then", "please", "confirm"];
        let mut out = String::new();
        let mut n = 7u64;
        while out.len() < bytes {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            out.push_str(WORDS[(n >> 33) as usize % WORDS.len()]);
            out.push(if (n >> 20) % 11 == 0 { '\n' } else { ' ' });
        }
        out.truncate(bytes);
        out.into_bytes()
    }

    #[test]
    fn what_is_squeezed_comes_back_and_text_gets_smaller() {
        for size in [0usize, 1, 60, 400, 4096, 60_000, 128 * 1024] {
            let plain = text(size);
            let packed = squeeze(&plain).unwrap();
            assert_eq!(unsqueeze(&packed, 128 * 1024).unwrap(), plain);
            if size >= 400 {
                assert!(packed.len() * 2 < plain.len(), "{size}: {}", packed.len());
            }
            // The level's price, for the note in this module's head.
            println!("{size} bytes of text: level 11 {} bytes, level 9 {} bytes, level 5 {} bytes", compress(&plain, 11, WINDOW_MESSAGE).len(), compress(&plain, 9, WINDOW_MESSAGE).len(), compress(&plain, 5, WINDOW_MESSAGE).len());
        }
        // What cannot be made smaller grows by a few bytes only.
        let noise: Vec<u8> = (0..65_536u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        assert!(squeeze(&noise).unwrap().len() <= noise.len() + 64);
        assert!(squeeze_chunk(&vec![0x5a; 1 << 20]).len() < 200);
    }

    #[test]
    fn a_bomb_costs_its_reader_no_more_than_the_bound() {
        // 64 MiB of zeros is about 50 bytes of Brotli.
        let bomb = compress(&vec![0u8; 64 << 20], 9, 22);
        assert!(bomb.len() < 200, "{}", bomb.len());
        assert_eq!(unsqueeze(&bomb, 128 * 1024), Err(PackError::TooLarge), "by the ratio, long before the cap");
        // By the cap, where the ratio would allow it.
        let big = squeeze(&text(100_000)).unwrap();
        assert_eq!(unsqueeze(&big, 50_000), Err(PackError::TooLarge));
        // The ratio alone: 40 KiB of one letter in 30 bytes is refused though it is under every cap; text is not.
        let dense = compress(&vec![b'a'; 100_000], 11, WINDOW_MESSAGE);
        assert!(dense.len() * MAX_RATIO < 100_000, "{}", dense.len());
        assert_eq!(unsqueeze(&dense, 128 * 1024), Err(PackError::TooLarge));
        assert_eq!(squeeze(&vec![b'a'; 100_000]), None, "and no sender makes one");
        // One sentence repeated for 50 KiB is a message somebody may send.
        let said = "The council passed the budget that nobody expected. ".repeat(1000).into_bytes();
        assert_eq!(unsqueeze(&squeeze(&said).unwrap(), 128 * 1024).unwrap(), said);
        // A short one is never refused by the ratio.
        assert_eq!(unsqueeze(&squeeze(&vec![b'a'; RATIO_FLOOR]).unwrap(), 128 * 1024).unwrap().len(), RATIO_FLOOR);
        // What is not Brotli, or is cut short.
        assert_eq!(unsqueeze(b"this was never compressed, it is only bytes", 1000), Err(PackError::Malformed));
        let cut = &big[..big.len() / 2];
        assert_eq!(unsqueeze(cut, 128 * 1024), Err(PackError::Malformed));
    }

    #[test]
    fn the_rule_for_a_files_type() {
        for (mime, name) in [("image/jpeg", "a.jpg"), ("image/png", "x"), ("video/mp4", "x"), ("audio/mpeg", "x"), ("application/pdf", "x"), ("application/zip", "x"), ("", "photo.JPG"), ("application/octet-stream", "backup.tar.gz"), ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "x")] {
            assert!(already_compressed(mime, name), "{mime} {name}");
        }
        for (mime, name) in [("text/plain", "notes.txt"), ("image/svg+xml", "a.svg"), ("image/bmp", "a.bmp"), ("audio/wav", "a.wav"), ("application/json", "a.json"), ("", "notes.txt"), ("", "noending"), ("text/csv", "a.zip"), ("application/wasm", "a.wasm")] {
            assert!(!already_compressed(mime, name), "{mime} {name}");
        }
    }
}
