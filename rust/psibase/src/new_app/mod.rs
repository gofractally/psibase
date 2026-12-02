//! `psibase new`: scaffolds a standalone app (package, service, plugin, and UI)
//! that builds outside the psibase repository.

use anyhow::{anyhow, bail, Context};
use clap::Args;
use include_dir::{include_dir, Dir};
use psibase::ExactAccountNumber;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

static TEMPLATE: Dir = include_dir!("$CARGO_MANIFEST_DIR/src/new_app/template");

/// WIT files (from the SDK's share/psibase/wit) that the template's plugin imports
const TEMPLATE_WIT: &[&str] = &[
    "host-client.wit",
    "host-http.wit",
    "host-types.wit",
    "transact-plugin.wit",
];

/// psibase crates the template depends on directly. Their source must match
/// the cargo-psibase used to build the app.
const PSIBASE_CRATES: &[&str] = &["psibase", "psibase_service"];

/// Repository for git dependencies when the commit was embedded at build time
const DEFAULT_GIT_URL: &str = "https://github.com/avelsi-io/psibase";

/// Crate names the generated project depends on, which the app's crates must not shadow
const RESERVED_CRATES: &[&str] = &[
    "psibase",
    "psibase_service",
    "async-graphql",
    "serde",
    "serde_json",
    "wit-bindgen-rt",
    "std",
    "core",
    "alloc",
    "test",
    "proc_macro",
];

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro", "override",
    "priv", "try", "typeof", "unsized", "virtual", "yield",
];

#[derive(Args, Debug)]
pub struct NewArgs {
    /// Account name of the app's service, e.g. "my-app". Lowercase letters
    /// and digits, with '-' between words; each word starts with a letter.
    name: String,

    /// Directory to create [default: ./NAME]
    #[clap(long, value_name = "DIR")]
    path: Option<PathBuf>,

    /// Name of the psibase package [default: NAME in PascalCase]
    #[clap(long, value_name = "NAME")]
    package_name: Option<String>,

    /// Use path dependencies on the psibase crates in this psibase source tree
    #[clap(long, value_name = "DIR", group = "source")]
    psibase_src: Option<PathBuf>,

    /// Use git dependencies on the psibase crates at this commit or tag
    #[clap(long, value_name = "REV", group = "source")]
    git_rev: Option<String>,

    /// Repository for --git-rev [default: the remote of the source tree this
    /// psibase was built from, else https://github.com/avelsi-io/psibase]
    #[clap(long, value_name = "URL", requires = "git_rev")]
    git_url: Option<String>,

    /// Use the psibase crates from crates.io
    #[clap(long, group = "source")]
    crates_io: bool,
}

/// Where the generated app gets the psibase crates from
#[derive(Debug, PartialEq)]
enum CrateSource {
    Git { url: String, rev: String },
    Path(PathBuf),
    CratesIo,
}

impl CrateSource {
    /// The `[workspace.dependencies]` value for psibase crate `name`
    fn dependency(&self, name: &str) -> String {
        let s = |v: &str| toml::Value::String(v.to_string()).to_string();
        match self {
            CrateSource::Git { url, rev } => format!("{{ git = {}, rev = {} }}", s(url), s(rev)),
            CrateSource::Path(tree) => {
                let dir = tree.join("rust").join(name);
                format!("{{ path = {} }}", s(&dir.to_string_lossy()))
            }
            CrateSource::CratesIo => s(env!("CARGO_PKG_VERSION")),
        }
    }
}

impl fmt::Display for CrateSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CrateSource::Git { url, rev } => write!(f, "git {url} at {rev}"),
            CrateSource::Path(tree) => write!(f, "{}", tree.display()),
            CrateSource::CratesIo => write!(f, "crates.io {}", env!("CARGO_PKG_VERSION")),
        }
    }
}

/// The psibase source tree this binary was built from, if it is still there.
/// Its crates match this CLI and its cargo-psibase; crates.io may not.
fn build_source_tree() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
    root.join("rust/psibase/src/new_app/mod.rs")
        .is_file()
        .then(|| root.to_path_buf())
}

