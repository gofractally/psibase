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
use psibase::{AccountNumber, GeneratedInterface, ModuleInterface, PackageIndexEntry};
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
    let release = text
        .lines()
        .find_map(|line| line.strip_prefix("release: "))?;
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
/// compiler known to generate it correctly, and with this program as the
/// rustc wrapper, which gives every crate of the build a `-C metadata`
/// that does not depend on where it is or on the machine, and remaps the
/// paths rustc writes into a module (`rustc_wrapper`). Cargo reads
/// RUSTFLAGS in preference to the per-target variable, so the flags go
/// wherever the caller's own flags already are.
///
/// No flag set here holds a path: cargo keeps what it built under the
/// flags it was built with, so flags that differ between two workspaces
/// make them build each other's crates again in a shared target directory.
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
    command.env(variable, flags);
    if let Err(e) = rustc_wrapper::wrap_service_build(command, package_table()) {
        println!(
            "{:}: cannot set cargo-psibase as the rustc wrapper: {e}",
            style("error").bold().red()
        );
        exit(1);
    }
}

/// What goes into the table of the build's packages for the rustc wrapper
/// (`rustc_wrapper::write_package_table`), from `cargo metadata`. Noted
/// once, when the workspace is known; nothing is written then.
struct PackageTableInputs {
    target_dir: PathBuf,
    workspace_root: PathBuf,
    packages: Vec<(String, PathBuf)>,
    /// Packages that could not be identified as they should be
    /// (`missing_checksum_notice`): said with the other notices.
    notices: Vec<String>,
}

impl PackageTableInputs {
    fn write(&self) -> Result<PathBuf, Error> {
        rustc_wrapper::write_package_table(&self.target_dir, &self.workspace_root, &self.packages)
            .with_context(|| {
                format!(
                    "Failed to write the table of packages in the target directory {}",
                    self.target_dir.display()
                )
            })
    }
}

static PACKAGE_TABLE_INPUTS: std::sync::OnceLock<PackageTableInputs> = std::sync::OnceLock::new();

/// The table itself: written into the target directory by the first cargo
/// call that builds services (`package_table`), and by nothing else, so
/// that a command or a run that builds nothing writes nothing there.
static PACKAGE_TABLE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// No directory above the workspace is looked at or named: the common
/// top of the workspace and its outside packages can be a directory a
/// machine named (two clones side by side in `~/src`), or the home
/// directory, or `/`. A path package outside the workspace is known by
/// its name and version alone, a path package inside by its place in the
/// workspace. So a checkout, an archive without a `.git`, and a service
/// in a repository of its own beside the SDK all give the same names.
fn package_table_inputs(metadata: &Metadata, target_dir: &Path) -> PackageTableInputs {
    let workspace_root = metadata.workspace_root.as_std_path();
    // A package from a source on this machine (a local registry) is known
    // by its checksum, which only the lock file has.
    let local_source = |package: &Package| {
        package
            .source
            .as_ref()
            .is_some_and(|source| source.repr.contains("+file:"))
    };
    let checksums = if metadata.packages.iter().any(local_source) {
        fs::read_to_string(workspace_root.join("Cargo.lock"))
            .map(|lock| lock_checksums(&lock))
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    let mut packages = Vec::new();
    let mut notices = Vec::new();
    for package in &metadata.packages {
        let Some(dir) = package.manifest_path.parent().map(|dir| dir.as_std_path()) else {
            continue;
        };
        let source = package.source.as_ref().map(|source| source.repr.as_str());
        let checksum = source.and_then(|source| {
            checksums.get(&(
                package.name.to_string(),
                package.version.to_string(),
                source.to_string(),
            ))
        });
        let checksum = checksum.map(|checksum| checksum.as_str());
        notices.extend(missing_checksum_notice(
            &package.name,
            &package.version.to_string(),
            source,
            checksum,
            &workspace_root.join("Cargo.lock"),
        ));
        let identity = rustc_wrapper::package_identity(workspace_root, dir, source, checksum);
        packages.push((identity, dir.to_path_buf()));
    }
    PackageTableInputs {
        target_dir: target_dir.to_path_buf(),
        workspace_root: workspace_root.to_path_buf(),
        packages,
        notices,
    }
}

/// A package from a registry on this machine (`registry+file:///...`) is
/// identified by its checksum in place of the registry's path
/// (`rustc_wrapper::package_identity`). With no checksum to be had (no
/// lock file, one that cannot be read, or one without the package) nothing
/// in the crate's key says what its contents are: that is a notice like
/// the wrapper's, an error under the strict variable, and not an empty
/// field that nobody sees. (A repository on this machine has its commit.)
fn missing_checksum_notice(
    name: &str,
    version: &str,
    source: Option<&str>,
    checksum: Option<&str>,
    lock: &Path,
) -> Option<String> {
    let (kind, address) = source?.split_once('+')?;
    if !address.starts_with("file:") || kind == "git" || checksum.is_some() {
        return None;
    }
    Some(format!(
        "cargo-psibase: NOT REPRODUCIBLE: `{name}` {version} comes from a registry on this \
         machine, and {} has no checksum for it (the lock file is missing, cannot be read, or \
         does not hold the package): its `-C metadata` says nothing of its contents",
        lock.display()
    ))
}

/// The checksums of a lock file, by name, version and source.
fn lock_checksums(lock: &str) -> HashMap<(String, String, String), String> {
    let mut checksums = HashMap::new();
    let Ok(lock) = lock.parse::<toml::Table>() else {
        return checksums;
    };
    for package in lock
        .get("package")
        .and_then(|packages| packages.as_array())
        .into_iter()
        .flatten()
    {
        let field = |name: &str| package.get(name).and_then(|value| value.as_str());
        if let (Some(name), Some(version), Some(source), Some(checksum)) = (
            field("name"),
            field("version"),
            field("source"),
            field("checksum"),
        ) {
            checksums.insert(
                (name.to_string(), version.to_string(), source.to_string()),
                checksum.to_string(),
            );
        }
    }
    checksums
}

/// The table's file, written when it is first asked for. A target
/// directory that cannot be written to ends the run here, with the reason:
/// the build that asked could not have written its output either.
fn package_table() -> Option<&'static Path> {
    let inputs = PACKAGE_TABLE_INPUTS.get()?;
    Some(PACKAGE_TABLE.get_or_init(|| match inputs.write() {
        Ok(table) => table,
        Err(e) => {
            println!("{:}: {:?}", style("error").bold().red(), e);
            exit_with_notices(1)
        }
    }))
}

/// What the rustc wrapper left beside the crates this run's builds used:
/// each is a crate that could not be given a path-free `-C metadata`
/// (`rustc_wrapper`). Gathered from every artifact cargo reports, compiled
/// in this run or found up to date, and printed when the run ends
/// (`settle_notices`): cargo shows what a compiler printed only when it
/// runs the compiler.
static NOTICES: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

fn gather_notices(artifact: &cargo_metadata::Artifact) {
    let notices =
        rustc_wrapper::notices_beside(artifact.filenames.iter().map(|file| file.as_std_path()));
    if !notices.is_empty() {
        NOTICES.lock().unwrap().extend(notices);
    }
}

/// The output directories of the build scripts cargo reported in this run
/// (run, or found up to date): a crate that a build script's own cargo
/// compiled is this run's when it is inside one of them
/// (`rustc_wrapper::nested_notices`).
static BUILD_SCRIPT_OUT_DIRS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn note_build_script(script: &cargo_metadata::BuildScript) {
    BUILD_SCRIPT_OUT_DIRS
        .lock()
        .unwrap()
        .push(script.out_dir.clone().into_std_path_buf());
}

/// What `settle_notices` does with the notices, by whether the strict
/// variable is set: said as warnings and the run goes on, or said as
/// errors and the run is to fail.
fn notices_outcome(
    notices: &std::collections::BTreeSet<String>,
    strict: bool,
) -> Result<(), String> {
    if strict && !notices.is_empty() {
        return Err(format!(
            "{} is set and the build uses {} that cargo-psibase could not make reproducible \
             (above). A crate cargo found up to date counts as one that was compiled: remove \
             the cause and build it again",
            rustc_wrapper::STRICT,
            if notices.len() == 1 {
                "a crate"
            } else {
                "crates"
            },
        ));
    }
    Ok(())
}

/// Prints the notices gathered so far, once each, with those of the crates
/// a build script's own cargo compiled, which are in no artifact this
/// program is told of (kept in the target directory, and read whether or
/// not this run wrote a table there). Called after every cargo run that
/// passed and at the end of every run, however it ends.
///
/// Under the strict variable a notice is an error wherever it comes from:
/// the wrapper refuses a crate only when it is COMPILED, the variable is
/// not something cargo rebuilds for, and so a crate left unreproducible by
/// an earlier build without the variable would be used by a strict build
/// that compiles nothing. `Err` then; the caller ends the run.
fn settle_notices() -> Result<(), ()> {
    let mut notices = std::mem::take(&mut *NOTICES.lock().unwrap());
    if let Some(inputs) = PACKAGE_TABLE_INPUTS.get() {
        notices.extend(rustc_wrapper::nested_notices(
            &inputs.target_dir,
            &BUILD_SCRIPT_OUT_DIRS.lock().unwrap(),
        ));
    }
    let outcome = notices_outcome(&notices, env::var_os(rustc_wrapper::STRICT).is_some());
    let label = if outcome.is_ok() {
        style("warning").bold().yellow()
    } else {
        style("error").bold().red()
    };
    for notice in &notices {
        println!("{}: {}", label, notice);
    }
    outcome.map_err(|why| println!("{}: {}", style("error").bold().red(), why))
}

/// After a cargo run that passed: the run ends here if what it used is
/// refused.
fn refuse_notices_if_strict() {
    if settle_notices().is_err() {
        exit(1)
    }
}

