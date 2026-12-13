//! A post's body and an invite link's secret: what needs no host.
//!
//! A body is the text as its author's client sent it: Brotli where that is
//! strictly smaller than the text, the text itself otherwise. No node
//! compresses or decompresses it; a body that does not decode to its
//! stated length harms only the post it is in.

use forum_core::rows::bound;
use std::io::{Read, Write};

/// What a transaction carries for a post's text: `(brotli, textLen, body)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub brotli: bool,
    pub text_len: u16,
    pub bytes: Vec<u8>,
}

/// The text as Brotli, at quality 11. The window (64 KiB) holds any text
/// a post may have.
pub fn compress(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 11, 16);
        // Writing into a Vec does not fail.
        let _ = writer.write_all(text);
        let _ = writer.flush();
    }
    out
}

/// The body to store for `text`: compressed, if that is strictly smaller.
/// Refuses a text over 16,384 bytes and a body over 8,192.
pub fn pack(text: &str) -> Result<Stored, String> {
    let plain = text.as_bytes();
    if plain.len() > bound::TEXT {
        return Err(format!(
            "a post is at most {} bytes of text; this is {}",
            bound::TEXT,
            plain.len()
        ));
    }
    let compressed = compress(plain);
    let (brotli, bytes) = if compressed.len() < plain.len() {
        (true, compressed)
    } else {
        (false, plain.to_vec())
    };
    if bytes.len() > bound::BODY {
        return Err(format!(
            "a post is stored in at most {} bytes; this text takes {} even compressed",
            bound::BODY,
            bytes.len()
        ));
    }
    Ok(Stored {
        brotli,
        text_len: plain.len() as u16,
        bytes,
    })
}

