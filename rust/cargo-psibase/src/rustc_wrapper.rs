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
//!   No hash of cargo's is in any key.
//! cargo-psibase writes the table (`write_package_table`); the wrapper
//! finds the crate it is compiling in it by `CARGO_MANIFEST_DIR`.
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

/// The target of the builds whose compiler calls are rewritten.
pub const SERVICE_TARGET: &str = "wasm32-wasip1";

/// Goes into every key, and into the flags of every service build (as
/// `--cfg`, see `service_rustflags`), so that a change of how the value is
/// made, or a target directory that was filled before there was a wrapper,
/// is built again instead of being taken for up to date.
pub const KEY_VERSION: &str = "psibase_metadata_v2";

/// What the generated crate is.
const GENERATED_CRATE_IDENTITY: &str = "generated service crate";

/// What a path package outside the build's workspace is.
const OUTSIDE_PATH_PACKAGE: &str = "path package outside the workspace";

/// What a package is, as far as a key may know. `source` is the package's
/// `source` in `cargo metadata`: none for a path package, else the
/// registry (`registry+https://github.com/rust-lang/crates.io-index`) or
/// the repository and commit.
pub fn package_identity(workspace_root: &Path, manifest_dir: &Path, source: Option<&str>) -> String {
    if let Some(source) = source {
        return format!("source:{source}");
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

/// Writes the table of the build's packages for the wrapper: a line for
/// each, `<identity><tab><directory of the manifest, resolved>`. The file
/// is named by its content, so two builds that share a target directory
/// do not write over each other. Returns the file.
pub fn write_package_table(
    directory: &Path,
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
    let text = lines.concat();
    let digest: String = Sha256::digest(text.as_bytes())[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    std::fs::create_dir_all(directory)?;
    let file = directory.join(format!("psibase-packages-{digest}.tsv"));
    if !file.exists() {
        let partial = directory.join(format!("psibase-packages-{digest}.{}.tmp", std::process::id()));
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &file)?;
    }
    Ok(file)
}

/// The identity the table gives the package in `manifest_dir`.
fn identity_in_table(table: &Path, manifest_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(table).ok()?;
    let manifest_dir = manifest_dir.canonicalize().ok()?;
    let manifest_dir = manifest_dir.to_str()?;
    text.lines().find_map(|line| {
        let (identity, dir) = line.split_once('\t')?;
        (dir == manifest_dir).then(|| identity.to_string())
    })
}

const SIDECAR_EXTENSION: &str = "psibase-metadata";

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
}

impl CrateEnv {
    fn from_process() -> Self {
        CrateEnv {
            packages: env::var_os(PACKAGES).map(PathBuf::from),
            generated_crate: env::var_os(GENERATED_CRATE).map(PathBuf::from),
            manifest_dir: env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from),
            package_name: env::var("CARGO_PKG_NAME").ok(),
            package_version: env::var("CARGO_PKG_VERSION").ok(),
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
/// against it, as a value that does not hold the tree's path:
/// - the value this wrapper gave it, if it left one beside the file;
/// - else, for a library (`.rlib`, `.rmeta`: a crate of the same target
///   that this wrapper did not see compiled, which is the library a
///   service is made from when the generated crate is built against the
///   copy cargo leaves at the top of the target directory), the file's
///   name. Cargo leaves the hash out of the name of a crate that
///   is also built as a dynamic library; where it then keeps each build in
///   a directory of its own, named by the same hash
///   (`build/<package>/<hash>/out`), the hash is taken from there;
/// - else (a proc-macro: a dynamic library built for the host, which the
///   wrapper does not touch) the file's name without cargo's hash, which
///   for a host crate inside the tree depends on the tree's path.
fn extern_identity(file: &Path) -> String {
    if let Ok(value) = std::fs::read_to_string(file.with_extension(SIDECAR_EXTENSION)) {
        return format!("metadata:{}", value.trim());
    }
    let stem = file.file_stem().and_then(OsStr::to_str).unwrap_or_default();
    match file.extension().and_then(OsStr::to_str) {
        Some("rlib" | "rmeta") => match unit_directory_hash(file) {
            Some(hash) if strip_cargo_hash(stem) == stem => format!("file:{stem}-{hash}"),
            _ => format!("file:{stem}"),
        },
        _ => format!("name:{}", strip_cargo_hash(stem)),
    }
}

/// The hash in `<hash>/out/<file>`: the directory cargo keeps one build of
/// a crate in, where it keeps each in its own.
fn unit_directory_hash(file: &Path) -> Option<&str> {
    let out = file.parent()?;
    if out.file_name()? != "out" {
        return None;
    }
    let hash = out.parent()?.file_name()?.to_str()?;
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

/// `-C` options that take no part in the key: the two this wrapper is
/// about, and the ones whose value is a path.
const CODEGEN_NOT_IN_KEY: &[&str] = &[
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
    /// Not a crate of a service build: nothing changes.
    Unchanged,
    /// `args[index]` becomes `metadata=<value>`; `sidecar`, if the call
    /// names an output directory, is where the value is left for the
    /// crates built against this one.
    Metadata {
        index: usize,
        value: String,
        sidecar: Option<PathBuf>,
    },
}

/// Decides the `-C metadata` of one compiler call. `args` are the
/// compiler's arguments, without the compiler.
pub fn rewrite(args: &[OsString], crate_env: &CrateEnv) -> Rewrite {
    // Requirement of scope: only what is compiled for the service target.
    // Cargo gives `--target` to those calls and not to the ones for the
    // host (build scripts, proc-macros and their dependencies).
    let target = match option_values(args, "--target").first() {
        Some((_, target)) if *target == SERVICE_TARGET => target.to_string(),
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
    // The replaced argument must be the value alone (`-C metadata=..`, as
    // cargo writes it), not `-Cmetadata=..`.
    if !args[index]
        .to_str()
        .is_some_and(|arg| arg.starts_with("metadata="))
    {
        return Rewrite::Unchanged;
    }
    let (Some(manifest_dir), Some(package_name), Some(package_version)) = (
        &crate_env.manifest_dir,
        &crate_env.package_name,
        &crate_env.package_version,
    ) else {
        return Rewrite::Unchanged;
    };
    let Some(&(_, crate_name)) = option_values(args, "--crate-name").first() else {
        return Rewrite::Unchanged;
    };

    let in_generated_crate = crate_env.generated_crate.as_ref().is_some_and(|generated| {
        match (generated.canonicalize(), manifest_dir.canonicalize()) {
            (Ok(generated), Ok(manifest_dir)) => generated == manifest_dir,
            _ => false,
        }
    });
    let identity = if in_generated_crate {
        GENERATED_CRATE_IDENTITY.to_string()
    } else {
        match crate_env
            .packages
            .as_ref()
            .and_then(|table| identity_in_table(table, manifest_dir))
        {
            Some(identity) => identity,
            None => return Rewrite::Unchanged,
        }
    };

    let out_dir = option_values(args, "--out-dir")
        .first()
        .map(|(_, dir)| PathBuf::from(dir));
    let externs = option_values(args, "--extern")
        .into_iter()
        .map(|(_, value)| match value.split_once('=') {
            Some((name, file)) => format!("{name}={}", extern_identity(Path::new(file))),
            None => value.to_string(),
        })
        .collect();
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
                .map(|(_, value)| value.to_string())
                .collect(),
        ),
        emit: sorted(
            values("--emit")
                .iter()
                .flat_map(|kinds| kinds.split(','))
                .map(|kind| kind.split_once('=').map_or(kind, |(kind, _)| kind).to_string())
                .collect(),
        ),
        externs: sorted(externs),
    };
    let extra_filename = codegen
        .iter()
        .find_map(|(_, value)| value.strip_prefix("extra-filename="))
        .unwrap_or_default();
    Rewrite::Metadata {
        index,
        value: metadata_key(&inputs),
        sidecar: out_dir
            .map(|dir| dir.join(format!("lib{crate_name}{extra_filename}.{SIDECAR_EXTENSION}"))),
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

/// The command a wrapper call ends in: the compiler with the rewritten
/// arguments, started through the next wrapper if there is one.
/// `args[0]` is the compiler.
pub fn wrapped_command(
    args: &[OsString],
    crate_env: &CrateEnv,
    next_wrapper: Option<&OsStr>,
) -> std::io::Result<Command> {
    let (rustc, rustc_args) = args.split_first().expect("a compiler to run");
    let mut rustc_args = rustc_args.to_vec();
    if let Rewrite::Metadata {
        index,
        value,
        sidecar,
    } = rewrite(&rustc_args, crate_env)
    {
        if let Some(sidecar) = sidecar {
            write_sidecar(&sidecar, &value)?;
        }
        rustc_args[index] = format!("metadata={value}").into();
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
    Ok(command)
}

/// The wrapper: `args` are this process's arguments after its own name
/// (the compiler, then the compiler's arguments). Does not return.
pub fn run(args: &[OsString]) -> ! {
    let next = env::var_os(NEXT_WRAPPER);
    let mut command = match wrapped_command(args, &CrateEnv::from_process(), next.as_deref()) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("cargo-psibase (rustc wrapper): {e}");
            std::process::exit(1);
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = command.exec();
        eprintln!(
            "cargo-psibase (rustc wrapper): failed to run {:?}: {e}",
            command.get_program()
        );
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!(
                "cargo-psibase (rustc wrapper): failed to run {:?}: {e}",
                command.get_program()
            );
            std::process::exit(1);
        }
    }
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
/// it, in cargo's order: `.cargo/config.toml` (or `.cargo/config`) of the
/// working directory and of each directory above it, then of cargo's home.
/// A path in a file is relative to the directory that holds `.cargo`.
/// (Not read: `include` and `--config`; cargo-psibase passes no
/// `--config`.)
fn wrapper_from_config_files(cwd: &Path, cargo_home: Option<&Path>) -> Option<OsString> {
    let config_dirs = cwd
        .ancestors()
        .map(|dir| (dir.join(".cargo"), dir.to_path_buf()))
        .chain(cargo_home.map(|home| (home.to_path_buf(), home.to_path_buf())));
    for (config_dir, base) in config_dirs {
        for name in ["config.toml", "config"] {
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
            // (cargo reads `config.toml` only, where both exist)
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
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
        let identity = package_identity(root, dir, None);
        env_with_table(root, &[(identity, dir.to_path_buf())], dir, name, version)
    }

    fn env_with_table(
        table_dir: &Path,
        packages: &[(String, PathBuf)],
        dir: &Path,
        name: &str,
        version: &str,
    ) -> CrateEnv {
        CrateEnv {
            packages: Some(write_package_table(&table_dir.join("tables"), packages).unwrap()),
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
        }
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
            let service_identity = package_identity(&workspace, &service, None);
            let psibase_identity = package_identity(&workspace, &psibase, None);
            assert_eq!(service_identity, "workspace:service");
            assert_eq!(psibase_identity, OUTSIDE_PATH_PACKAGE);
            let table = [
                (service_identity, service.clone()),
                (psibase_identity, psibase.clone()),
            ];
            let key = |dir: &Path, name: &str| {
                value_of(rewrite(
                    &lib_args(name, "1111111111111111", &[]),
                    &env_with_table(top.path(), &table, dir, name, "0.29.0"),
                ))
            };
            [key(&service, "service"), key(&psibase, "psibase")]
        };
        let here = build("src", "src/psibase");
        let there = build("work/alice-clone-2", "vendor/psibase-fork");
        assert_eq!(here, there);
        assert_ne!(here[0], here[1]);
        // The workspace's own root, and a package from a registry.
        assert_eq!(package_identity(Path::new("/w"), Path::new("/w"), None), "workspace:");
    }

    #[test]
    fn registry_crates_are_keyed_by_what_they_are() {
        const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
        // One crate in two cargo homes, with the two values cargo gives it
        // on two kinds of host.
        let key = |source: Option<&str>, version: &str, features: &[&str], cargo: &str| {
            let home = tempfile::tempdir().unwrap();
            let dir = home.path().join(format!("registry/src/index-0123/serde-{version}"));
            std::fs::create_dir_all(&dir).unwrap();
            let identity = package_identity(Path::new("/some/workspace"), &dir, source);
            value_of(rewrite(
                &lib_args("serde", cargo, features),
                &env_with_table(home.path(), &[(identity, dir.clone())], &dir, "serde", version),
            ))
        };
        let base = key(Some(CRATES_IO), "1.0.228", &["derive"], "1111111111111111");
        assert_eq!(base, key(Some(CRATES_IO), "1.0.228", &["derive"], "2222222222222222"));
        let all = [
            base,
            // two versions, two feature sets
            key(Some(CRATES_IO), "1.0.100", &["derive"], "1111111111111111"),
            key(Some(CRATES_IO), "1.0.228", &["derive", "rc"], "1111111111111111"),
            // one name and version from a registry, from a repository, by path
            key(Some("git+https://example.com/serde?rev=1#0123"), "1.0.228", &["derive"], "1111111111111111"),
            key(None, "1.0.228", &["derive"], "1111111111111111"),
        ];
        let distinct: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
        assert_eq!(
            package_identity(Path::new("/w"), Path::new("/c/registry/src/i/serde-1.0.228"), Some(CRATES_IO)),
            format!("source:{CRATES_IO}")
        );
    }

    #[test]
    fn rewrites_cargos_value_in_place() {
        let (root, dir) = tree("rust/psibase");
        let args = lib_args("psibase", "1111111111111111", &[]);
        let Rewrite::Metadata { index, sidecar, .. } = rewrite(
            &args,
            &crate_env(root.path(), &dir, "psibase", "0.29.0"),
        ) else {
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
        let key = |dir: &Path, version: &str, features: &[&str], args: &dyn Fn(&mut Vec<OsString>)| {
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
            key(&dir, "1.0.0", &["a"], &|call| call.extend(os(&["-C", "debuginfo=2"]))),
            // a test build of it
            key(&dir, "1.0.0", &["a"], &|call| call.push("--test".into())),
            // another crate type
            key(&dir, "1.0.0", &["a"], &|call| call.extend(os(&["--crate-type", "cdylib"]))),
            // a check, not a build
            key(&dir, "1.0.0", &["a"], &|call| {
                let emit = call.iter().position(|arg| arg == "--emit=dep-info,metadata,link");
                call[emit.unwrap()] = "--emit=dep-info,metadata".into();
            }),
            // built against something more
            key(&dir, "1.0.0", &["a"], &|call| call.extend(os(&["--extern", "proc_macro"]))),
        ];
        let distinct: std::collections::HashSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
        // Not everything changes it: the order of the features does not,
        // nor cargo's own value, nor a path.
        assert_eq!(key(&dir, "1.0.0", &["a", "b"], &none), {
            let mut call = lib_args("dup", "9999999999999999", &["b", "a"]);
            call.extend(os(&["-C", "incremental=/some/where", "-L", "dependency=/else/where"]));
            value_of(rewrite(&call, &crate_env(root.path(), &dir, "dup", "1.0.0")))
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
                wrapped_command(
                    &[os(&["rustc"]), dep_call].concat(),
                    &dep_env,
                    None,
                )
                .unwrap();
                let mut user_call = lib_args("user", hashes[2 + i], &[]);
                user_call.extend([OsString::from("--out-dir"), out.clone().into()]);
                user_call.extend([
                    OsString::from("--extern"),
                    format!("dep={}/libdep-{}.rmeta", out.display(), hashes[i]).into(),
                    // a registry crate of the same build: no file beside it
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
            ["1111111111111111", "2222222222222222", "3333333333333333", "4444444444444444"],
            features,
        );
        let there = build(
            ["5555555555555555", "6666666666666666", "7777777777777777", "8888888888888888"],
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
        std::fs::write(out.join("libdep-0123456789abcdef.psibase-metadata"), "feedfacefeedface\n")
            .unwrap();
        assert_eq!(
            extern_identity(&out.join("libdep-0123456789abcdef.rlib")),
            "metadata:feedfacefeedface"
        );
        assert_eq!(
            extern_identity(&out.join("libserde-0123456789abcdef.rmeta")),
            "file:libserde-0123456789abcdef"
        );
        assert_eq!(
            extern_identity(Path::new("/t/release/deps/libmac-0123456789abcdef.dylib")),
            "name:libmac"
        );
        assert_eq!(
            extern_identity(Path::new("/t/wasm32-wasip1/release/libtokens.rlib")),
            "file:libtokens"
        );
        // A library with no hash in its name, in a directory of its own.
        assert_eq!(
            extern_identity(Path::new(
                "/t/wasm32-wasip1/release/build/reg/0123456789abcdef/out/libreg.rmeta"
            )),
            "file:libreg-0123456789abcdef"
        );
        assert_eq!(
            extern_identity(Path::new(
                "/t/wasm32-wasip1/release/build/serde/0123456789abcdef/out/libserde-0123456789abcdef.rmeta"
            )),
            "file:libserde-0123456789abcdef"
        );
        // Only cargo's hash is taken off a name.
        assert_eq!(strip_cargo_hash("libwide-arithmetic"), "libwide-arithmetic");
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
        let probe = os(&["-", "--crate-name", "___", "--print=file-names", "--target", SERVICE_TARGET]);
        assert_eq!(rewrite(&probe, &CrateEnv::default()), Rewrite::Unchanged);
        assert_eq!(rewrite(&os(&["-vV"]), &CrateEnv::default()), Rewrite::Unchanged);

        // A package that is not in the table, and no table.
        let registry = tempfile::tempdir().unwrap();
        let other = CrateEnv {
            manifest_dir: Some(registry.path().to_path_buf()),
            ..env.clone()
        };
        assert_eq!(rewrite(&service, &other), Rewrite::Unchanged);
        assert_eq!(
            rewrite(&service, &CrateEnv { packages: None, ..env.clone() }),
            Rewrite::Unchanged
        );

        // The whole command of such a call is the one cargo asked for.
        let mut call = os(&["/path/to/rustc"]);
        call.extend(host.clone());
        let command = wrapped_command(&call, &env, None).unwrap();
        assert_eq!(command.get_program(), "/path/to/rustc");
        assert_eq!(command.get_args().collect::<Vec<_>>(), host.iter().collect::<Vec<_>>());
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
            value_of(rewrite(&lib_args("psibase_service", "1111111111111111", &[]), &env))
        };
        assert_eq!(key(), key());
    }

    #[test]
    fn an_existing_wrapper_is_chained() {
        let (root, dir) = tree("rust/psibase");
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let mut call = os(&["/path/to/rustc"]);
        call.extend(lib_args("psibase", "1111111111111111", &[]));

        let direct = wrapped_command(&call, &env, None).unwrap();
        assert_eq!(direct.get_program(), "/path/to/rustc");
        let direct_args: Vec<&OsStr> = direct.get_args().collect();
        // Rewritten, and nothing else touched.
        assert!(!direct_args.contains(&OsStr::new("metadata=1111111111111111")));
        assert_eq!(direct_args.len(), call.len() - 1);
        assert!(direct_args.contains(&OsStr::new("extra-filename=-1111111111111111")));

        // The previous wrapper is started, with the compiler and then the
        // same rewritten arguments.
        let chained = wrapped_command(&call, &env, Some(OsStr::new("sccache"))).unwrap();
        assert_eq!(chained.get_program(), "sccache");
        let chained_args: Vec<&OsStr> = chained.get_args().collect();
        assert_eq!(chained_args[0], "/path/to/rustc");
        assert_eq!(chained_args[1..], direct_args[..]);

        // The wrapper's own variables do not reach what it starts.
        for variable in [WRAPPER_MODE, PACKAGES, NEXT_WRAPPER, GENERATED_CRATE] {
            assert!(chained
                .get_envs()
                .any(|(name, value)| name == variable && value.is_none()));
        }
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
        let rustc = script("rustc", &format!("echo \"rustc $*\" >> {}", log.display()));
        let previous = script(
            "previous-wrapper",
            &format!("echo \"wrapper $1\" >> {}\nexec \"$@\"", log.display()),
        );
        let mut call = vec![rustc.clone().into_os_string()];
        call.extend(lib_args("psibase", "1111111111111111", &[]));
        let env = crate_env(root.path(), &dir, "psibase", "0.29.0");
        let status = wrapped_command(&call, &env, Some(previous.as_os_str()))
            .unwrap()
            .status()
            .unwrap();
        assert!(status.success());
        let log = std::fs::read_to_string(log).unwrap();
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 2, "{log}");
        assert_eq!(lines[0], format!("wrapper {}", rustc.display()));
        let expected = value_of(rewrite(&call[1..], &env));
        assert!(lines[1].starts_with("rustc --crate-name psibase "), "{log}");
        assert!(lines[1].contains(&format!("-C metadata={expected} ")), "{log}");
    }

    #[test]
    fn the_configured_wrapper_is_found_as_cargo_finds_it() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().join("work/space");
        let home = dir.path().join("cargo-home");
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let none = |_: &str| -> Option<OsString> { None };
        let find = |env: &dyn Fn(&str) -> Option<OsString>| configured_wrapper(env, &cwd, Some(&home));

        assert_eq!(find(&none), None);

        // cargo's home
        std::fs::write(home.join("config.toml"), "[build]\nrustc-wrapper = \"sccache\"\n").unwrap();
        assert_eq!(find(&none), Some("sccache".into()));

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

        // A file without the key does not hide the ones above it.
        std::fs::create_dir_all(cwd.join(".cargo")).unwrap();
        std::fs::write(cwd.join(".cargo/config.toml"), "[build]\njobs = 2\n").unwrap();
        assert_eq!(find(&none), Some(above.join("tools/wrap").into_os_string()));

        // The environment goes before the files, RUSTC_WRAPPER first.
        let config_env = |name: &str| (name == "CARGO_BUILD_RUSTC_WRAPPER").then(|| "from-config-env".into());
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
        assert_eq!(find(&relative), Some(cwd.join("bin/wrapper").into_os_string()));

        // An empty RUSTC_WRAPPER is no wrapper, whatever is configured.
        let empty = |name: &str| (name == "RUSTC_WRAPPER").then(OsString::new);
        assert_eq!(find(&empty), None);
    }
}
