use anyhow::Error;
use anyhow::{anyhow, Context};
use cargo_metadata::semver::Version;
use cargo_metadata::Message;
use cargo_metadata::{DepKindInfo, DependencyKind, Metadata, NodeDep, Package, PackageId};
use clap::{Parser, Subcommand};
use console::style;
use futures::{
    future::{select, Either},
    stream::FuturesUnordered,
    Future, StreamExt,
};
use psibase::{AccountNumber, PackageInfo};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::{read, write, File};
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::{exit, ExitCode, Stdio};
use std::time::SystemTime;
use std::{env, fs};
use tokio::io::AsyncBufReadExt;
use tokio::task::spawn_blocking;
use walrus::{ExportItem, Module};
use wasm_opt::OptimizationOptions;

mod link;
use link::{bind_env, link_module};
mod package;
use package::*;
mod rustc_wrapper;

/// The version of the cargo-psibase crate at compile time
const CARGO_PSIBASE_VERSION: &str = env!("CARGO_PKG_VERSION");

const SERVICE_ARGS: &[&str] = &["--lib"];

/// Target features of code that runs in a psibase node, beyond rustc's
/// defaults for the target. Every psibase engine executes wide arithmetic, so
/// 128-bit math compiles to it instead of calls into compiler-rt. Plugins run
/// in browsers and do not get this.
///
/// rustc still calls the feature unstable and warns that the flag will become
/// an error; when a toolchain update does that, this is the line to change.
const SERVICE_TARGET_FEATURES: &str = "-Ctarget-feature=+wide-arithmetic";

/// The first rustc release whose wide-arithmetic code generation is known to
/// be right. rustc 1.98.0 accepts the flag and then computes wrong 128-bit
/// products and sums: the same source gives different results with and
/// without it, on every engine. 1.100.0 is correct. Releases between the two
/// have not been checked, so they do not get the flag either.
const WIDE_ARITHMETIC_MIN_RUSTC_MINOR: u32 = 100;

/// The minor version of the rustc cargo will run, if it can be determined.
fn rustc_minor_version() -> Option<u32> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = std::process::Command::new(rustc).arg("-vV").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let release = text.lines().find_map(|line| line.strip_prefix("release: "))?;
    let mut parts = release.split('.');
    if parts.next()? != "1" {
        return None;
    }
    parts.next()?.parse().ok()
}

fn wide_arithmetic_is_safe() -> bool {
    static SAFE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SAFE.get_or_init(|| {
        let safe = matches!(rustc_minor_version(), Some(minor) if minor >= WIDE_ARITHMETIC_MIN_RUSTC_MINOR);
        if !safe {
            eprintln!(
                "cargo-psibase: building without wide arithmetic: this rustc is older than 1.{} \
                 (or its version could not be read), and earlier releases miscompile 128-bit \
                 math with the feature on",
                WIDE_ARITHMETIC_MIN_RUSTC_MINOR
            );
        }
        safe
    })
}

/// Compiles the crate and its dependencies with SERVICE_TARGET_FEATURES, on a
/// compiler known to generate it correctly, with the paths of the
/// source tree remapped (`remap_flags`), and with this program as the
/// rustc wrapper, which gives the build's path packages a `-C metadata`
/// that does not depend on where they are (`rustc_wrapper`). Cargo reads
/// RUSTFLAGS in preference to the per-target variable, so the flags go
/// wherever the caller's own flags already are.
///
/// `--cfg <KEY_VERSION>` is there for cargo, not for any code: cargo does
/// not build a crate again because the wrapper changed, and it does when
/// the flags did. Without it a target directory filled by an earlier
/// cargo-psibase would keep its crates, with the values that depend on
/// the path.
fn service_rustflags(command: &mut tokio::process::Command) {
    const TARGET_VARIABLE: &str = "CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS";
    let variable = if std::env::var_os("RUSTFLAGS").is_some() {
        "RUSTFLAGS"
    } else {
        TARGET_VARIABLE
    };
    let mut flags = std::env::var(variable).unwrap_or_default();
    if !flags.is_empty() {
        flags.push(' ');
    }
    if wide_arithmetic_is_safe() {
        flags.push_str(SERVICE_TARGET_FEATURES);
    }
    if !flags.is_empty() && !flags.ends_with(' ') {
        flags.push(' ');
    }
    flags.push_str("--cfg=");
    flags.push_str(rustc_wrapper::KEY_VERSION);
    flags.push_str(&remap_flags());
    command.env(variable, flags);
    if let Err(e) = rustc_wrapper::wrap_service_build(command, BUILD_PACKAGES.get().map(|p| p.table.as_path())) {
        println!(
            "{:}: cannot set cargo-psibase as the rustc wrapper: {e}",
            style("error").bold().red()
        );
        exit(1);
    }
}

/// What a build's cargo calls need to know about its packages, from
/// `cargo metadata`. Set once, when the workspace is known.
struct BuildPackages {
    /// The workspace's own directory.
    workspace_root: PathBuf,
    /// The path packages outside it (`psibase` and `psio` for the
    /// workspaces under `packages/`): directory, and `<name>-<version>`.
    outside: Vec<(PathBuf, String)>,
    /// The table of packages for the rustc wrapper
    /// (`rustc_wrapper::write_package_table`).
    table: PathBuf,
}

static BUILD_PACKAGES: std::sync::OnceLock<BuildPackages> = std::sync::OnceLock::new();

/// No directory above the workspace is looked at or named: the common
/// top of the workspace and its outside packages can be a directory a
/// machine named (two clones side by side in `~/src`), or the home
/// directory, or `/`. A path package outside the workspace is known by
/// its name and version alone, a path package inside by its place in the
/// workspace. So a checkout, an archive without a `.git`, and a service
/// in a repository of its own beside the SDK all give the same names.
fn note_build_packages(metadata: &Metadata, target_dir: &Path) -> Result<(), Error> {
    let workspace_root = metadata.workspace_root.as_std_path();
    let mut outside = Vec::new();
    let mut table = Vec::new();
    for package in &metadata.packages {
        let Some(dir) = package.manifest_path.parent().map(|dir| dir.as_std_path()) else {
            continue;
        };
        let source = package.source.as_ref().map(|source| source.repr.as_str());
        let Some(identity) = rustc_wrapper::package_identity(workspace_root, dir, source) else {
            continue;
        };
        if !dir.starts_with(workspace_root) {
            outside.push((dir.to_path_buf(), format!("{}-{}", package.name, package.version)));
        }
        table.push((identity, dir.to_path_buf()));
    }
    let table = rustc_wrapper::write_package_table(target_dir, &table)
        .with_context(|| format!("Failed to write the package table in {}", target_dir.display()))?;
    let _ = BUILD_PACKAGES.set(BuildPackages {
        workspace_root: workspace_root.to_path_buf(),
        outside,
        table,
    });
    Ok(())
}