/// Ends the run after a failed build, with what there is to say.
fn exit_with_notices(code: i32) -> ! {
    let _ = settle_notices();
    exit(code)
}

const SERVICE_POLYFILL: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/service_wasi_polyfill.wasm"));

// (the exports of doc/consensus/host-api.json)
const SERVICE_EXPORTS: &[&str] = &[
    "psibase_alloc",
    "start",
    "called",
    "serve",
    "processTransaction",
    "recv",
    "close",
];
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

    /// An account a signing key is a key of, besides the sender
    /// (`psibase`'s `--key-of`; may be given more than once). For a key it
    /// holds its record decides, before the senders'. Records of
    /// auth-multi (a shared account's member keys) are not read.
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    key_of: Vec<AccountNumber>,

    /// Stages transactions instead of executing them immediately
    #[clap(long, value_name = "ACCOUNT")]
    #[arg(value_parser = AccountNumber::from_exact)]
    proposer: Option<AccountNumber>,
}

impl SigArgs {
    /// These options as `psibase` takes them. `psibase` forms and signs
    /// the transactions; this program signs nothing, and gives on what it
    /// was given.
    fn for_psibase(&self) -> Vec<String> {
        let mut options = Vec::new();
        for key in &self.sign {
            options.extend(["--sign".to_string(), key.clone()]);
        }
        for account in &self.key_of {
            options.extend(["--key-of".to_string(), account.to_string()]);
        }
        if let Some(proposer) = &self.proposer {
            options.extend(["--proposer".to_string(), proposer.to_string()]);
        }
        options
    }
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

    /// Build the tests and everything they need, and run none of them.
    /// What was built is written beside the package index, one file for
    /// each package, for `--run-only`.
    #[clap(long, conflicts_with = "run_only")]
    no_run: bool,

    /// Run the tests an earlier `test --no-run` built. Builds nothing,
    /// starts no cargo and writes nothing in the target directory, so
    /// any number of these may run at once. Needs `--target-dir` and
    /// `-p`. It cannot know whether the sources changed since the
    /// build: whoever calls it runs `--no-run` first.
    #[clap(long)]
    run_only: bool,
}

/// What `test --no-run` leaves for `test --run-only`, for one package:
/// `<target-dir>/wasm32-wasip1/release/packages/<package>-tests.json`.
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
struct BuiltTests {
    /// The package index the tests are given (CARGO_PSIBASE_PACKAGE_PATH).
    index: PathBuf,
    /// The test modules, ready for psitest.
    tests: Vec<PathBuf>,
}

fn packages_dir(target_dir: &Path) -> PathBuf {
    target_dir.join("wasm32-wasip1/release/packages")
}

fn built_tests_file(out_dir: &Path, package: &str) -> PathBuf {
    out_dir.join(format!("{package}-tests.json"))
}

/// Writes the package index of `package`'s tests, `<package>-index.json`
/// in `out_dir` ([`packages_dir`]): the packages its tests may boot, as
/// `index` (JSON). Returns the file.
///
/// The directory is made here. Otherwise only the packing of a package
/// makes it, and a crate that is no package and depends on none has had
/// nothing packed when its index is written.
fn write_package_index(out_dir: &Path, package: &str, index: &str) -> Result<PathBuf, Error> {
    fs::create_dir_all(out_dir)
        .with_context(|| format!("Failed to create {}", out_dir.display()))?;
    let file = out_dir.join(format!("{package}-index.json"));
    fs::write(&file, index).with_context(|| format!("Failed to write {}", file.display()))?;
    Ok(file)
}

fn write_built_tests(out_dir: &Path, package: &str, built: &BuiltTests) -> Result<(), Error> {
    let file = built_tests_file(out_dir, package);
    fs::write(&file, serde_json::to_vec_pretty(built)?)
        .with_context(|| format!("Failed to write {}", file.display()))
}

/// The tests `--no-run` built for `package`. A list that is missing, or
/// names a file that is not there, is an error: a run that found nothing
/// to run must not pass.
fn read_built_tests(out_dir: &Path, package: &str) -> Result<BuiltTests, Error> {
    let file = built_tests_file(out_dir, package);
    let text = fs::read(&file).with_context(|| {
        format!(
            "{} is not there: `test --run-only` runs what `test --no-run -p {package}` built",
            file.display()
        )
    })?;
    let built: BuiltTests = serde_json::from_slice(&text)
        .with_context(|| format!("{} is not a list of built tests", file.display()))?;
    for module in built.tests.iter().chain([&built.index]) {
        if !module.is_file() {
            return Err(anyhow!(
                "{} names {}, which is not there: build again with `test --no-run`",
                file.display(),
                module.display()
            ));
        }
    }
    Ok(built)
}

/// One test module under psitest. The module keeps the code of the
/// modules it boots and installs in a folder under `target_dir`, from one
/// run to the next: it can neither make the folder nor reach one that is
/// not named from the root.
async fn run_test_module(
    args: &Args,
    opts: &TestCommand,
    module: &Path,
    index: &OsStr,
    target_dir: &Path,
) -> Result<(), Error> {
    pretty_path("Running", module);
    let mut command = tokio::process::Command::new(&args.psitest);
    command.env("CARGO_PSIBASE_PACKAGE_PATH", index);
    let code_store = target_dir.join("psibase-code-store");
    match std::fs::create_dir_all(&code_store).and_then(|()| std::fs::canonicalize(&code_store)) {
        Ok(folder) => command.env("CARGO_PSIBASE_CODE_STORE", folder),
        Err(_) => command.env_remove("CARGO_PSIBASE_CODE_STORE"),
    };
    command.arg(module);
    command.arg("--nocapture");
    if let Some(ref filter) = opts.test_filter {
        command.arg(filter);
    }
    let msg = format!("Failed running: {:?}", command);
    if !command.status().await.context(msg.clone())?.success() {
        return Err(anyhow! {msg});
    }
    Ok(())
}

/// `test --run-only`.
async fn run_built_tests(
    jobs: &AsyncJobServer,
    args: &Args,
    opts: &TestCommand,
) -> Result<(), Error> {
    let target_dir = args
        .target_dir
        .as_ref()
        .ok_or_else(|| anyhow!("test --run-only needs --target-dir"))?;
    if args.package.is_empty() {
        return Err(anyhow!("test --run-only needs -p <package>"));
    }
    let out_dir = packages_dir(target_dir);
    let mut built = Vec::new();
    for package in &args.package {
        built.push(read_built_tests(&out_dir, package)?);
    }
    let mut running = JobRunner::new(|| jobs.acquire());
    for package in &built {
        for module in &package.tests {
            running
                .push(async move {
                    run_test_module(args, opts, module, package.index.as_os_str(), target_dir).await
                })
                .await?
        }
    }
    running.wait().await?;
    Ok(())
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

    /// Compress the files of a site folder in place, as `package` carries
    /// a site kept in Files: each file that Brotli makes at least 5%
    /// smaller becomes `<name>.br` (psibase::files_format::compress, the
    /// one rule). For a packer that is not this program (the CMake
    /// `SITE` rule). No Cargo project is read.
    CompressSite {
        /// The folder: `site/<account>` of a package being put together
        dir: PathBuf,
    },

    /// Build a plain wasm module that is not a service (a signer module, a
    /// client plugin): `cargo build --release --target <TARGET>` with the
    /// packages named by `-p`, run as a service build is, so that the
    /// module's bytes do not depend on the directory or the machine it is
    /// built on. A crate that cannot be built that way fails the build.
    Module {
        /// The target the module is built for
        #[clap(long, value_name = "TRIPLE", default_value = "wasm32-unknown-unknown")]
        target: String,

        /// More arguments for `cargo build`
        #[clap(last = true, value_name = "CARGO_ARGS")]
        cargo_args: Vec<OsString>,
    },
}

/// `module`: see `Command::Module`.
async fn build_module(args: &Args, target: &str, cargo_args: &[OsString]) -> Result<(), Error> {
    let mut command = tokio::process::Command::new(get_cargo());
    // As for a service (`service_rustflags`): cargo must build a crate
    // again when the rule for its value changes, and it reads RUSTFLAGS in
    // preference to the per-target variable.
    let target_variable = format!(
        "CARGO_TARGET_{}_RUSTFLAGS",
        target.to_uppercase().replace(['-', '.'], "_")
    );
    let variable = if env::var_os("RUSTFLAGS").is_some() {
        "RUSTFLAGS".to_string()
    } else {
        target_variable
    };
    let mut flags = env::var(&variable).unwrap_or_default();
    if !flags.is_empty() {
        flags.push(' ');
    }
    flags.push_str("--cfg=");
    flags.push_str(rustc_wrapper::KEY_VERSION);
    command.env(&variable, flags);
    rustc_wrapper::wrap_module_build(&mut command, package_table(), target)
        .context("cannot set cargo-psibase as the rustc wrapper")?;
    // What is published must be the same everywhere, or not built.
    command.env(rustc_wrapper::STRICT, "1");
    command
        .arg("build")
        .arg("--release")
        .arg(format!("--target={target}"))
        .args(get_manifest_path(args))
        .args(get_target_dir(args));
    for package in &args.package {
        command.arg("-p").arg(package);
    }
    command.args(cargo_args);
    let status = command.status().await?;
    if !status.success() {
        exit_with_notices(status.code().unwrap_or(1));
    }
    if settle_notices().is_err() {
        exit(1);
    }
    Ok(())
}

