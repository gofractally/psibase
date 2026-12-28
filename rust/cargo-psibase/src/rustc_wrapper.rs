//! cargo-psibase as cargo's rustc wrapper, for the service builds it drives.
//!
//! Cargo gives every crate a `-C metadata` value, and rustc makes the
//! crate's id (the disambiguator in every symbol name) from it. For a
//! path crate outside the workspace cargo hashes the crate's ABSOLUTE path
//! into that value, so a service built in another directory gets other
//! crate ids for `psibase`, `psio` and the rest and for everything that
//! depends on them, and with them another choice of which crate's copy of
//! a shared generic is kept and another order of functions and data: the
//! module differs though no string in it does
//! (gofractally/psibase#2518). `--remap-path-prefix` does not reach this.
//!
//! So each service build runs cargo with this program as `RUSTC_WRAPPER`
//! (`wrap_service_build`). Cargo then starts every compiler as
//! `cargo-psibase <rustc> <arguments>`; `main` sees `WRAPPER_MODE` and calls
//! `run`, which replaces the `-C metadata` value of every crate compiled
//! for the service target with one made from what the package IS, not
//! where it is or what machine builds it (`metadata_key`), and starts the
//! compiler: through the wrapper that was
//! configured before, if there was one (sccache), or directly.
//!
//! What a package is (`package_identity`), from `cargo metadata`:
//! - a path package inside the build's workspace: its directory relative
//!   to the workspace root;
//! - a path package outside it (`psibase` and `psio` for the workspaces
//!   under packages/; the SDK for a service kept in another repository):
//!   nothing but that it is one. Its name and version are in the key
//!   anyway, and cargo allows one path package of a name and version in a
//!   build. No directory above the workspace is ever looked at, so no name
//!   a machine gave a directory (a clone, a home) can enter a key;
//! - any other package (a registry, a git repository): its source as
//!   cargo names it, which holds no path. These get a value of ours too,
//!   though cargo's own holds no path: cargo's hash of a crate takes in
//!   the crates it is built with FOR THE HOST (a proc-macro, a build
//!   script), and theirs the host's name, so `serde` with `derive`, and
//!   everything above it, has another value on another kind of machine
//!   (seen by giving cargo another host line: gofractally/psibase#2518).
//!   No hash of cargo's is in any key. (Checked with a real second host:
//!   the three services of the reproducibility test, built by the
//!   x86_64-apple-darwin toolchain of the same release under Rosetta, are
//!   the bytes the aarch64-apple-darwin one gives. Linux has not been
//!   tried.)
//! cargo-psibase writes the table (`write_package_table`); the wrapper
//! finds the crate it is compiling in it by `CARGO_MANIFEST_DIR`.
//!
//! A crate of the service target that CANNOT be given a value (it is not
//! in the table, cargo did not say what it is, a crate it is built
//! against has no value) keeps cargo's, and the build is then not
//! reproducible. That is never silent, and stays said: the wrapper says so
//! on the call and leaves the notice in a file beside the crate's output
//! (`...psibase-not-reproducible`), and cargo-psibase prints the notice of
//! every crate a build used at the end of that build, also when cargo did
//! not compile the crate again (cargo replays nothing the wrapper printed).
//! With `STRICT` set (the reproducibility test sets it) the call fails.
//!
//! A build script that starts a cargo of its own for the service target
//! is such a case: that cargo inherits this wrapper and this build's table
//! from the environment (a build script is cargo's child, and nothing
//! this program starts stands between them), its crates are not in the
//! table, and what it builds is not among the artifacts of the build
//! cargo-psibase watches. The wrapper knows it by just that: the cargo
//! this table was written for compiles only packages that are in it, so a
//! crate that is not is another cargo's. It then leaves a record in the
//! target directory the table is in as well (`psibase-not-reproducible/`),
//! which points at the notice beside that crate's output. cargo-psibase
//! reads the records after every cargo run it makes (`nested_notices`): a
//! record counts for a run that reports the build script in whose output
//! directory the nested build is, and is gone when the notice it points
//! at is.
//!
//! What is left alone:
//! - Every compiler call that is not for the service target: host tools,
//!   build scripts and proc-macros have no `--target` (cargo gives it only
//!   to what it cross-compiles), and cargo's own probes have no
//!   `-C metadata`.
//! - `-C extra-filename`: cargo decides the names of the files and looks
//!   for them, so they stay as cargo made them. They still differ between
//!   two directories; the module does not depend on them.
//!
//! The value of a crate depends on the values of the crates it is built
//! against. The wrapper does not see cargo's graph, only one compiler call
//! at a time, so it leaves each value it made in a file beside the crate's
//! output (`lib<crate><extra-filename>.psibase-metadata`), where the call
//! for a dependent finds it by the name in its `--extern`.

use sha2::{Digest, Sha256};
use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Set (to anything) for the cargo a service build runs; `main` then acts
/// as the wrapper when it is started with a compiler as its first argument.
///
/// None of these names begins with `CARGO_`: sccache takes every such
/// variable into its key, and these hold absolute paths. They are removed
/// from the environment of what the wrapper starts.
pub const WRAPPER_MODE: &str = "PSIBASE_RUSTC_WRAPPER";
/// The file that says what each package of the build is
/// (`write_package_table`).
pub const PACKAGES: &str = "PSIBASE_RUSTC_WRAPPER_PACKAGES";
/// The wrapper that was configured before this one, if any: it is started
/// with the compiler and the rewritten arguments.
pub const NEXT_WRAPPER: &str = "PSIBASE_RUSTC_WRAPPER_NEXT";
/// The directory of the crate cargo-psibase generates around a service
/// (`write_service_crate`): a temporary directory, another one each time.
pub const GENERATED_CRATE: &str = "PSIBASE_RUSTC_WRAPPER_GENERATED_CRATE";

/// Set (to anything): a crate of the service target that cannot be given
/// a value fails to compile instead of being compiled with cargo's.
pub const STRICT: &str = "PSIBASE_RUSTC_WRAPPER_STRICT";

/// The target of the builds whose compiler calls are rewritten.
pub const SERVICE_TARGET: &str = "wasm32-wasip1";

/// Set for a wrapped build of something that is not a service (`cargo
/// psibase module`): the target whose crates get a value, in place of
/// `SERVICE_TARGET`. A build wraps one target.
pub const TARGET: &str = "PSIBASE_RUSTC_WRAPPER_TARGET";

/// The target the build this call belongs to is wrapped for.
fn wrapped_target() -> String {
    env::var(TARGET)
        .ok()
        .filter(|target| !target.is_empty())
        .unwrap_or_else(|| SERVICE_TARGET.to_string())
}

/// Goes into every key, and into the flags of every service build (as
/// `--cfg`, see `service_rustflags`), so that a change of how the value is
/// made, or a target directory that was filled before there was a wrapper,
/// is built again instead of being taken for up to date.
pub const KEY_VERSION: &str = "psibase_metadata_v3";

/// What the generated crate is.
const GENERATED_CRATE_IDENTITY: &str = "generated service crate";

/// What a path package outside the build's workspace is.
const OUTSIDE_PATH_PACKAGE: &str = "path package outside the workspace";

/// What a package is, as far as a key may know. `source` is the package's
/// `source` in `cargo metadata`: none for a path package, else the
/// registry (`registry+https://github.com/rust-lang/crates.io-index`) or
/// the repository and commit. `checksum` is the package's in the lock
/// file, if it has one.
///
/// A source can itself be a place on this machine: a local registry
/// (`registry+file:///home/u/mirror`) or a repository cloned beside the
/// work (`git+file:///home/u/src/dep?branch=main#<commit>`). The path
/// never goes into the identity: such a source is its kind, the commit
/// (for a repository) and the checksum (for a registry), which say what
/// the package's contents are wherever they are kept.
pub fn package_identity(
    workspace_root: &Path,
    manifest_dir: &Path,
    source: Option<&str>,
    checksum: Option<&str>,
) -> String {
    if let Some(source) = source {
        return match source.split_once('+') {
            Some((kind, url)) if url.starts_with("file:") => {
                let commit = url.split_once('#').map_or("", |(_, commit)| commit);
                format!(
                    "source:{kind}+file: commit:{commit} checksum:{}",
                    checksum.unwrap_or_default()
                )
            }
            _ => format!("source:{source}"),
        };
    }
    match manifest_dir.strip_prefix(workspace_root) {
        Ok(relative) => {
            let parts: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            format!("workspace:{}", parts.join("/"))
        }
        Err(_) => OUTSIDE_PATH_PACKAGE.to_string(),
    }
}

/// Writes the table of the build's packages for the wrapper: the
/// workspace's directory in the first line (`root<tab><directory>`, as
/// cargo names it), then a line for each package,
/// `<identity><tab><directory of the manifest, resolved>`. The file is
/// named by its content, so two builds that share a target directory do
/// not write over each other. Returns the file, by an absolute path.
pub fn write_package_table(
    directory: &Path,
    workspace_root: &Path,
    packages: &[(String, PathBuf)],
) -> std::io::Result<PathBuf> {
    let mut lines: Vec<String> = packages
        .iter()
        .map(|(identity, dir)| {
            let dir = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            format!("{identity}\t{}\n", dir.display())
        })
        .collect();
    lines.sort();
    let text = format!(
        "{TABLE_ROOT}\t{}\n{}",
        workspace_root.display(),
        lines.concat()
    );
    let digest: String = Sha256::digest(text.as_bytes())[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    std::fs::create_dir_all(directory)?;
    // The wrapper is started in another directory (the crate's): the
    // file's path must not be relative to this one.
    let directory = &directory.canonicalize()?;
    let file = directory.join(format!("psibase-packages-{digest}.tsv"));
    if !file.exists() {
        let partial = directory.join(format!(
            "psibase-packages-{digest}.{}.tmp",
            std::process::id()
        ));
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &file)?;
    }
    Ok(file)
}

/// What the table's first line begins with (no identity is this word).
const TABLE_ROOT: &str = "root";

/// The workspace's directory, and the identity the table gives the package
/// in `manifest_dir`.
fn find_in_table(table: &Path, manifest_dir: &Path) -> Option<(PathBuf, String)> {
    let text = std::fs::read_to_string(table).ok()?;
    let manifest_dir = manifest_dir.canonicalize().ok()?;
    let manifest_dir = manifest_dir.to_str()?;
    let mut lines = text.lines();
    let root = match lines.next()?.split_once('\t')? {
        (TABLE_ROOT, root) => PathBuf::from(root),
        _ => return None,
    };
    lines.find_map(|line| {
        let (identity, dir) = line.split_once('\t')?;
        (dir == manifest_dir).then(|| (root.clone(), identity.to_string()))
    })
}

/// The prefixes of paths that are replaced in what rustc writes into a
/// crate (the file of every panic and `file!()`), so that a module does
/// not say where anything was checked out and its data does not grow with
/// the length of that path:
///   <cargo home>/registry/src/<index>/serde-1.0.0/src/lib.rs
///       -> /cargo/registry/src/<index>/serde-1.0.0/src/lib.rs
///   <workspace>/Tokens/service/src/lib.rs -> ./Tokens/service/src/lib.rs
///   <anywhere>/rust/psibase/src/lib.rs    -> psibase-0.29.0/src/lib.rs
///       (`own`: the crate's directory, for a path package outside the
///       workspace and for the generated crate)
///   <target directory>/.../out/generated.rs -> /out/psibase-0.29.0/generated.rs
///       (`out_dir`: where the crate's build script wrote, if it has one)
/// In the order they are given to rustc: of the prefixes that match a path
/// rustc takes the LAST, so the more specific one (the longer path) comes
/// later, whichever it is. A cargo home inside the workspace is still
/// `/cargo`; a workspace that is the home directory, or `/`, is still `.`.
///
/// The wrapper gives these with each compiler call. They are not in
/// RUSTFLAGS: cargo keeps what it built under the flags it was built
/// with, and flags that hold the workspace's path made two workspaces
/// that share a target directory build each other's crates again.
fn remap_list(
    cargo_home: Option<&Path>,
    workspace_root: Option<&Path>,
    own: Option<(&Path, String)>,
    out_dir: Option<(&Path, String)>,
) -> Vec<(PathBuf, String)> {
    let mut list: Vec<(PathBuf, String)> = Vec::new();
    if let Some(home) = cargo_home {
        list.push((home.to_path_buf(), "/cargo".to_string()));
    }
    if let Some(root) = workspace_root {
        list.push((root.to_path_buf(), ".".to_string()));
    }
    for (from, to) in [own, out_dir].into_iter().flatten() {
        list.push((from.to_path_buf(), to));
    }
    // (stable: equal lengths keep this order)
    list.sort_by_key(|(from, _)| from.components().count());
    list
}

const SIDECAR_EXTENSION: &str = "psibase-metadata";