fn git(tree: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Rewrites SSH remotes to HTTPS, which cargo can fetch without SSH keys.
fn https_url(url: &str) -> String {
    let url = url.trim();
    let rest = url
        .strip_prefix("git@")
        .map(|r| r.replacen(':', "/", 1))
        .or_else(|| url.strip_prefix("ssh://git@").map(str::to_string));
    match rest {
        Some(rest) => format!("https://{}", rest.trim_end_matches(".git")),
        None => url.to_string(),
    }
}

/// The commit a git dependency on `tree` should use, or why there isn't one.
fn pushed_commit(tree: &Path) -> Result<(String, String), String> {
    let rev = git(tree, &["rev-parse", "HEAD"]).ok_or("it is not a git checkout")?;
    let dirty = git(tree, &["status", "--porcelain", "--", "rust"]).unwrap_or_default();
    if !dirty.is_empty() {
        return Err("its rust/ directory has uncommitted changes".into());
    }
    // Remote-tracking branches that contain HEAD, e.g. "origin/main"
    let branches = git(tree, &["branch", "-r", "--contains", "HEAD"]).unwrap_or_default();
    let remote = branches
        .lines()
        .map(str::trim)
        .find(|b| !b.contains(" -> "))
        .and_then(|b| b.split_once('/'))
        .map(|(remote, _)| remote.to_string())
        .ok_or("its HEAD is not on any remote branch")?;
    let url = git(tree, &["remote", "get-url", &remote]).ok_or("its remote has no URL")?;
    Ok((https_url(&url), rev))
}

fn resolve_source(args: &NewArgs) -> Result<CrateSource, anyhow::Error> {
    if let Some(src) = &args.psibase_src {
        let src = src
            .canonicalize()
            .with_context(|| format!("--psibase-src {}", src.display()))?;
        for name in PSIBASE_CRATES {
            if !src.join("rust").join(name).join("Cargo.toml").is_file() {
                bail!(
                    "--psibase-src {} does not look like a psibase source tree (no rust/{name}/Cargo.toml)",
                    src.display()
                );
            }
        }
        return Ok(CrateSource::Path(src));
    }
    if let Some(rev) = &args.git_rev {
        let url = match &args.git_url {
            Some(url) => url.clone(),
            None => build_source_tree()
                .and_then(|tree| git(&tree, &["remote", "get-url", "origin"]))
                .map(|url| https_url(&url))
                .unwrap_or_else(|| DEFAULT_GIT_URL.to_string()),
        };
        return Ok(CrateSource::Git {
            url,
            rev: rev.clone(),
        });
    }
    if args.crates_io {
        return Ok(CrateSource::CratesIo);
    }
    if let Some(tree) = build_source_tree() {
        return Ok(match pushed_commit(&tree) {
            Ok((url, rev)) => CrateSource::Git { url, rev },
            Err(why) => {
                println!(
                    "Not using git dependencies because {} is not usable from git: {why}. \
                     Using path dependencies on it instead.",
                    tree.display()
                );
                CrateSource::Path(tree)
            }
        });
    }
    // Set by builds that have no source tree at runtime, such as Nix
    if let Some(rev) = option_env!("PSIBASE_GIT_REV").filter(|r| !r.is_empty()) {
        let url = option_env!("PSIBASE_GIT_URL").unwrap_or(DEFAULT_GIT_URL);
        return Ok(CrateSource::Git {
            url: url.to_string(),
            rev: rev.to_string(),
        });
    }
    Ok(CrateSource::CratesIo)
}

fn validate_name(name: &str) -> Result<(), anyhow::Error> {
    // WIT package namespaces are kebab-case words that each start with a letter
    let words_ok = !name.is_empty()
        && name.split('-').all(|word| {
            let mut chars = word.chars();
            matches!(chars.next(), Some('a'..='z'))
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        });
    if !words_ok {
        bail!(
            "invalid app name \"{name}\": use lowercase letters and digits, with '-' between \
             words, and start each word with a letter (e.g. \"my-app\")"
        );
    }
    ExactAccountNumber::from_str(name)
        .map_err(|e| anyhow!("invalid app name \"{name}\": not a valid account name ({e})"))?;
    let ident = name.replace('-', "_");
    if RUST_KEYWORDS.contains(&ident.as_str()) {
        bail!("invalid app name \"{name}\": it is a Rust keyword");
    }
    if RESERVED_CRATES.contains(&name) || RESERVED_CRATES.contains(&ident.as_str()) {
        bail!("invalid app name \"{name}\": it clashes with a crate the app depends on");
    }
    Ok(())
}

fn pascal_case(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn validate_package_name(name: &str) -> Result<(), anyhow::Error> {
    let ok = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !ok {
        bail!(
            "invalid package name \"{name}\": use letters, digits and '-', starting with a letter"
        );
    }
    Ok(())
}

fn render(text: &str, vars: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("{{{{{key}}}}}"), value);
    }
    out
}

