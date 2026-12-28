//! An outside library a C++ part uses: its archive is taken from a place
//! that is named, held to the hash the description pins, and unpacked by
//! this build.
//!
//! A description names an outside library by where it is (`git`), one
//! commit, and the hash of that commit's archive (`sha256`), which is the
//! bytes of `<git>/archive/<commit>.tar.gz`. NOTHING IS FETCHED HERE AND
//! NOTHING IS LOOKED FOR: whoever builds puts those bytes into a folder,
//! as the file `<name>-<commit>.tar.gz`, and names the folder
//! ([`ARCHIVES_VARIABLE`], or the command's `--archives`). Where no
//! folder is named, or the file is not in it, the build refuses and says
//! which file it is and where its bytes are ([`archive`]).
//!
//! THE BYTES ARE HELD TO THE HASH BEFORE THEY ARE READ AS AN ARCHIVE
//! ([`take`]): an archive of other bytes is refused, and nothing of it is
//! unpacked. Then the archive is unpacked by this build itself, into
//! `<built>/outside/<name>-<commit>/`, anew each time: what is there from
//! a build before is removed, so a file that was changed there is not
//! compiled. It is written under another name and gets its own when it
//! is whole. The archive's one top folder is left off.
//!
//! WHAT THIS BUILD REMOVES is that one folder, and one it was making
//! itself: each one name below `<built>/outside`, a path this build makes
//! from the library's name and its commit. A name or a commit that is
//! more than one name of a path is refused before anything is made or
//! removed ([`take`]).
//!
//! WHAT AN ARCHIVE MAY HOLD: plain files and folders, each below the one
//! top folder. The record a commit's archive begins with (it holds the
//! commit's id) is passed over. Anything else is refused in words: a
//! link, a record that carries a long name, a path that is absolute or
//! steps up, an entry beside the top folder.

use crate::{Library, Origin};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The variable that names the folder of the archives, where the command
/// is not given one.
pub const ARCHIVES_VARIABLE: &str = "APP_BUILD_ARCHIVES";

/// Where an outside library's sources lie when its table does not list
/// them: every `.c` and `.cpp` file under this folder of its tree.
pub const USUAL_SOURCES: &str = "src";

/// An outside library as it was taken: unpacked, with what compiles it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub name: String,
    /// Its tree, unpacked: `<built>/outside/<name>-<commit>`.
    pub folder: PathBuf,
    /// Its header folder, in that tree: what a part that uses it, and
    /// its own sources, are given.
    pub include: PathBuf,
    /// Its sources, by their path in its tree, in the order they are
    /// compiled.
    pub sources: Vec<String>,
    /// What its sources are told (`-D<each>`).
    pub defines: Vec<String>,
}

/// The name of a library's archive in the folder of the archives.
pub fn file_name(name: &str, commit: &str) -> String {
    format!("{name}-{commit}.tar.gz")
}

/// Where the bytes of a commit's archive are.
pub fn address(git: &str, commit: &str) -> String {
    format!("{}/archive/{commit}.tar.gz", git.trim_end_matches('/'))
}

/// What the table of an outside library says, or the refusal for one
/// that is a folder of the project.
fn pinned(library: &Library) -> Result<(&str, &str, &str), String> {
    match &library.origin {
        Origin::Outside {
            git,
            commit,
            sha256,
            ..
        } => Ok((git, commit, sha256)),
        Origin::Project { folder } => Err(format!(
            "`{}` is a folder of the project ({folder}/), not an outside library: it has no \
             archive",
            library.name
        )),
    }
}

/// The archive of the outside library `library`: the file of the folder
/// `archives` that is named for it. Where no folder is named, or the
/// file is not there, the build stops and says which file it is and
/// where its bytes are. Nothing is fetched, and no other place is tried.
pub fn archive(library: &Library, archives: Option<&Path>) -> Result<PathBuf, String> {
    let (git, commit, _) = pinned(library)?;
    let name = &library.name;
    let file = file_name(name, commit);
    let how = format!(
        "This build fetches nothing: put the bytes of {} into a folder, as the file {file}, and \
         name that folder with --archives or in {ARCHIVES_VARIABLE}",
        address(git, commit)
    );
    let Some(archives) = archives else {
        return Err(format!(
            "[lib.{name}] is an outside library, and no folder of archives is named. {how}"
        ));
    };
    let at = archives.join(&file);
    if !at.is_file() {
        return Err(format!(
            "[lib.{name}] is an outside library, and its archive is not in the folder that is \
             named: there is no {}. {how}",
            at.display()
        ));
    }
    Ok(at)
}