/// Beside a crate's output, under the same name as its value would have:
/// why the crate has none (`notices_beside`).
const NOTICE_EXTENSION: &str = "psibase-not-reproducible";

/// `<out-dir>/lib<crate><extra-filename>.<extension>`: the name of a
/// library's `.rmeta` with another extension, which is how the file is
/// found again from the artifacts cargo reports (and from an `--extern`).
/// `None` if the call does not say where its output goes or what it is.
fn beside_output(args: &[OsString], extension: &str) -> Option<PathBuf> {
    let (_, out_dir) = *option_values(args, "--out-dir").first()?;
    let (_, crate_name) = *option_values(args, "--crate-name").first()?;
    let codegen = option_values(args, "-C");
    let extra_filename = codegen
        .iter()
        .find_map(|(_, value)| value.strip_prefix("extra-filename="))
        .unwrap_or_default();
    Some(Path::new(out_dir).join(format!("lib{crate_name}{extra_filename}.{extension}")))
}

/// In the target directory a build's table is in: the notices of crates
/// that a cargo started by a build script compiled (`nested_notices`).
const NESTED_NOTICES: &str = "psibase-not-reproducible";

/// The notices of crates that a build script's own cargo compiled, for a
/// run of cargo in `target_dir` that reported the build scripts whose
/// output directories are `out_dirs` (cargo reports a build script it
/// found up to date as it reports one it ran).
///
/// A record is `<path of the notice beside the nested crate's output>`
/// on its first line and the notice after it. The rule:
/// - the notice file is gone (the crate was given a value by a later
///   call, or its output was removed: a clean, another OUT_DIR): the cause
///   is gone, and the record is removed;
/// - the nested crate's output is inside this target directory, so inside
///   some build script's OUT_DIR, and that build script is not among the
///   ones this run reported: the record is another build's (another
///   workspace in the same target directory), and is left alone;
/// - otherwise it is this run's. That includes a nested build whose
///   output is outside the target directory: nothing ties it to a build
///   script, and it is every run's.
///
/// The limit that is left: a build script that stops starting its own
/// cargo, and leaves what that cargo built in its OUT_DIR, keeps the
/// notice until that directory is removed. Nothing tells such a script
/// from one whose nested cargo found everything up to date.
pub fn nested_notices(target_dir: &Path, out_dirs: &[PathBuf]) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(target_dir.join(NESTED_NOTICES)) else {
        return Vec::new();
    };
    let resolved = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let target_dir = resolved(target_dir);
    let out_dirs: Vec<PathBuf> = out_dirs.iter().map(|dir| resolved(dir)).collect();
    let mut notices = Vec::new();
    for record in entries.filter_map(|entry| Some(entry.ok()?.path())) {
        let Ok(text) = std::fs::read_to_string(&record) else {
            continue;
        };
        let (pointer, notice) = text.split_once('\n').unwrap_or(("", &text));
        if !pointer.is_empty() {
            let pointer = Path::new(pointer);
            if !pointer.exists() {
                let _ = std::fs::remove_file(&record);
                continue;
            }
            let pointer = resolved(pointer);
            if pointer.starts_with(&target_dir)
                && !out_dirs.iter().any(|dir| pointer.starts_with(dir))
            {
                continue;
            }
        }
        notices.push(notice.trim().to_string());
    }
    notices.sort();
    notices.dedup();
    notices
}

/// The notices left beside the files of one artifact cargo reported (its
/// `filenames`: for a library the `.rmeta` is always the one in the
/// crate's own output directory, where the notice is).
pub fn notices_beside<'a>(filenames: impl Iterator<Item = &'a Path>) -> Vec<String> {
    let mut notices: Vec<String> = filenames
        .filter_map(|file| std::fs::read_to_string(file.with_extension(NOTICE_EXTENSION)).ok())
        .map(|notice| notice.trim().to_string())
        .collect();
    notices.dedup();
    notices
}

/// Whether this process was started by cargo as its rustc wrapper: the
/// variable is set and the first argument is a compiler, not one of this
/// program's own commands (a cargo-psibase started from inside a wrapped
/// build is not a wrapper).
pub fn is_wrapper_call(args: &[OsString]) -> bool {
    if env::var_os(WRAPPER_MODE).is_none() {
        return false;
    }
    match args.get(1).and_then(|arg| arg.to_str()) {
        Some(first) => {
            !first.starts_with('-')
                && !["psibase", "build", "package", "test", "install", "help"].contains(&first)
        }
        // Not UTF-8: a path.
        None => args.len() > 1,
    }
}

/// What the wrapper reads from its environment for one compiler call.
#[derive(Debug, Default, Clone)]
pub struct CrateEnv {
    /// The table of the build's packages.
    pub packages: Option<PathBuf>,
    pub generated_crate: Option<PathBuf>,
    /// `CARGO_MANIFEST_DIR`, `CARGO_PKG_NAME`, `CARGO_PKG_VERSION`: cargo
    /// sets them for every crate it compiles.
    pub manifest_dir: Option<PathBuf>,
    pub package_name: Option<String>,
    pub package_version: Option<String>,
    /// `OUT_DIR`: set for a crate that has a build script.
    pub out_dir: Option<PathBuf>,
    /// Cargo's home (`CARGO_HOME`, else `.cargo` in the home directory).
    pub cargo_home: Option<PathBuf>,
}

impl CrateEnv {
    fn from_process() -> Self {
        CrateEnv {
            packages: env::var_os(PACKAGES).map(PathBuf::from),
            generated_crate: env::var_os(GENERATED_CRATE).map(PathBuf::from),
            manifest_dir: env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from),
            package_name: env::var("CARGO_PKG_NAME").ok(),
            package_version: env::var("CARGO_PKG_VERSION").ok(),
            out_dir: env::var_os("OUT_DIR").map(PathBuf::from),
            cargo_home: env::var_os("CARGO_HOME")
                .map(PathBuf::from)
                .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo"))),
        }
    }
}

/// The values of an option of rustc's command line, in both forms cargo and
/// RUSTFLAGS use: `--name value` and `--name=value` (for `-C`: `-C value`
/// and `-Cvalue`). With each value, the index of the argument holding it.
fn option_values<'a>(args: &'a [OsString], name: &str) -> Vec<(usize, &'a str)> {
    let mut result = Vec::new();
    let joined = if name.starts_with("--") {
        format!("{name}=")
    } else {
        name.to_string()
    };
    let mut i = 0;
    while i < args.len() {
        if let Some(arg) = args[i].to_str() {
            if arg == name {
                if let Some(value) = args.get(i + 1).and_then(|value| value.to_str()) {
                    result.push((i + 1, value));
                }
                i += 2;
                continue;
            }
            if let Some(value) = arg.strip_prefix(&joined) {
                result.push((i, value));
            }
        }
        i += 1;
    }
    result
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}

/// `-<16 hex digits>` at the end of a file's stem: the hash cargo puts in
/// the names of what it builds (`-C extra-filename`).
fn strip_cargo_hash(stem: &str) -> &str {
    match stem.rsplit_once('-') {
        Some((name, hash)) if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
            name
        }
        _ => stem,
    }
}

/// How a crate named by `--extern` enters the key of the crate built
/// against it:
/// - the value this wrapper gave it, which it left beside the file;
/// - for a proc-macro (a dynamic library built for the host, which the
///   wrapper does not touch): the file's name without cargo's hash;
/// - for the library a service is made from, when the generated crate is
///   built against it (the copy cargo leaves at the top of the target
///   directory, with no value beside it): the file's name;
/// - any other library without a value was not compiled through this
///   wrapper, and is an error: its own value is cargo's, and nothing that
///   does not depend on the directory or the host can be said of it.
fn extern_identity(file: &Path, for_generated_crate: bool) -> Result<String, String> {
    if let Ok(value) = std::fs::read_to_string(file.with_extension(SIDECAR_EXTENSION)) {
        return Ok(format!("metadata:{}", value.trim()));
    }
    let stem = file.file_stem().and_then(OsStr::to_str).unwrap_or_default();
    match file.extension().and_then(OsStr::to_str) {
        Some("rlib" | "rmeta") if !for_generated_crate => Err(format!(
            "{} was not compiled through this wrapper (no {} beside it)",
            file.display(),
            file.with_extension(SIDECAR_EXTENSION)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        )),
        _ => Ok(format!("name:{}", strip_cargo_hash(stem))),
    }
}

/// `-C` options that take no part in the key: the two this wrapper is
/// about, and the ones whose value is a path.
const CODEGEN_NOT_IN_KEY: &[&str] = &[
    "ar",
    "extra-filename",
    "incremental",
    "linker",
    "link-arg",
    "link-args",
    "profile-generate",
    "profile-use",
];

/// The parts of one compiler call that make up the crate's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInputs {
    pub package_name: String,
    pub package_version: String,
    /// What the package is (`package_identity`).
    pub identity: String,
    pub crate_name: String,
    pub crate_types: Vec<String>,
    pub test: bool,
    pub target: String,
    pub edition: Vec<String>,
    /// `--cfg`: the crate's features (`feature="x"`) and everything else.
    pub cfgs: Vec<String>,
    /// `-C`, without `CODEGEN_NOT_IN_KEY` and cargo's `metadata`: the
    /// profile and what RUSTFLAGS adds (`target-feature`).
    pub codegen: Vec<String>,
    /// The kinds of `--emit` (a check is not a build).
    pub emit: Vec<String>,
    /// `<name>=<extern_identity>` for each `--extern`.
    pub externs: Vec<String>,
}

