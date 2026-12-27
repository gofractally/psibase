//! Build a local source snapshot without credentials or broker authority.
//! Writes are confined to private staging and, for cached builds, the compiler cache.
//! The operator's project and final output paths are never passed to Node.
use anyhow::{bail, ensure, Context, Result};
use clap::Parser;
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside build",
    about = "Build local project sources with your trusted PsiDE SDK (Node 22.13+)"
)]
struct Args {
    /// A local project with pside.json in its root.
    project: PathBuf,
    /// New output directory outside the project. Existing files are never replaced.
    #[arg(long)]
    out: PathBuf,
    /// Absolute path to the trusted local PsiDE installation.
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    #[command(flatten)]
    jobs: super::pside_jobs::Jobs,
    #[command(flatten)]
    selection: super::pside_profile::Selection,
    /// Bypass the compiler cache for this build. Verify always builds clean.
    #[arg(long)]
    clean: bool,
    /// Clear cached compiler outputs before building. PSIDE_CACHE_DIR overrides the cache root.
    #[arg(long)]
    clear_cache: bool,
}

pub(super) fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new(parent: &Path) -> Result<Self> {
        let mut id = [0u8; 16];
        SystemRandom::new()
            .fill(&mut id)
            .map_err(|_| anyhow::anyhow!("creating private build directory name"))?;
        let path = parent.join(format!(".pside-build-{:032x}", u128::from_le_bytes(id)));
        private_dir(&path).context("creating the private build directory")?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Use the same source exclusions as the browser. Only ordinary files enter
// the snapshot. A changed input cannot alter the tree while Node reads it.
pub(super) fn snapshot(input: &Path, target: &Path, remaining: &mut u64, depth: u8) -> Result<()> {
    ensure!(
        depth <= 11,
        "project is nested too deeply for the release verifier"
    );
    ensure!(
        input.symlink_metadata()?.is_dir(),
        "choose a directory without links"
    );
    private_dir(target)?;
    for item in fs::read_dir(input)? {
        let entry = item?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        let name = name.to_str().context("project paths must be UTF-8")?;
        ensure!(
            !kind.is_symlink(),
            "symbolic links cannot enter the source snapshot"
        );
        if name.starts_with('.') || matches!(name, "node_modules" | "target") {
            continue;
        }
        if let Some((_, ext)) = name.rsplit_once('.') {
            ensure!(
                !matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "pem" | "key" | "p12" | "pfx"
                ),
                "keep key material outside the source directory"
            );
        }
        let dest = target.join(name);
        if kind.is_dir() {
            snapshot(&entry.path(), &dest, remaining, depth + 1)?;
        } else {
            ensure!(
                kind.is_file(),
                "only regular files are supported in a project"
            );
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
            }
            let file = options.open(entry.path())?;
            let attr = file.metadata()?;
            ensure!(
                attr.is_file() && attr.len() <= *remaining,
                "expected regular files within the 64 MiB verification limit"
            );
            let mut out = fs::File::create_new(dest)?;
            let size = io::copy(&mut file.take(attr.len() + 1), &mut out)?;
            ensure!(
                size == attr.len(),
                "a source file changed during the snapshot"
            );
            *remaining -= size;
        }
    }
    Ok(())
}