/// `compress-site`: every file under `dir`, by the rule `package` uses.
/// The file is replaced, never written through: a packer may have put it
/// there as a hard link to its source.
fn compress_site(top: &Path, dir: &Path) -> Result<(u64, u64, u32), Error> {
    use psibase::files_format::{compress, BR_ENDING};
    let (mut before, mut after, mut files) = (0u64, 0u64, 0u32);
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            let (b, a, f) = compress_site(top, &path)?;
            (before, after, files) = (before + b, after + a, files + f);
            continue;
        }
        let name = format!("/{}", path.strip_prefix(top)?.to_string_lossy());
        let bytes = std::fs::read(&path)?;
        before += bytes.len() as u64;
        match compress::stored_form(&name, &bytes, compress::BEST) {
            Some(compressed) => {
                after += compressed.len() as u64;
                files += 1;
                let mut stored = path.clone().into_os_string();
                stored.push(BR_ENDING);
                std::fs::remove_file(&path)?;
                std::fs::write(stored, compressed)?;
            }
            None => after += bytes.len() as u64,
        }
    }
    Ok((before, after, files))
}

/// Every file under `dir`, as the site names it (`/a/b.html`).
fn site_names(top: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), Error> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            site_names(top, &path, out)?;
        } else {
            out.push(format!("/{}", path.strip_prefix(top)?.to_string_lossy()));
        }
    }
    Ok(())
}

/// A policy for a path that is no file of the site (`_csp-paths`): the
/// site is not packed. This is the step every CMake `SITE` package passes
/// through, so a package with such a key cannot be produced there either.
fn refuse_csp_paths_naming_nothing(dir: &Path) -> Result<(), Error> {
    let paths = dir.join("_csp-paths");
    if !paths.is_file() {
        return Ok(());
    }
    let mut names = Vec::new();
    site_names(dir, dir, &mut names)?;
    let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    if let Some(key) = psibase::csp_path_naming_nothing(&std::fs::read(&paths)?, &names) {
        return Err(anyhow!(
            "{} gives a policy to {key}, which is no file of the site in {}. A page that was renamed would be served under the site's general policy instead of its own.",
            paths.display(),
            dir.display()
        ));
    }
    Ok(())
}

/// A `_routes` the node would not use (it is used whole or not at all:
/// packages/user/Ipfs/SITES.md): the site is not packed. This is the step
/// every CMake `SITE` package passes through, as for `_csp-paths` above.
/// The verdict is the node's own reader's (`psibase::routes_not_used`).
fn refuse_routes_not_used(dir: &Path) -> Result<(), Error> {
    let routes = dir.join("_routes");
    if !routes.is_file() {
        return Ok(());
    }
    if let Some(why) = psibase::routes_not_used(&std::fs::read(&routes)?) {
        return Err(anyhow!(
            "{} would give the site in {} no routes at all (the node uses the file whole or not at all): {why}.",
            routes.display(),
            dir.display()
        ));
    }
    Ok(())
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
    only_sections: Option<&[&str]>,
    output_file: &Path,
) -> Result<(), Error> {
    let code = &read(filename).with_context(|| format!("Failed to read {}", filename.display()))?;

    let debug_build = false;
    let mut config = walrus::ModuleConfig::new();
    config.generate_name_section(debug_build);
    config.generate_producers_section(false);
    let mut dest_module = config.parse(code)?;

    let kept = only_sections.map(|names| take_sections(&mut dest_module, names));

    if let Some(polyfill) = polyfill {
        let polyfill_source_module = config.parse(polyfill)?;
        link_module(&polyfill_source_module, &mut dest_module)?;
    }
    bind_env(&mut dest_module)?;

    strip(&mut dest_module, exports)?;

    optimize(&mut dest_module)?;

    if let Some(kept) = kept {
        remove_custom_sections(&mut dest_module);
        for section in kept {
            dest_module.customs.add(section);
        }
    }

    write(output_file, dest_module.emit_wasm())
        .with_context(|| format!("Failed to write {}", output_file.display()))?;

    Ok(())
}

fn take_sections(module: &mut Module, names: &[&str]) -> Vec<walrus::RawCustomSection> {
    let mut taken = Vec::new();
    for name in names {
        while let Some(section) = module.customs.remove_raw(name) {
            taken.push(section);
        }
    }
    taken
}

fn remove_custom_sections(module: &mut Module) {
    let ids: Vec<_> = module.customs.iter().map(|(id, _)| id).collect();
    for id in ids {
        module.customs.delete(id);
    }
}

fn custom_section_names(module: &[u8]) -> Result<Vec<String>, Error> {
    let mut names = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(module) {
        if let wasmparser::Payload::CustomSection(section) = payload? {
            names.push(section.name().to_string());
        }
    }
    Ok(names)
}