/// The text of a stored body; none if it does not decode to exactly
/// `text_len` bytes of UTF-8. Never produces more than `text_len` bytes
/// (and never more than 16,384), whatever the body says.
pub fn unpack(brotli: bool, text_len: u16, bytes: &[u8]) -> Option<String> {
    let want = text_len as usize;
    if want > bound::TEXT || bytes.len() > bound::BODY {
        return None;
    }
    if !brotli {
        return (bytes.len() == want)
            .then(|| String::from_utf8(bytes.to_vec()).ok())
            .flatten();
    }
    // One byte more than the stated length is asked for: a body that has
    // it is too long, and nothing past it is decoded.
    let mut text = vec![0u8; want + 1];
    let mut reader = brotli::Decompressor::new(bytes, 4096);
    let mut have = 0;
    while have < text.len() {
        match reader.read(&mut text[have..]) {
            Ok(0) => break,
            Ok(n) => have += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    if have != want {
        return None;
    }
    text.truncate(want);
    String::from_utf8(text).ok()
}

/// A post as a view is given it: the text, or that it cannot be read.
/// `hex` is the stored body as the query service sends it. An empty body
/// (a deleted post; a hidden one the asker may not see) is no text and is
/// not unreadable. Returns `(text, unreadable, stored_len)`.
pub fn read(brotli: bool, text_len: u16, hex: &str, withheld: bool) -> (String, bool, u16) {
    if hex.is_empty() && (withheld || text_len == 0) {
        return (String::new(), false, 0);
    }
    let Ok(bytes) = psio::hex::from_hex(hex) else {
        return (String::new(), true, 0);
    };
    let stored = bytes.len().min(u16::MAX as usize) as u16;
    match unpack(brotli, text_len, &bytes) {
        Some(text) => (text, false, stored),
        None => (String::new(), true, stored),
    }
}

/// The bytes of an invite link's secret.
pub const SECRET: usize = 32;

/// A secret as a link carries it: lowercase hex.
pub fn secret_hex(secret: &[u8; SECRET]) -> String {
    psio::hex::to_hex_lower(secret)
}

/// The secret a link carries. The service takes at most 64 bytes.
pub fn secret_of(hex: &str) -> Result<Vec<u8>, String> {
    let bytes = psio::hex::from_hex(hex.trim())
        .map_err(|_| "that is not an invitation link's secret".to_string())?;
    if bytes.is_empty() || bytes.len() > 64 {
        return Err("that is not an invitation link's secret".to_string());
    }
    Ok(bytes)
}

/// What the chain keeps of a secret: the first 16 bytes of its SHA-256.
pub fn secret_hash(secret: &[u8]) -> Vec<u8> {
    let hash = psibase::sha256(secret);
    hash[..16].to_vec()
}

/// `days` from `now` (seconds), as the absolute time an action takes.
pub fn days_from(now: u64, days: u16) -> u32 {
    (now + days as u64 * 86_400).min(u32::MAX as u64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prose(bytes: usize) -> String {
        let sentence =
            "A community is its topics, and a topic is its replies, in the order they were made. ";
        sentence.repeat(bytes / sentence.len() + 1)[..bytes].to_string()
    }

    /// Bytes Brotli cannot make smaller, as text: hex of a generator's output.
    fn noise(bytes: usize) -> String {
        let mut state = 0x9e3779b97f4a7c15u64;
        let mut out = String::new();
        while out.len() < bytes {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            out.push_str(&format!("{state:016x}"));
        }
        out[..bytes].to_string()
    }

    #[test]
    fn round_trip_compressed() {
        let text = prose(3000);
        let stored = pack(&text).unwrap();
        assert!(stored.brotli);
        assert!(stored.bytes.len() < text.len());
        assert_eq!(stored.text_len as usize, text.len());
        assert_eq!(
            unpack(stored.brotli, stored.text_len, &stored.bytes),
            Some(text)
        );
    }

    #[test]
    fn round_trip_through_the_query_answer() {
        let text = "Ünïcödé and **Markdown**, ".repeat(40);
        let stored = pack(&text).unwrap();
        let hex = psio::hex::to_hex_lower(&stored.bytes);
        let (read_text, unreadable, stored_len) = read(stored.brotli, stored.text_len, &hex, false);
        assert_eq!(
            (read_text, unreadable, stored_len as usize),
            (text, false, stored.bytes.len())
        );
    }

    #[test]
    fn kept_only_when_strictly_smaller() {
        // A short post: Brotli's framing makes it longer, so it stays text.
        let stored = pack("ok").unwrap();
        assert_eq!(
            stored,
            Stored {
                brotli: false,
                text_len: 2,
                bytes: b"ok".to_vec()
            }
        );
        assert!(compress(b"ok").len() >= 2);
        assert_eq!(unpack(false, 2, b"ok"), Some("ok".to_string()));
        // The empty text.
        let stored = pack("").unwrap();
        assert_eq!(
            stored,
            Stored {
                brotli: false,
                text_len: 0,
                bytes: vec![]
            }
        );
        // Whatever is chosen is never longer than the text.
        for text in [prose(1), prose(40), prose(200), noise(64), noise(500)] {
            let stored = pack(&text).unwrap();
            assert!(stored.bytes.len() <= text.len());
            assert_eq!(stored.brotli, stored.bytes.len() < text.len());
            assert_eq!(
                unpack(stored.brotli, stored.text_len, &stored.bytes),
                Some(text)
            );
        }
    }

    #[test]
    fn text_over_the_cap_is_refused() {
        assert!(pack(&prose(bound::TEXT)).is_ok());
        let refused = pack(&prose(bound::TEXT + 1)).unwrap_err();
        assert!(refused.contains("16384"), "{refused}");
    }

    #[test]
    fn body_over_the_cap_is_refused() {
        // 16,384 bytes of hex digits hold 8,192 bytes of noise: Brotli
        // gets them to a little over that, which is over the cap.
        let text = noise(bound::TEXT);
        assert!(compress(text.as_bytes()).len() > bound::BODY);
        let refused = pack(&text).unwrap_err();
        assert!(refused.contains("8192"), "{refused}");
        // Half as much fits.
        assert!(pack(&noise(bound::TEXT / 2)).is_ok());
    }

    #[test]
    fn decoding_stops_at_the_stated_length() {
        let text = prose(5000);
        let stored = pack(&text).unwrap();
        // The stated length is shorter than what the body holds, or longer.
        assert_eq!(unpack(true, 4999, &stored.bytes), None);
        assert_eq!(unpack(true, 5001, &stored.bytes), None);
        assert_eq!(unpack(true, 0, &stored.bytes), None);
        // A body that decodes to far more than a post may have: a megabyte of zeros.
        let bomb = compress(&vec![0u8; 1 << 20]);
        assert!(bomb.len() < bound::BODY);
        assert_eq!(unpack(true, bound::TEXT as u16, &bomb), None);
        assert_eq!(unpack(true, u16::MAX, &bomb), None);
        // Plain text of another length than stated.
        assert_eq!(unpack(false, 3, b"ok"), None);
        // Bytes that are not Brotli, and bytes that are not text.
        assert_eq!(unpack(true, 5, b"\xff\xff\xff\xff\xff"), None);
        assert_eq!(unpack(false, 2, b"\xff\xfe"), None);
        assert_eq!(unpack(true, 2, &compress(b"\xff\xfe")), None);
    }

    #[test]
    fn an_unreadable_post_has_no_text() {
        let stored = pack(&prose(900)).unwrap();
        let hex = psio::hex::to_hex_lower(&stored.bytes);
        assert_eq!(
            read(true, 899, &hex, false),
            (String::new(), true, stored.bytes.len() as u16)
        );
        assert_eq!(read(true, 900, "zz", false), (String::new(), true, 0));
        // A deleted post, or a hidden one that is withheld: no body, and not unreadable.
        assert_eq!(read(true, 900, "", true), (String::new(), false, 0));
        // No body where one is stated and nothing was withheld.
        assert_eq!(read(false, 5, "", false), (String::new(), true, 0));
    }

    #[test]
    fn a_links_secret_and_its_hash() {
        let secret: [u8; SECRET] = core::array::from_fn(|i| i as u8);
        let hex = secret_hex(&secret);
        assert_eq!(
            hex,
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"
        );
        assert_eq!(secret_of(&hex).unwrap(), secret.to_vec());
        assert_eq!(secret_of(&hex.to_uppercase()).unwrap(), secret.to_vec());
        // SHA-256 of bytes 00..1f is 630dcd29 66c43366 91125448 bbb25b4f f412a49c 732db2c8 abc1b858 1bd710dd.
        assert_eq!(
            psio::hex::to_hex_lower(secret_hash(&secret)),
            "630dcd2966c4336691125448bbb25b4f"
        );
        assert_eq!(secret_hash(&secret).len(), 16);
        assert!(secret_of("").is_err());
        assert!(secret_of("not hex").is_err());
        assert!(secret_of(&"ab".repeat(65)).is_err());
    }

    #[test]
    fn days_become_an_absolute_time() {
        assert_eq!(days_from(1_000, 0), 1_000);
        assert_eq!(days_from(1_000, 7), 1_000 + 7 * 86_400);
        assert_eq!(days_from(u32::MAX as u64, 1), u32::MAX);
    }
}