/// The `-C metadata` value of a crate: 16 hex digits, as cargo's own.
/// Equal for equal inputs wherever the tree is; different for two versions
/// of a crate, two feature sets, two places in the workspace, two profiles or
/// targets, and for two builds against dependencies that differ in any of
/// these.
pub fn metadata_key(inputs: &KeyInputs) -> String {
    let mut hasher = Sha256::new();
    // Every field and every element with its length before it: no two
    // different inputs give the same bytes.
    let mut text = |value: &str| {
        hasher.update((value.len() as u64).to_le_bytes());
        hasher.update(value.as_bytes());
    };
    text(KEY_VERSION);
    text(&inputs.package_name);
    text(&inputs.package_version);
    text(&inputs.identity);
    text(&inputs.crate_name);
    text(if inputs.test { "test" } else { "" });
    text(&inputs.target);
    for list in [
        &inputs.crate_types,
        &inputs.edition,
        &inputs.cfgs,
        &inputs.codegen,
        &inputs.emit,
        &inputs.externs,
    ] {
        text(&list.len().to_string());
        for value in list {
            text(value);
        }
    }
    hasher.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What `rewrite` decided for one compiler call.
#[derive(Debug, PartialEq, Eq)]
pub enum Rewrite {
    /// Not a crate of a service build (compiled for the host, or one of
    /// cargo's probes): nothing changes.
    Unchanged,
    /// A crate of a service build that cannot be given a value, and why.
    Failed(String),
    /// The same, because its package is not in the table: the crate is
    /// compiled by another cargo than the one the table was written for
    /// (that one compiles nothing else), which a build script started.
    NotInTable(String),
    /// `args[index]` becomes `metadata=<value>` (after `-C` if the
    /// argument began with it); `remap` are the `--remap-path-prefix`
    /// values to add (`remap_list`); `sidecar`, if the call
    /// names an output directory, is where the value is left for the
    /// crates built against this one.
    Metadata {
        index: usize,
        value: String,
        remap: Vec<String>,
        sidecar: Option<PathBuf>,
    },
}

/// Decides the `-C metadata` of one compiler call. `args` are the
/// compiler's arguments, without the compiler.
pub fn rewrite(args: &[OsString], crate_env: &CrateEnv) -> Rewrite {
    rewrite_for(args, crate_env, &wrapped_target())
}

/// `rewrite` in a build wrapped for the target `wrapped`.
pub fn rewrite_for(args: &[OsString], crate_env: &CrateEnv, wrapped: &str) -> Rewrite {
    // Requirement of scope: only what is compiled for the service target.
    // Cargo gives `--target` to those calls and not to the ones for the
    // host (build scripts, proc-macros and their dependencies).
    let target = match option_values(args, "--target").first() {
        Some((_, target)) if *target == wrapped => target.to_string(),
        _ => return Rewrite::Unchanged,
    };
    let codegen = option_values(args, "-C");
    // Cargo's value is the first one (RUSTFLAGS come after cargo's own).
    let Some(&(index, _)) = codegen
        .iter()
        .find(|(_, value)| value.starts_with("metadata="))
    else {
        return Rewrite::Unchanged;
    };
    // From here on the call is for a crate of a service build: every way
    // out without a value is a failure, and is said.
    let (Some(manifest_dir), Some(package_name), Some(package_version)) = (
        &crate_env.manifest_dir,
        &crate_env.package_name,
        &crate_env.package_version,
    ) else {
        return Rewrite::Failed(
            "CARGO_MANIFEST_DIR, CARGO_PKG_NAME or CARGO_PKG_VERSION is not set".to_string(),
        );
    };
    let Some(&(_, crate_name)) = option_values(args, "--crate-name").first() else {
        return Rewrite::Failed("the compiler call has no --crate-name".to_string());
    };

    let in_generated_crate = crate_env.generated_crate.as_ref().is_some_and(|generated| {
        match (generated.canonicalize(), manifest_dir.canonicalize()) {
            (Ok(generated), Ok(manifest_dir)) => generated == manifest_dir,
            _ => false,
        }
    });
    let (workspace_root, identity) = if in_generated_crate {
        (None, GENERATED_CRATE_IDENTITY.to_string())
    } else {
        let Some(table) = &crate_env.packages else {
            return Rewrite::Failed(format!("{PACKAGES} is not set: no table of packages"));
        };
        if !table.is_file() {
            return Rewrite::Failed(format!(
                "the table of packages {} cannot be read",
                table.display()
            ));
        }
        match find_in_table(table, manifest_dir) {
            Some((root, identity)) => (Some(root), identity),
            None => {
                return Rewrite::NotInTable(format!(
                    "the package in {} is not in the table of packages {}",
                    manifest_dir.display(),
                    table.display()
                ))
            }
        }
    };
    let label = format!("{package_name}-{package_version}");
    let remap = remap_list(
        crate_env.cargo_home.as_deref(),
        workspace_root.as_deref(),
        (in_generated_crate || identity == OUTSIDE_PATH_PACKAGE)
            .then(|| (manifest_dir.as_path(), label.clone())),
        crate_env
            .out_dir
            .as_deref()
            .map(|dir| (dir, format!("/out/{label}"))),
    )
    .into_iter()
    .map(|(from, to)| format!("{}={to}", from.display()))
    .collect();

    let mut externs = Vec::new();
    for (_, value) in option_values(args, "--extern") {
        externs.push(match value.split_once('=') {
            Some((name, file)) => match extern_identity(Path::new(file), in_generated_crate) {
                Ok(identity) => format!("{name}={identity}"),
                Err(why) => return Rewrite::Failed(why),
            },
            None => value.to_string(),
        });
    }
    let values = |name: &str| -> Vec<String> {
        option_values(args, name)
            .into_iter()
            .map(|(_, value)| value.to_string())
            .collect()
    };
    let inputs = KeyInputs {
        package_name: package_name.clone(),
        package_version: package_version.clone(),
        identity,
        crate_name: crate_name.to_string(),
        crate_types: sorted(values("--crate-type")),
        test: args.iter().any(|arg| arg == "--test"),
        target,
        edition: values("--edition"),
        cfgs: sorted(values("--cfg")),
        codegen: sorted(
            codegen
                .iter()
                .filter(|(i, value)| {
                    *i != index
                        && !CODEGEN_NOT_IN_KEY
                            .contains(&value.split_once('=').map_or(*value, |(name, _)| name))
                })
                // (`linker-plugin-lto` is a switch or a path: in the key as
                // the switch)
                .map(|(_, value)| match value.split_once('=') {
                    Some(("linker-plugin-lto", _)) => "linker-plugin-lto".to_string(),
                    _ => value.to_string(),
                })
                .collect(),
        ),
        emit: sorted(
            values("--emit")
                .iter()
                .flat_map(|kinds| kinds.split(','))
                .map(|kind| {
                    kind.split_once('=')
                        .map_or(kind, |(kind, _)| kind)
                        .to_string()
                })
                .collect(),
        ),
        externs: sorted(externs),
    };
    Rewrite::Metadata {
        index,
        value: metadata_key(&inputs),
        remap,
        sidecar: beside_output(args, SIDECAR_EXTENSION),
    }
}

/// Leaves a crate's value where the calls for its dependents look for it.
/// Written whole under another name first: a dependent never reads half of
/// it. Not rewritten when it already holds the value (it is the same for
/// the same call).
fn write_sidecar(path: &Path, value: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|existing| existing.trim() == value) {
        return Ok(());
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}.tmp", std::process::id()));
    let partial = PathBuf::from(partial);
    std::fs::write(&partial, format!("{value}\n"))?;
    std::fs::rename(&partial, path)
}

/// The arguments with every `@file` replaced by the arguments in the
/// file, one on each line (rustc's rule; cargo passes its arguments this
/// way when the command line is too long for the system), and for each
/// whether it came from a file. `None` if a file cannot be read.
///
/// (A wrapper chained after this one gets the rewritten file. Tried with
/// sccache 0.14.0: the compile passes and its output is right, but sccache
/// does not read an @file. It counts the call as not cacheable, "missing
/// output_dir", and hands it to the compiler, as it would cargo's own.)
fn expand_argfiles(args: &[OsString]) -> Option<(Vec<OsString>, Vec<bool>)> {
    let mut expanded = Vec::new();
    let mut from_file = Vec::new();
    for arg in args {
        match arg.to_str().and_then(|arg| arg.strip_prefix('@')) {
            Some(file) => {
                let text = std::fs::read_to_string(file).ok()?;
                for line in text.lines() {
                    expanded.push(OsString::from(line));
                    from_file.push(true);
                }
            }
            None => {
                expanded.push(arg.clone());
                from_file.push(false);
            }
        }
    }
    Some((expanded, from_file))
}

/// What a wrapper call ends in.
pub struct Wrapped {
    /// The compiler with the rewritten arguments, started through the next
    /// wrapper if there is one.
    pub command: Command,
    /// The file the arguments are in, if the call came with one: it must
    /// outlive the command.
    pub argfile: Option<tempfile::NamedTempFile>,
    /// Said when the crate could not be given a value.
    pub warning: Option<String>,
    /// Whether the compiler call enables the unstable wide-arithmetic feature.
    pub filters_wide_arithmetic: bool,
}

/// Prepares one wrapper call. `args[0]` is the compiler. With `strict`, a
/// crate of the service target that cannot be given a value is an error.
pub fn wrapped_command(
    args: &[OsString],
    crate_env: &CrateEnv,
    next_wrapper: Option<&OsStr>,
    strict: bool,
) -> std::io::Result<Wrapped> {
    let (rustc, given_args) = args.split_first().expect("a compiler to run");
    let mut warning = None;
    let mut rustc_args = given_args.to_vec();
    let mut argfile = None;
    // For each of `rustc_args`, whether it came from an @file.
    let mut from_file = vec![false; rustc_args.len()];
    let argfiles = given_args
        .iter()
        .filter(|arg| arg.to_str().is_some_and(|arg| arg.starts_with('@')))
        .count();
    let (filters_wide_arithmetic, outcome) = match expand_argfiles(given_args) {
        // Cargo passes one file. With more, what was on the command line
        // between them could not be put back in its place: such a call is
        // not rewritten, and says so.
        Some((expanded, _)) if argfiles > 1 => (
            expanded
                .iter()
                .any(|arg| arg == crate::SERVICE_TARGET_FEATURES),
            Rewrite::Failed(format!(
                "the compiler call has {argfiles} @files of arguments; one is what cargo passes \
                 and what is handled"
            )),
        ),
        Some((expanded, in_file)) => {
            let filters = expanded
                .iter()
                .any(|arg| arg == crate::SERVICE_TARGET_FEATURES);
            let outcome = rewrite(&expanded, crate_env);
            if in_file.contains(&true) && matches!(outcome, Rewrite::Metadata { .. }) {
                argfile = Some(
                    tempfile::Builder::new()
                        .prefix("cargo-psibase-argfile.")
                        .tempfile()?,
                );
            }
            rustc_args = expanded;
            from_file = in_file;
            (filters, outcome)
        }
        None => (
            given_args
                .iter()
                .any(|arg| arg == crate::SERVICE_TARGET_FEATURES),
            Rewrite::Failed("an @file of arguments cannot be read".to_string()),
        ),
    };
    let of_another_cargo = matches!(outcome, Rewrite::NotInTable(_));
    match outcome {
        Rewrite::Unchanged => rustc_args = given_args.to_vec(),
        Rewrite::Metadata {
            index,
            value,
            remap,
            sidecar,
        } => {
            if let Some(sidecar) = sidecar {
                write_sidecar(&sidecar, &value)?;
            }
            // (it has its value now: what an earlier call said of it is over)
            if let Some(notice) = beside_output(&rustc_args, NOTICE_EXTENSION) {
                let _ = std::fs::remove_file(notice);
            }
            let joined = rustc_args[index]
                .to_str()
                .is_some_and(|arg| arg.starts_with("-C"));
            rustc_args[index] =
                format!("{}metadata={value}", if joined { "-C" } else { "" }).into();
            rustc_args.extend(
                remap
                    .into_iter()
                    .map(|prefix| OsString::from(format!("--remap-path-prefix={prefix}"))),
            );
            if let Some(file) = &argfile {
                // What came from a file goes back into one (it was text,
                // one argument on a line), with the prefixes, where the
                // first file was. What was on the command line stays
                // there, in its place: with RUSTC_WORKSPACE_WRAPPER cargo
                // starts `<this> <workspace wrapper> <rustc> @file`, and
                // the compiler's path is then an argument of this call.
                from_file.resize(rustc_args.len(), true);
                let lines: Vec<String> = rustc_args
                    .iter()
                    .zip(&from_file)
                    .filter(|(_, in_file)| **in_file)
                    .map(|(arg, _)| arg.to_string_lossy().into_owned())
                    .collect();
                std::fs::write(file.path(), lines.join("\n"))?;
                let mut at = OsString::from("@");
                at.push(file.path());
                let first = from_file.iter().position(|in_file| *in_file).unwrap_or(0);
                let mut on_command_line: Vec<OsString> = Vec::new();
                for (position, (arg, in_file)) in rustc_args.iter().zip(&from_file).enumerate() {
                    if position == first {
                        on_command_line.push(at.clone());
                    }
                    if !in_file {
                        on_command_line.push(arg.clone());
                    }
                }
                rustc_args = on_command_line;
            }
        }
        Rewrite::Failed(why) | Rewrite::NotInTable(why) => {
            let package = crate_env.package_name.as_deref().unwrap_or("a crate");
            let mut message = format!(
                "cargo-psibase: NOT REPRODUCIBLE: `{package}` is compiled with cargo's own \
                 `-C metadata`, which depends on the directory and the host: {why}"
            );
            let beside = beside_output(&rustc_args, NOTICE_EXTENSION);
            let nested = crate_env.packages.as_ref().filter(|_| of_another_cargo);
            let nested_record = nested.and_then(|table| {
                // One record for each nested crate's output (or, where the
                // call does not say where that is, for its directory).
                let of = beside.as_ref().or(crate_env.manifest_dir.as_ref());
                let digest: String = Sha256::digest(
                    of.map(|path| path.to_string_lossy().into_owned())
                        .unwrap_or_default()
                        .as_bytes(),
                )[..8]
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                Some(
                    table
                        .parent()?
                        .join(NESTED_NOTICES)
                        .join(format!("{package}-{digest}.txt")),
                )
            });
            if nested_record.is_some() {
                message.push_str(
                    ". It is compiled by a cargo that a build script started, for the service \
                     target: whatever of it reaches a service is outside what cargo-psibase \
                     makes reproducible",
                );
            }
            if strict {
                return Err(std::io::Error::other(message));
            }
            if let Some(record) = &nested_record {
                if let Some(dir) = record.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let pointer = beside
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let _ = std::fs::write(record, format!("{pointer}\n{message}\n"));
            }
            // For every later build that uses this crate without compiling
            // it: the same words, beside its output.
            if let Some(notice) = &beside {
                let _ = std::fs::write(notice, format!("{message}\n"));
            }
            warning = Some(message);
            rustc_args = given_args.to_vec();
        }
    }
    let mut command = match next_wrapper {
        Some(next) if !next.is_empty() => {
            let mut command = Command::new(next);
            command.arg(rustc);
            command
        }
        _ => Command::new(rustc),
    };
    command.args(rustc_args);
    for variable in [WRAPPER_MODE, PACKAGES, NEXT_WRAPPER, GENERATED_CRATE] {
        command.env_remove(variable);
    }
    // What the compiler starts (a proc-macro or a build step that runs
    // cargo) must not find this program as its wrapper without the
    // variables that make it one: RUSTC_WRAPPER is again what it was
    // before cargo-psibase set its own.
    match next_wrapper {
        Some(next) if !next.is_empty() => command.env("RUSTC_WRAPPER", next),
        _ => command.env_remove("RUSTC_WRAPPER"),
    };
    Ok(Wrapped {
        command,
        argfile,
        warning,
        filters_wide_arithmetic,
    })
}