/// The bytes of the file `archive`, held to the hash the table of the
/// outside library `library` pins: bytes of another hash are refused,
/// and the refusal names both. Nothing is read as an archive here, and
/// nothing is written.
pub fn held(library: &Library, archive: &Path) -> Result<Vec<u8>, String> {
    let (_, _, sha256) = pinned(library)?;
    let name = &library.name;
    let bytes = fs::read(archive).map_err(|why| format!("{}: {why}", archive.display()))?;
    let have: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if have != *sha256 {
        return Err(format!(
            "{} is not the archive [lib.{name}] pins: its sha256 is {have}, and the description \
             says {sha256}. Nothing of it was unpacked",
            archive.display()
        ));
    }
    Ok(bytes)
}

/// Takes the outside library `library` from its archive, the file
/// `archive` ([`archive`]): holds the file's bytes to the hash the table
/// pins ([`held`]), unpacks them into `<built>/outside/<name>-<commit>`,
/// and holds the table's `include` and `sources` to the tree that was
/// unpacked. Where the table lists no sources they are every `.c` and
/// `.cpp` file under [`USUAL_SOURCES`], in order.
///
/// The folder is one name below `<built>/outside`, and it is the one
/// thing a build before left that is removed here. A library whose name
/// or commit is more than one name of a path is refused before anything
/// is read, made or removed. (A description that is read holds no such
/// name; this holds for a library however it was made.)
pub fn take(library: &Library, archive: &Path, built: &Path) -> Result<Taken, String> {
    let (_, commit, _) = pinned(library)?;
    let one_name =
        |text: &str| !text.is_empty() && !text.contains(['/', '\\']) && text != "." && text != "..";
    if !one_name(&library.name) || !one_name(commit) {
        return Err(format!(
            "[lib.{}] at the commit `{commit}`: a library's name and its commit are each one \
             name of a path, since they name the folder its archive is unpacked into, which is \
             removed before it is unpacked anew. Nothing was made or removed",
            library.name
        ));
    }
    let bytes = held(library, archive)?;
    let Origin::Outside {
        include,
        sources,
        defines,
        ..
    } = &library.origin
    else {
        unreachable!("`pinned` took an outside library")
    };
    let name = &library.name;

    let folder = built.join("outside").join(format!("{name}-{commit}"));
    // (a folder a stopped build left under the same name is not written
    // into, and not removed: another name is taken)
    let written = loop {
        let written = being_made(&folder);
        if !written.exists() {
            break written;
        }
    };
    let unpacked = unpack(&bytes, &written).map_err(|why| {
        format!(
            "{} is not an archive this build unpacks: {why}. Nothing of it was kept",
            archive.display()
        )
    });
    let kept = unpacked.and_then(|()| {
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
        }
        fs::rename(&written, &folder).map_err(|why| format!("{}: {why}", folder.display()))
    });
    if let Err(why) = kept {
        // (the folder this call was making, and no other)
        let _ = fs::remove_dir_all(&written);
        return Err(why);
    }

    let headers = folder.join(include);
    if !headers.is_dir() {
        return Err(format!(
            "[lib.{name}] says its headers are in `{include}`, and the library's tree has no \
             such folder ({}). Say where they are: include = \"...\"",
            headers.display()
        ));
    }
    let sources = match sources {
        Some(listed) => {
            for source in listed {
                let plain = source
                    .split('/')
                    .all(|name| !name.is_empty() && name != "." && name != "..");
                if !plain || !is_source(source) || !folder.join(source).is_file() {
                    return Err(format!(
                        "[lib.{name}] lists the source `{source}`, and the library's tree has no \
                         such .c or .cpp file ({}): a source is named by its path in the \
                         library's own tree",
                        folder.join(source).display()
                    ));
                }
            }
            listed.clone()
        }
        None => {
            let mut found = Vec::new();
            sources_under(&folder.join(USUAL_SOURCES), USUAL_SOURCES, &mut found)?;
            found.sort();
            if found.is_empty() {
                return Err(format!(
                    "[lib.{name}] lists no sources, and the library's tree has no .c or .cpp \
                     file under `{USUAL_SOURCES}/` ({}). Say which files are compiled: sources = \
                     [\"...\"]",
                    folder.display()
                ));
            }
            found
        }
    };
    Ok(Taken {
        name: name.clone(),
        include: headers,
        folder,
        sources,
        defines: defines.clone(),
    })
}