// An ordinary rename can replace an existing empty directory on Unix.
// No-replace is checked by the filesystem even if another build finishes first.
#[cfg(any(target_vendor = "apple", target_os = "linux"))]
pub(super) fn install(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let source = CString::new(from.as_os_str().as_bytes())?;
    let dest = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both paths are live, NUL-terminated strings for the entire syscall.
    let result = unsafe {
        #[cfg(target_vendor = "apple")]
        {
            libc::renamex_np(source.as_ptr(), dest.as_ptr(), libc::RENAME_EXCL)
        }
        #[cfg(target_os = "linux")]
        {
            libc::renameat2(
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                dest.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
pub(super) fn install(from: &Path, to: &Path) -> io::Result<()> {
    private_dir(to)?;
    for child in fs::read_dir(from)? {
        let child = child?;
        fs::rename(child.path(), to.join(child.file_name()))?;
    }
    Ok(())
}

pub(super) fn grant(path: &Path) -> Result<&str> {
    let name = path.to_str().context("SDK and build paths must be UTF-8")?;
    ensure!(
        !name.contains('*'),
        "wildcards in permission paths are not supported"
    );
    Ok(name)
}

pub(super) fn trusted_sdk(path: &Path) -> Result<(PathBuf, PathBuf)> {
    ensure!(
        path.is_absolute(),
        "select your trusted SDK by absolute path with --sdk"
    );
    let sdk = path.canonicalize().context("locating the trusted SDK")?;
    let helper = sdk
        .join("pside.mjs")
        .canonicalize()
        .context("locating the trusted SDK's pside.mjs")?;
    ensure!(
        helper.starts_with(&sdk) && helper.is_file(),
        "pside.mjs must be installed in the trusted SDK"
    );
    Ok((sdk, helper))
}

pub(super) fn source_dir(path: &Path, sdk: &Path, helper: &Path) -> Result<PathBuf> {
    let project: PathBuf = path.components().collect();
    ensure!(
        project.symlink_metadata()?.is_dir(),
        "choose a project directory without links"
    );
    let project = project.canonicalize()?;
    ensure!(
        !sdk.starts_with(&project) && !helper.starts_with(&project),
        "choose an SDK outside the project"
    );
    ensure!(
        project.join("pside.json").is_file(),
        "expected pside.json in the project directory"
    );

    Ok(project)
}

pub(super) fn new_destination(out: &Path, project: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    let dest = std::env::current_dir()?.join(out);
    let parent = dest
        .parent()
        .context("choose a new release directory")?
        .canonicalize()
        .context("locating the output parent directory")?;
    let dest = parent.join(dest.file_name().context("choose a new release directory")?);
    ensure!(
        !project.is_some_and(|p| dest.starts_with(p)),
        "choose an output outside the source project"
    );
    match dest.symlink_metadata() {
        Ok(_) => bail!("output already exists. Choose a new folder"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }

    Ok((parent, dest))
}

fn cache_root() -> Option<PathBuf> {
    let path = |var| std::env::var_os(var).map(PathBuf::from);
    if let Some(root) = path("PSIDE_CACHE_DIR") {
        return Some(root);
    }
    #[cfg(target_os = "macos")]
    let base = path("HOME")?.join("Library/Caches");
    #[cfg(windows)]
    let base =
        path("LOCALAPPDATA").or_else(|| path("USERPROFILE").map(|p| p.join("AppData/Local")))?;
    #[cfg(not(any(target_os = "macos", windows)))]
    let base = path("XDG_CACHE_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| path("HOME").map(|p| p.join(".cache")))?;
    Some(base.join("PsiDE"))
}

// Only grant the SDK its versioned cache. Never grant an entire user-selected
// directory, and keep the cache out of both the project and the trusted SDK.
fn cache_dir(root: &Path, sdk: &Path, project: Option<&Path>) -> Result<PathBuf> {
    ensure!(root.is_absolute(), "PSIDE_CACHE_DIR must be absolute");
    grant(root)?;
    let ancestor = root
        .ancestors()
        .find(|p| p.exists())
        .context("locating cache root")?;
    let suffix = root.strip_prefix(ancestor)?;
    ensure!(
        !root.is_symlink()
            && suffix
                .components()
                .all(|p| matches!(p, std::path::Component::Normal(_))),
        "choose a cache root without links or unresolved parent components"
    );
    let root = ancestor.canonicalize()?.join(suffix);
    let dir = root.join("compiler-v1");
    for protected in [Some(sdk), project].into_iter().flatten() {
        ensure!(
            !dir.starts_with(protected) && !protected.starts_with(&dir),
            "choose a cache outside the project and SDK"
        );
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        builder.mode(0o700).recursive(true).create(&root)?;
        let meta = root.symlink_metadata()?;
        // SAFETY: geteuid has no inputs or preconditions.
        ensure!(
            meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o022 == 0,
            "expected a safe compiler cache root"
        );
    }
    #[cfg(not(unix))]
    builder.recursive(true).create(&root)?;
    match private_dir(&dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        other => other?,
    }
    let meta = dir.symlink_metadata()?;
    ensure!(meta.is_dir(), "expected a cache directory without links");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no inputs or preconditions.
        ensure!(
            meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
            "expected a private cache directory"
        );
    }
    Ok(dir)
}

pub(super) fn allow_cache(cmd: &mut Command, sdk: &Path, project: Option<&Path>) -> Result<()> {
    let root = cache_root().context("set PSIDE_CACHE_DIR to an absolute path")?;
    let dir = cache_dir(&root, sdk, project)?;
    let path = grant(&dir)?;
    cmd.env("PSIDE_CACHE_DIR", dir.parent().unwrap())
        .arg(format!("--allow-fs-read={path}"))
        .arg(format!("--allow-fs-write={path}"));
    Ok(())
}

fn build(args: Args) -> Result<()> {
    let (sdk, helper) = trusted_sdk(&args.sdk)?;
    let project = source_dir(&args.project, &sdk, &helper)?;
    let (parent, dest) = new_destination(&args.out, Some(&project))?;
    let node = super::pside_verify::node()?.canonicalize()?;
    ensure!(
        !node.starts_with(&project),
        "choose a Node installation outside the project"
    );
    let temp = Scratch::new(&parent)?;
    let source = temp.0.join("source");
    let staging = temp.0.join("output");
    let release = staging.join("release");
    let mut remaining = 64 << 20;
    snapshot(&project, &source, &mut remaining, 0)?;
    private_dir(&staging)?;

    // Only SDK code runs on the host. No inherited credentials or preloads,
    // no subprocess/native-addon grants, and no Git or network build mode.
    // Older Node permission models do not mediate network I/O themselves.
    let mut cmd = Command::new(node);
    cmd.env_clear()
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", grant(&sdk)?))
        .arg(format!("--allow-fs-read={}", grant(&source)?))
        .arg(format!("--allow-fs-write={}", grant(&staging)?));
    args.jobs.configure(&mut cmd, &sdk)?;
    let mut clean_build = args.clean;
    if !args.clean || args.clear_cache {
        if let Err(e) = allow_cache(&mut cmd, &sdk, Some(&project)) {
            if args.clear_cache {
                return Err(e.context("cannot clear compiler cache"));
            }
            eprintln!("Compiler cache unavailable ({e}). Building clean.");
            clean_build = true;
        }
    }
    cmd.arg(helper)
        .arg("build")
        .arg(&source)
        .arg("--out")
        .arg(&release);
    let configured = source.join("build-profiles.json").try_exists()?;
    args.selection.forward(&mut cmd, &sdk, configured)?;
    if clean_build {
        cmd.arg("--clean");
    }
    if args.clear_cache {
        cmd.arg("--clear-cache");
    }
    let status = cmd.output().context("starting Node with the trusted SDK")?;
    let clean = |s: &[u8]| {
        String::from_utf8_lossy(s)
            .replace(release.to_string_lossy().as_ref(), &dest.to_string_lossy())
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect::<String>()
    };
    if !status.status.success() {
        eprint!("{}", clean(&status.stdout));
        bail!("build failed. {}", clean(&status.stderr).trim());
    }
    ensure!(
        release.symlink_metadata()?.is_dir()
            && release
                .join("source/pside.json")
                .symlink_metadata()?
                .is_file()
            && release.join("psibase.json").symlink_metadata()?.is_file(),
        "the SDK did not produce a complete release"
    );
    args.selection.check_output(&release, configured)?;
    install(&release, &dest)
        .context("installing the new release without overwriting existing files")?;
    print!("{}", clean(&status.stdout));
    eprint!("{}", clean(&status.stderr));
    Ok(())
}

pub(super) fn run(words: &[String]) -> Result<()> {
    build(Args::parse_from(
        std::iter::once("clpsi pside build").chain(words.iter().map(String::as_str)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_profile_is_a_single_named_choice() {
        let parse = |args: &[&str]| {
            Args::try_parse_from(
                ["build", "app", "--out", "out", "--sdk", "/sdk"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        assert!(parse(&["--profile", "debug"]).is_ok());
        assert!(parse(&["--profile=release"]).is_ok());
        assert!(parse(&["--profile", "debug", "--profile", "release"]).is_err());
        assert!(parse(&["--profile", "-Copt-level=1"]).is_err());
        assert!(parse(&["--profile=dev"]).is_err());
    }

    #[test]
    fn accepts_bounded_job_limits_and_documents_short_option() {
        let parse = |flag: &str| {
            Args::try_parse_from(["build", "a", "--out", "out", "--sdk", "/sdk", flag])
        };
        for flag in ["-j1", "--jobs=18", "-j256"] {
            assert!(parse(flag).is_ok());
        }
        for flag in ["-j0", "--jobs=-1", "-j257", "--jobs=auto", "--jobs"] {
            assert!(parse(flag).is_err());
        }
        let help = parse("--help").err().unwrap().to_string();
        assert!(help.contains("-j, --jobs <N>"));
    }

    #[test]
    fn build_cache_is_optional_and_confined() {
        let base = ["build", "a", "--out", "b", "--sdk", "/sdk"];
        let defaults = Args::try_parse_from(base).unwrap();
        assert!(!defaults.clean && !defaults.clear_cache);
        let flags =
            Args::try_parse_from(base.into_iter().chain(["--clean", "--clear-cache"])).unwrap();
        assert!(flags.clean && flags.clear_cache);
        let temp = Scratch::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let sdk = temp.0.join("sdk");
        let project = temp.0.join("project");
        let root = temp.0.join("cache");
        assert!(cache_dir(&sdk, &sdk, None).is_err());
        assert!(cache_dir(&project, &sdk, Some(&project)).is_err());
        assert!(cache_dir(Path::new("."), &sdk, None).is_err());
        let dir = cache_dir(&root, &sdk, None).unwrap();
        assert_eq!(dir, root.join("compiler-v1"));
        assert_eq!(cache_dir(&root, &sdk, None).unwrap(), dir);
        #[cfg(unix)]
        {
            let linked = temp.0.join("linked");
            std::os::unix::fs::symlink(&root, &linked).unwrap();
            assert!(cache_dir(&linked, &sdk, None).is_err());
            fs::remove_dir(&dir).unwrap();
            std::os::unix::fs::symlink(&temp.0, &dir).unwrap();
            assert!(cache_dir(&root, &sdk, None).is_err());
        }
    }

    #[test]
    fn no_publishing_flags_or_implicit_paths() {
        for option in ["--apply", "--sign", "--release", "--network", "--node"] {
            assert!(
                Args::try_parse_from(["build", "a", "--out", "out", "--sdk", "/sdk", option])
                    .is_err()
            );
        }
        assert!(Args::try_parse_from(["build", "a", "--sdk", "/sdk"]).is_err());
        let args = Args::try_parse_from(["build", "a", "--out", "out", "--sdk", "."]).unwrap();
        assert!(build(args).unwrap_err().to_string().contains("absolute"));
        assert!(grant(Path::new("/tmp/sdk*")).is_err());
    }

    #[test]
    fn source_snapshot_keeps_files_without_build_state_or_private_keys() {
        let test = Scratch::new(&std::env::temp_dir()).unwrap();
        let project = test.0.join("app");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::create_dir_all(project.join(".git")).unwrap();
        fs::create_dir_all(project.join("target")).unwrap();
        fs::write(project.join("src/lib.rs"), "abc").unwrap();
        let out = test.0.join("snapshot");
        let mut remaining = 3;
        snapshot(&project, &out, &mut remaining, 0).unwrap();
        assert_eq!(remaining, 0);
        fs::write(project.join("src/lib.rs"), "def").unwrap();
        assert_eq!(fs::read_to_string(out.join("src/lib.rs")).unwrap(), "abc");
        assert!(!out.join("target").exists());
        assert!(!out.join(".git").exists());
        fs::write(project.join("secret.KEY"), "").unwrap();
        let mut space = 4;
        assert!(snapshot(&project, &test.0.join("keys"), &mut space, 0).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_and_nested_workspaces_as_output() {
        use std::os::unix::fs::symlink;
        let test = Scratch::new(&std::env::temp_dir()).unwrap();
        let sdk = test.0.join("sdk");
        let project = test.0.join("project");
        fs::create_dir(&sdk).unwrap();
        fs::create_dir(&project).unwrap();
        fs::write(sdk.join("pside.mjs"), "").unwrap();
        fs::write(project.join("pside.json"), "{}").unwrap();
        let args = |project: &Path, out: PathBuf| Args {
            sdk: sdk.clone(),
            jobs: Default::default(),
            selection: Default::default(),
            project: project.to_path_buf(),
            out,
            clean: false,
            clear_cache: false,
        };
        assert!(build(args(&project, project.join("output")))
            .unwrap_err()
            .to_string()
            .contains("outside"));
        let root_link = test.0.join("linked");
        symlink(&project, &root_link).unwrap();
        assert!(build(args(&root_link, test.0.join("output")))
            .unwrap_err()
            .to_string()
            .contains("links"));
        symlink(&sdk, project.join("dependency")).unwrap();
        let mut space = 100;
        assert!(snapshot(&project, &test.0.join("snapshot"), &mut space, 0)
            .unwrap_err()
            .to_string()
            .contains("links"));
        symlink("missing", test.0.join("output")).unwrap();
        assert!(build(args(&project, test.0.join("output")))
            .unwrap_err()
            .to_string()
            .contains("already exists"));
    }

    #[test]
    fn release_install_never_replaces_an_existing_output() {
        let test = Scratch::new(&std::env::temp_dir()).unwrap();
        let source = test.0.join("new");
        let dest = test.0.join("release");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&dest).unwrap();
        fs::write(source.join("file"), "next").unwrap();
        assert!(install(&source, &dest).is_err());
        assert!(dest.read_dir().unwrap().next().is_none());
        fs::write(dest.join("file"), "previous").unwrap();
        assert!(install(&source, &dest).is_err());
        assert_eq!(fs::read_to_string(dest.join("file")).unwrap(), "previous");
        let selected = test.0.join("published");
        install(&source, &selected).unwrap();
        assert_eq!(fs::read_to_string(selected.join("file")).unwrap(), "next");
    }
}
