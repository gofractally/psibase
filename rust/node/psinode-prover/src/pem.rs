//! PEM armor, as `libraries/psibase/common/src/pem.cpp` defines it
//! (RFC 7468): `-----BEGIN <label>-----`, base64 in lines of 64 characters,
//! `-----END <label>-----`, each line ended by a newline. This is also what
//! `openssl pkey` writes.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn from_base64(text: &[u8]) -> Option<Vec<u8>> {
    if text.len() % 4 != 0 {
        return None;
    }
    let value = |c: u8| ALPHABET.iter().position(|&a| a == c).map(|p| p as u32);
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let chunks = text.len() / 4;
    for (i, chunk) in text.chunks(4).enumerate() {
        let pad = if i + 1 == chunks {
            chunk.iter().rev().take_while(|&&c| c == b'=').count()
        } else {
            0
        };
        if pad > 2 {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = n << 6 | value(c)?;
        }
        n <<= 6 * pad as u32;
        // The bits that padding leaves over must be zero (canonical).
        if (pad == 1 && n & 0xff != 0) || (pad == 2 && n & 0xffff != 0) {
            return None;
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn is_space(ch: u8) -> bool {
    matches!(ch, b' ' | b'\t' | b'\r' | b'\n')
}

/// The PEM armor of `der` (C++ `pemEncode`)
pub fn pem_encode(der: &[u8], label: &str) -> String {
    let body = to_base64(der);
    let mut result = format!("-----BEGIN {label}-----\n");
    for line in body.as_bytes().chunks(64) {
        result.push_str(std::str::from_utf8(line).unwrap());
        result.push('\n');
    }
    result.push_str(&format!("-----END {label}-----\n"));
    result
}

/// The bytes inside the PEM armor `text` with the label `label`, or `None`
/// when `text` is not such a document (C++ `pemDecode`). White space is
/// allowed around the armor and inside the base64 body; nothing else is.
pub fn pem_decode(text: &str, label: &str) -> Option<Vec<u8>> {
    let mut text = text.as_bytes();
    while let [first, rest @ ..] = text {
        if !is_space(*first) {
            break;
        }
        text = rest;
    }
    while let [rest @ .., last] = text {
        if !is_space(*last) {
            break;
        }
        text = rest;
    }
    fn eat(text: &mut &[u8], prefix: &[u8]) -> bool {
        if text.starts_with(prefix) {
            *text = &text[prefix.len()..];
            true
        } else {
            false
        }
    }
    if !eat(&mut text, b"-----BEGIN ")
        || !eat(&mut text, label.as_bytes())
        || !eat(&mut text, b"-----")
    {
        return None;
    }
    let end = text.iter().position(|&c| c == b'-')?;
    let body: Vec<u8> = text[..end]
        .iter()
        .copied()
        .filter(|c| !is_space(*c))
        .collect();
    text = &text[end..];
    if !eat(&mut text, b"-----END ")
        || !eat(&mut text, label.as_bytes())
        || !eat(&mut text, b"-----")
        || !text.is_empty()
    {
        return None;
    }
    from_base64(&body)
}

/// The label of the first armor in `text`, if it starts with one
pub fn pem_label(text: &str) -> Option<&str> {
    let text = text.trim_start_matches([' ', '\t', '\r', '\n']);
    let rest = text.strip_prefix("-----BEGIN ")?;
    let end = rest.find("-----")?;
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for len in 0..200usize {
            let data: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            let pem = pem_encode(&data, "PRIVATE KEY");
            assert!(pem.lines().all(|l| l.len() <= 64));
            assert_eq!(pem_decode(&pem, "PRIVATE KEY").unwrap(), data);
            assert_eq!(pem_label(&pem), Some("PRIVATE KEY"));
            assert!(pem_decode(&pem, "PUBLIC KEY").is_none());
        }
    }

    #[test]
    fn rejects() {
        assert!(pem_decode("", "X").is_none());
        assert!(pem_decode("-----BEGIN X-----\nAAAA\n-----END X-----\ntrailing", "X").is_none());
        assert!(pem_decode("-----BEGIN X-----\nAA!A\n-----END X-----\n", "X").is_none());
        assert!(pem_decode("-----BEGIN X-----\nAAA\n-----END X-----\n", "X").is_none());
        assert_eq!(
            pem_decode(" \n-----BEGIN X-----\nAA A\tA\r\n-----END X-----\n\n", "X").unwrap(),
            vec![0, 0, 0]
        );
    }
}