/// The prefixes `remap_flags` replaces, in the order they are given to
/// rustc: of the prefixes that match a path rustc takes the LAST, so the
/// more specific one (the longer path) comes later, whichever it is. A
/// cargo home inside the workspace is still `/cargo`; a workspace inside
/// the home directory is still `.`.
fn remap_list(
    cargo_home: Option<&Path>,
    workspace_root: &Path,
    outside: &[(PathBuf, String)],
) -> Vec<(PathBuf, String)> {
    let mut list: Vec<(PathBuf, String)> = Vec::new();
    if let Some(home) = cargo_home {
        list.push((home.to_path_buf(), "/cargo".to_string()));
    }
    list.push((workspace_root.to_path_buf(), ".".to_string()));
    list.extend(outside.iter().cloned());
    // (stable: equal lengths keep this order)
    list.sort_by_key(|(from, _)| from.components().count());
    list
}

/// `--remap-path-prefix` for cargo's home, the workspace and each path
/// package outside it, so that the paths rustc writes into a module (the
/// file of every panic and `file!()`: a crate outside the workspace is
/// named by its absolute path) do not say where anything was checked out,
/// and a service's data does not grow with the length of that path:
///   <cargo home>/registry/src/<index>/serde-1.0.0/src/lib.rs
///       -> /cargo/registry/src/<index>/serde-1.0.0/src/lib.rs
///   <workspace>/Tokens/service/src/lib.rs -> ./Tokens/service/src/lib.rs
///   <anywhere>/rust/psibase/src/lib.rs    -> psibase-0.29.0/src/lib.rs
/// (That alone does not make the module the same byte for byte from two
/// directories: cargo's hash of a crate outside the registry takes its
/// path in, and the generated code follows that hash. `rustc_wrapper` is
/// for that.) A path with a space in it is left as it is (the flags are
/// separated by spaces).
fn remap_flags() -> String {
    let cargo_home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")));
    let Some(packages) = BUILD_PACKAGES.get() else {
        return String::new();
    };
    let mut flags = String::new();
    for (from, to) in remap_list(cargo_home.as_deref(), &packages.workspace_root, &packages.outside) {
        if let Some(from) = from.to_str() {
            if !from.is_empty() && !from.contains(char::is_whitespace) {
                flags.push_str(&format!(" --remap-path-prefix={from}={to}"));
            }
        }
    }
    flags
}

const SERVICE_POLYFILL: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/service_wasi_polyfill.wasm"));

const SERVICE_EXPORTS: &[&str] = &["start", "called", "verify", "serve", "recv", "close"];
const TESTER_EXPORTS: &[&str] = &["_start"];

/// Build, test, and deploy psibase services
#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None, bin_name = "cargo")]
struct CargoSubcommandArgs {
    #[clap(subcommand)]
    command: PsibaseCommand,
}

#[derive(Subcommand, Debug)]
enum PsibaseCommand {
    Psibase(Args),
}

/// Build, test, and deploy psibase services
#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    /// Path to Cargo.toml
    #[clap(long, global = true, value_name = "PATH")]
    manifest_path: Option<PathBuf>,

    /// Directory for all generated artifacts
    #[clap(long, global = true, value_name = "DIRECTORY")]
    target_dir: Option<PathBuf>,

    /// Path to psitest executable
    #[clap(long, global = true, value_name = "PATH", default_value_os_t = find_psitest(), env = "CARGO_PSIBASE_PSITEST")]
    psitest: PathBuf,

    /// Path to psibase executable
    #[clap(long, global = true, value_name = "PATH", default_value_os_t = find_psibase(), env = "CARGO_PSIBASE_PSIBASE")]
    psibase: PathBuf,

    /// Build only the specified packages
    #[clap(short = 'p', long, global = true, value_name = "SPEC")]
    package: Vec<String>,

    /// The number of jobs to run in parallel
    #[clap(short = 'j', long, global = true, value_name = "N")]
    jobs: Option<usize>,

    #[clap(subcommand)]
    command: Command,
}

/// Signing and staged-transaction options, using the same flags as `psibase`'s `SigArgs` (flattened the same way).
#[derive(clap::Args, Debug)]
#[clap(long_about = None)]
struct SigArgs {
    /// Sign transactions with one or more keys.
    /// Each KEY may be a secp256k1 private key in WIF or a file holding one,
    /// a path to a PEM/DER-encoded private key file, or a PKCS #11 URI.
    #[clap(short = 's', long, value_name = "KEY")]
    sign: Vec<String>,

    /// Stages transactions instead of executing them immediately
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    proposer: Option<AccountNumber>,
}

#[derive(Parser, Debug)]
struct InstallCommand {
    /// API Endpoint URL (ie https://psibase-api.example.com) or a Host Alias (ie prod, dev). See `psibase config --help` for more details.
    #[clap(
        short = 'a',
        long,
        value_name = "URL_OR_HOST_ALIAS",
        env = "PSINODE_URL"
    )]
    api: Option<String>,

    #[command(flatten)]
    sig_args: SigArgs,

    /// Sender to use for installing. The packages and all accounts
    /// that they create will be owned by this account.
    #[clap(short = 'S', long, value_name = "SENDER")]
    #[arg(value_parser = AccountNumber::from_exact)]
    sender: Option<AccountNumber>,

    /// Configure compression level for package file uploads
    /// (1=fastest, 11=most compression)
    #[clap(short = 'z', long, value_name = "LEVEL")]
    compression_level: Option<u32>,

    /// Reinstall the package
    #[clap(short = 'r', long)]
    reinstall: bool,

    /// Automatically accept install confirmation
    #[clap(short = 'y', long)]
    yes: bool,
}

#[derive(Parser, Debug)]
struct TestCommand {
    /// Matches any test containing this string
    #[clap(value_name = "TEST_NAME")]
    test_filter: Option<String>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Build a service
    Build {},

    /// Build a psibase package
    Package {},

    /// Build and run tests
    Test(TestCommand),

    /// Build and install a psibase package
    Install(InstallCommand),
}

fn pretty(label: &str, message: &str) {
    println!("{:>12} {}", style(label).bold().green(), message);
}

fn warn(label: &str, message: &str) {
    println!(
        "{}: {} {}",
        style("warning").bold().yellow(),
        style(label).bold().yellow(),
        message
    );
}

fn pretty_path(label: &str, filename: &Path) {
    pretty(label, &filename.file_name().unwrap().to_string_lossy());
}

