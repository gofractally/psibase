//! One app build (gofractally/psibase#3422): an app's source project is
//! described in ONE small hand-written file, `app.toml`, and the build
//! makes from it the folder that is deployed
//! (`packages/user/Ipfs/APP.md`).
//!
//! WHAT `app.toml` SAYS is said once, by what reads it: the crate
//! `app-reader` (`rust/app-reader`), whose own text is the description of
//! the form. This build links that crate; the toolkit, which builds in a
//! browser, runs the same crate as a WebAssembly module. Nothing here
//! reads the file a second way. The reader looks into no folder: [`read`]
//! gives it the bytes of the project's `app.toml`, the names of the
//! project's files, and the text of a file it asks for by name.
//!
//! [`read`] reads a project's `app.toml` and holds it to the project's
//! files; [`plan`] says what it found, in words; [`manifest`] is the
//! `psibase.json` the build writes; [`build`] compiles the parts (a Rust
//! service, so far); [`cpp`] says what builds a C++ part (where its
//! compiler comes from, every command that is run, and how one is run);
//! [`kit`] reads what a psibase source tree gives that build;
//! [`library`] compiles psibase's own library from that tree's sources,
//! into a cache that is named; [`outside`] takes an outside library from
//! its archive, in a folder that is named, held to the handle its table
//! names it by; [`cpp_build`] is the whole build of an
//! app's C++ parts, from places that are each named, to the optimised
//! module; [`layout`] makes the folder to deploy
//! from parts that are built.

mod build;
pub mod cpp;
pub mod cpp_build;
pub mod kit;
mod layout;
pub mod library;
pub mod outside;

pub use app_reader::{
    manifest, plan, App, Dependency, Fault, Language, Library, Origin, Pages, Role, Unit, CARRIED,
    DEFAULT_POLICY, DESCRIPTION, LIBRARIES, OWN_HEADERS,
};
pub use app_reader::{Made, Module, Script, ENTRY_SCRIPT};
pub use build::{build, steps, Step};
pub use layout::{folder, layout, schema_layout};

use std::path::{Path, PathBuf};

/// Reads the description of the project in `dir` and holds it to the
/// project's files.
///
/// The reader (`app_reader::read`) is given the bytes of the folder's
/// `app.toml`, the name of every file in the folder and below it, and the
/// bytes of a file it asks for by its name. It is given no path of this
/// machine, and what it says of a project is what it says of the same
/// files anywhere.
pub fn read(dir: &Path) -> Result<App, Fault> {
    let description = std::fs::read(dir.join(DESCRIPTION)).map_err(|e| Fault {
        line: None,
        text: format!("there is none to read in {} ({e})", dir.display()),
    })?;
    let names = names_of(dir);
    app_reader::read(&description, names.iter().map(String::as_str), &|file| {
        std::fs::read(dir.join(file)).ok()
    })
}

/// The name of every file in `dir` and below it: its path from `dir`,
/// with `/` between the names, in no order. Folders are not named: one
/// with no file below it is not there for the reader. A folder that
/// cannot be read holds nothing. A link is followed, but not into a
/// folder it is itself below.
fn names_of(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    list(dir, "", &mut vec![real], &mut names);
    names
}

/// `above`: where `folder` and each folder above it really is, so that a
/// link that leads back up is not followed round and round.
fn list(folder: &Path, within: &str, above: &mut Vec<PathBuf>, names: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = match within {
            "" => name.clone(),
            within => format!("{within}/{name}"),
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let at = entry.path();
        let (is_folder, real) = if kind.is_symlink() {
            // (a link that leads nowhere is passed over)
            let Ok(real) = at.canonicalize() else {
                continue;
            };
            (real.is_dir(), real)
        } else {
            let real = above.last().map(|above| above.join(&name));
            (kind.is_dir(), real.unwrap_or_default())
        };
        if !is_folder {
            names.push(path);
        } else if !above.contains(&real) {
            above.push(real);
            list(&at, &path, above, names);
            above.pop();
        }
    }
}
