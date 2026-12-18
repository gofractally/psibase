//! What names a package file (`.psi`): its IPFS handle, the content id the
//! Files app (`ipfs`) gives a file of those bytes (profile
//! `unixfs-v1-2025`, `packages/user/Ipfs/FORMAT.md`). The rule is the one
//! of [`crate::files_format`], held to `packages/user/Ipfs/vectors`; this
//! file states no rule of its own.
//!
//! The record of an installed package (on the chain and on a node), the
//! list of published packages and a package index all name a file by this
//! handle. A record holds its 36 bytes; the text form (59 characters) is
//! for a package index, a path and a person.

use crate::files_format::{build_tree, handle_of, sha256, Cid, Digest, CHUNK};
use std::io::Read;

/// The 36 bytes of a handle, as a record or an action holds them
/// ([`Cid::to_bytes`]).
pub type PackageHandle = [u8; Cid::BYTES];

/// The handle of a package file of these bytes.
pub fn package_handle(bytes: &[u8]) -> Cid {
    handle_of(bytes)
}

/// The handle of a package file read to its end, a chunk at a time: the
/// same as [`package_handle`] of all its bytes.
pub fn package_handle_of(reader: &mut impl Read) -> std::io::Result<Cid> {
    let mut chunks: Vec<(Digest, u32)> = Vec::new();
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let mut have = 0;
        while have < CHUNK {
            let got = reader.read(&mut chunk[have..])?;
            if got == 0 {
                break;
            }
            have += got;
        }
        if have == 0 {
            break;
        }
        chunks.push((sha256(&chunk[..have]), have as u32));
        if have < CHUNK {
            break;
        }
    }
    if chunks.is_empty() {
        chunks.push((sha256(&[]), 0));
    }
    Ok(build_tree(&chunks).0)
}

/// The text of a handle, for a package index, a path and a person. Bytes
/// that are no content id (no record made by an install holds such) are
/// written in hex, so that the text still tells two of them apart.
pub fn package_handle_text(handle: &PackageHandle) -> String {
    match Cid::from_bytes(handle) {
        Some(cid) => cid.to_string(),
        None => psio::to_hex(handle).to_lowercase(),
    }
}

/// The bytes of a handle written as text ([`Cid::parse`]).
pub fn package_handle_from_text(text: &str) -> Option<PackageHandle> {
    Cid::parse(text).map(|cid| cid.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files_format::pattern;

    /// The content id `vectors.json` pins for a file of `size` bytes of
    /// the pattern.
    fn pinned(size: usize) -> String {
        let file: serde_json::Value = serde_json::from_str(include_str!(
            "../../../packages/user/Ipfs/vectors/vectors.json"
        ))
        .unwrap();
        file["vectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["size"].as_u64() == Some(size as u64))
            .unwrap()["cid"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// A reader that gives at most `step` bytes at a time.
    struct Short<'a>(&'a [u8], usize);
    impl Read for Short<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let n = self.1.min(out.len()).min(self.0.len());
            out[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    /// THE FAULT THIS HOLDS OFF: a package's handle that is not the id
    /// IPFS gives the file (a plain SHA-256, a tree of another shape, a
    /// last chunk dropped by the reader): the record of an install would
    /// then name nothing a store or another tool can find. One chunk, a
    /// chunk and a byte, and six chunks, against the pinned vectors.
    #[test]
    fn a_package_handle_is_the_pinned_content_id_of_the_file() {
        for size in [1000, 1_048_577, 5_242_881] {
            let bytes = pattern(size);
            let handle = package_handle(&bytes);
            assert_eq!(handle.to_string(), pinned(size), "{size}");
            // Read a chunk at a time, in pieces that do not line up with
            // the chunks: the same handle.
            for step in [CHUNK, 65_537] {
                assert_eq!(
                    package_handle_of(&mut Short(&bytes, step)).unwrap(),
                    handle,
                    "{size} by {step}"
                );
            }
        }
        // One chunk is a raw leaf, more is a node: the two kinds of id.
        assert!(package_handle(&pattern(1000)).is_raw());
        assert!(!package_handle(&pattern(1_048_577)).is_raw());
        assert_eq!(
            package_handle_of(&mut Short(&[], 1)).unwrap().to_string(),
            pinned(0)
        );
    }

    #[test]
    fn the_text_of_a_handle_reads_back_as_its_bytes() {
        let handle = package_handle(&pattern(1000)).to_bytes();
        let text = package_handle_text(&handle);
        assert_eq!(text, pinned(1000));
        assert_eq!(package_handle_from_text(&text), Some(handle));
        assert_eq!(package_handle_from_text("0123"), None);
        // Bytes that are no content id still have a text of their own.
        // (In lower case, as the C++ twin writes it: site_files::handleToString.)
        assert_eq!(package_handle_text(&[0xab; 36]), "ab".repeat(36));
    }
}