fn output_path(template_path: &Path) -> PathBuf {
    let path = template_path.with_extension("");
    match path.file_name().and_then(|n| n.to_str()) {
        Some("gitignore") => path.with_file_name(".gitignore"),
        _ => path,
    }
}

fn write_template(dir: &Dir, dest: &Path, vars: &[(&str, &str)]) -> Result<(), anyhow::Error> {
    for file in dir.files() {
        let text = file
            .contents_utf8()
            .ok_or_else(|| anyhow!("template file {} is not UTF-8", file.path().display()))?;
        let out = dest.join(output_path(file.path()));
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&out, render(text, vars))
            .with_context(|| format!("writing {}", out.display()))?;
    }
    for sub in dir.dirs() {
        write_template(sub, dest, vars)?;
    }
    Ok(())
}

fn copy_wit(wit_dir: &Path, dest: &Path) -> Result<(), anyhow::Error> {
    let deps = dest.join("plugin/wit/deps");
    fs::create_dir_all(&deps)?;
    for name in TEMPLATE_WIT {
        let src = wit_dir.join(name);
        fs::copy(&src, deps.join(name)).with_context(|| {
            format!(
                "copying {}. The psibase SDK's share/psibase/wit directory is missing or \
                 incomplete; rebuild or reinstall psibase",
                src.display()
            )
        })?;
    }
    Ok(())
}