/// The wrapper: `args` are this process's arguments after its own name
/// (the compiler, then the compiler's arguments). Does not return.
pub fn run(args: &[OsString]) -> ! {
    let next = env::var_os(NEXT_WRAPPER);
    let strict = env::var_os(STRICT).is_some();
    let wrapped = match wrapped_command(args, &CrateEnv::from_process(), next.as_deref(), strict) {
        Ok(wrapped) => wrapped,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    if let Some(warning) = &wrapped.warning {
        eprintln!("warning: {warning}");
    }
    let Wrapped {
        mut command,
        argfile,
        filters_wide_arithmetic: filter,
        ..
    } = wrapped;
    // The process is replaced by the compiler where that is possible and
    // nothing has to be removed after it.
    #[cfg(unix)]
    if argfile.is_none() && !filter {
        use std::os::unix::process::CommandExt;
        let e = command.exec();
        eprintln!(
            "error: cargo-psibase (rustc wrapper): failed to run {:?}: {e}",
            command.get_program()
        );
        std::process::exit(1);
    }
    let status = if filter {
        status_without_wide_arithmetic_warning(&mut command)
    } else {
        command.status()
    };
    drop(argfile);
    match status {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!(
                "error: cargo-psibase (rustc wrapper): failed to run {:?}: {e}",
                command.get_program()
            );
            std::process::exit(1);
        }
    }
}

/// rustc's warning for `+wide-arithmetic`, which it still calls unstable.
/// It has no lint name, so no `-A` turns it off alone.
const WIDE_ARITHMETIC_WARNING: &str =
    "unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`";

/// rustc's trailing summary when WIDE_ARITHMETIC_WARNING was the only warning.
const ONE_WARNING_EMITTED: &str = "1 warning emitted";

enum JsonDiagnostic {
    WideArithmeticWarning,
    OneWarningEmitted,
    Other,
}

/// Classifies a line of rustc's JSON diagnostics.
fn classify_json_diagnostic(line: &[u8]) -> JsonDiagnostic {
    #[derive(serde::Deserialize)]
    struct Diagnostic<'a> {
        #[serde(rename = "$message_type")]
        message_type: &'a str,
        level: &'a str,
        message: &'a str,
        #[serde(default)]
        code: Option<serde::de::IgnoredAny>,
    }
    let Ok(d) = serde_json::from_slice::<Diagnostic>(line) else {
        return JsonDiagnostic::Other;
    };
    if d.message_type != "diagnostic" || d.level != "warning" {
        return JsonDiagnostic::Other;
    }
    if d.message == WIDE_ARITHMETIC_WARNING {
        JsonDiagnostic::WideArithmeticWarning
    } else if d.message == ONE_WARNING_EMITTED && d.code.is_none() {
        JsonDiagnostic::OneWarningEmitted
    } else {
        JsonDiagnostic::Other
    }
}

/// A line of rustc's human-readable output without its colors.
fn without_ansi(line: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(line.len());
    let mut bytes = line.iter();
    while let Some(&b) = bytes.next() {
        if b == 0x1b {
            for &c in bytes.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(b);
        }
    }
    plain
}

/// Drops WIDE_ARITHMETIC_WARNING from rustc's stderr: the JSON line of a
/// compile, or the block (heading, `|` and `= note` lines, a blank line)
/// that cargo's target query prints, which is not JSON, along with rustc's
/// trailing "1 warning emitted" summary when no other warning was emitted.
#[derive(Default)]
struct WideArithmeticFilter {
    in_block: bool,
    drop_next_blank: bool,
    dropped_wide_arithmetic: bool,
}

impl WideArithmeticFilter {
    fn keeps(&mut self, line: &[u8]) -> bool {
        if line.starts_with(b"{") {
            self.in_block = false;
            self.drop_next_blank = false;
            return match classify_json_diagnostic(line) {
                JsonDiagnostic::WideArithmeticWarning => {
                    self.dropped_wide_arithmetic = true;
                    false
                }
                JsonDiagnostic::OneWarningEmitted if self.dropped_wide_arithmetic => false,
                _ => true,
            };
        }
        let plain = without_ansi(line);
        if self.drop_next_blank {
            self.drop_next_blank = false;
            if plain.is_empty() {
                return false;
            }
        }
        if self.in_block {
            let trimmed = plain.trim_ascii_start();
            if trimmed.starts_with(b"|") || trimmed.starts_with(b"= ") {
                return false;
            }
            self.in_block = false;
            if plain.is_empty() {
                return false;
            }
        }
        if plain.strip_prefix(b"warning: ") == Some(WIDE_ARITHMETIC_WARNING.as_bytes()) {
            self.in_block = true;
            self.dropped_wide_arithmetic = true;
            return false;
        }
        if self.dropped_wide_arithmetic
            && plain.strip_prefix(b"warning: ") == Some(ONE_WARNING_EMITTED.as_bytes())
        {
            self.drop_next_blank = true;
            return false;
        }
        true
    }
}

/// Runs the compiler with every line of its stderr passed on but
/// WIDE_ARITHMETIC_WARNING.
fn status_without_wide_arithmetic_warning(
    command: &mut Command,
) -> std::io::Result<std::process::ExitStatus> {
    use std::io::{BufRead, Write};
    command.stderr(std::process::Stdio::piped());
    let mut child = command.spawn()?;
    let stderr = child.stderr.take().expect("stderr is piped");
    let mut out = std::io::stderr().lock();
    let mut filter = WideArithmeticFilter::default();
    for line in std::io::BufReader::new(stderr).split(b'\n') {
        let line = line?;
        if filter.keeps(&line) {
            out.write_all(&line)?;
            out.write_all(b"\n")?;
        }
    }
    child.wait()
}

/// A wrapper named in configuration, as the program to start: a name with
/// no directory in it is looked up in PATH when it is started; anything
/// else is a path relative to `base`. An empty value is no wrapper.
fn wrapper_program(value: &str, base: &Path) -> Option<OsString> {
    if value.is_empty() {
        None
    } else if Path::new(value).components().count() > 1 {
        Some(base.join(value).into_os_string())
    } else {
        Some(value.into())
    }
}

/// `build.rustc-wrapper` of the first cargo configuration file that has
/// it, in cargo's order: `.cargo/config` or `.cargo/config.toml` of the
/// working directory and of each directory above it, then of cargo's home.
/// Where a directory has both files cargo reads the one WITHOUT the
/// extension and ignores the other (The Cargo Book, "Configuration":
/// "If a file exists both with and without the extension, Cargo will use
/// the file without the extension"). A value with a directory in it is a
/// path relative to the PARENT of the directory the file is in (The Cargo
/// Book, "Config-relative paths": "paths in config files ... are relative
/// to the parent directory of the directory where the config file is
/// located"): for `D/.cargo/config.toml` that is `D`, and for the file in
/// cargo's home (`~/.cargo/config.toml`) it is the directory cargo's home
/// is IN (`~`), not cargo's home. A value with no directory in it is a
/// program's name, looked up in PATH.
/// (Not read: `include` and `--config`; cargo-psibase passes no
/// `--config`.)
fn wrapper_from_config_files(cwd: &Path, cargo_home: Option<&Path>) -> Option<OsString> {
    // (a relative CARGO_HOME is relative to the working directory, for
    // cargo and so here: the path made from it must not be relative)
    let cargo_home = cargo_home.map(|home| cwd.join(home));
    let cargo_home = cargo_home.as_deref();
    let config_dirs = cwd
        .ancestors()
        .map(|dir| (dir.join(".cargo"), dir.to_path_buf()))
        .chain(cargo_home.map(|home| {
            (
                home.to_path_buf(),
                home.parent().unwrap_or(home).to_path_buf(),
            )
        }));
    for (config_dir, base) in config_dirs {
        for name in ["config", "config.toml"] {
            let Ok(text) = std::fs::read_to_string(config_dir.join(name)) else {
                continue;
            };
            let Ok(config) = text.parse::<toml::Table>() else {
                continue;
            };
            if let Some(value) = config
                .get("build")
                .and_then(|build| build.get("rustc-wrapper"))
                .and_then(|wrapper| wrapper.as_str())
            {
                return wrapper_program(value, &base);
            }
            // (the first of the two that is there is the one cargo reads)
            break;
        }
    }
    None
}

/// The rustc wrapper cargo would use if cargo-psibase did not set its own,
/// by cargo's rules: `RUSTC_WRAPPER` (empty: none, whatever the
/// configuration says), else `build.rustc-wrapper`, for which the
/// environment (`CARGO_BUILD_RUSTC_WRAPPER`) goes before the files.
pub fn configured_wrapper(
    env_var: &dyn Fn(&str) -> Option<OsString>,
    cwd: &Path,
    cargo_home: Option<&Path>,
) -> Option<OsString> {
    if let Some(value) = env_var("RUSTC_WRAPPER") {
        return wrapper_program(&value.to_string_lossy(), cwd);
    }
    if let Some(value) = env_var("CARGO_BUILD_RUSTC_WRAPPER") {
        return wrapper_program(&value.to_string_lossy(), cwd);
    }
    wrapper_from_config_files(cwd, cargo_home)
}

/// Makes `command` (a cargo that builds services) run every compiler
/// through this program, and tells the wrapper what it needs: the table of
/// the build's packages, and the wrapper to start in its turn. A wrapper that is already
/// this program (a cargo-psibase started by a wrapped build) is not
/// chained to itself.
pub fn wrap_service_build(
    command: &mut tokio::process::Command,
    packages: Option<&Path>,
) -> std::io::Result<()> {
    let this = env::current_exe()?;
    let cwd = env::current_dir()?;
    let cargo_home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")));
    let next = if env::var_os(WRAPPER_MODE).is_some() {
        // Already inside a wrapped build: RUSTC_WRAPPER is this program,
        // and what was configured before it is in NEXT_WRAPPER.
        env::var_os(NEXT_WRAPPER)
    } else {
        configured_wrapper(&|name| env::var_os(name), &cwd, cargo_home.as_deref())
    };
    command.env("RUSTC_WRAPPER", &this).env(WRAPPER_MODE, "1");
    match next {
        Some(next) => command.env(NEXT_WRAPPER, next),
        None => command.env_remove(NEXT_WRAPPER),
    };
    match packages {
        Some(table) => command.env(PACKAGES, table),
        None => command.env_remove(PACKAGES),
    };
    command.env_remove(GENERATED_CRATE);
    // A service build inside a module build (or the other way round) is a
    // build of its own target.
    command.env_remove(TARGET);
    Ok(())
}

