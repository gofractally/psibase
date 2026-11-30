//! The content ids this service takes: CIDv1 in lower-case base32 with a
//! sha2-256 digest, of a raw block (`bafkrei…`) or a dag-pb node
//! (`bafybei…`). That is what the node's file store addresses files by.

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Decodes unpadded lower-case base32, refusing anything else.
fn base32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|a| *a == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    // Left-over bits must be zero padding, less than one character's worth
    if bits >= 5 || acc != 0 {
        return None;
    }
    Some(out)
}

/// The codec of `cid` if it is the canonical text of a content id the file
/// store uses: raw (0x55) or dag-pb (0x70).
fn codec(cid: &str) -> Option<u8> {
    let bytes = base32(cid.strip_prefix('b')?)?;
    // version 1, the codec, sha2-256 (0x12), 32 bytes
    (bytes.len() == 36
        && bytes[0] == 1
        && (bytes[1] == 0x55 || bytes[1] == 0x70)
        && bytes[2] == 0x12
        && bytes[3] == 0x20)
        .then_some(bytes[1])
}

/// A file: one raw block, or a node listing its parts.
pub fn is_file_cid(cid: &str) -> bool {
    codec(cid).is_some()
}

/// A directory is always a node.
pub fn is_directory_cid(cid: &str) -> bool {
    codec(cid) == Some(0x70)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_two_kinds() {
        assert!(is_file_cid("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvi"));
        assert!(is_file_cid("bafybeigxz24hsfrxlbj3pmcadmigx3pj5gzhfhf6hi6omdconcjlm25awa"));
    }

    #[test]
    fn refuses_everything_else() {
        assert!(!is_file_cid(""));
        assert!(!is_file_cid("QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG"));
        // upper case, another base, truncated, trailing junk
        assert!(!is_file_cid("BAFKREIB7OGWH5VWIQVYQ5XTQQEV2ZS7SASUNZB3ZTNETYM5BT4BEQZRZVI"));
        assert!(!is_file_cid("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzv"));
        assert!(!is_file_cid("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvia"));
        assert!(!is_file_cid("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzv1"));
        // dag-cbor (0x71) is not a file
        assert!(!is_file_cid("bafyreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvi"));
    }

    #[test]
    fn a_directory_is_a_node() {
        assert!(is_directory_cid("bafybeigxz24hsfrxlbj3pmcadmigx3pj5gzhfhf6hi6omdconcjlm25awa"));
        assert!(!is_directory_cid("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvi"));
    }

    #[test]
    fn accrual_keeps_the_remainder() {
        assert_eq!(crate::accrue(1500, 1, 0), (1, 500));
        assert_eq!(crate::accrue(1500, 1, 500), (2, 0));
        assert_eq!(crate::accrue(1, 999, 0), (0, 999));
        assert_eq!(crate::accrue(u64::MAX, u32::MAX, 999).1 < 1000, true);
    }
}