pub fn new_app(args: &NewArgs, data_dir: &Path) -> Result<(), anyhow::Error> {
    let name = args.name.as_str();
    validate_name(name)?;
    let package = match &args.package_name {
        Some(package) => package.clone(),
        None => pascal_case(name),
    };
    validate_package_name(&package)?;
    let source = resolve_source(args)?;

    let wit_dir = data_dir.join("wit");
    if !wit_dir.is_dir() {
        bail!(
            "{} not found. `psibase new` copies plugin interfaces from the psibase SDK; \
             use a psibase built with its SDK data (e.g. build/rust/release/psibase after a \
             full build, or an installed psidk)",
            wit_dir.display()
        );
    }

    let dest = args.path.clone().unwrap_or_else(|| PathBuf::from(name));
    if dest.exists() && fs::read_dir(&dest)?.next().is_some() {
        bail!("{} already exists and is not empty", dest.display());
    }

    let ident = name.replace('-', "_");
    let vars = [
        ("service", name),
        ("ident", ident.as_str()),
        ("package", package.as_str()),
        ("psibase_version", env!("CARGO_PKG_VERSION")),
    ];
    let source_desc = source.to_string();
    let psibase_dep = source.dependency("psibase");
    let psibase_service_dep = source.dependency("psibase_service");
    let vars = [
        &vars[..],
        &[
            ("psibase_source", source_desc.as_str()),
            ("psibase_dep", psibase_dep.as_str()),
            ("psibase_service_dep", psibase_service_dep.as_str()),
        ],
    ]
    .concat();

    fs::create_dir_all(&dest)?;
    write_template(&TEMPLATE, &dest, &vars)?;
    copy_wit(&wit_dir, &dest)?;

    println!("Using psibase crates from {source}");
    println!(
        "Created {package} in {}\n\n\
         Next steps:\n  \
         cd {}\n  \
         cargo psibase install        # build and install on http://psibase.localhost:8080/\n\n\
         Then open http://{name}.psibase.localhost:8080/",
        dest.display(),
        dest.display(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["myapp", "my-app", "app2", "a-b2-c"] {
            validate_name(ok).unwrap();
        }
        for bad in [
            "",
            "MyApp",
            "my_app",
            "2app",
            "my--app",
            "my-app-",
            "-app",
            "my-2app",
            "type",
            "psibase",
            "serde-json",
            "averyveryverylongappname",
        ] {
            assert!(validate_name(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn pascal() {
        assert_eq!(pascal_case("my-app"), "MyApp");
        assert_eq!(pascal_case("counter"), "Counter");
    }

    #[test]
    fn ssh_urls_become_https() {
        assert_eq!(
            https_url("git@github.com:avelsi-io/psibase.git"),
            "https://github.com/avelsi-io/psibase"
        );
        assert_eq!(
            https_url("ssh://git@github.com/avelsi-io/psibase.git"),
            "https://github.com/avelsi-io/psibase"
        );
        assert_eq!(
            https_url("https://github.com/avelsi-io/psibase"),
            "https://github.com/avelsi-io/psibase"
        );
    }

    #[test]
    fn dependency_specs() {
        let git = CrateSource::Git {
            url: "https://example.com/psibase".into(),
            rev: "abc123".into(),
        };
        assert_eq!(
            git.dependency("psibase"),
            r#"{ git = "https://example.com/psibase", rev = "abc123" }"#
        );
        let path = CrateSource::Path("/src/psibase".into());
        assert_eq!(
            path.dependency("psibase_service"),
            r#"{ path = "/src/psibase/rust/psibase_service" }"#
        );
        assert_eq!(
            CrateSource::CratesIo.dependency("psibase"),
            format!("\"{}\"", env!("CARGO_PKG_VERSION"))
        );
    }

    /// A repo whose HEAD is pushed gives a git source; local changes or an
    /// unpushed HEAD do not.
    #[test]
    fn pushed_commit_detection() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, tree) = (tmp.path().join("bare.git"), tmp.path().join("tree"));
        let run = |dir: &Path, args: &[&str]| {
            let ok = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        fs::create_dir_all(tree.join("rust")).unwrap();
        run(
            tmp.path(),
            &["init", "-q", "--bare", bare.to_str().unwrap()],
        );
        run(&tree, &["init", "-q"]);
        run(
            &tree,
            &["remote", "add", "origin", "git@example.com:org/psibase.git"],
        );
        fs::write(tree.join("rust/a"), "1").unwrap();
        run(&tree, &["add", "."]);
        run(&tree, &["commit", "-qm", "one"]);

        assert!(pushed_commit(&tree)
            .unwrap_err()
            .contains("not on any remote branch"));

        run(
            &tree,
            &[
                "remote",
                "set-url",
                "--push",
                "origin",
                bare.to_str().unwrap(),
            ],
        );
        run(&tree, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
        run(
            &tree,
            &[
                "fetch",
                "-q",
                bare.to_str().unwrap(),
                "main:refs/remotes/origin/main",
            ],
        );
        let (url, rev) = pushed_commit(&tree).unwrap();
        assert_eq!(url, "https://example.com/org/psibase");
        assert_eq!(rev.len(), 40);

        fs::write(tree.join("rust/a"), "2").unwrap();
        assert!(pushed_commit(&tree).unwrap_err().contains("uncommitted"));
    }

    #[test]
    fn render_only_known_keys() {
        let vars = [("service", "x")];
        assert_eq!(render("{{service}} {{ count }}", &vars), "x {{ count }}");
    }
}