/// The same for a cargo that builds a plain wasm module for `target` (a
/// signer module, a client plugin): every crate compiled for that target
/// gets its value as a service's crates do.
pub fn wrap_module_build(
    command: &mut tokio::process::Command,
    packages: Option<&Path>,
    target: &str,
) -> std::io::Result<()> {
    wrap_service_build(command, packages)?;
    command.env(TARGET, target);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_the_wide_arithmetic_warning_is_dropped() {
        let warning: &[u8] = br#"{"$message_type":"diagnostic","message":"unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`","code":null,"level":"warning","spans":[],"children":[],"rendered":"warning"}"#;
        let error: &[u8] = br#"{"$message_type":"diagnostic","message":"unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`","code":null,"level":"error","spans":[],"children":[],"rendered":"error"}"#;
        let summary: &[u8] = br#"{"$message_type":"diagnostic","message":"1 warning emitted","code":null,"level":"warning","spans":[],"children":[],"rendered":"warning: 1 warning emitted\n\n"}"#;
        let other: &[u8] = br#"{"$message_type":"diagnostic","message":"unused import: `Mutex`","code":{"code":"unused_imports","explanation":null},"level":"warning","spans":[],"children":[],"rendered":"warning"}"#;
        let artifact: &[u8] =
            br#"{"$message_type":"artifact","artifact":"libl.rlib","emit":"link"}"#;
        let panic: &[u8] = b"thread 'main' panicked";

        // Without a preceding wide-arithmetic warning, "1 warning emitted" and errors are kept.
        let mut filter = WideArithmeticFilter::default();
        assert!(filter.keeps(error));
        assert!(filter.keeps(other));
        assert!(filter.keeps(summary));
        assert!(filter.keeps(artifact));
        assert!(filter.keeps(panic));

        // After dropping the wide-arithmetic warning, the lone "1 warning emitted" is dropped too.
        let mut filter = WideArithmeticFilter::default();
        assert!(!filter.keeps(warning));
        assert!(filter.keeps(artifact));
        assert!(!filter.keeps(summary));
        assert!(filter.keeps(error));
    }

    #[test]
    fn the_target_querys_wide_arithmetic_block_is_dropped() {
        let stderr: &[&[u8]] = &[
            b"\x1b[1m\x1b[33mwarning\x1b[0m\x1b[1m: unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`\x1b[0m",
            b"  \x1b[1m\x1b[94m|\x1b[0m",
            b"  \x1b[1m\x1b[94m= \x1b[0m\x1b[1mnote\x1b[0m: this feature is not stably supported; its behavior can change in the future",
            b"  \x1b[1m\x1b[94m= \x1b[0m\x1b[1mnote\x1b[0m: for more information, see issue #162235",
            b"",
            b"\x1b[1m\x1b[33mwarning\x1b[0m\x1b[1m: 1 warning emitted\x1b[0m",
            b"",
            b"warning: unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`",
            b"  = note: this feature is not stably supported",
            b"",
            b"warning: 1 warning emitted",
            b"",
            b"___.wasm",
            b"",
            b"warning: unused variable: `x`",
            b"  |",
            b"error: unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`",
        ];
        let mut filter = WideArithmeticFilter::default();
        let kept: Vec<&[u8]> = stderr
            .iter()
            .copied()
            .filter(|line| filter.keeps(line))
            .collect();
        let expected: &[&[u8]] = &[
            b"___.wasm",
            b"",
            b"warning: unused variable: `x`",
            b"  |",
            b"error: unstable feature specified for `-Ctarget-feature`: `wide-arithmetic`",
        ];
        assert_eq!(kept, expected);

        // Without a wide-arithmetic warning, "warning: 1 warning emitted" is kept.
        let mut filter = WideArithmeticFilter::default();
        assert!(filter.keeps(b"warning: 1 warning emitted"));
        assert!(filter.keeps(b""));
    }

    /// A tree with one crate directory in it, under a temporary directory.
    fn tree(crate_path: &str) -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(crate_path);
        std::fs::create_dir_all(&dir).unwrap();
        (root, dir)
    }

    /// The environment of a call for the path package in `dir`, in a build
    /// whose workspace is `root` and which has no other package.
    fn crate_env(root: &Path, dir: &Path, name: &str, version: &str) -> CrateEnv {
        let identity = package_identity(root, dir, None, None);
        env_with_table(root, &[(identity, dir.to_path_buf())], dir, name, version)
    }

    /// `workspace` is the workspace's directory, and where the table goes.
    fn env_with_table(
        workspace: &Path,
        packages: &[(String, PathBuf)],
        dir: &Path,
        name: &str,
        version: &str,
    ) -> CrateEnv {
        CrateEnv {
            out_dir: None,
            cargo_home: None,
            packages: Some(
                write_package_table(&workspace.join("tables"), workspace, packages).unwrap(),
            ),
            generated_crate: None,
            manifest_dir: Some(dir.to_path_buf()),
            package_name: Some(name.into()),
            package_version: Some(version.into()),
        }
    }

    /// A call as cargo makes it for a library of a service build.
    fn lib_args(crate_name: &str, cargo_metadata: &str, features: &[&str]) -> Vec<OsString> {
        let mut args = os(&[
            "--crate-name",
            crate_name,
            "--edition=2021",
            "src/lib.rs",
            "--crate-type",
            "lib",
            "--emit=dep-info,metadata,link",
            "-C",
            "opt-level=s",
        ]);
        for feature in features {
            args.extend(os(&["--cfg", &format!("feature=\"{feature}\"")]));
        }
        args.extend(os(&[
            "-C",
            &format!("metadata={cargo_metadata}"),
            "-C",
            &format!("extra-filename=-{cargo_metadata}"),
            "--target",
            SERVICE_TARGET,
            "-Ctarget-feature=+wide-arithmetic",
        ]));
        args
    }

    fn value_of(rewrite: Rewrite) -> String {
        match rewrite {
            Rewrite::Metadata { value, .. } => value,
            Rewrite::Unchanged => panic!("not rewritten"),
            Rewrite::Failed(why) | Rewrite::NotInTable(why) => panic!("not rewritten: {why}"),
        }
    }

    /// A build wrapped for a plain wasm module (`cargo psibase module`):
    /// the crates of that target get a value, one that is not the value of
    /// the same crate built for a service, and equal under another root;
    /// the crates of any other target are left alone, the service target
    /// included.
    #[test]
    fn a_module_build_keys_the_crates_of_its_own_target() {
        const MODULE: &str = "wasm32-unknown-unknown";
        let for_module = |args: &[OsString]| -> Vec<OsString> {
            args.iter()
                .map(|arg| match arg.to_str() {
                    Some(SERVICE_TARGET) => MODULE.into(),
                    _ => arg.clone(),
                })
                .collect()
        };
        let (root_a, dir_a) = tree("signer");
        let (root_b, dir_b) = tree("signer");
        let env_a = crate_env(root_a.path(), &dir_a, "signer", "0.1.0");
        let env_b = crate_env(root_b.path(), &dir_b, "signer", "0.1.0");
        let service_args = lib_args("signer", "1111111111111111", &[]);
        let module_args = for_module(&service_args);

        let module = value_of(rewrite_for(&module_args, &env_a, MODULE));
        assert_eq!(
            module,
            value_of(rewrite_for(
                &for_module(&lib_args("signer", "2222222222222222", &[])),
                &env_b,
                MODULE
            ))
        );
        assert_ne!(
            module,
            value_of(rewrite_for(&service_args, &env_a, SERVICE_TARGET))
        );
        assert_eq!(
            rewrite_for(&service_args, &env_a, MODULE),
            Rewrite::Unchanged
        );
        assert_eq!(
            rewrite_for(&module_args, &env_a, SERVICE_TARGET),
            Rewrite::Unchanged
        );
    }

    #[test]
    fn equal_inputs_under_different_roots_are_equal() {
        let (root_a, dir_a) = tree("rust/psibase");
        let (root_b, dir_b) = tree("rust/psibase");
        // Another root, deeper, and cargo's own values differ as they do
        // between two checkouts.
        let deep_root = root_b.path().join("a/longer/way/down");
        let deep_dir = deep_root.join("rust/psibase");
        std::fs::create_dir_all(&deep_dir).unwrap();
        let a = rewrite(
            &lib_args("psibase", "1111111111111111", &["std"]),
            &crate_env(root_a.path(), &dir_a, "psibase", "0.29.0"),
        );
        let b = rewrite(
            &lib_args("psibase", "2222222222222222", &["std"]),
            &crate_env(root_b.path(), &dir_b, "psibase", "0.29.0"),
        );
        let c = rewrite(
            &lib_args("psibase", "3333333333333333", &["std"]),
            &crate_env(&deep_root, &deep_dir, "psibase", "0.29.0"),
        );
        let a = value_of(a);
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(a, value_of(b));
        assert_eq!(a, value_of(c));
    }

    #[test]
    fn no_directory_outside_the_workspace_enters_a_key() {
        // A service kept in its own repository, with the SDK beside it:
        //   <somewhere>/<a clone's name>/app      the workspace
        //   <somewhere>/<a clone's name>/sdk/rust/psibase
        // on two machines that named everything above differently.
        let build = |clone: &str, sdk: &str| {
            let top = tempfile::tempdir().unwrap();
            let workspace = top.path().join(clone).join("app");
            let service = workspace.join("service");
            let psibase = top.path().join(sdk).join("rust/psibase");
            std::fs::create_dir_all(&service).unwrap();
            std::fs::create_dir_all(&psibase).unwrap();
            let service_identity = package_identity(&workspace, &service, None, None);
            let psibase_identity = package_identity(&workspace, &psibase, None, None);
            assert_eq!(service_identity, "workspace:service");
            assert_eq!(psibase_identity, OUTSIDE_PATH_PACKAGE);
            let table = [
                (service_identity, service.clone()),
                (psibase_identity, psibase.clone()),
            ];
            let key = |dir: &Path, name: &str| {
                value_of(rewrite(
                    &lib_args(name, "1111111111111111", &[]),
                    &env_with_table(&workspace, &table, dir, name, "0.29.0"),
                ))
            };
            [key(&service, "service"), key(&psibase, "psibase")]
        };
        let here = build("src", "src/psibase");
        let there = build("work/alice-clone-2", "vendor/psibase-fork");
        assert_eq!(here, there);
        assert_ne!(here[0], here[1]);
        // The workspace's own root, and a package from a registry.
        assert_eq!(
            package_identity(Path::new("/w"), Path::new("/w"), None, None),
            "workspace:"
        );
    }

    #[test]
    fn the_more_specific_prefix_is_remapped_last() {
        let flat = |list: Vec<(PathBuf, String)>| -> Vec<(String, String)> {
            list.into_iter()
                .map(|(from, to)| (from.to_string_lossy().into_owned(), to))
                .collect()
        };
        let pair = |from: &str, to: &str| (from.to_string(), to.to_string());
        let psibase = Path::new("/home/u/src/psibase/rust/psibase");
        let own = || Some((psibase, "psibase-0.29.0".to_string()));
        // The usual: a workspace somewhere under the home directory, an
        // SDK beside it, a target directory elsewhere.
        assert_eq!(
            flat(remap_list(
                Some(Path::new("/home/u/.cargo")),
                Some(Path::new("/home/u/src/app")),
                own(),
                Some((
                    Path::new("/b/t/wasm32-wasip1/release/build/psibase/0123/out"),
                    "/out/psibase-0.29.0".to_string()
                )),
            )),
            [
                pair("/home/u/.cargo", "/cargo"),
                pair("/home/u/src/app", "."),
                pair("/home/u/src/psibase/rust/psibase", "psibase-0.29.0"),
                pair(
                    "/b/t/wasm32-wasip1/release/build/psibase/0123/out",
                    "/out/psibase-0.29.0"
                ),
            ]
        );
        // A workspace that IS the home directory (or `/`): cargo's home is
        // inside it and is still `/cargo`, not `./.cargo`.
        for workspace in ["/home/u", "/"] {
            let list = flat(remap_list(
                Some(Path::new("/home/u/.cargo")),
                Some(Path::new(workspace)),
                own(),
                None,
            ));
            assert_eq!(list[0], pair(workspace, "."));
            assert_eq!(list[1], pair("/home/u/.cargo", "/cargo"));
        }
        // A tree that holds its own cargo home, and an outside package
        // that is above the workspace.
        assert_eq!(
            flat(remap_list(
                Some(Path::new("/src/tree/app/.cargo-home")),
                Some(Path::new("/src/tree/app")),
                Some((Path::new("/src/tree"), "sdk-1.0.0".to_string())),
                None,
            )),
            [
                pair("/src/tree", "sdk-1.0.0"),
                pair("/src/tree/app", "."),
                pair("/src/tree/app/.cargo-home", "/cargo"),
            ]
        );
    }

    #[test]
    fn each_call_gets_its_own_prefixes() {
        // A path package outside the workspace is named by its name and
        // version; one inside by its place; a registry crate by cargo's
        // home; and what a build script wrote by the crate.
        let top = tempfile::tempdir().unwrap();
        let workspace = top.path().join("app");
        let member = workspace.join("service");
        let outside = top.path().join("sdk/rust/psibase");
        let home = top.path().join("cargo-home");
        let registry = home.join("registry/src/index/serde-1.0.228");
        for dir in [&member, &outside, &registry] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let table = [
            (
                package_identity(&workspace, &member, None, None),
                member.clone(),
            ),
            (
                package_identity(&workspace, &outside, None, None),
                outside.clone(),
            ),
            (
                package_identity(&workspace, &registry, Some("registry+x"), None),
                registry.clone(),
            ),
        ];
        let prefixes = |dir: &Path, name: &str, out_dir: Option<&str>| -> Vec<String> {
            let env = CrateEnv {
                cargo_home: Some(home.clone()),
                out_dir: out_dir.map(PathBuf::from),
                ..env_with_table(&workspace, &table, dir, name, "1.0.0")
            };
            match rewrite(&lib_args(name, "1111111111111111", &[]), &env) {
                Rewrite::Metadata { remap, .. } => remap,
                other => panic!("{other:?}"),
            }
        };
        let home_prefix = format!("{}=/cargo", home.display());
        let workspace_prefix = format!("{}=.", workspace.display());
        assert_eq!(
            prefixes(&member, "service", None),
            [home_prefix.clone(), workspace_prefix.clone()]
        );
        assert_eq!(
            prefixes(&registry, "serde", None),
            [home_prefix.clone(), workspace_prefix.clone()]
        );
        assert_eq!(
            // (One folder deep: the order is by depth, so it comes first
            // wherever the machine's temporary folder lies,
            // gofractally/psibase#3547.)
            prefixes(&outside, "psibase", Some("/o")),
            [
                "/o=/out/psibase-1.0.0".to_string(),
                home_prefix,
                workspace_prefix,
                format!("{}=psibase-1.0.0", outside.display()),
            ]
        );
        // They hold paths: the value is the same without them and with
        // other ones.
        let key = |home: &Path| {
            let env = CrateEnv {
                cargo_home: Some(home.to_path_buf()),
                out_dir: Some(home.join("out")),
                ..env_with_table(&workspace, &table, &outside, "psibase", "1.0.0")
            };
            value_of(rewrite(&lib_args("psibase", "1111111111111111", &[]), &env))
        };
        assert_eq!(key(&home), key(Path::new("/another/home")));
    }

    #[test]
    fn the_table_is_found_from_any_directory() {
        // `--target-dir` may be relative; the wrapper runs in the
        // directory of the crate it compiles.
        let here = tempfile::tempdir_in(".").unwrap();
        let relative = Path::new(here.path().file_name().unwrap()).join("target");
        assert!(relative.is_relative());
        let table = write_package_table(&relative, Path::new("/w"), &[]).unwrap();
        assert!(table.is_absolute(), "{}", table.display());
        assert!(table.is_file());
        // A table that is not there is said to be that, not an unknown
        // package.
        let (root, dir) = tree("rust/psibase");
        let env = CrateEnv {
            packages: Some(PathBuf::from("no/such/table.tsv")),
            ..crate_env(root.path(), &dir, "psibase", "0.29.0")
        };
        match rewrite(&lib_args("psibase", "1111111111111111", &[]), &env) {
            Rewrite::Failed(why) => assert!(why.contains("cannot be read"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn registry_crates_are_keyed_by_what_they_are() {
        const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
        // One crate in two cargo homes, with the two values cargo gives it
        // on two kinds of host.
        let key = |source: Option<&str>, version: &str, features: &[&str], cargo: &str| {
            let home = tempfile::tempdir().unwrap();
            let dir = home
                .path()
                .join(format!("registry/src/index-0123/serde-{version}"));
            std::fs::create_dir_all(&dir).unwrap();
            let identity = package_identity(Path::new("/some/workspace"), &dir, source, None);
            value_of(rewrite(
                &lib_args("serde", cargo, features),
                &env_with_table(
                    home.path(),
                    &[(identity, dir.clone())],
                    &dir,
                    "serde",
                    version,
                ),
            ))
        };
        let base = key(Some(CRATES_IO), "1.0.228", &["derive"], "1111111111111111");
        assert_eq!(
            base,
            key(Some(CRATES_IO), "1.0.228", &["derive"], "2222222222222222")
        );
        let all = [
            base,
            // two versions, two feature sets
            key(Some(CRATES_IO), "1.0.100", &["derive"], "1111111111111111"),
            key(
                Some(CRATES_IO),
                "1.0.228",
                &["derive", "rc"],
                "1111111111111111",
            ),
            // one name and version from a registry, from a repository, by path
            key(
                Some("git+https://example.com/serde?rev=1#0123"),
                "1.0.228",
                &["derive"],
                "1111111111111111",
            ),
            key(None, "1.0.228", &["derive"], "1111111111111111"),
        ];
        let distinct: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
        assert_eq!(
            package_identity(
                Path::new("/w"),
                Path::new("/c/registry/src/i/serde-1.0.228"),
                Some(CRATES_IO),
                Some("abc")
            ),
            format!("source:{CRATES_IO}")
        );
    }

    #[test]
    fn a_source_on_this_machine_is_known_by_its_contents_not_its_path() {
        let identity = |source: &str, checksum: Option<&str>| {
            package_identity(
                Path::new("/w"),
                Path::new("/c/registry/src/i/dep-1.0.0"),
                Some(source),
                checksum,
            )
        };
        // A local registry, in two places: the checksum of the lock file
        // is what it is.
        let here = identity("registry+file:///home/alice/mirror", Some("9c8d87e7"));
        let there = identity("registry+file:///srv/build/crates-mirror", Some("9c8d87e7"));
        assert_eq!(here, there);
        for word in ["alice", "home", "mirror", "srv"] {
            assert!(!here.contains(word), "{here}");
        }
        assert_ne!(
            here,
            identity("registry+file:///home/alice/mirror", Some("00000000"))
        );
        // A repository cloned on this machine: the commit.
        let cloned = identity("git+file:///home/alice/src/dep?branch=main#0123abcd", None);
        assert_eq!(cloned, identity("git+file:///tmp/dep#0123abcd", None));
        assert!(
            !cloned.contains("alice") && cloned.contains("0123abcd"),
            "{cloned}"
        );
        assert_ne!(
            cloned,
            identity("git+file:///home/alice/src/dep?branch=main#ffff0000", None)
        );
        // The kinds stay apart, and from the same crate by other ways.
        assert_ne!(here, cloned);
        assert_ne!(
            here,
            identity(
                "registry+https://github.com/rust-lang/crates.io-index",
                Some("9c8d87e7")
            )
        );
        // A source elsewhere is named as cargo names it.
        assert_eq!(
            identity("git+https://example.com/dep?rev=1#0123abcd", None),
            "source:git+https://example.com/dep?rev=1#0123abcd"
        );
        // And it is the key that differs or not.
        let key = |identity: String| {
            let home = tempfile::tempdir().unwrap();
            let dir = home.path().join("dep-1.0.0");
            std::fs::create_dir_all(&dir).unwrap();
            value_of(rewrite(
                &lib_args("dep", "1111111111111111", &[]),
                &env_with_table(
                    home.path(),
                    &[(identity, dir.clone())],
                    &dir,
                    "dep",
                    "1.0.0",
                ),
            ))
        };
        assert_eq!(key(here.clone()), key(there));
        assert_ne!(key(here), key(cloned));
    }

    #[test]
    fn rewrites_cargos_value_in_place() {
        let (root, dir) = tree("rust/psibase");
        let args = lib_args("psibase", "1111111111111111", &[]);
        let Rewrite::Metadata { index, sidecar, .. } =
            rewrite(&args, &crate_env(root.path(), &dir, "psibase", "0.29.0"))
        else {
            panic!("not rewritten");
        };
        assert_eq!(args[index], "metadata=1111111111111111");
        assert_eq!(args[index - 1], "-C");
        // No --out-dir in this call: nowhere to leave the value.
        assert_eq!(sidecar, None);
    }

    #[test]
    fn two_versions_two_feature_sets_two_places_differ() {
        let (root, dir) = tree("crates/dup");
        let other_dir = root.path().join("crates/dup-other");
        std::fs::create_dir_all(&other_dir).unwrap();
        let key =
            |dir: &Path, version: &str, features: &[&str], args: &dyn Fn(&mut Vec<OsString>)| {
                let mut call = lib_args("dup", "1111111111111111", features);
                args(&mut call);
                value_of(rewrite(&call, &crate_env(root.path(), dir, "dup", version)))
            };
        let none = |_: &mut Vec<OsString>| {};
        let base = key(&dir, "1.0.0", &["a"], &none);
        let all = [
            base.clone(),
            // another version
            key(&dir, "2.0.0", &["a"], &none),
            // other features
            key(&dir, "1.0.0", &["a", "b"], &none),
            key(&dir, "1.0.0", &[], &none),
            // the same package and version at another place in the tree
            key(&other_dir, "1.0.0", &["a"], &none),
            // another profile
            key(&dir, "1.0.0", &["a"], &|call| {
                call.extend(os(&["-C", "debuginfo=2"]))
            }),
            // a test build of it
            key(&dir, "1.0.0", &["a"], &|call| call.push("--test".into())),
            // another crate type
            key(&dir, "1.0.0", &["a"], &|call| {
                call.extend(os(&["--crate-type", "cdylib"]))
            }),
            // a check, not a build
            key(&dir, "1.0.0", &["a"], &|call| {
                let emit = call
                    .iter()
                    .position(|arg| arg == "--emit=dep-info,metadata,link");
                call[emit.unwrap()] = "--emit=dep-info,metadata".into();
            }),
            // built against something more
            key(&dir, "1.0.0", &["a"], &|call| {
                call.extend(os(&["--extern", "proc_macro"]))
            }),
            // linker-plugin-lto, as a switch
            key(&dir, "1.0.0", &["a"], &|call| {
                call.extend(os(&["-C", "linker-plugin-lto"]))
            }),
        ];
        let distinct: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
        // A path as the value of linker-plugin-lto is not in the key.
        assert_eq!(
            key(&dir, "1.0.0", &["a"], &|call| call
                .extend(os(&["-C", "linker-plugin-lto"]))),
            key(&dir, "1.0.0", &["a"], &|call| call.extend(os(&[
                "-C",
                "linker-plugin-lto=/opt/lib/LLVMgold.so"
            ]))),
        );
        // Not everything changes it: the order of the features does not,
        // nor cargo's own value, nor a path.
        assert_eq!(key(&dir, "1.0.0", &["a", "b"], &none), {
            let mut call = lib_args("dup", "9999999999999999", &["b", "a"]);
            call.extend(os(&[
                "-C",
                "incremental=/some/where",
                "-L",
                "dependency=/else/where",
                "-C",
                "ar=/usr/local/bin/ar",
                "-Clinker=/opt/bin/ld",
            ]));
            value_of(rewrite(
                &call,
                &crate_env(root.path(), &dir, "dup", "1.0.0"),
            ))
        });
    }

    #[test]
    fn a_dependent_follows_its_dependencies() {
        // Two builds of `user`, against two builds of `dep` that got
        // different values: `user` must differ too, though nothing in its
        // own call does but the file names. And the same from another
        // directory, with other hashes in the file names, is equal.
        let build = |hashes: [&str; 4], dep_features: [&[&str]; 2]| -> [String; 2] {
            let (root, dir) = tree("crates/dep");
            let user_dir = root.path().join("crates/user");
            let out = root.path().join("target/wasm32-wasip1/release/deps");
            std::fs::create_dir_all(&user_dir).unwrap();
            std::fs::create_dir_all(&out).unwrap();
            let mut users = Vec::new();
            for i in 0..2 {
                let mut dep_call = lib_args("dep", hashes[i], dep_features[i]);
                dep_call.extend([OsString::from("--out-dir"), out.clone().into()]);
                let dep_env = crate_env(root.path(), &dir, "dep", "1.0.0");
                wrapped_command(&[os(&["rustc"]), dep_call].concat(), &dep_env, None, true)
                    .unwrap();
                // (a registry crate of the same build has its value too)
                std::fs::write(
                    out.join("libserde-00000000000000aa.psibase-metadata"),
                    "5e5e5e5e5e5e5e5e\n",
                )
                .unwrap();
                let mut user_call = lib_args("user", hashes[2 + i], &[]);
                user_call.extend([OsString::from("--out-dir"), out.clone().into()]);
                user_call.extend([
                    OsString::from("--extern"),
                    format!("dep={}/libdep-{}.rmeta", out.display(), hashes[i]).into(),
                    OsString::from("--extern"),
                    format!("serde={}/libserde-00000000000000aa.rmeta", out.display()).into(),
                    // a proc-macro, built for the host
                    OsString::from("--extern"),
                    format!(
                        "mac={}/target/release/deps/libmac-{}.dylib",
                        root.path().display(),
                        hashes[i]
                    )
                    .into(),
                ]);
                users.push(value_of(rewrite(
                    &user_call,
                    &crate_env(root.path(), &user_dir, "user", "1.0.0"),
                )));
            }
            [users[0].clone(), users[1].clone()]
        };
        let features: [&[&str]; 2] = [&["x"], &["y"]];
        let here = build(
            [
                "1111111111111111",
                "2222222222222222",
                "3333333333333333",
                "4444444444444444",
            ],
            features,
        );
        let there = build(
            [
                "5555555555555555",
                "6666666666666666",
                "7777777777777777",
                "8888888888888888",
            ],
            features,
        );
        assert_ne!(here[0], here[1]);
        assert_eq!(here, there);
    }

    #[test]
    fn extern_identities() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("deps");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join("libdep-0123456789abcdef.psibase-metadata"),
            "feedfacefeedface\n",
        )
        .unwrap();
        assert_eq!(
            extern_identity(&out.join("libdep-0123456789abcdef.rlib"), false).unwrap(),
            "metadata:feedfacefeedface"
        );
        // A library with no value beside it was not compiled through the
        // wrapper: no hash of cargo's stands in for it.
        let missing = extern_identity(&out.join("libserde-0123456789abcdef.rmeta"), false);
        assert!(missing
            .unwrap_err()
            .contains("libserde-0123456789abcdef.psibase-metadata"));
        // A proc-macro, by its name.
        assert_eq!(
            extern_identity(
                Path::new("/t/release/deps/libmac-0123456789abcdef.dylib"),
                false
            )
            .unwrap(),
            "name:libmac"
        );
        // The library a service is made from, for the generated crate.
        assert_eq!(
            extern_identity(Path::new("/t/wasm32-wasip1/release/libtokens.rlib"), true).unwrap(),
            "name:libtokens"
        );
        // Only cargo's hash is taken off a name.
        assert_eq!(strip_cargo_hash("libwide-arithmetic"), "libwide-arithmetic");
    }

    #[test]
    fn a_crate_that_cannot_be_given_a_value_is_never_silent() {
        let (root, dir) = tree("rust/psibase");
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let mut call = os(&["/path/to/rustc"]);
        call.extend(lib_args("psibase", "1111111111111111", &[]));
        let failures = [
            // not in the table
            CrateEnv {
                manifest_dir: Some(tempfile::tempdir().unwrap().path().to_path_buf()),
                ..env.clone()
            },
            // a directory that is not there
            CrateEnv {
                manifest_dir: Some(root.path().join("gone")),
                ..env.clone()
            },
            // no table
            CrateEnv {
                packages: None,
                ..env.clone()
            },
            // cargo did not say what the crate is
            CrateEnv {
                manifest_dir: None,
                ..env.clone()
            },
            CrateEnv {
                package_name: None,
                ..env.clone()
            },
        ];
        for failing in &failures {
            assert!(
                matches!(
                    rewrite(&call[1..], failing),
                    Rewrite::Failed(_) | Rewrite::NotInTable(_)
                ),
                "{failing:?}"
            );
            // It is compiled as cargo asked, and said.
            let wrapped = wrapped_command(&call, failing, None, false).unwrap();
            assert_eq!(
                wrapped.command.get_args().collect::<Vec<_>>(),
                call[1..].iter().collect::<Vec<_>>()
            );
            assert!(wrapped.warning.unwrap().contains("NOT REPRODUCIBLE"));
            // Under the test's variable it does not compile.
            let error = wrapped_command(&call, failing, None, true).err().unwrap();
            assert!(error.to_string().contains("NOT REPRODUCIBLE"), "{error}");
        }
        // Built against a library that has no value.
        let mut against = call.clone();
        against.extend(os(&[
            "--extern",
            "serde=/t/wasm32-wasip1/release/deps/libserde-0123456789abcdef.rmeta",
        ]));
        assert!(wrapped_command(&against, &env, None, true).is_err());
        // Two @files: passed on as they came, and said.
        let file = root.path().join("args");
        std::fs::write(&file, "--cap-lints=allow").unwrap();
        let mut two = call.clone();
        two.extend([
            format!("@{}", file.display()).into(),
            format!("@{}", file.display()).into(),
        ]);
        assert!(wrapped_command(&two, &env, None, true)
            .err()
            .unwrap()
            .to_string()
            .contains("2 @files"));
        let wrapped = wrapped_command(&two, &env, None, false).unwrap();
        assert_eq!(
            wrapped.command.get_args().collect::<Vec<_>>(),
            two[1..].iter().collect::<Vec<_>>()
        );
        assert!(wrapped.argfile.is_none() && wrapped.warning.is_some());
        // An @file that is not there.
        let unreadable = os(&["/path/to/rustc", "@/no/such/file"]);
        assert!(wrapped_command(&unreadable, &env, None, true).is_err());
        assert!(wrapped_command(&unreadable, &env, None, false)
            .unwrap()
            .warning
            .is_some());
        // And the ordinary call has nothing to say.
        assert!(wrapped_command(&call, &env, None, true)
            .unwrap()
            .warning
            .is_none());
    }

    #[test]
    fn the_notice_stays_beside_the_crate_until_it_has_a_value() {
        // First build: the crate cannot be given a value, and is compiled.
        let (root, dir) = tree("rust/psibase");
        let out = root
            .path()
            .join("target/wasm32-wasip1/release/build/psibase/0123456789abcdef/out");
        std::fs::create_dir_all(&out).unwrap();
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let mut call = os(&["rustc"]);
        call.extend(lib_args("psibase", "0123456789abcdef", &[]));
        call.extend([OsString::from("--out-dir"), out.clone().into()]);
        let failing = CrateEnv {
            packages: None,
            ..env.clone()
        };
        let said = wrapped_command(&call, &failing, None, false)
            .unwrap()
            .warning
            .unwrap();

        // What cargo reports of the crate, in that build and in every
        // later one that finds it up to date: the library lifted to the
        // top of the target directory and the .rmeta beside the output.
        let artifact = [
            root.path()
                .join("target/wasm32-wasip1/release/libpsibase.rlib"),
            out.join("libpsibase-0123456789abcdef.rmeta"),
        ];
        let notices = || notices_beside(artifact.iter().map(|file| file.as_path()));
        assert_eq!(notices(), [said.clone()]);
        assert_eq!(
            notices(),
            [said],
            "the notice is there for a second build too"
        );
        assert!(notices()[0].contains("NOT REPRODUCIBLE"));
        assert!(
            notices()[0].contains("no table of packages"),
            "the reason is in it"
        );

        // Under the test's variable nothing is recorded: the call fails.
        std::fs::remove_file(out.join("libpsibase-0123456789abcdef.psibase-not-reproducible"))
            .unwrap();
        assert!(wrapped_command(&call, &failing, None, true).is_err());
        assert!(notices().is_empty());

        // Compiled again with a value: the notice is gone.
        wrapped_command(&call, &failing, None, false).unwrap();
        assert_eq!(notices().len(), 1);
        wrapped_command(&call, &env, None, false).unwrap();
        assert!(notices().is_empty());
        // And a crate with a value never had one.
        assert!(notices_beside([out.join("libserde-1.rmeta").as_path()].into_iter()).is_empty());
    }

    #[test]
    fn a_cargo_started_by_a_build_script_is_known_and_recorded() {
        // The build cargo-psibase started: its table is in its target
        // directory.
        let (root, dir) = tree("rust/psibase");
        let target = root.path().join("target");
        let outer_out = target.join("wasm32-wasip1/release/build/psibase/0123/out");
        // A build script of that build runs `cargo build --target
        // wasm32-wasip1` on a crate of its own: same wrapper, same table.
        // Its target directory is usually inside its OUT_DIR, so inside
        // the outer one; it may be anywhere.
        let inner_dir = root.path().join("rust/psibase/inner");
        let inner_outs = [
            outer_out.join("inner-target/wasm32-wasip1/release/deps"),
            root.path()
                .join("elsewhere/inner-target/wasm32-wasip1/release/deps"),
        ];
        for dir in [&outer_out, &inner_dir, &inner_outs[0], &inner_outs[1]] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let identity = package_identity(root.path(), &dir, None, None);
        let table = write_package_table(&target, root.path(), &[(identity, dir.clone())]).unwrap();
        let env = |manifest_dir: &Path, name: &str| CrateEnv {
            packages: Some(table.clone()),
            manifest_dir: Some(manifest_dir.to_path_buf()),
            package_name: Some(name.into()),
            ..crate_env(root.path(), &dir, name, "0.1.0")
        };
        let call = |name: &str, out: &Path| {
            let mut call = os(&["rustc"]);
            call.extend(lib_args(name, "1111111111111111", &[]));
            call.extend([OsString::from("--out-dir"), out.into()]);
            call
        };
        // What a run of the outer cargo reports: the build script of
        // `psibase` (run, or found up to date), or only others'.
        let this_run = [outer_out.clone()];
        let another_run = [target.join("wasm32-wasip1/release/build/other/4567/out")];
        let found = |out_dirs: &[PathBuf]| nested_notices(&target, out_dirs);
        assert!(found(&this_run).is_empty());

        // A crate of the outer build has nothing said of it; one that
        // fails for another reason is not taken for another cargo's.
        assert!(wrapped_command(
            &call("psibase", &outer_out),
            &env(&dir, "psibase"),
            None,
            true
        )
        .unwrap()
        .warning
        .is_none());
        let unnamed = CrateEnv {
            package_version: None,
            ..env(&dir, "psibase")
        };
        let said = wrapped_command(&call("psibase", &outer_out), &unnamed, None, false)
            .unwrap()
            .warning
            .unwrap();
        assert!(!said.contains("build script"), "{said}");
        assert!(found(&this_run).is_empty());

        for (inner_out, inside_the_target_dir) in inner_outs.iter().zip([true, false]) {
            // The nested one: refused under the test's variable, with the
            // reason; otherwise compiled as cargo asked, said, and kept
            // where the outer build's cargo-psibase finds it every time.
            let inner = call("inner", inner_out);
            let refused = wrapped_command(&inner, &env(&inner_dir, "inner"), None, true)
                .err()
                .unwrap()
                .to_string();
            assert!(
                refused.contains("NOT REPRODUCIBLE") && refused.contains("a build script started")
            );
            assert!(found(&this_run).is_empty());
            let wrapped = wrapped_command(&inner, &env(&inner_dir, "inner"), None, false).unwrap();
            assert_eq!(
                wrapped.command.get_args().collect::<Vec<_>>(),
                inner[1..].iter().collect::<Vec<_>>()
            );
            let said = wrapped.warning.unwrap();
            // Once, however often it is compiled; and it is there for the
            // runs that do not run the build script again.
            assert_eq!(found(&this_run), [said.clone()]);
            wrapped_command(&inner, &env(&inner_dir, "inner"), None, false).unwrap();
            assert_eq!(found(&this_run), [said.clone()]);
            assert_eq!(found(&this_run), [said.clone()]);
            // A run that does not report that build script (another
            // workspace in the same target directory) is not told, unless
            // nothing ties the nested build to a build script.
            if inside_the_target_dir {
                assert!(found(&another_run).is_empty());
                assert!(found(&[]).is_empty());
                assert_eq!(
                    found(&this_run),
                    [said.clone()],
                    "and it is kept for the run it is of"
                );
            } else {
                assert_eq!(found(&another_run), [said.clone()]);
            }
            // The cause goes (the nested crate's notice is removed with
            // its output, or because it got a value): so does the record.
            std::fs::remove_file(
                inner_out.join("libinner-1111111111111111.psibase-not-reproducible"),
            )
            .unwrap();
            assert!(found(&this_run).is_empty());
            assert_eq!(
                std::fs::read_dir(target.join(NESTED_NOTICES))
                    .unwrap()
                    .count(),
                0
            );
        }
    }

    #[test]
    fn arguments_in_a_file_are_read_and_rewritten() {
        // As cargo does when the command line is too long: `rustc @file`,
        // one argument on each line.
        let (root, dir) = tree("rust/psibase");
        let out = root.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let mut args = lib_args("psibase", "1111111111111111", &["std"]);
        args.extend([OsString::from("--out-dir"), out.clone().into()]);
        let expected = value_of(rewrite(&args, &env));

        let file = root.path().join("cargo-argfile");
        let lines: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        std::fs::write(&file, lines.join("\n")).unwrap();
        let call = [
            OsString::from("/path/to/rustc"),
            format!("@{}", file.display()).into(),
        ];
        let wrapped = wrapped_command(&call, &env, Some(OsStr::new("sccache")), true).unwrap();

        // The compiler gets a file again, with the same arguments but one.
        let passed: Vec<&OsStr> = wrapped.command.get_args().collect();
        assert_eq!(passed.len(), 2);
        assert_eq!(passed[0], "/path/to/rustc");
        let rewritten = wrapped.argfile.as_ref().expect("a file of arguments");
        assert_eq!(
            passed[1].to_str().unwrap(),
            format!("@{}", rewritten.path().display())
        );
        let text = std::fs::read_to_string(rewritten.path()).unwrap();
        let got: Vec<&str> = text.lines().collect();
        // (and the remapped workspace after them)
        assert_eq!(got.len(), lines.len() + 1);
        assert!(got.last().unwrap().starts_with("--remap-path-prefix="));
        for (got, given) in got.iter().zip(&lines) {
            if given == "metadata=1111111111111111" {
                assert_eq!(*got, format!("metadata={expected}"));
            } else {
                assert_eq!(got, given);
            }
        }
        // The value is left for the dependents as for any other call.
        assert_eq!(
            std::fs::read_to_string(out.join("libpsibase-1111111111111111.psibase-metadata"))
                .unwrap()
                .trim(),
            expected
        );
        // cargo's file is not touched.
        assert_eq!(std::fs::read_to_string(&file).unwrap(), lines.join("\n"));

        // With RUSTC_WORKSPACE_WRAPPER cargo starts
        // `<this> <workspace wrapper> <rustc> @file`: the workspace
        // wrapper is what this call starts, and the compiler's path stays
        // an argument on the command line, before the file.
        std::fs::remove_file(out.join("libpsibase-1111111111111111.psibase-metadata")).unwrap();
        let workspace_call = [
            OsString::from("/path/to/clippy-driver"),
            "/path/to/rustc".into(),
            format!("@{}", file.display()).into(),
        ];
        let wrapped =
            wrapped_command(&workspace_call, &env, Some(OsStr::new("sccache")), true).unwrap();
        assert_eq!(wrapped.command.get_program(), "sccache");
        let passed: Vec<&OsStr> = wrapped.command.get_args().collect();
        let rewritten = wrapped.argfile.as_ref().expect("a file of arguments");
        assert_eq!(
            passed,
            [
                OsStr::new("/path/to/clippy-driver"),
                OsStr::new("/path/to/rustc"),
                OsString::from(format!("@{}", rewritten.path().display())).as_os_str(),
            ]
        );
        let text = std::fs::read_to_string(rewritten.path()).unwrap();
        assert!(
            !text.contains("/path/to/rustc"),
            "the compiler is not an argument in the file"
        );
        assert!(text
            .lines()
            .any(|line| line == format!("metadata={expected}")));
        assert_eq!(text.lines().count(), lines.len() + 1);
        // Arguments after the file stay after it.
        let mut trailing = workspace_call.to_vec();
        trailing.push("--cap-lints=allow".into());
        let wrapped = wrapped_command(&trailing, &env, None, true).unwrap();
        let passed: Vec<&OsStr> = wrapped.command.get_args().collect();
        assert_eq!(wrapped.command.get_program(), "/path/to/clippy-driver");
        assert_eq!(passed.len(), 3);
        assert_eq!(passed[0], "/path/to/rustc");
        assert!(passed[1].to_str().unwrap().starts_with('@'));
        assert_eq!(passed[2], "--cap-lints=allow");

        // A call for the host in a file passes as it came.
        let host: Vec<String> = lines
            .iter()
            .filter(|l| *l != "--target" && *l != SERVICE_TARGET)
            .cloned()
            .collect();
        std::fs::write(&file, host.join("\n")).unwrap();
        let wrapped = wrapped_command(&call, &env, None, true).unwrap();
        assert!(wrapped.argfile.is_none());
        assert_eq!(
            wrapped.command.get_args().collect::<Vec<_>>(),
            vec![call[1].as_os_str()]
        );
    }

    #[test]
    fn a_joined_metadata_argument_is_rewritten_too() {
        let (root, dir) = tree("rust/psibase");
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let spaced = lib_args("psibase", "1111111111111111", &[]);
        let mut joined = spaced.clone();
        let at = joined
            .iter()
            .position(|arg| arg == "metadata=1111111111111111")
            .unwrap();
        joined[at] = "-Cmetadata=1111111111111111".into();
        joined.remove(at - 1);
        let expected = value_of(rewrite(&spaced, &env));
        let mut call = os(&["rustc"]);
        call.extend(joined);
        let wrapped = wrapped_command(&call, &env, None, true).unwrap();
        assert!(wrapped
            .command
            .get_args()
            .any(|arg| arg.to_str() == Some(&format!("-Cmetadata={expected}"))));
    }

    #[test]
    fn calls_outside_the_scope_pass_unchanged() {
        let (root, dir) = tree("rust/psibase");
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let service = lib_args("psibase", "1111111111111111", &[]);
        assert!(matches!(rewrite(&service, &env), Rewrite::Metadata { .. }));

        // For the host: no --target (a build script, a proc-macro).
        let host: Vec<OsString> = service
            .iter()
            .filter(|arg| *arg != "--target" && *arg != SERVICE_TARGET)
            .cloned()
            .collect();
        assert_eq!(rewrite(&host, &env), Rewrite::Unchanged);

        // For another target.
        let mut other = service.clone();
        let target = other.iter().position(|arg| arg == SERVICE_TARGET).unwrap();
        other[target] = "wasm32-unknown-unknown".into();
        assert_eq!(rewrite(&other, &env), Rewrite::Unchanged);
        other[target] = "aarch64-apple-darwin".into();
        assert_eq!(rewrite(&other, &env), Rewrite::Unchanged);

        // Cargo's probes: a target, no metadata, no package.
        let probe = os(&[
            "-",
            "--crate-name",
            "___",
            "--print=file-names",
            "--target",
            SERVICE_TARGET,
        ]);
        assert_eq!(rewrite(&probe, &CrateEnv::default()), Rewrite::Unchanged);
        assert_eq!(
            rewrite(&os(&["-vV"]), &CrateEnv::default()),
            Rewrite::Unchanged
        );

        // (A crate OF the service target that cannot be given a value is
        // not such a call: a_crate_that_cannot_be_given_a_value_is_never_silent.)

        // The whole command of such a call is the one cargo asked for.
        let mut call = os(&["/path/to/rustc"]);
        call.extend(host.clone());
        let command = wrapped_command(&call, &env, None, true).unwrap().command;
        assert_eq!(command.get_program(), "/path/to/rustc");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            host.iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_generated_crate_is_rewritten_wherever_it_is() {
        let (root, _) = tree("rust/psibase");
        let key = || {
            let generated = tempfile::tempdir().unwrap();
            let env = CrateEnv {
                generated_crate: Some(generated.path().to_path_buf()),
                ..crate_env(root.path(), generated.path(), "psibase-service", "1.0.0")
            };
            value_of(rewrite(
                &lib_args("psibase_service", "1111111111111111", &[]),
                &env,
            ))
        };
        assert_eq!(key(), key());
    }

    #[test]
    fn an_existing_wrapper_is_chained() {
        let (root, dir) = tree("rust/psibase");
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let mut call = os(&["/path/to/rustc"]);
        call.extend(lib_args("psibase", "1111111111111111", &[]));

        let direct = wrapped_command(&call, &env, None, true).unwrap().command;
        assert_eq!(direct.get_program(), "/path/to/rustc");
        let direct_args: Vec<&OsStr> = direct.get_args().collect();
        // Rewritten, the workspace's path remapped, and nothing else
        // touched.
        assert!(!direct_args.contains(&OsStr::new("metadata=1111111111111111")));
        assert_eq!(direct_args.len(), call.len());
        assert_eq!(
            direct_args.last().unwrap().to_str().unwrap(),
            format!("--remap-path-prefix={}=.", root.path().display())
        );
        assert!(direct_args.contains(&OsStr::new("extra-filename=-1111111111111111")));

        // The previous wrapper is started, with the compiler and then the
        // same rewritten arguments.
        let chained = wrapped_command(&call, &env, Some(OsStr::new("sccache")), true)
            .unwrap()
            .command;
        assert_eq!(chained.get_program(), "sccache");
        let chained_args: Vec<&OsStr> = chained.get_args().collect();
        assert_eq!(chained_args[0], "/path/to/rustc");
        assert_eq!(chained_args[1..], direct_args[..]);

        // The wrapper's own variables do not reach what it starts, and
        // RUSTC_WRAPPER is what it was before cargo-psibase: the previous
        // wrapper, or not set.
        for variable in [WRAPPER_MODE, PACKAGES, NEXT_WRAPPER, GENERATED_CRATE] {
            assert!(chained
                .get_envs()
                .any(|(name, value)| name == variable && value.is_none()));
        }
        let wrapper_of = |command: &Command| {
            command
                .get_envs()
                .find(|(name, _)| *name == "RUSTC_WRAPPER")
                .map(|(_, value)| value.map(OsStr::to_owned))
        };
        assert_eq!(wrapper_of(&chained), Some(Some("sccache".into())));
        assert_eq!(wrapper_of(&direct), Some(None));
    }

    #[cfg(unix)]
    #[test]
    fn the_chained_wrapper_runs() {
        use std::os::unix::fs::PermissionsExt;
        // A wrapper and a compiler that write down how they were started.
        let (root, dir) = tree("rust/psibase");
        let log = root.path().join("log");
        let script = |name: &str, body: &str| {
            let path = root.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        // (a cargo started from inside the compiler would see this)
        let rustc = script(
            "rustc",
            &format!(
                "echo \"rustc $*\" >> {0}\necho \"RUSTC_WRAPPER=$RUSTC_WRAPPER mode=${{{1}-unset}}\" >> {0}",
                log.display(),
                WRAPPER_MODE
            ),
        );
        let previous = script(
            "previous-wrapper",
            &format!("echo \"wrapper $1\" >> {}\nexec \"$@\"", log.display()),
        );
        let mut call = vec![rustc.clone().into_os_string()];
        call.extend(lib_args("psibase", "1111111111111111", &[]));
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        // (What the command sets and removes goes over whatever this
        // process has, as it goes over what cargo gave the wrapper.)
        let in_cargo = |mut command: Command| assert!(command.status().unwrap().success());
        in_cargo(
            wrapped_command(&call, &env, Some(previous.as_os_str()), true)
                .unwrap()
                .command,
        );
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert_eq!(
            lines[2],
            format!("RUSTC_WRAPPER={} mode=unset", previous.display())
        );
        // With no previous wrapper there is none for the compiler's children.
        in_cargo(wrapped_command(&call, &env, None, true).unwrap().command);
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().last().unwrap(), "RUSTC_WRAPPER= mode=unset");
        let log = text.clone();
        assert_eq!(lines[0], format!("wrapper {}", rustc.display()));
        let expected = value_of(rewrite(&call[1..], &env));
        assert!(lines[1].starts_with("rustc --crate-name psibase "), "{log}");
        assert!(
            lines[1].contains(&format!("-C metadata={expected} ")),
            "{log}"
        );
    }

    #[test]
    fn the_configured_wrapper_is_found_as_cargo_finds_it() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().join("work/space");
        let home = dir.path().join("cargo-home");
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let none = |_: &str| -> Option<OsString> { None };
        let find =
            |env: &dyn Fn(&str) -> Option<OsString>| configured_wrapper(env, &cwd, Some(&home));

        assert_eq!(find(&none), None);

        // cargo's home: a program's name is looked up in PATH; a path is
        // relative to the directory cargo's home is in, as a path in
        // `D/.cargo/config.toml` is relative to `D`.
        std::fs::write(
            home.join("config.toml"),
            "[build]\nrustc-wrapper = \"sccache\"\n",
        )
        .unwrap();
        assert_eq!(find(&none), Some("sccache".into()));
        std::fs::write(
            home.join("config.toml"),
            "[build]\nrustc-wrapper = \"bin/wrap\"\n",
        )
        .unwrap();
        assert_eq!(
            find(&none),
            Some(dir.path().join("bin/wrap").into_os_string())
        );
        std::fs::write(
            home.join("config.toml"),
            "[build]\nrustc-wrapper = \"./wrap\"\n",
        )
        .unwrap();
        assert_eq!(
            find(&none),
            Some(dir.path().join("./wrap").into_os_string())
        );
        std::fs::write(
            home.join("config.toml"),
            "[build]\nrustc-wrapper = \"/opt/bin/wrap\"\n",
        )
        .unwrap();
        assert_eq!(find(&none), Some("/opt/bin/wrap".into()));
        std::fs::write(
            home.join("config.toml"),
            "[build]\nrustc-wrapper = \"sccache\"\n",
        )
        .unwrap();

        // A directory above the working directory goes before it; a path
        // is relative to the directory holding `.cargo`.
        let above = dir.path().join("work");
        std::fs::create_dir_all(above.join(".cargo")).unwrap();
        std::fs::write(
            above.join(".cargo/config.toml"),
            "[build]\nrustc-wrapper = \"tools/wrap\"\n",
        )
        .unwrap();
        assert_eq!(find(&none), Some(above.join("tools/wrap").into_os_string()));

        // Both files in one directory: cargo reads `config`, not
        // `config.toml`.
        std::fs::write(
            above.join(".cargo/config"),
            "[build]\nrustc-wrapper = \"old-style\"\n",
        )
        .unwrap();
        assert_eq!(find(&none), Some("old-style".into()));
        std::fs::remove_file(above.join(".cargo/config")).unwrap();

        // A file without the key does not hide the ones above it.
        std::fs::create_dir_all(cwd.join(".cargo")).unwrap();
        std::fs::write(cwd.join(".cargo/config.toml"), "[build]\njobs = 2\n").unwrap();
        assert_eq!(find(&none), Some(above.join("tools/wrap").into_os_string()));

        // The environment goes before the files, RUSTC_WRAPPER first.
        let config_env =
            |name: &str| (name == "CARGO_BUILD_RUSTC_WRAPPER").then(|| "from-config-env".into());
        assert_eq!(find(&config_env), Some("from-config-env".into()));
        let both = |name: &str| -> Option<OsString> {
            match name {
                "RUSTC_WRAPPER" => Some("/abs/wrapper".into()),
                "CARGO_BUILD_RUSTC_WRAPPER" => Some("from-config-env".into()),
                _ => None,
            }
        };
        assert_eq!(find(&both), Some("/abs/wrapper".into()));
        let relative = |name: &str| (name == "RUSTC_WRAPPER").then(|| "bin/wrapper".into());
        assert_eq!(
            find(&relative),
            Some(cwd.join("bin/wrapper").into_os_string())
        );

        // A relative CARGO_HOME is taken from the working directory, and
        // what comes of it is not a relative path.
        let relative_home = cwd.join("local-cargo-home");
        std::fs::create_dir_all(&relative_home).unwrap();
        std::fs::write(
            relative_home.join("config.toml"),
            "[build]\nrustc-wrapper = \"bin/wrap\"\n",
        )
        .unwrap();
        std::fs::remove_file(above.join(".cargo/config.toml")).unwrap();
        assert_eq!(
            configured_wrapper(&none, &cwd, Some(Path::new("local-cargo-home"))),
            Some(cwd.join("bin/wrap").into_os_string())
        );

        // An empty RUSTC_WRAPPER is no wrapper, whatever is configured.
        let empty = |name: &str| (name == "RUSTC_WRAPPER").then(OsString::new);
        assert_eq!(find(&empty), None);
    }
}