fn carried_interface(
    module: &[u8],
    printed: &GeneratedInterface,
    service: &str,
) -> Result<ModuleInterface, Error> {
    let refuse = |why: String| {
        anyhow!("The module of the service {service} does not carry its interface: {why}")
    };
    let interface =
        ModuleInterface::from_module(module).map_err(|error| refuse(error.to_string()))?;
    let wanted = printed.sections();
    for (name, bytes) in &wanted {
        let carried = ModuleInterface::section_of(module, name)
            .map_err(|error| refuse(error.to_string()))?
            .ok_or_else(|| refuse(format!("the module has no custom section named {name}")))?;
        if psio::wasm_section::unframed(carried).ok() != Some(*bytes) {
            return Err(refuse(format!(
                "its {name} section does not hold the bytes its schema generator printed"
            )));
        }
    }
    let wanted: Vec<_> = wanted.iter().map(|(name, _)| *name).collect();
    let names = custom_section_names(module)?;
    if names != wanted {
        return Err(refuse(format!(
            "it has the custom sections {names:?} where {wanted:?} alone are to be"
        )));
    }
    Ok(interface)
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
            Message::BuildScriptExecuted(script) => note_build_script(&script),
            Message::CompilerArtifact(artifact) => {
                gather_notices(&artifact);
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
            Message::BuildScriptExecuted(script) => note_build_script(&script),
            Message::CompilerArtifact(artifact) => {
                gather_notices(&artifact);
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
        exit_with_notices(status.code().unwrap_or(1));
    }
    refuse_notices_if_strict();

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

/// The cargo that compiles the crate around a service (`manifest`, in a
/// temporary directory made for that one service): its library, which is
/// the module (`--lib`), or the program that writes the schema (`--bins`).
fn generated_crate_cargo(
    manifest: &Path,
    target: &str,
    rustc_args: &[OsString],
) -> tokio::process::Command {
    let own = manifest.parent().expect("wrapper manifest directory");
    let mut command = tokio::process::Command::new(get_cargo());
    service_rustflags(&mut command);
    // The crate around the service is in a temporary directory: the
    // wrapper is told which, or cargo's hash of that path stays in.
    command.env(rustc_wrapper::GENERATED_CRATE, own);
    // All that cargo compiles of this crate stays in its own directory. A
    // build directory that the environment or a settings file of cargo
    // names (CARGO_BUILD_BUILD_DIR, `build.build-dir`) is shared by many
    // builds: this crate's path is another one every time, so each build
    // would leave an entry there that no later one takes, and would wait
    // for that directory's lock.
    command.env("CARGO_BUILD_BUILD_DIR", own.join("target"));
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
        .arg(own.join("target"))
        .arg("--message-format=json-diagnostic-rendered-ansi")
        .arg("--color=always")
        .arg(target)
        .arg("--")
        .args(rustc_args);
    command
}

async fn build_service_impl(
    manifest: &Path,
    target: &str,
    rustc_args: &[OsString],
) -> Result<Vec<PathBuf>, Error> {
    let mut command = generated_crate_cargo(manifest, target, rustc_args);

    // What cargo says of this build is the same for every service (the
    // generated crate's progress, the flag's warning) and is not shown;
    // but it is kept, and shown if the build fails: a compiler that could
    // not be started, or the rustc wrapper refusing the crate, says why
    // there and nowhere else.
    let mut command = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = tokio::io::BufReader::new(command.stdout.take().unwrap()).lines();
    let stderr = tokio::io::BufReader::new(command.stderr.take().unwrap()).lines();
    let status = command.wait();
    let (status, files, said) = tokio::join!(status, get_wasm_files(stdout), collect_lines(stderr));

    let status = status?;
    if !status.success() {
        for line in said? {
            eprintln!("{}", line);
        }
        exit_with_notices(status.code().unwrap_or(1));
    }
    refuse_notices_if_strict();

    files
}

async fn collect_lines(
    mut lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStderr>>,
) -> Result<Vec<String>, Error> {
    let mut result = Vec::new();
    while let Some(line) = lines.next_line().await? {
        result.push(line);
    }
    Ok(result)
}

async fn build_service(
    args: &Args,
    lib: &Path,
    output_file: &Path,
    schema_file: &Path,
    ui_events_file: &Path,
    query_file: &Path,
    dep_dirs: &HashSet<PathBuf>,
    stack: Option<u64>,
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
    // is none: a service made before this was recorded). The stack the
    // service names is in the record too (`made_from_record`).
    let made_from = service_made_from_path(output_file);
    let lib_hash = {
        let lib = lib.to_owned();
        spawn_blocking(move || file_sha256(&lib)).await??
    };
    let beside = [schema_file, ui_events_file, query_file];
    if is_as_built(output_file, beside, &lib_hash, stack).unwrap_or(false) {
        return Ok(());
    }
    // (a run that stops below leaves no record: the service is made again)
    remove_earlier_build(&[
        &made_from,
        output_file,
        &partial_name(output_file),
        schema_file,
        &partial_name(schema_file),
        ui_events_file,
        &partial_name(ui_events_file),
        query_file,
        &partial_name(query_file),
    ])?;
    pretty(
        "Creating",
        &format!(
            "service {}",
            output_file.file_name().unwrap().to_string_lossy()
        ),
    );
    let tmp_crate = tempfile::tempdir()?;

    let manifest = write_service_crate(tmp_crate.path())?;

    let rustc_args = wrapper_rustc_args(lib, dep_dirs, stack);
    let service_name = output_file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();

    let schema_gen = build_service_impl(&manifest, "--bins", &rustc_args.schema_generator).await?;
    the_one_module(&schema_gen, "its schema generator")?;
    let schema_gen_file = schema_gen[0].clone();
    spawn_blocking(move || {
        process(
            &schema_gen_file,
            None,
            TESTER_EXPORTS,
            None,
            &schema_gen_file,
        )
    })
    .await??;
    let printed_file = tmp_crate.path().join("interface.pssz");
    generated(&args.psitest, &schema_gen[0], &printed_file).await?;
    let printed = fs::read(&printed_file)
        .with_context(|| format!("Failed to read {}", printed_file.display()))?;
    let printed = printed_interface(&printed, &service_name)?;
    write_wrapper_sections(tmp_crate.path(), &printed)?;

    let files = build_service_impl(&manifest, "--lib", &rustc_args.module).await?;
    the_one_module(&files, "the service")?;
    let module_file = partial_name(output_file);
    {
        let module_file = module_file.clone();
        spawn_blocking(move || {
            process(
                &files[0],
                Some(SERVICE_POLYFILL),
                SERVICE_EXPORTS,
                Some(&ModuleInterface::SECTIONS),
                &module_file,
            )
        })
        .await??;
    }

    let module = fs::read(&module_file)
        .with_context(|| format!("Failed to read {}", module_file.display()))?;
    let interface = match carried_interface(&module, &printed, &service_name) {
        Ok(interface) => interface,
        Err(error) => {
            let _ = fs::remove_file(&module_file);
            return Err(error);
        }
    };
    for (file, text) in beside.iter().zip(beside_a_module(&interface, &printed)?) {
        write_whole(file, text.as_bytes())?;
    }
    fs::rename(&module_file, output_file)
        .with_context(|| format!("Failed to write {}", output_file.display()))?;
    fs::write(&made_from, made_from_record(&lib_hash, stack, &printed))
        .with_context(|| format!("Failed to write {}", made_from.display()))?;
    Ok(())
}

fn beside_a_module(
    interface: &ModuleInterface,
    printed: &GeneratedInterface,
) -> Result<[String; 3], Error> {
    Ok([
        interface.schema_json().map_err(Error::msg)?,
        interface.service.ui_events_json().unwrap_or_default(),
        printed.query_text.clone().unwrap_or_default(),
    ])
}

fn printed_in(module: &[u8], query_text: &str) -> Result<GeneratedInterface, Error> {
    let part = |name| -> Result<Option<Vec<u8>>, Error> {
        match ModuleInterface::section_of(module, name)? {
            Some(contents) => Ok(Some(psio::wasm_section::unframed(contents)?.to_vec())),
            None => Ok(None),
        }
    };
    let [service, table, query] = ModuleInterface::SECTIONS;
    Ok(GeneratedInterface {
        service: part(service)?.ok_or(psibase::PsifError::NoSection(service))?,
        table: part(table)?,
        query: part(query)?,
        query_text: (!query_text.is_empty()).then(|| query_text.to_string()),
    })
}

fn is_as_built(
    output_file: &Path,
    beside: [&Path; 3],
    lib_hash: &str,
    stack: Option<u64>,
) -> Result<bool, Error> {
    let module = fs::read(output_file)?;
    let printed = printed_in(&module, &fs::read_to_string(beside[2])?)?;
    let interface = carried_interface(&module, &printed, "")?;
    let recorded = fs::read_to_string(service_made_from_path(output_file))?;
    if recorded != made_from_record(lib_hash, stack, &printed) {
        return Ok(false);
    }
    for (file, text) in beside.iter().zip(beside_a_module(&interface, &printed)?) {
        if fs::read(file)? != text.as_bytes() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn printed_interface(printed: &[u8], service: &str) -> Result<GeneratedInterface, Error> {
    let printed = psio::pssz::decode_strict::<psio::pssz::Pssz, GeneratedInterface>(printed)
        .map_err(|error| {
            anyhow!(
                "The schema generator of the service {service} did not print an interface as \
                 this cargo-psibase reads one ({error}): the psibase crate the service is built \
                 with and this cargo-psibase do not agree on the interface's form"
            )
        })?;
    printed.interface().map_err(|error| {
        anyhow!(
            "The schema generator of the service {service} did not print its interface: {error}"
        )
    })?;
    Ok(printed)
}

fn remove_earlier_build(files: &[&Path]) -> Result<(), Error> {
    for file in files {
        match fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error).with_context(|| format!("Failed to remove {}", file.display()))
            }
            _ => {}
        }
    }
    Ok(())
}

// Keep in sync with the file `service/src/lib.rs` includes.
const WRAPPER_SECTIONS: &str = "sections.rs";

fn write_wrapper_sections(wrapper: &Path, printed: &GeneratedInterface) -> Result<(), Error> {
    let mut declarations = String::new();
    for (name, bytes) in printed.sections() {
        let file = format!("{name}.unframed");
        fs::write(wrapper.join(&file), bytes).with_context(|| format!("Failed to write {file}"))?;
        declarations.push_str(&format!(
            "service::service_wasm_interface::psibase::psio::wasm_section!(\n    \
             {name:?},\n    include_bytes!({file:?})\n);\n"
        ));
    }
    fs::write(wrapper.join(WRAPPER_SECTIONS), declarations)
        .with_context(|| format!("Failed to write {WRAPPER_SECTIONS}"))
}

fn partial_name(of: &Path) -> PathBuf {
    let mut partial = of.as_os_str().to_owned();
    partial.push(".partial");
    PathBuf::from(partial)
}

fn write_whole(to: &Path, bytes: &[u8]) -> Result<(), Error> {
    let partial = partial_name(to);
    fs::write(&partial, bytes)
        .and_then(|()| fs::rename(&partial, to))
        .with_context(|| format!("Failed to write {}", to.display()))
}

/// What the generator `module` prints when psitest runs it, in the file
/// `to`; a run that fails ends this one and leaves no file.
async fn generated(psitest: &Path, module: &Path, to: &Path) -> Result<(), Error> {
    let partial = partial_name(to);
    let status = tokio::process::Command::new(psitest)
        .arg(module)
        .stdout(File::create(&partial)?)
        .status()
        .await;
    match status {
        Ok(status) if status.success() => {
            std::fs::rename(&partial, to)?;
            Ok(())
        }
        Ok(status) => {
            let _ = std::fs::remove_file(&partial);
            exit_with_notices(status.code().unwrap_or(1));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            Err(e).with_context(|| format!("Failed to run {}", psitest.to_string_lossy()))
        }
    }
}

/// The build of the crate generated around a service gives one module.
/// Anything else is an error of the run (which ends as every failed run
/// does, with the notices), not a panic (which ends with nothing).
fn the_one_module<'a>(files: &'a [PathBuf], what: &str) -> Result<&'a Path, Error> {
    match files {
        [file] => Ok(file),
        _ => Err(anyhow!(
            "cargo reported {} modules for {what} where one was expected: {files:?}",
            files.len()
        )),
    }
}

/// What a service is recorded to be made from (`<service>.wasm.from`):
/// the hash of its library, the stack it names where it names one
/// (`[package.metadata.psibase] stack-size`), so that a service whose
/// stack changed is made again, and the hash of what its schema generator
/// printed, which its sections and the text of its queries are made from.
fn made_from_record(lib_hash: &str, stack: Option<u64>, printed: &GeneratedInterface) -> String {
    use sha2::Digest;
    let interface: String = sha2::Sha256::digest(psio::to_pssz(printed))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match stack {
        Some(bytes) => format!("{lib_hash} stack-size={bytes} interface={interface}\n"),
        None => format!("{lib_hash} interface={interface}\n"),
    }
}

/// The arguments the compiler of the crate generated around a service is
/// given, for each of the two things built from it.
struct WrapperArgs {
    /// For the service's module
    module: Vec<OsString>,
    /// For the program that writes the service's schema
    schema_generator: Vec<OsString>,
}