fn is_source(name: &str) -> bool {
    name.ends_with(".c") || name.ends_with(".cpp")
}

/// Every source in `folder` and below it, by its path in the library's
/// tree. No folder: none.
fn sources_under(folder: &Path, within: &str, out: &mut Vec<String>) -> Result<(), String> {
    if !folder.is_dir() {
        return Ok(());
    }
    let fault = |why: std::io::Error| format!("{}: {why}", folder.display());
    for entry in fs::read_dir(folder).map_err(fault)? {
        let entry = entry.map_err(fault)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{within}/{name}");
        if entry.path().is_dir() {
            sources_under(&entry.path(), &path, out)?;
        } else if is_source(&name) {
            out.push(path);
        }
    }
    Ok(())
}

/// A name for a folder that is being made, which no other build has.
fn being_made(of: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let mut name = of.as_os_str().to_owned();
    name.push(format!(
        ".being-made-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    PathBuf::from(name)
}

// ---- the archive ---------------------------------------------------------------

/// One record of a tar is this many bytes, and so is its header.
const RECORD: usize = 512;

/// The text a field of a header holds: up to its first zero byte.
fn field(bytes: &[u8]) -> Result<&str, String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).map_err(|_| "it holds a name that is not UTF-8".to_string())
}

/// Unpacks the gzipped tar `bytes` into the folder `into`, which this
/// makes, without the archive's one top folder. Where it refuses, what
/// was written of `into` is for the caller to remove.
fn unpack(bytes: &[u8], into: &Path) -> Result<(), String> {
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut tar)
        .map_err(|why| format!("it is not compressed with gzip ({why})"))?;
    fs::create_dir_all(into).map_err(|why| format!("{}: {why}", into.display()))?;

    let mut top: Option<String> = None;
    let mut at = 0;
    while at + RECORD <= tar.len() {
        let header = &tar[at..at + RECORD];
        if header.iter().all(|b| *b == 0) {
            // (two records of zeros end a tar)
            return Ok(());
        }
        at += RECORD;
        let name = field(&header[..100])?;
        // (the ustar form: a long path has its first names in `prefix`)
        let prefix = match &header[257..262] {
            b"ustar" => field(&header[345..500])?,
            _ => "",
        };
        let path = match prefix {
            "" => name.to_string(),
            prefix => format!("{prefix}/{name}"),
        };
        let digits = field(&header[124..136])?.trim_matches(' ');
        let size = usize::from_str_radix(digits, 8)
            .map_err(|_| format!("the size of `{path}` is not a number written in octal"))?;
        let ends = at
            .checked_add(size)
            .filter(|ends| *ends <= tar.len())
            .ok_or_else(|| format!("it is cut short in `{path}`"))?;
        let data = &tar[at..ends];
        at = ends.div_ceil(RECORD) * RECORD;

        let kind = header[156];
        if kind == b'g' {
            // (the record a commit's archive begins with: the commit's id)
            continue;
        }
        let folder = kind == b'5' || (matches!(kind, b'0' | 0) && path.ends_with('/'));
        if !folder && !matches!(kind, b'0' | 0) {
            return Err(format!(
                "it holds `{path}`, an entry of the kind `{}`: only plain files and folders are \
                 taken, no link and no record that carries a long name",
                char::from(kind).escape_default()
            ));
        }
        let names: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        if names
            .iter()
            .any(|name| name.is_empty() || *name == "." || *name == "..")
        {
            return Err(format!(
                "it holds the path `{path}`, which is absolute or steps up: nothing is written \
                 outside the library's own folder"
            ));
        }
        let top = top.get_or_insert_with(|| names[0].to_string());
        if names[0] != top.as_str() || (!folder && names.len() == 1) {
            return Err(format!(
                "it holds `{path}` beside its top folder `{top}`: a commit's archive has one \
                 top folder and everything below it"
            ));
        }
        let to = names[1..]
            .iter()
            .fold(into.to_path_buf(), |to, name| to.join(name));
        let fault = |why: std::io::Error| format!("{}: {why}", to.display());
        if folder {
            fs::create_dir_all(&to).map_err(fault)?;
        } else {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(fault)?;
            }
            fs::write(&to, data).map_err(fault)?;
        }
    }
    Err("it does not end as a tar ends".to_string())
}