fn find_psibase() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(exe) = exe.canonicalize() {
            if let Some(parent) = exe.parent() {
                let psibase = format!("psibase{}", std::env::consts::EXE_SUFFIX);
                let sibling = parent.join(&psibase);
                if sibling.is_file() {
                    return sibling;
                }
            }
        }
    }
    "psibase".to_string().into()
}

fn find_psitest() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(exe) = exe.canonicalize() {
            if let Some(parent) = exe.parent() {
                let psitest = format!("psitest{}", std::env::consts::EXE_SUFFIX);
                let sibling = parent.join(&psitest);
                if sibling.is_file() {
                    return sibling;
                }
                if parent.ends_with("rust/release") {
                    let in_build_dir = parent.parent().unwrap().parent().unwrap().join(psitest);
                    if in_build_dir.exists() {
                        return in_build_dir;
                    }
                }
            }
        }
    }
    "psitest".to_string().into()
}

fn strip(code: &mut Module, fns: &[&str]) -> Result<(), Error> {
    let mut ids = Vec::new();
    for exp in code.exports.iter() {
        if !matches!(exp.item, ExportItem::Function(_)) || !fns.contains(&exp.name.as_str()) {
            ids.push(exp.id())
        }
    }
    for id in ids {
        code.exports.delete(id)
    }
    Ok(())
}

/// The binaryen release whose `wasm-opt` is the version of record for Rust
/// services: a published service is the module THIS release writes, and
/// another release writes other bytes from the same input
/// (gofractally/psibase#2518). 133 is the release the tree names everywhere
/// it names one: the builder image's toolchain (.github/scripts/build.sh),
/// flake.nix and the README.
///
/// cargo-psibase does not run the `wasm-opt` that is on PATH: binaryen is
/// compiled into it (the `wasm-opt` crate), so which release optimizes a
/// Rust service is decided when cargo-psibase is built. A cargo-psibase
/// that was built with another release builds no service: by the decision
/// of the owner of the published services (2026-12-12), a service's bytes
/// must be the ones a second party gets.
const BINARYEN_VERSION_OF_RECORD: &str = "133";

/// The binaryen release this program is linked with, as the linked library
/// itself says (build.rs asks it when cargo-psibase is built, and the
/// build fails if it gets no answer).
const LINKED_BINARYEN: &str = env!("CARGO_PSIBASE_LINKED_BINARYEN");

/// Refuses to optimize with a binaryen that is not the version of record.
fn check_binaryen_version(linked: &str) -> Result<(), Error> {
    if linked == BINARYEN_VERSION_OF_RECORD {
        return Ok(());
    }
    Err(anyhow!(
        "this cargo-psibase is linked with binaryen (wasm-opt) version {linked}; the version \
         of record is {BINARYEN_VERSION_OF_RECORD}. A service optimized here would not be byte \
         for byte the one a build with version {BINARYEN_VERSION_OF_RECORD} gives, so none is \
         built. Build cargo-psibase with the `wasm-opt` crate 0.{BINARYEN_VERSION_OF_RECORD}"
    ))
}

fn optimize(code: &mut Module) -> Result<(), Error> {
    check_binaryen_version(LINKED_BINARYEN)?;
    let file = tempfile::NamedTempFile::new()?;
    code.emit_wasm_file(file.path())?;

    let debug_build = false;
    OptimizationOptions::new_opt_level_2()
        .shrink_level(wasm_opt::ShrinkLevel::Level1)
        .enable_feature(wasm_opt::Feature::BulkMemory)
        .enable_feature(wasm_opt::Feature::TruncSat)
        .enable_feature(wasm_opt::Feature::SignExt)
        .enable_feature(wasm_opt::Feature::Simd)
        // Every psibase engine executes wide arithmetic; a service may use it.
        .enable_feature(wasm_opt::Feature::WideArithmetic)
        // wasm-opt holds a wide instruction's two results as a tuple, which
        // it only accepts with multivalue enabled.
        .enable_feature(wasm_opt::Feature::Multivalue)
        .debug_info(debug_build)
        .run(file.path(), file.path())?;

    let mut config = walrus::ModuleConfig::new();
    config.generate_name_section(false);
    config.generate_producers_section(false);
    *code = config.parse_file(file.path().to_path_buf())?;

    Ok(())
}