/// THE STACK A SERVICE NAMES IS GIVEN TO THE LINKER OF ITS MODULE, and to
/// nothing else: `stack` is `[package.metadata.psibase] stack-size`, in
/// bytes. The program that writes the schema runs in the tester and is
/// linked as it was. (The flag is an argument of this one compiler, not a
/// `rustflags` of the build: it reaches no other crate and hangs on no
/// working directory.)
fn wrapper_rustc_args(lib: &Path, dep_dirs: &HashSet<PathBuf>, stack: Option<u64>) -> WrapperArgs {
    let mut rustc_args: Vec<OsString> = Vec::new();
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
    let mut module = rustc_args.clone();
    if let Some(bytes) = stack {
        module.push("-C".into());
        module.push(format!("link-arg=-zstack-size={bytes}").into());
    }
    WrapperArgs {
        module,
        schema_generator: rustc_args,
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
    let mut file =
        File::open(path).with_context(|| format!("Failed to read {}", path.display()))?;
    let mut hasher = sha2::Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[derive(Clone)]
struct ServicePaths {
    service: PathBuf,
    schema: PathBuf,
    /// The service's UI-events document; an empty file when it declares
    /// no UI events.
    ui_events: PathBuf,
    /// The schema of the service's GraphQL queries (SDL); an empty file
    /// when it declares no query root.
    query: PathBuf,
}

type ServiceArtifacts = PackageArtifact<ServicePaths>;

async fn build(
    jobs: &AsyncJobServer,
    args: &Args,
    packages: &[&Package],
    extra: &[&PackageId],
) -> Result<Vec<ServiceArtifacts>, Error> {
    // The stack each service names, read before anything is built: a
    // manifest that names one that cannot be is refused here.
    let mut stacks = Vec::new();
    for package in packages {
        stacks.push(
            package::get_metadata(package)
                .and_then(|metadata| metadata.stack_size())
                .with_context(|| format!("package {}", package.name))?,
        );
    }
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
        let ui_events = service.with_extension("ui-events.json");
        let query = service.with_extension("query.graphql");
        {
            let service = service.clone();
            let schema = schema.clone();
            let ui_events = ui_events.clone();
            let query = query.clone();
            let files = &files;
            let stack = stacks[f.package_index];
            running
                .push(async move {
                    build_service(
                        args,
                        &f.value,
                        &service,
                        &schema,
                        &ui_events,
                        &query,
                        &files.dep_dirs,
                        stack,
                    )
                    .await
                    .with_context(|| format!("Failed to build service {}", service.display()))
                })
                .await?;
        }
        result.push(ServiceArtifacts {
            value: ServicePaths {
                service,
                schema,
                ui_events,
                query,
            },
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
        exit_with_notices(status.code().unwrap_or(1));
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
    async fn build(
        &self,
        jobs: &AsyncJobServer,
        args: &Args,
    ) -> Result<Vec<PackageIndexEntry>, Error> {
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
    let out_dir = packages_dir(target_dir);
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
        let index_file = write_package_index(&out_dir, &package.name, &psio::to_ijson(&index))?;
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
    let mut built: Vec<Vec<PathBuf>> = vec![Vec::new(); packages.len()];

    for test in files.tests {
        let index_files = &index_files;
        if opts.no_run {
            built[test.package_index].push(test.value.with_extension("polyfilled.wasm"));
        }

        running
            .push(async move {
                let p = test.value.with_extension("polyfilled.wasm");
                if test.value.is_newer_than(&p)? {
                    pretty_path("Reoptimizing", &p);
                    let src = test.value;
                    let dst = p.clone();
                    spawn_blocking(move || process(&src, None, TESTER_EXPORTS, None, &dst))
                        .await??;
                }
                if opts.no_run {
                    return Ok(());
                }
                run_test_module(args, opts, &p, &index_files[test.package_index], target_dir).await
            })
            .await?
    }

    running.wait().await?;
    if opts.no_run {
        for (i, package) in packages.iter().enumerate() {
            write_built_tests(
                &out_dir,
                &package.name,
                &BuiltTests {
                    index: PathBuf::from(&index_files[i]),
                    tests: std::mem::take(&mut built[i]),
                },
            )?;
        }
    }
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
    command.args(opts.sig_args.for_psibase());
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

    if let Command::CompressSite { dir } = &args.command {
        refuse_csp_paths_naming_nothing(dir)?;
        refuse_routes_not_used(dir)?;
        let (before, after, files) = compress_site(dir, dir)
            .with_context(|| format!("compressing the site in {}", dir.display()))?;
        pretty(
            "Compressed",
            &format!(
                "{files} file(s) of {}: {before} -> {after} bytes",
                dir.display()
            ),
        );
        return Ok(());
    }

    let jobs = AsyncJobServer::new(jclient, args.jobs)?;

    // (before anything asks cargo a question: this mode starts no cargo)
    if let Command::Test(opts) = &args.command {
        if opts.run_only {
            run_built_tests(&jobs, &args, opts).await?;
            pretty("Done", "All tests passed");
            return Ok(());
        }
    }

    let metadata = get_metadata(&args)?;
    // (a module need not be built on the SDK at all)
    if !matches!(args.command, Command::Module { .. }) {
        check_psibase_version(&metadata);
    }
    let inputs = package_table_inputs(
        &metadata,
        args.target_dir
            .as_deref()
            .unwrap_or(metadata.target_directory.as_std_path()),
    );
    NOTICES
        .lock()
        .unwrap()
        .extend(inputs.notices.iter().cloned());
    let _ = PACKAGE_TABLE_INPUTS.set(inputs);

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
            if opts.no_run {
                pretty("Done", "Tests built, none run");
            } else {
                pretty("Done", "All tests passed");
            }
        }
        Command::CompressSite { .. } => unreachable!("answered above"),
        Command::Module { target, cargo_args } => {
            build_module(&args, target, cargo_args).await?;
            pretty("Done", "");
        }
        Command::Install(opts) => {
            install(&jobs, &args, opts, &MetadataIndex::new(&metadata)).await?;
        }
    };

    Ok(())
}

/// The build of the polyfill, as build.rs has it.
#[cfg(test)]
mod polyfill_build {
    include!("../polyfill_build.rs");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leb(mut value: usize) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    fn custom(name: &str, contents: &[u8]) -> Vec<u8> {
        let body = [leb(name.len()), name.as_bytes().to_vec(), contents.to_vec()].concat();
        [vec![0], leb(body.len()), body].concat()
    }

    fn linked_service(sections: &[(&str, &[u8])]) -> Vec<u8> {
        let mut linked = fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/test-data/simple.wasm"
        ))
        .unwrap();
        for (name, contents) in sections {
            linked.extend(custom(name, contents));
        }
        linked
    }

    fn pack(linked: &[u8], polyfill: Option<&[u8]>, only_sections: Option<&[&str]>) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("linked.wasm");
        let to = dir.path().join("packed.wasm");
        fs::write(&from, linked).unwrap();
        process(&from, polyfill, SERVICE_EXPORTS, only_sections, &to).unwrap();
        fs::read(&to).unwrap()
    }

    const SECTIONS: [&str; 3] = ModuleInterface::SECTIONS;

    #[test]
    fn the_packer_keeps_the_interface_sections_and_no_other() {
        let [service, table, query] =
            SECTIONS.map(|name| psio::wasm_section::framed(name.as_bytes()));
        let linked = linked_service(&[
            (SECTIONS[2], &query),
            ("another.tool", b"bytes of another tool"),
            (SECTIONS[0], &service),
            (SECTIONS[1], &table),
        ]);
        let before = custom_section_names(&linked).unwrap();
        for name in [
            "name",
            "producers",
            "target_features",
            ".debug_info",
            "another.tool",
        ]
        .iter()
        .chain(&SECTIONS)
        {
            assert!(before.iter().any(|section| section == name), "{name}");
        }

        let packed = pack(&linked, Some(SERVICE_POLYFILL), Some(&SECTIONS));
        assert_eq!(custom_section_names(&packed).unwrap(), SECTIONS);
        let as_before = pack(&linked, Some(SERVICE_POLYFILL), None);
        assert_eq!(custom_section_names(&as_before).unwrap(), [""; 0]);
        let mut at = as_before.len();
        assert_eq!(packed[..at], as_before);
        for (name, contents) in SECTIONS.iter().zip([&service, &table, &query]) {
            let found = psio::wasm_section::custom_section(&packed, name)
                .unwrap()
                .unwrap();
            assert_eq!(found.contents, *contents);
            assert_eq!(found.range.start, at);
            at = found.range.end;
        }
        assert_eq!(at, packed.len());

        let one_part = linked_service(&[(SECTIONS[0], &service)]);
        assert_eq!(
            custom_section_names(&pack(&one_part, Some(SERVICE_POLYFILL), Some(&SECTIONS)))
                .unwrap(),
            SECTIONS[..1]
        );
    }

    #[test]
    fn the_packer_drops_a_custom_section_of_another_name() {
        let service = psio::wasm_section::framed(b"the bytes of an interface");
        let linked = linked_service(&[
            ("another.tool", b"bytes of another tool"),
            (SECTIONS[0], &service),
        ]);
        let let_through = custom_section_names(&pack(&linked, None, None)).unwrap();
        for name in ["another.tool", "target_features", SECTIONS[0]] {
            assert!(let_through.iter().any(|section| section == name), "{name}");
        }
        assert_eq!(
            custom_section_names(&pack(&linked, None, Some(&SECTIONS))).unwrap(),
            SECTIONS[..1]
        );

        let look_alikes = linked_service(&[
            ("service.psif2", b"a"),
            ("SERVICE.PSIF", b"b"),
            ("psif", b"c"),
            ("table", b"d"),
            ("query.pql", b"e"),
        ]);
        for polyfill in [Some(SERVICE_POLYFILL), None] {
            assert_eq!(
                custom_section_names(&pack(&look_alikes, polyfill, Some(&SECTIONS))).unwrap(),
                [""; 0]
            );
        }

        let twice = linked_service(&[(SECTIONS[0], &service), (SECTIONS[0], &service)]);
        assert_eq!(
            custom_section_names(&pack(&twice, Some(SERVICE_POLYFILL), Some(&SECTIONS))).unwrap(),
            [SECTIONS[0], SECTIONS[0]]
        );
    }

    fn printed_by(service: &str) -> GeneratedInterface {
        use psio::pssz::schema_ir::SchemaBuilder;
        let mut builder = SchemaBuilder::new();
        let row = builder.insert::<u32>().unwrap();
        let text = builder.insert::<String>().unwrap();
        let types = builder.finish();
        let schema = psibase::ServiceSchema {
            service: AccountNumber::from_exact(service).unwrap(),
            types: SchemaBuilder::new().finish(),
            actions: Default::default(),
            history: Default::default(),
            merkle: Default::default(),
            database: Some(Default::default()),
        };
        let table = psibase::TableInfo {
            name: Some("RowTable".to_string()),
            table: 0,
            r#type: row,
            indexes: Vec::new(),
        };
        let tables = psibase::TablesSchema {
            types: types.clone(),
            database: [("service".to_string(), vec![table])].into(),
        };
        let queries = psio::graphql::GqlSchema {
            ir: types,
            objects: vec![psio::graphql::ObjectType {
                name: "Query".to_string(),
                slots: Vec::new(),
                description: None,
            }],
            unions: Vec::new(),
            query: 0,
            mutation: None,
            string: text,
            scalars: Vec::new(),
        };
        let interface = psibase::ServiceInterface {
            name: service.to_string(),
            schema,
            ui_events: None,
        };
        GeneratedInterface {
            service: psibase::Psif::Service(interface).to_pssz(),
            table: Some(psibase::Psif::Table(tables).to_pssz()),
            query: Some(queries.to_bytes().unwrap()),
            query_text: Some("type Query\n".to_string()),
        }
    }

    fn module_with(sections: &[(&str, &[u8])]) -> Vec<u8> {
        let mut module = b"\0asm\x01\0\0\0".to_vec();
        for (name, contents) in sections {
            module.extend(custom(name, contents));
        }
        module
    }

    const BUILT_FROM: &str = "5f70bf18a086007016e948b04aed3b82103a36bea41755b6cddfaf10ace3c6ef";

    struct Built {
        _dir: tempfile::TempDir,
        module: PathBuf,
        beside: [PathBuf; 3],
    }

    impl Built {
        fn is_kept_for(&self, lib_hash: &str, stack: Option<u64>) -> bool {
            let beside = [0, 1, 2].map(|at| self.beside[at].as_path());
            is_as_built(&self.module, beside, lib_hash, stack).unwrap_or(false)
        }

        fn is_kept(&self) -> bool {
            self.is_kept_for(BUILT_FROM, None)
        }

        fn write_beside(&self, printed: &GeneratedInterface) {
            let texts = beside_a_module(&printed.interface().unwrap(), printed).unwrap();
            for (file, text) in self.beside.iter().zip(texts) {
                fs::write(file, text).unwrap();
            }
        }

        fn record(&self, printed: &GeneratedInterface) {
            let record = made_from_record(BUILT_FROM, None, printed);
            fs::write(service_made_from_path(&self.module), record).unwrap();
        }
    }

    fn framed_sections(printed: &GeneratedInterface) -> Vec<(&'static str, Vec<u8>)> {
        let framed =
            |(name, bytes): &(&'static str, &[u8])| (*name, psio::wasm_section::framed(bytes));
        printed.sections().iter().map(framed).collect()
    }

    fn carrying(sections: &[&(&'static str, Vec<u8>)]) -> Vec<u8> {
        let sections: Vec<(&str, &[u8])> = sections
            .iter()
            .map(|(name, contents)| (*name, &contents[..]))
            .collect();
        module_with(&sections)
    }

    fn built_from(printed: &GeneratedInterface) -> Built {
        let dir = tempfile::tempdir().unwrap();
        let module = dir.path().join("example.wasm");
        let built = Built {
            beside: ["schema.json", "ui-events.json", "query.graphql"]
                .map(|ending| module.with_extension(ending)),
            module,
            _dir: dir,
        };
        let sections = framed_sections(printed);
        fs::write(
            &built.module,
            carrying(&sections.iter().collect::<Vec<_>>()),
        )
        .unwrap();
        built.write_beside(printed);
        built.record(printed);
        built
    }

    #[test]
    fn a_module_is_kept_as_its_build_left_it_and_not_without_its_interface() {
        let built = built_from(&printed_by("example"));
        assert!(built.is_kept());
        assert!(!built.is_kept_for(&BUILT_FROM.replace('5', "6"), None));
        assert!(!built.is_kept_for(BUILT_FROM, Some(16_384)));

        let as_built = fs::read(&built.module).unwrap();
        fs::write(&built.module, module_with(&[("name", b"x")])).unwrap();
        assert!(!built.is_kept());
        fs::write(
            &built.module,
            module_with(&[("service.psif", b"not a frame")]),
        )
        .unwrap();
        assert!(!built.is_kept());
        fs::remove_file(&built.module).unwrap();
        assert!(!built.is_kept());
        fs::write(&built.module, as_built).unwrap();
        assert!(built.is_kept());
        fs::remove_file(service_made_from_path(&built.module)).unwrap();
        assert!(!built.is_kept());
    }

    #[test]
    fn a_kept_module_names_the_account_its_generator_printed() {
        let built = built_from(&printed_by("example"));
        let another = printed_by("another");
        let sections = framed_sections(&another);
        fs::write(
            &built.module,
            carrying(&sections.iter().collect::<Vec<_>>()),
        )
        .unwrap();
        built.write_beside(&another);
        assert!(!built.is_kept());
        built.record(&another);
        assert!(built.is_kept());
    }

    #[test]
    fn a_kept_module_has_the_sections_of_its_interface_alone_and_in_their_order() {
        let printed = printed_by("example");
        let built = built_from(&printed);
        let sections = framed_sections(&printed);
        let [service, table, query] = [&sections[0], &sections[1], &sections[2]];
        let name = ("name", b"x".to_vec());

        fs::write(&built.module, carrying(&[&name, service, table, query])).unwrap();
        assert!(!built.is_kept());
        fs::write(&built.module, carrying(&[table, service, query])).unwrap();
        assert!(!built.is_kept());
        fs::write(&built.module, carrying(&[service, table, query])).unwrap();
        assert!(built.is_kept());
    }

    #[test]
    fn a_kept_module_has_beside_it_what_its_sections_give() {
        let built = built_from(&printed_by("example"));
        for file in &built.beside {
            let as_built = fs::read(file).unwrap();
            fs::write(file, [&as_built[..], b" "].concat()).unwrap();
            assert!(!built.is_kept(), "{}", file.display());
            fs::remove_file(file).unwrap();
            assert!(!built.is_kept(), "{}", file.display());
            fs::write(file, as_built).unwrap();
            assert!(built.is_kept());
        }
    }

    #[test]
    fn what_an_earlier_build_left_is_removed_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let module = dir.path().join("example.wasm");
        let neighbour = dir.path().join("example-two.wasm");
        let left = [
            module.clone(),
            partial_name(&module),
            service_made_from_path(&module),
            module.with_extension("schema.json"),
        ];
        for file in left.iter().chain([&neighbour]) {
            fs::write(file, b"of an earlier build").unwrap();
        }
        let never_there = module.with_extension("query.graphql");
        let mut files: Vec<&Path> = left.iter().map(PathBuf::as_path).collect();
        files.push(&never_there);
        remove_earlier_build(&files).unwrap();
        let there: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(there, [neighbour]);

        let not_a_file = dir.path().join("a-directory.wasm");
        fs::create_dir(&not_a_file).unwrap();
        assert!(remove_earlier_build(&[&not_a_file])
            .unwrap_err()
            .to_string()
            .starts_with("Failed to remove "));
    }

    #[test]
    fn what_a_generator_printed_in_another_form_is_said_to_be_that() {
        let printed = printed_by("example");
        assert_eq!(
            printed_interface(&psio::to_pssz(&printed), "example").unwrap(),
            printed
        );

        let said = printed_interface(b"the bytes of another form", "example")
            .unwrap_err()
            .to_string();
        assert!(
            said.starts_with(
                "The schema generator of the service example did not print an interface as \
                 this cargo-psibase reads one ("
            ),
            "{said}"
        );
        assert!(
            said.ends_with(
                "): the psibase crate the service is built with and this cargo-psibase do not \
                 agree on the interface's form"
            ),
            "{said}"
        );

        let mut tables_for_the_service = printed.clone();
        tables_for_the_service.service = printed.table.clone().unwrap();
        assert_eq!(
            printed_interface(&psio::to_pssz(&tables_for_the_service), "example")
                .unwrap_err()
                .to_string(),
            "The schema generator of the service example did not print its interface: the \
             custom section service.psif does not hold what its name says: it holds a service's \
             tables"
        );
    }

    #[test]
    fn a_module_that_does_not_carry_its_interface_is_refused() {
        let printed = printed_by("example");
        let [service, table, query] = SECTIONS;
        let framed = psio::wasm_section::framed;
        let service_part = framed(&printed.service);
        let table_part = framed(printed.table.as_ref().unwrap());
        let query_part = framed(printed.query.as_ref().unwrap());
        let whole: [(&str, &[u8]); 3] = [
            (service, &service_part),
            (table, &table_part),
            (query, &query_part),
        ];
        let refused_of = |sections: &[(&str, &[u8])], printed: &GeneratedInterface| {
            carried_interface(&module_with(sections), printed, "example")
                .unwrap_err()
                .to_string()
        };
        let refused = |sections: &[(&str, &[u8])]| refused_of(sections, &printed);
        const NOT_CARRIED: &str =
            "The module of the service example does not carry its interface: ";

        assert_eq!(
            carried_interface(&module_with(&whole), &printed, "example").unwrap(),
            printed.interface().unwrap()
        );

        assert_eq!(
            refused(&whole[1..]),
            format!("{NOT_CARRIED}the module has no custom section named service.psif")
        );
        assert_eq!(
            refused(&[("service.psif2", &service_part), whole[1], whole[2]]),
            format!("{NOT_CARRIED}the module has no custom section named service.psif")
        );
        assert_eq!(
            refused(&whole[..2]),
            format!("{NOT_CARRIED}the module has no custom section named query.pqls")
        );
        assert_eq!(
            refused(&[whole[0], whole[2]]),
            format!("{NOT_CARRIED}the module has no custom section named table.psif")
        );
        assert_eq!(
            refused(&[whole[0], whole[0], whole[1], whole[2]]),
            format!("{NOT_CARRIED}the module has more than one custom section named service.psif")
        );
        let twice = [service_part.clone(), service_part.clone()].concat();
        assert!(
            refused(&[(service, &twice), whole[1], whole[2]]).starts_with(&format!(
                "{NOT_CARRIED}the custom section service.psif is not one frame: a second frame"
            ))
        );
        assert!(
            refused(&[whole[0], whole[1], (query, printed.query.as_ref().unwrap())]).starts_with(
                &format!(
                    "{NOT_CARRIED}the custom section query.pqls is not one frame: the section"
                )
            )
        );
        let other = framed(b"bytes of something else");
        for (at, name) in SECTIONS.iter().enumerate() {
            let mut sections = whole;
            sections[at].1 = &other;
            assert!(
                refused(&sections).starts_with(&format!(
                    "{NOT_CARRIED}the custom section {name} does not hold what its name says: "
                )),
                "{name}"
            );
        }
        assert_eq!(
            refused(&[(service, &table_part), whole[1], whole[2]]),
            format!(
                "{NOT_CARRIED}the custom section service.psif does not hold what its name says: \
                 it holds a service's tables"
            )
        );
        assert_eq!(
            refused(&[whole[0], (table, &service_part), whole[2]]),
            format!(
                "{NOT_CARRIED}the custom section table.psif does not hold what its name says: it \
                 holds a service's interface"
            )
        );
        let another = framed(&printed_by("another").service);
        assert_eq!(
            refused(&[(service, &another), whole[1], whole[2]]),
            format!(
                "{NOT_CARRIED}its service.psif section does not hold the bytes its schema \
                 generator printed"
            )
        );
        assert_eq!(
            refused(&[("target_features", b"x"), whole[0], whole[1], whole[2]]),
            format!(
                "{NOT_CARRIED}it has the custom sections [\"target_features\", \"service.psif\", \
                 \"table.psif\", \"query.pqls\"] where [\"service.psif\", \"table.psif\", \
                 \"query.pqls\"] alone are to be"
            )
        );
        let mut without_tables = printed.clone();
        without_tables.table = None;
        assert_eq!(
            refused_of(&whole, &without_tables),
            format!(
                "{NOT_CARRIED}it has the custom sections [\"service.psif\", \"table.psif\", \
                 \"query.pqls\"] where [\"service.psif\", \"query.pqls\"] alone are to be"
            )
        );
    }

    #[test]
    fn the_signing_options_are_given_on_to_psibase() {
        // `psibase` reads the record of each account a key is a key of
        // for the hash of the code that checks the key
        // (doc/consensus/claims-build.md, 3.4): an account named here
        // must reach it, or the key is signed for as a key no account
        // holds.
        let args = Args::try_parse_from([
            "cargo-psibase",
            "install",
            "--sign",
            "a.pem",
            "--key-of",
            "prod",
            "--sign",
            "b.pem",
            "--key-of",
            "alice",
            "--proposer",
            "bob",
        ])
        .unwrap();
        let Command::Install(install) = args.command else {
            panic!("not an install");
        };
        assert_eq!(
            install.sig_args.for_psibase(),
            [
                "--sign",
                "a.pem",
                "--sign",
                "b.pem",
                "--key-of",
                "prod",
                "--key-of",
                "alice",
                "--proposer",
                "bob"
            ]
        );

        let args = Args::try_parse_from(["cargo-psibase", "install"]).unwrap();
        let Command::Install(install) = args.command else {
            panic!("not an install");
        };
        assert_eq!(install.sig_args.for_psibase(), Vec::<String>::new());
    }

    #[test]
    fn the_polyfill_is_the_same_bytes_from_any_directory() {
        // The polyfill is linked into every service, and is built when
        // cargo-psibase is: in cargo's OUT_DIR, whose path holds the
        // directory of the build and a hash. Built again here, by the same
        // toolchain, in two directories of other length and depth, it must
        // be the bytes this program has embedded.
        let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(polyfill_build::POLYFILL_NAME);
        let top = tempfile::tempdir().unwrap();
        let mut built = Vec::new();
        for work in ["a", "a-longer-directory/and/a/deeper/one"] {
            let work = top.path().join(work);
            fs::create_dir_all(&work).unwrap();
            let out = work.join("polyfill.wasm");
            polyfill_build::build_polyfill(&cargo, &source, &work, &out).unwrap();
            built.push(read(&out).unwrap());
        }
        assert!(
            built[0] == built[1],
            "the polyfill differs between two directories"
        );
        assert!(
            built[0] == SERVICE_POLYFILL,
            "the polyfill built here ({} bytes) is not the one embedded when cargo-psibase was \
             built ({} bytes)",
            built[0].len(),
            SERVICE_POLYFILL.len()
        );
    }

    #[test]
    fn a_cargo_configuration_file_does_not_reach_the_polyfill() {
        // A developer's configuration, in a directory above the build (as
        // ~/.cargo/config.toml or one in the checkout would be): another
        // profile, per-package overrides, incremental builds, and a linker
        // for the target that does not exist.
        let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(polyfill_build::POLYFILL_NAME);
        let top = tempfile::tempdir().unwrap();
        fs::create_dir_all(top.path().join(".cargo")).unwrap();
        fs::write(
            top.path().join(".cargo/config.toml"),
            r#"
[build]
incremental = true

[profile.release]
opt-level = 0
lto = false
debug = true
codegen-units = 1
strip = "none"
overflow-checks = true

[profile.release.package."*"]
opt-level = 3
debug = true

[profile.release.package.wasi]
opt-level = 1
codegen-units = 3
overflow-checks = true

[profile.release.package.service_wasi_polyfill]
opt-level = 2
debug-assertions = true

[target.wasm32-wasip1]
linker = "/no/such/linker"
rustflags = ["-C", "target-cpu=bleeding-edge"]
"#,
        )
        .unwrap();
        let work = top.path().join("build");
        fs::create_dir_all(&work).unwrap();
        let out = work.join("polyfill.wasm");
        polyfill_build::build_polyfill(&cargo, &source, &work, &out).unwrap();
        assert!(
            read(&out).unwrap() == SERVICE_POLYFILL,
            "a cargo configuration file changed the polyfill"
        );
    }

    #[test]
    fn the_table_of_packages_is_written_only_when_a_build_asks() {
        // What every command does when it starts: read `cargo metadata`
        // (this workspace's, here) and note what the table will hold. The
        // target directory may be one that cannot be written to, or is
        // not there at all.
        let metadata = cargo_metadata::MetadataCommand::new()
            .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .other_options(vec!["--offline".to_string()])
            .exec()
            .unwrap();
        let top = tempfile::tempdir().unwrap();
        let target = top.path().join("no/such/target");
        let inputs = package_table_inputs(&metadata, &target);
        assert!(inputs.packages.len() > 1);
        assert!(
            !top.path().join("no").exists(),
            "noting the packages wrote something"
        );

        // A build asks: the table is written, with this package in it.
        let table = inputs.write().unwrap();
        assert!(table.starts_with(target.canonicalize().unwrap()));
        let text = fs::read_to_string(&table).unwrap();
        assert!(text.contains(&format!(
            "\t{}\n",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .canonicalize()
                .unwrap()
                .display()
        )));

        // Where it cannot be written the build that asked is told why.
        let blocked = top.path().join("a-file");
        fs::write(&blocked, "").unwrap();
        let inputs = package_table_inputs(&metadata, &blocked.join("target"));
        let error = format!("{:?}", inputs.write().unwrap_err());
        assert!(
            error.contains("table of packages") && error.contains("a-file"),
            "{error}"
        );
    }

    #[test]
    fn checksums_are_read_from_a_lock_file() {
        let checksums = lock_checksums(
            r#"
version = 4

[[package]]
name = "service"
version = "0.1.0"
dependencies = ["dep"]

[[package]]
name = "dep"
version = "1.0.0"
source = "registry+file:///home/alice/mirror"
checksum = "9c8d87e7"

[[package]]
name = "dep"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "abcdef01"
"#,
        );
        assert_eq!(checksums.len(), 2);
        assert_eq!(
            checksums[&(
                "dep".to_string(),
                "1.0.0".to_string(),
                "registry+file:///home/alice/mirror".to_string()
            )],
            "9c8d87e7"
        );
        assert!(lock_checksums("not a lock file [").is_empty());
    }

    #[test]
    fn a_local_registry_package_without_a_checksum_is_said() {
        let lock = Path::new("/w/Cargo.lock");
        let notice = |source: Option<&str>, checksum: Option<&str>| {
            missing_checksum_notice("dep", "1.0.0", source, checksum, lock)
        };
        // The lock file is missing or cannot be read: no checksum.
        let said = notice(Some("registry+file:///home/alice/mirror"), None).unwrap();
        assert!(said.contains("NOT REPRODUCIBLE: `dep` 1.0.0"), "{said}");
        assert!(said.contains("/w/Cargo.lock"), "{said}");
        // It is a notice like any other: an error under strict.
        let notices: std::collections::BTreeSet<String> = [said].into();
        assert!(notices_outcome(&notices, false).is_ok());
        assert!(notices_outcome(&notices, true).is_err());
        // Nothing to say with a checksum, of a repository (it has its
        // commit), of a source elsewhere, or of a path package.
        assert!(notice(Some("registry+file:///home/alice/mirror"), Some("9c8d")).is_none());
        assert!(notice(Some("git+file:///home/alice/dep#0123"), None).is_none());
        assert!(notice(
            Some("registry+https://github.com/rust-lang/crates.io-index"),
            None
        )
        .is_none());
        assert!(notice(None, None).is_none());
    }

    #[test]
    fn under_strict_a_notice_fails_the_run_whoever_compiled_the_crate() {
        let none = std::collections::BTreeSet::new();
        let one: std::collections::BTreeSet<String> =
            ["cargo-psibase: NOT REPRODUCIBLE: `x` ...".to_string()].into();
        // Without the variable they are warnings.
        assert!(notices_outcome(&none, false).is_ok());
        assert!(notices_outcome(&one, false).is_ok());
        // With it, a notice found beside an artifact (which cargo may have
        // found up to date: this function is not told, and must not care)
        // is the end of the run, and says which variable did it.
        assert!(notices_outcome(&none, true).is_ok());
        let refusal = notices_outcome(&one, true).unwrap_err();
        assert!(refusal.contains(rustc_wrapper::STRICT), "{refusal}");
        assert!(refusal.contains("up to date"), "{refusal}");
    }

    /// THE STACK A SERVICE NAMES (`[package.metadata.psibase] stack-size`)
    /// is given to the linker of its module, and to nothing else: the
    /// program that writes its schema is linked as it was.
    #[test]
    fn the_stack_a_service_names_is_on_the_link_of_its_module_and_nowhere_else() {
        let lib = Path::new("/t/release/libservice.rlib");
        let dirs: HashSet<PathBuf> = [PathBuf::from("/t/release/deps")].into();
        let names_a_stack = |args: &[OsString]| {
            args.iter()
                .any(|arg| arg.to_string_lossy().contains("stack-size"))
        };
        let without = wrapper_rustc_args(lib, &dirs, None);
        assert!(!names_a_stack(&without.module));
        assert!(!names_a_stack(&without.schema_generator));
        assert_eq!(without.module, without.schema_generator);
        for bytes in [16_384u64, 32_768, 262_144] {
            let with = wrapper_rustc_args(lib, &dirs, Some(bytes));
            // (the linker's argument, as one argument of the compiler's)
            let link: [OsString; 2] =
                ["-C".into(), format!("link-arg=-zstack-size={bytes}").into()];
            assert_eq!(
                with.module,
                [without.module.as_slice(), link.as_slice()].concat(),
                "{bytes}"
            );
            assert_eq!(with.schema_generator, without.schema_generator, "{bytes}");
        }
    }

    /// A service is made again when the stack it names changed: the stack
    /// is part of what it is recorded to be made from. A service that
    /// names none is recorded as it was before there was such a key.
    #[test]
    fn a_changed_stack_is_a_changed_made_from() {
        const LIB: &str = "5f70bf18a086007016e948b04aed3b82103a36bea41755b6cddfaf10ace3c6ef";
        let printed = printed_by("example");
        let without = made_from_record(LIB, None, &printed);
        let interface = without
            .strip_prefix(&format!("{LIB} interface="))
            .and_then(|rest| rest.strip_suffix('\n'))
            .unwrap();
        assert_eq!(interface.len(), 64);
        assert!(interface.bytes().all(|digit| digit.is_ascii_hexdigit()));
        assert_eq!(
            made_from_record(LIB, Some(16_384), &printed),
            format!("{LIB} stack-size=16384 interface={interface}\n")
        );
        let records = [None, Some(16u64), Some(16_384), Some(32_768)]
            .map(|s| made_from_record(LIB, s, &printed));
        for (i, one) in records.iter().enumerate() {
            for other in &records[i + 1..] {
                assert_ne!(one, other);
            }
        }
        assert_ne!(
            made_from_record(LIB, Some(16_384), &printed),
            made_from_record(&LIB.replace('5', "6"), Some(16_384), &printed)
        );
        assert_ne!(
            made_from_record(LIB, Some(16_384), &printed),
            made_from_record(LIB, Some(16_384), &printed_by("another"))
        );
    }

    #[test]
    fn a_wrong_number_of_modules_is_an_error_not_a_panic() {
        let one = [PathBuf::from("/t/service.wasm")];
        assert_eq!(
            the_one_module(&one, "the service").unwrap(),
            Path::new("/t/service.wasm")
        );
        let none = the_one_module(&[], "the service").unwrap_err().to_string();
        assert!(none.contains("0 modules for the service"), "{none}");
        let two = [PathBuf::from("/t/a.wasm"), PathBuf::from("/t/b.wasm")];
        assert!(the_one_module(&two, "its schema generator").is_err());
    }

    /// THE CRATE AROUND A SERVICE IS COMPILED IN ITS OWN DIRECTORY, all of
    /// it. cargo keeps what it compiles in its build directory, which is
    /// the target directory unless one is named (`build.build-dir`, in the
    /// environment CARGO_BUILD_BUILD_DIR). A build directory that many
    /// builds share must not be this crate's: its directory is made for one
    /// service and removed after it, so every build would leave an entry
    /// there that no later build takes, and would wait for whoever holds
    /// that directory's lock, to compile a crate that nothing else uses.
    #[test]
    fn the_crate_around_a_service_is_compiled_in_its_own_directory() {
        let manifest = Path::new("/made/for/one/service/Cargo.toml");
        let own = Path::new("/made/for/one/service/target");
        for target in ["--lib", "--bins"] {
            let command = generated_crate_cargo(manifest, target, &[]);
            let command = command.as_std();
            let args: Vec<&OsStr> = command.get_args().collect();
            let at = args.iter().position(|arg| *arg == "--target-dir");
            assert_eq!(at.map(|at| args[at + 1]), Some(own.as_os_str()), "{target}");
            let build_directory: Vec<_> = command
                .get_envs()
                .filter(|(name, _)| *name == "CARGO_BUILD_BUILD_DIR")
                .collect();
            assert_eq!(
                build_directory,
                [(OsStr::new("CARGO_BUILD_BUILD_DIR"), Some(own.as_os_str()))],
                "{target}: the build directory of the crate around a service is not its own \
                 target directory"
            );
        }
    }

    #[test]
    fn run_only_reads_what_no_run_wrote_and_refuses_what_is_not_there() {
        let top = tempfile::tempdir().unwrap();
        let out = packages_dir(top.path());
        fs::create_dir_all(&out).unwrap();
        // Nothing built: the refusal names the file and the call that makes it.
        let none = format!("{:#}", read_built_tests(&out, "tokens").unwrap_err());
        assert!(none.contains("tokens-tests.json"), "{none}");
        assert!(none.contains("--no-run -p tokens"), "{none}");
        // Built: the list comes back as written, each package in its own file.
        let index = out.join("tokens-index.json");
        let module = top.path().join("tokens-0123.polyfilled.wasm");
        fs::write(&index, "[]").unwrap();
        fs::write(&module, "").unwrap();
        let built = BuiltTests {
            index: index.clone(),
            tests: vec![module.clone()],
        };
        write_built_tests(&out, "tokens", &built).unwrap();
        assert_eq!(read_built_tests(&out, "tokens").unwrap(), built);
        assert!(read_built_tests(&out, "nft").is_err());
        // A module the list names and the directory no longer has (a clean,
        // or another build's hash): an error, not a run of nothing.
        fs::remove_file(&module).unwrap();
        let gone = format!("{:#}", read_built_tests(&out, "tokens").unwrap_err());
        assert!(gone.contains("tokens-0123.polyfilled.wasm"), "{gone}");
        // The same for the package index the tests are given.
        fs::write(&module, "").unwrap();
        fs::remove_file(&index).unwrap();
        assert!(read_built_tests(&out, "tokens").is_err());
    }

    // A crate that is no package and depends on none (a system service that
    // is a workspace of its own: `producers-service`) has had nothing built
    // into the target directory when its package index is written, and a
    // target directory nothing was built into yet does not exist. The
    // index is written all the same, where `test --run-only` and the tests
    // are told it is. (The fault: the write failed with "No such file or
    // directory" and nothing said which file, before any test was built.)
    #[test]
    fn the_package_index_is_written_into_a_target_directory_not_yet_made() {
        let top = tempfile::tempdir().unwrap();
        let target = top.path().join("fresh-target");
        let out = packages_dir(&target);
        assert!(!target.exists());
        let file = write_package_index(&out, "producers-service", "[]").unwrap();
        assert_eq!(file, out.join("producers-service-index.json"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "[]");
        // A second crate's index goes beside it, and the first is kept.
        let other = write_package_index(&out, "r-producers", "[ ]").unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "[ ]");
        assert_eq!(fs::read_to_string(&file).unwrap(), "[]");
        // Where the directory cannot be made, the error names it.
        let blocked = top.path().join("a-file");
        fs::write(&blocked, "").unwrap();
        let refused = write_package_index(&packages_dir(&blocked), "tokens", "[]").unwrap_err();
        let refused = format!("{refused:#}");
        assert!(refused.contains("a-file"), "{refused}");
    }

    // `compress-site` (the step every CMake `SITE` package passes) refuses a
    // site whose `_routes` the node would not use, and says the file, the
    // line and why; a good file, and a site without one, are packed.
    #[test]
    fn compress_site_refuses_a_routes_file_the_node_would_not_use() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path();
        fs::write(dir.join("index.html"), "<p>the page</p>").unwrap();
        refuse_routes_not_used(dir).unwrap();
        let routes = dir.join("_routes");
        for good in ["/@\n", "/@\r\n\n/docs/v1.2/\n", ""] {
            fs::write(&routes, good).unwrap();
            refuse_routes_not_used(dir).unwrap();
        }
        for (bad, why) in [
            (
                "/@\nassets\n".to_string(),
                "line 2 is no prefix: it does not begin with /",
            ),
            (
                format!("/@\n{}", "/f\n".repeat(32)),
                "line 33 is one prefix more than the 32 it may list",
            ),
            (
                "/@\n".repeat(1366),
                "it is 4098 bytes, and at most 4096 are read",
            ),
        ] {
            fs::write(&routes, &bad).unwrap();
            assert_eq!(
                refuse_routes_not_used(dir).unwrap_err().to_string(),
                format!(
                    "{} would give the site in {} no routes at all (the node uses the file whole or not at all): {why}.",
                    routes.display(),
                    dir.display()
                )
            );
        }
        // (And the file is one of those never carried compressed: the node reads it as it is stored.)
        fs::write(&routes, "/@\n/docs/\n".repeat(16)).unwrap();
        refuse_routes_not_used(dir).unwrap();
        compress_site(dir, dir).unwrap();
        assert!(routes.is_file() && !dir.join("_routes.br").exists());
    }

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
}

fn main() -> ExitCode {
    // Started by cargo as its rustc wrapper (`rustc_wrapper`): there is no
    // command line of this program to read, only the compiler's.
    let args: Vec<OsString> = env::args_os().collect();
    if rustc_wrapper::is_wrapper_call(&args) {
        rustc_wrapper::run(&args[1..]);
    }
    // A panic anywhere below ends the run too: what there is to say of the
    // crates it used is said after the panic's own message.
    let panic_message = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        panic_message(info);
        // (not while the notices are held by whoever panicked)
        if let Ok(mut notices) = NOTICES.try_lock() {
            for notice in std::mem::take(&mut *notices) {
                eprintln!("warning: {notice}");
            }
        }
    }));
    let result = main2(unsafe { jobserver::Client::from_env_ext(false) });
    let refused = settle_notices().is_err();
    if let Err(e) = result {
        println!("{:}: {:?}", style("error").bold().red(), e);
        ExitCode::FAILURE
    } else if refused {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
