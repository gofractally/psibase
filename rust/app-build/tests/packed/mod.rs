//! An archive that a test makes: a small tar, compressed with gzip, as a
//! repository's host gives the archive of a commit. What tests/outside.rs
//! and tests/cpp_build.rs take an outside library from, so that nothing
//! is fetched by them.

#![allow(dead_code)]

use app_build::{Library, Origin, Role};
use std::io::Write;

/// One entry of an archive.
pub enum Entry<'a> {
    /// A plain file: its path and its text.
    File(&'a str, &'a str),
    /// A plain file whose path is written in two fields, as the ustar
    /// form writes a long one: the first names, the last name, its text.
    Split(&'a str, &'a str, &'a str),
    Folder(&'a str),
    /// An entry of another kind: its path, the letter of its kind, and
    /// what it holds.
    Other(&'a str, u8, &'a str),
}

/// Where the archive of the library `z` is to be had, as its table says
/// it. (No test asks for it: nothing is fetched.)
pub const LOCATION: &str = "https://example.invalid/them/z/archive/0123.tar.gz";

/// The record a commit's archive begins with: it holds the commit's id.
pub const OF_A_COMMIT: Entry<'static> = Entry::Other(
    "pax_global_header",
    b'g',
    "52 comment=0123456789abcdef0123456789abcdef01234567\n",
);

fn header(prefix: &str, name: &str, size: usize, kind: u8) -> [u8; 512] {
    let mut header = [0u8; 512];
    let mut put = |at: usize, text: &str| {
        header[at..at + text.len()].copy_from_slice(text.as_bytes());
    };
    put(0, name);
    put(100, "0000644");
    put(108, "0000000");
    put(116, "0000000");
    put(124, &format!("{size:011o}"));
    put(136, "00000000000");
    put(257, "ustar");
    put(263, "00");
    put(345, prefix);
    header[156] = kind;
    // (the sum of the header's bytes, with spaces where the sum is)
    header[148..156].fill(b' ');
    let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
    header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
    header
}

/// The entries as a tar: each a header and what it holds, in records of
/// 512 bytes, and two records of zeros at the end.
pub fn tar(entries: &[Entry]) -> Vec<u8> {
    let mut tar = Vec::new();
    for entry in entries {
        let (prefix, name, kind, holds) = match entry {
            Entry::File(path, text) => ("", *path, b'0', *text),
            Entry::Split(prefix, name, text) => (*prefix, *name, b'0', *text),
            Entry::Folder(path) => ("", *path, b'5', ""),
            Entry::Other(path, kind, holds) => ("", *path, *kind, *holds),
        };
        tar.extend_from_slice(&header(prefix, name, holds.len(), kind));
        tar.extend_from_slice(holds.as_bytes());
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    tar
}

/// `bytes`, compressed with gzip.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    packer.write_all(bytes).unwrap();
    packer.finish().unwrap()
}

/// The entries as the archive of a commit.
pub fn archive(entries: &[Entry]) -> Vec<u8> {
    gzip(&tar(entries))
}

/// The handle a table names an archive by: the one the file store gives
/// a file of these bytes.
pub fn handle(bytes: &[u8]) -> String {
    ipfs_core::handle_of(bytes).to_string()
}

/// The outside library `name`, as a description's table says it: its
/// archive named by `handle` and to be had from [`LOCATION`], its
/// headers in `include`, with the sources it lists (or none) and two
/// defines.
pub fn library(name: &str, handle: &str, include: &str, sources: Option<&[&str]>) -> Library {
    Library {
        name: name.to_string(),
        origin: Origin::Outside {
            handle: handle.to_string(),
            locations: vec![LOCATION.to_string()],
            include: include.to_string(),
            include_as: None,
            sources: sources.map(|listed| listed.iter().map(|s| s.to_string()).collect()),
            defines: vec!["A=1".to_string(), "B".to_string()],
        },
        used_by: vec![Role::Service],
        used_by_modules: Vec::new(),
    }
}