trait MTime {
    fn oldest_mtime(&self) -> Result<SystemTime, Error> {
        self.newest_mtime()
    }
    fn newest_mtime(&self) -> Result<SystemTime, Error>;
    fn is_newer_than<T: MTime>(&self, other: T) -> Result<bool, Error> {
        if let Ok(md2) = other.newest_mtime() {
            if md2 >= self.oldest_mtime()? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl MTime for Path {
    fn newest_mtime(&self) -> Result<SystemTime, Error> {
        let md = fs::metadata(self)
            .with_context(|| format!("Failed to get metadata for {}", self.display()))?;
        Ok(md
            .modified()
            .with_context(|| format!("Failed to read mtime for {}", self.display()))?)
    }
}

impl MTime for PathBuf {
    fn newest_mtime(&self) -> Result<SystemTime, Error> {
        self.as_path().newest_mtime()
    }
}

impl<T: MTime + ?Sized> MTime for &T {
    fn newest_mtime(&self) -> Result<SystemTime, Error> {
        (*self).newest_mtime()
    }
}

impl<T0: MTime, T1: MTime> MTime for (T0, T1) {
    fn oldest_mtime(&self) -> Result<SystemTime, Error> {
        Ok(self.0.oldest_mtime()?.min(self.1.oldest_mtime()?))
    }
    fn newest_mtime(&self) -> Result<SystemTime, Error> {
        Ok(self.0.newest_mtime()?.max(self.1.newest_mtime()?))
    }
}

impl<T: MTime, const N: usize> MTime for [T; N] {
    fn oldest_mtime(&self) -> Result<SystemTime, Error> {
        let mut iter = self.iter();
        let mut result = iter.next().unwrap().oldest_mtime()?;
        for x in iter {
            result = result.min(x.oldest_mtime()?)
        }
        Ok(result)
    }
    fn newest_mtime(&self) -> Result<SystemTime, Error> {
        let mut iter = self.iter();
        let mut result = iter.next().unwrap().newest_mtime()?;
        for x in iter {
            result = result.max(x.newest_mtime()?)
        }
        Ok(result)
    }
}

fn process(
    filename: &PathBuf,
    polyfill: Option<&[u8]>,
    exports: &[&str],
    output_file: &Path,
) -> Result<(), Error> {
    let code = &read(filename).with_context(|| format!("Failed to read {}", filename.display()))?;

    let debug_build = false;
    let mut config = walrus::ModuleConfig::new();
    config.generate_name_section(debug_build);
    config.generate_producers_section(false);
    let mut dest_module = config.parse(code)?;

    if let Some(polyfill) = polyfill {
        let polyfill_source_module = config.parse(polyfill)?;
        link_module(&polyfill_source_module, &mut dest_module)?;
    }
    bind_env(&mut dest_module)?;

    strip(&mut dest_module, exports)?;

    optimize(&mut dest_module)?;

    write(output_file, dest_module.emit_wasm())
        .with_context(|| format!("Failed to write {}", output_file.display()))?;

    Ok(())
}

#[derive(Debug, Clone)]
struct PackageArtifact<T> {
    value: T,
    package_index: usize,
}

type ArtifactFile = PackageArtifact<PathBuf>;

#[derive(Debug, Default)]
struct ArtifactList {
    services: Vec<ArtifactFile>,
    tests: Vec<ArtifactFile>,
    dep_dirs: HashSet<PathBuf>,
}

async fn get_files(
    packages: &[&Package],
    mut lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
) -> Result<ArtifactList, Error> {
    let mut result = ArtifactList::default();
    while let Some(line) = lines.next_line().await? {
        match serde_json::from_str::<cargo_metadata::Message>(&line)? {
            Message::CompilerMessage(msg) => {
                print!("{}", msg.message.rendered.unwrap());
            }
            Message::CompilerArtifact(artifact) => {
                // The directory rustc must search for this crate. With
                // per-package build directories every library, including a
                // procedural macro (a dylib with no .rmeta), is in its own.
                // When both are listed the .rmeta is the one beside the
                // hashed library; the .rlib may be a copy lifted to the
                // profile directory.
                let library = |extension| {
                    artifact
                        .filenames
                        .iter()
                        .find(|p| p.extension() == Some(extension))
                };
                if let Some(parent) = library("rmeta")
                    .or_else(|| library("rlib"))
                    .or_else(|| library("dylib"))
                    .or_else(|| library("so"))
                    .or_else(|| library("dll"))
                    .and_then(|p| p.parent())
                {
                    result.dep_dirs.insert(parent.as_std_path().to_path_buf());
                }
                if let Some(idx) = packages
                    .iter()
                    .position(|package| package.id == artifact.package_id)
                {
                    if artifact.profile.test {
                        if let Some(path) = artifact.executable {
                            result.tests.push(ArtifactFile {
                                value: path.clone().into_std_path_buf(),
                                package_index: idx,
                            })
                        }
                    } else {
                        for p in &artifact.filenames {
                            if p.extension() == Some("rlib") {
                                result.services.push(ArtifactFile {
                                    value: p.clone().into_std_path_buf(),
                                    package_index: idx,
                                })
                            }
                        }
                    }
                }
            }
            _ => (),
        }
    }
    Ok(result)
}

async fn get_plugin_files(
    packages: &[&Package],
    mut lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
) -> Result<Vec<ArtifactFile>, Error> {
    let mut result = Vec::new();
    while let Some(line) = lines.next_line().await? {
        match serde_json::from_str::<cargo_metadata::Message>(&line)? {
            Message::CompilerMessage(msg) => {
                print!("{}", msg.message.rendered.unwrap());
            }
            Message::CompilerArtifact(artifact) => {
                if let Some(idx) = packages
                    .iter()
                    .position(|package| package.id == artifact.package_id)
                {
                    for p in &artifact.filenames {
                        if p.extension() == Some("wasm") {
                            result.push(ArtifactFile {
                                value: p.clone().into_std_path_buf(),
                                package_index: idx,
                            })
                        }
                    }
                }
            }
            _ => (),
        }
    }
    Ok(result)
}

async fn get_wasm_files(
    mut lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
) -> Result<Vec<PathBuf>, Error> {
    let mut result = Vec::new();
    while let Some(line) = lines.next_line().await? {
        match serde_json::from_str::<cargo_metadata::Message>(&line)? {
            Message::CompilerMessage(msg) => {
                print!("{}", msg.message.rendered.unwrap());
            }
            Message::CompilerArtifact(artifact) => {
                result.extend(
                    artifact
                        .filenames
                        .iter()
                        .filter(|p| p.extension() == Some("wasm"))
                        .map(|p| p.clone().into_std_path_buf()),
                );
            }
            _ => (),
        }
    }
    Ok(result)
}

async fn print_messages(
    mut lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStderr>>,
) -> Result<(), Error> {
    while let Some(line) = lines.next_line().await? {
        eprintln!("{}", line);
    }
    Ok(())
}

fn get_cargo() -> OsString {
    env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

fn get_manifest_path(args: &Args) -> Vec<&OsStr> {
    if let Some(mpath) = &args.manifest_path {
        vec![OsStr::new("--manifest-path"), mpath.as_os_str()]
    } else {
        vec![]
    }
}

fn get_target_dir(args: &Args) -> Vec<&OsStr> {
    if let Some(tdir) = &args.target_dir {
        vec![OsStr::new("--target-dir"), tdir.as_os_str()]
    } else {
        vec![]
    }
}

fn get_metadata(args: &Args) -> Result<Metadata, Error> {
    let output = std::process::Command::new(get_cargo())
        .arg("metadata")
        .arg("--format-version=1")
        .args(get_manifest_path(args))
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        exit(output.status.code().unwrap());
    }
    Ok(serde_json::from_slice::<Metadata>(&output.stdout)?)
}

/// Check the psibase dependency version against cargo-psibase
fn check_psibase_version(metadata: &Metadata) {
    let psibase_version = &metadata
        .packages
        .iter()
        .find(|pkg| pkg.name == "psibase")
        .expect("psibase dependency not found")
        .version;

    let cargo_psibase_version = Version::parse(CARGO_PSIBASE_VERSION).unwrap();

    if *psibase_version != cargo_psibase_version {
        let version_mismatch_msg = format!(
            "The version of `cargo-psibase` used (v{}) and the version of `psibase` on which your service depends (v{}) should match",
            CARGO_PSIBASE_VERSION, psibase_version
        );
        warn("Version Mismatch", &version_mismatch_msg);
    }
}

type JobAcquiredSender = tokio::sync::oneshot::Sender<std::io::Result<jobserver::Acquired>>;

struct AsyncJobServer {
    helper: jobserver::HelperThread,
    queue: std::sync::mpsc::Sender<JobAcquiredSender>,
}

impl AsyncJobServer {
    fn new(client: jobserver::FromEnv, limit: Option<usize>) -> Result<AsyncJobServer, Error> {
        use jobserver::FromEnvErrorKind::*;
        let client = match client.client {
            Ok(client) => client,
            Err(err) => match err.kind() {
                NoEnvVar | NoJobserver | Unsupported => jobserver::Client::new(
                    limit.unwrap_or_else(|| {
                        std::thread::available_parallelism().map_or(1, |n| n.get())
                    }) - 1,
                )?,
                CannotParse | CannotOpenPath | CannotOpenFd | NegativeFd => {
                    eprintln!("{:}: {}", style("warning").bold().yellow(), "A jobserver was found in the environment, but it could not be accessed. Add '+' to parent make rule.");
                    jobserver::Client::new(limit.unwrap_or(1) - 1)?
                }
                _ => Err(err)?,
            },
        };
        let (sender, receiver) = std::sync::mpsc::channel::<JobAcquiredSender>();
        let helper = client.into_helper_thread(move |aq| {
            if let Ok(send_token) = receiver.recv() {
                let _ = send_token.send(aq);
            }
        })?;
        Ok(AsyncJobServer {
            helper,
            queue: sender,
        })
    }
    async fn acquire(&self) -> Result<jobserver::Acquired, Error> {
        let (send, receive) = tokio::sync::oneshot::channel();
        self.queue.send(send)?;
        self.helper.request_token();
        Ok(receive.await??)
    }
}

struct JobRunner<
    Fut: Future<Output = Result<(), Error>>,
    Acq: Future<Output = Result<jobserver::Acquired, Error>>,
    F: Fn() -> Acq,
> {
    slots: u32,
    acquire: F,
    running: FuturesUnordered<Fut>,
    acquired: Vec<jobserver::Acquired>,
    pending: Option<Pin<Box<Acq>>>,
}

impl<
        Fut: Future<Output = Result<(), Error>>,
        Acq: Future<Output = Result<jobserver::Acquired, Error>>,
        F: Fn() -> Acq,
    > JobRunner<Fut, Acq, F>
{
    fn new(acquire: F) -> Self {
        JobRunner {
            slots: 1,
            acquire,
            running: FuturesUnordered::new(),
            acquired: Vec::new(),
            pending: None,
        }
    }
    async fn push(&mut self, fut: Fut) -> Result<(), Error> {
        if self.slots > 0 {
            self.slots -= 1
        } else {
            let new_slot =
                std::mem::take(&mut self.pending).unwrap_or_else(|| Box::pin((self.acquire)()));
            if self.running.is_empty() {
                self.acquired.push(
                    new_slot
                        .await
                        .with_context(|| format!("Failed to acquire job"))?,
                );
            } else {
                match select(new_slot, self.running.next()).await {
                    Either::Left((slot, _)) => {
                        self.acquired
                            .push(slot.with_context(|| format!("Failed to acquire job"))?);
                    }
                    Either::Right((res, slot)) => {
                        res.unwrap()?;
                        self.pending = Some(slot)
                    }
                }
            }
        }
        self.running.push(fut);
        Ok(())
    }
    async fn wait(&mut self) -> Result<(), Error> {
        while let Some(res) = self.running.next().await {
            res?;
            if self.acquired.pop().is_none() {
                self.slots += 1;
            }
        }
        assert!(self.slots == 1);
        Ok(())
    }
}

async fn wait_for_child(
    mut command: tokio::process::Child,
    packages: &[&Package],
) -> Result<ArtifactList, Error> {
    let stdout = tokio::io::BufReader::new(command.stdout.take().unwrap()).lines();
    let stderr = tokio::io::BufReader::new(command.stderr.take().unwrap()).lines();
    let status = command.wait();
    let (status, files, _) =
        tokio::join!(status, get_files(packages, stdout), print_messages(stderr),);

    let status = status.with_context(|| format!("Failed to wait for child"))?;
    if !status.success() {
        exit(status.code().unwrap());
    }

    files
}

fn write_service_crate(root: &Path) -> Result<PathBuf, Error> {
    let manifest = root.join("Cargo.toml");
    let libsrc = root.join("src/lib.rs");
    let exesrc = root.join("src/main.rs");
    write!(
        &mut File::create(&manifest)?,
        "{}",
        include_str!("service/Cargo.toml.in")
    )?;
    std::fs::create_dir(root.join("src"))?;
    write!(
        &mut File::create(libsrc)?,
        "{}",
        include_str!("service/src/lib.rs")
    )?;
    write!(
        &mut File::create(exesrc)?,
        "{}",
        include_str!("service/src/main.rs")
    )?;
    Ok(manifest)
}

async fn build_service_impl(
    manifest: &Path,
    target: &str,
    rustc_args: &[OsString],
) -> Result<Vec<PathBuf>, Error> {
    let mut command = tokio::process::Command::new(get_cargo());
    service_rustflags(&mut command);
    // The crate around the service is in a temporary directory: the
    // wrapper is told which, or cargo's hash of that path stays in.
    command.env(
        rustc_wrapper::GENERATED_CRATE,
        manifest.parent().expect("wrapper manifest directory"),
    );
    command
        .arg("rustc")
        .arg("--release")
        .arg("--target=wasm32-wasip1")
        .arg("--manifest-path")
        .arg(manifest)
        // Every generated wrapper has the same package/output name. Do not
        // inherit a shared CARGO_TARGET_DIR: parallel services could overwrite
        // another wrapper after normalization and before schema execution.
        .arg("--target-dir")
        .arg(manifest.parent().expect("wrapper manifest directory").join("target"))
        .arg("--message-format=json-diagnostic-rendered-ansi")
        .arg("--color=always")
        .arg(target)
        .arg("--")
        .args(rustc_args);

    let mut command = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;

    let stdout = tokio::io::BufReader::new(command.stdout.take().unwrap()).lines();
    let status = command.wait();
    let (status, files) = tokio::join!(status, get_wasm_files(stdout));

    let status = status?;
    if !status.success() {
        exit(status.code().unwrap());
    }

    files
}

async fn build_service(
    args: &Args,
    lib: &Path,
    output_file: &Path,
    schema_file: &Path,
    dep_dirs: &HashSet<PathBuf>,
) -> Result<(), Error> {
    // WHICH LIBRARY THE SERVICE WAS MADE FROM, not which file is newer.
    // Cargo keeps every build of a crate (one for each set of features
    // its dependencies were built with) and puts the one an invocation
    // asked for at `lib`, with the time it was first built. So a library
    // put back there is older than a service made from another build of
    // the same crate, and a comparison of times would keep that service.
    // The hash of the library the service was made from is written beside
    // the service when the service and its schema are complete; the
    // service is made again when that is not the hash of `lib` (or there
    // is none: a service made before this was recorded).
    let made_from = service_made_from_path(output_file);
    let lib_hash = {
        let lib = lib.to_owned();
        spawn_blocking(move || file_sha256(&lib)).await??
    };
    if output_file.exists()
        && schema_file.exists()
        && fs::read_to_string(&made_from).is_ok_and(|recorded| recorded.trim() == lib_hash)
    {
        return Ok(());
    }
    // (a run that stops below leaves no record: the service is made again)
    let _ = fs::remove_file(&made_from);
    pretty(
        "Creating",
        &format!(
            "service {}",
            output_file.file_name().unwrap().to_string_lossy()
        ),
    );
    let tmp_crate = tempfile::tempdir()?;

    let manifest = write_service_crate(tmp_crate.path())?;

    let mut rustc_args = Vec::new();
    rustc_args.push("--extern".into());
    let mut dep = OsString::from("service=");
    dep.push(lib);
    rustc_args.push(dep);
    for dir in dep_dirs {
        rustc_args.push("-L".into());
        let mut libpath = OsString::from("dependency=");
        libpath.push(dir);
        rustc_args.push(libpath);
    }
    let files = build_service_impl(&manifest, "--lib", &rustc_args).await?;
    assert!(files.len() == 1);
    let output_file_copy = output_file.to_owned();
    spawn_blocking(move || {
        process(
            &files[0],
            Some(SERVICE_POLYFILL),
            SERVICE_EXPORTS,
            &output_file_copy,
        )
    })
    .await??;
    let schema_gen = build_service_impl(&manifest, "--bins", &rustc_args).await?;
    assert!(schema_gen.len() == 1);
    let schema_gen_file = schema_gen[0].clone();
    spawn_blocking(move || process(&schema_gen_file, None, TESTER_EXPORTS, &schema_gen_file))
        .await??;

    // The schema is newer than the service once it exists, and is then not
    // generated again. Write it under another name until psitest has
    // succeeded: a run that fails, or cannot start, must not leave an empty
    // schema behind that every later build takes for the real one.
    let mut partial = schema_file.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let status = tokio::process::Command::new(&args.psitest)
        .arg(&schema_gen[0])
        .stdout(File::create(&partial)?)
        .status()
        .await;
    match status {
        Ok(status) if status.success() => {
            std::fs::rename(&partial, schema_file)?;
            fs::write(&made_from, format!("{lib_hash}\n"))
                .with_context(|| format!("Failed to write {}", made_from.display()))?;
            Ok(())
        }
        Ok(status) => {
            let _ = std::fs::remove_file(&partial);
            exit(status.code().unwrap_or(1));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            Err(e).with_context(|| format!("Failed to run {}", args.psitest.to_string_lossy()))
        }
    }
}

/// Where the hash of the library a service was made from is kept:
/// `<service>.wasm.from`, beside the service.
fn service_made_from_path(service: &Path) -> PathBuf {
    let mut name = service.as_os_str().to_owned();
    name.push(".from");
    PathBuf::from(name)
}

fn file_sha256(path: &Path) -> Result<String, Error> {
    use sha2::Digest;
    let mut file = File::open(path).with_context(|| format!("Failed to read {}", path.display()))?;
    let mut hasher = sha2::Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

#[derive(Clone)]
struct ServicePaths {
    service: PathBuf,
    schema: PathBuf,
}

type ServiceArtifacts = PackageArtifact<ServicePaths>;

async fn build(
    jobs: &AsyncJobServer,
    args: &Args,
    packages: &[&Package],
    extra: &[&PackageId],
) -> Result<Vec<ServiceArtifacts>, Error> {
    let mut command = tokio::process::Command::new(get_cargo());
    service_rustflags(&mut command);
    command
        .arg("build")
        .args(SERVICE_ARGS)
        .arg("--release")
        .arg("--target=wasm32-wasip1")
        .args(get_manifest_path(args))
        .args(get_target_dir(args))
        .arg("--message-format=json-diagnostic-rendered-ansi")
        .arg("--color=always")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for package in packages {
        command.arg("-p");
        command.arg(&package.name);
    }
    for package in extra {
        command.arg("-p");
        command.arg(&package.repr);
    }

    let files = wait_for_child(command.spawn()?, packages).await?;
    let mut result = Vec::new();

    let mut running = JobRunner::new(|| jobs.acquire());
    for f in &files.services {
        let name = &packages[f.package_index].name;
        let service = f.value.with_file_name(format!("{name}.wasm"));
        let schema = service.with_extension("schema.json");
        {
            let service = service.clone();
            let schema = schema.clone();
            let files = &files;
            running
                .push(async move {
                    build_service(args, &f.value, &service, &schema, &files.dep_dirs)
                        .await
                        .with_context(|| format!("Failed to build service {}", service.display()))
                })
                .await?;
        }
        result.push(ServiceArtifacts {
            value: ServicePaths { service, schema },
            package_index: f.package_index,
        });
    }

    running.wait().await?;

    Ok(result)
}

async fn build_plugins(args: &Args, packages: &[&Package]) -> Result<Vec<ArtifactFile>, Error> {
    // A package with no plugin builds none. (With no `-p` at all, cargo
    // would build every component of the workspace.)
    if packages.is_empty() {
        return Ok(Vec::new());
    }
    let mut command = tokio::process::Command::new(get_cargo());
    command
        .arg("component")
        .arg("build")
        .arg("--release")
        .arg("--target=wasm32-wasip1")
        .args(get_manifest_path(args))
        .args(get_target_dir(args))
        .arg("--message-format=json-render-diagnostics")
        .arg("--color=always")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for p in packages {
        command.arg("-p");
        command.arg(&p.name);
    }

    let mut command = command.spawn()?;
    let stdout = tokio::io::BufReader::new(command.stdout.take().unwrap()).lines();
    let stderr = tokio::io::BufReader::new(command.stderr.take().unwrap()).lines();
    let status = command.wait();
    let (status, files, _) = tokio::join!(
        status,
        get_plugin_files(packages, stdout),
        print_messages(stderr),
    );

    let status = status?;
    if !status.success() {
        exit(status.code().unwrap());
    }

    Ok(files?)
}

fn is_wasm32_wasi(dep: &DepKindInfo) -> bool {
    if let Some(platform) = &dep.target {
        if platform.matches("wasm32-wasip1", &[]) {
            true
        } else {
            false
        }
    } else {
        true
    }
}

fn is_test_dependency(dep: &NodeDep) -> bool {
    for kind in &dep.dep_kinds {
        if matches!(
            kind.kind,
            DependencyKind::Normal | DependencyKind::Development
        ) && is_wasm32_wasi(kind)
        {
            return true;
        }
    }
    false
}

fn is_normal_dependency(dep: &NodeDep) -> bool {
    for kind in &dep.dep_kinds {
        if matches!(kind.kind, DependencyKind::Normal) && is_wasm32_wasi(kind) {
            return true;
        }
    }
    false
}

struct PackageSet<'a> {
    packages: Vec<&'a PackageId>,
    visited: HashMap<&'a PackageId, usize>,
    metadata: &'a MetadataIndex<'a>,
}

impl<'a> PackageSet<'a> {
    fn new(metadata: &'a MetadataIndex) -> Self {
        PackageSet {
            packages: Vec::new(),
            visited: HashMap::new(),
            metadata,
        }
    }
    fn try_insert(&mut self, id: &'a PackageId) -> Result<bool, anyhow::Error> {
        if package::get_metadata(self.metadata.packages.get(id.repr.as_str()).unwrap())?
            .is_package()
        {
            if !self.visited.contains_key(id) {
                self.visited.insert(id, self.packages.len());
                self.packages.push(id);
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn resolve_dependencies(&mut self) -> Result<(), anyhow::Error> {
        for i in 0.. {
            if i == self.packages.len() {
                break;
            }
            let id = &self.packages[i];
            let node = self.metadata.resolved.get(&id.repr.as_str()).unwrap();
            for dep in &node.deps {
                if is_normal_dependency(dep) {
                    self.try_insert(&dep.pkg)?;
                }
            }
        }
        Ok(())
    }
    async fn build(&self, jobs: &AsyncJobServer, args: &Args) -> Result<Vec<PackageInfo>, Error> {
        pretty(
            "Packages",
            &self
                .packages
                .iter()
                .map(|item| {
                    self.metadata
                        .packages
                        .get(&item.repr.as_str())
                        .unwrap()
                        .name
                        .to_string()
                })
                .reduce(|acc, item| acc + ", " + &item)
                .unwrap_or_default(),
        );

        let mut index = Vec::new();

        index.extend(build_packages(jobs, args, self.metadata, &self.packages).await?);
        Ok(index)
    }
}

fn get_test_packages<'a>(
    metadata: &'a MetadataIndex,
    root: &str,
) -> Result<PackageSet<'a>, anyhow::Error> {
    let node = metadata.resolved.get(root).unwrap();
    let mut packages = PackageSet::new(metadata);
    let root = &metadata.packages.get(root).unwrap().id;
    packages.try_insert(root)?;
    // get packages that are dependencies and dev-dependencies of the root package
    for dep in &node.deps {
        if is_test_dependency(dep) {
            packages.try_insert(&dep.pkg)?;
        }
    }
    packages.resolve_dependencies()?;
    Ok(packages)
}

async fn test(
    jobs: &AsyncJobServer,
    args: &Args,
    opts: &TestCommand,
    metadata: &MetadataIndex<'_>,
) -> Result<(), Error> {
    let mut test_packages: Vec<(&Package, PackageSet)> = Vec::new();
    if args.package.is_empty() {
        for id in &*metadata.metadata.workspace_default_members {
            let p = metadata.packages.get(id.repr.as_str()).unwrap();
            test_packages.push((*p, get_test_packages(metadata, &id.repr)?));
        }
    } else {
        for package in &args.package {
            let p = &metadata
                .metadata
                .packages
                .iter()
                .find(|p| &p.name == package)
                .ok_or_else(|| anyhow!("Could not find package {}", package))?;
            test_packages.push((*p, get_test_packages(metadata, &p.id.repr)?));
        }
    }

    let target_dir = args.target_dir.as_ref().map_or_else(
        || metadata.metadata.target_directory.as_std_path(),
        |p| p.as_path(),
    );
    let out_dir = target_dir.join("wasm32-wasip1/release/packages");
    let mut test_info = Vec::new();
    pretty("Packages", "building dependencies...");
    let mut all_dependencies = PackageSet::new(metadata);
    for (_, deps) in &test_packages {
        for package in &deps.packages {
            all_dependencies.try_insert(*package).unwrap();
        }
    }
    let info = all_dependencies.build(jobs, args).await?;

    for (package, deps) in test_packages {
        let mut index = Vec::new();
        for p in &deps.packages {
            index.push(info[all_dependencies.visited[*p]].clone());
        }

        // Write a package index specific to the crate
        let index_file = out_dir.join(package.name.clone() + "-index.json");
        std::fs::write(&index_file, psio::to_ijson(&index))?;
        test_info.push((package, index_file));
    }

    let mut index_files = Vec::new();
    let mut packages = Vec::new();

    let mut command = tokio::process::Command::new(get_cargo());
    service_rustflags(&mut command);
    command
        .arg("build")
        .arg("--tests")
        .arg("--release")
        .arg("--target=wasm32-wasip1")
        .args(get_manifest_path(args))
        .args(get_target_dir(args))
        .arg("--message-format=json-diagnostic-rendered-ansi")
        .arg("--color=always")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    pretty("Test", "building unit tests...");
    for (package, index_file) in test_info {
        let name = &package.name;

        index_files.push(index_file.canonicalize()?.into_os_string());
        packages.push(package);
        command.args(["-p", name.as_str()]);
    }

    let files = wait_for_child(command.spawn()?, &packages).await?;

    let mut running = JobRunner::new(|| jobs.acquire());

    for test in files.tests {
        let index_files = &index_files;

        running
            .push(async move {
                let p = test.value.with_extension("polyfilled.wasm");
                if test.value.is_newer_than(&p)? {
                    pretty_path("Reoptimizing", &p);
                    let src = test.value;
                    let dst = p.clone();
                    spawn_blocking(move || process(&src, None, TESTER_EXPORTS, &dst)).await??;
                }
                pretty_path("Running", &p);
                let mut command = tokio::process::Command::new(&args.psitest);
                command.env(
                    "CARGO_PSIBASE_PACKAGE_PATH",
                    &index_files[test.package_index],
                );
                command.arg(p);
                command.arg("--nocapture");
                if let Some(ref filter) = opts.test_filter {
                    command.arg(filter);
                }
                let msg = format!("Failed running: {:?}", command);
                if !command.status().await.context(msg.clone())?.success() {
                    return Err(anyhow! {msg});
                }
                Ok(())
            })
            .await?
    }

    running.wait().await?;
    Ok(())
}

async fn install(
    jobs: &AsyncJobServer,
    args: &Args,
    opts: &InstallCommand,
    metadata: &MetadataIndex<'_>,
) -> Result<(), Error> {
    let mut packages = PackageSet::new(metadata);
    if args.package.is_empty() {
        for id in &*metadata.metadata.workspace_default_members {
            packages.try_insert(id)?;
        }
    } else {
        for package in &args.package {
            let id = &metadata
                .metadata
                .packages
                .iter()
                .find(|p| &p.name == package)
                .ok_or_else(|| anyhow!("Could not find package {}", package))?
                .id;
            if !packages.try_insert(id)? {
                Err(anyhow!("{} is not a psibase package", package))?
            }
        }
    }
    packages.resolve_dependencies()?;
    let index = packages.build(jobs, args).await?;

    let mut command = std::process::Command::new(&args.psibase);

    command.arg("install");
    for key in &opts.sig_args.sign {
        command.args(["--sign", key]);
    }
    if let Some(proposer) = &opts.sig_args.proposer {
        command.args(["--proposer", &proposer.to_string()]);
    }
    if let Some(api) = &opts.api {
        command.args(["--api", api.as_str()]);
    }
    if let Some(sender) = &opts.sender {
        command.args(["--sender", &sender.to_string()]);
    }

    if opts.reinstall {
        command.args(["--reinstall"]);
    }

    if opts.yes {
        command.args(["--yes"]);
    }

    if let Some(compression_level) = opts.compression_level {
        command.args(["--compression-level", &compression_level.to_string()]);
    }

    // Get package files
    let out_dir = get_package_dir(args, metadata);
    for info in index {
        command.arg(out_dir.join(&info.file));
    }

    let msg = format!("Failed running: {:?}", command);
    if !command.status().context(msg.clone())?.success() {
        Err(anyhow! {msg})?;
    }
    Ok(())
}

#[tokio::main]
async fn main2(jclient: jobserver::FromEnv) -> Result<(), Error> {
    let mut is_cargo_subcommand = false;
    if let Some(arg) = env::args().nth(1) {
        is_cargo_subcommand = arg == "psibase";
    }
    let args = if is_cargo_subcommand {
        match CargoSubcommandArgs::parse().command {
            PsibaseCommand::Psibase(args) => args,
        }
    } else {
        Args::parse()
    };

    let jobs = AsyncJobServer::new(jclient, args.jobs)?;

    let metadata = get_metadata(&args)?;
    check_psibase_version(&metadata);
    note_build_packages(
        &metadata,
        args.target_dir
            .as_deref()
            .unwrap_or(metadata.target_directory.as_std_path()),
    )?;

    match &args.command {
        Command::Build {} => {
            if args.package.is_empty() {
                let index = MetadataIndex::new(&metadata);
                for id in &*metadata.workspace_default_members {
                    let package = *index.packages.get(id.repr.as_str()).unwrap();
                    build(&jobs, &args, &[package], &[]).await?;
                }
            } else {
                for package in &args.package {
                    let p = metadata
                        .packages
                        .iter()
                        .find(|p| &p.name == package)
                        .ok_or_else(|| anyhow!("Could not find package {}", package))?;
                    build(&jobs, &args, &[p], &[]).await?;
                }
            }
            pretty("Done", "");
        }
        Command::Package {} => {
            let index = MetadataIndex::new(&metadata);
            let mut ids = Vec::new();
            if args.package.is_empty() {
                for id in &*metadata.workspace_default_members {
                    let package = index.packages.get(id.repr.as_str()).unwrap();
                    if package::get_metadata(package)?.is_package() {
                        ids.push(id);
                    }
                }
            } else {
                for package in &args.package {
                    ids.push(
                        &metadata
                            .packages
                            .iter()
                            .find(|p| &p.name == package)
                            .ok_or_else(|| anyhow!("Could not find package {}", package))?
                            .id,
                    );
                }
            }
            build_packages(&jobs, &args, &index, &ids).await?;
            pretty("Done", "");
        }
        Command::Test(opts) => {
            test(&jobs, &args, opts, &MetadataIndex::new(&metadata)).await?;
            pretty("Done", "All tests passed");
        }
        Command::Install(opts) => {
            install(&jobs, &args, opts, &MetadataIndex::new(&metadata)).await?;
        }
    };

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_linked_binaryen_is_the_version_of_record() {
        // If this fails the `wasm-opt` dependency moved: decide whether
        // the version of record moves with it.
        assert_eq!(LINKED_BINARYEN, BINARYEN_VERSION_OF_RECORD);
        check_binaryen_version(LINKED_BINARYEN).unwrap();
    }

    #[test]
    fn another_binaryen_is_refused_and_both_versions_are_named() {
        let refusal = check_binaryen_version("134").unwrap_err().to_string();
        assert!(refusal.contains("version 134"), "{refusal}");
        assert!(refusal.contains("version of record is 133"), "{refusal}");
    }

    #[test]
    fn the_more_specific_prefix_is_remapped_last() {
        let flat = |list: Vec<(PathBuf, String)>| -> Vec<(String, String)> {
            list.into_iter()
                .map(|(from, to)| (from.to_string_lossy().into_owned(), to))
                .collect()
        };
        let pair = |from: &str, to: &str| (from.to_string(), to.to_string());
        let outside = [(PathBuf::from("/home/u/src/psibase/rust/psibase"), "psibase-0.29.0".to_string())];
        // The usual: a workspace somewhere under the home directory.
        assert_eq!(
            flat(remap_list(
                Some(Path::new("/home/u/.cargo")),
                Path::new("/home/u/src/app"),
                &outside
            )),
            [
                pair("/home/u/.cargo", "/cargo"),
                pair("/home/u/src/app", "."),
                pair("/home/u/src/psibase/rust/psibase", "psibase-0.29.0"),
            ]
        );
        // A workspace that IS the home directory (or `/`): cargo's home
        // is inside it and is still `/cargo`, not `./.cargo`.
        for workspace in ["/home/u", "/"] {
            let list = flat(remap_list(
                Some(Path::new("/home/u/.cargo")),
                Path::new(workspace),
                &outside,
            ));
            assert_eq!(list[0], pair(workspace, "."));
            assert_eq!(list[1], pair("/home/u/.cargo", "/cargo"));
        }
        // A tree that holds its own cargo home, and an outside package
        // that is above the workspace.
        let list = flat(remap_list(
            Some(Path::new("/src/tree/app/.cargo-home")),
            Path::new("/src/tree/app"),
            &[(PathBuf::from("/src/tree"), "sdk-1.0.0".to_string())],
        ));
        assert_eq!(
            list,
            [
                pair("/src/tree", "sdk-1.0.0"),
                pair("/src/tree/app", "."),
                pair("/src/tree/app/.cargo-home", "/cargo"),
            ]
        );
    }
}

fn main() -> ExitCode {
    // Started by cargo as its rustc wrapper (`rustc_wrapper`): there is no
    // command line of this program to read, only the compiler's.
    let args: Vec<OsString> = env::args_os().collect();
    if rustc_wrapper::is_wrapper_call(&args) {
        rustc_wrapper::run(&args[1..]);
    }
    if let Err(e) = main2(unsafe { jobserver::Client::from_env_ext(false) }) {
        println!("{:}: {:?}", style("error").bold().red(), e);
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
