//! A local rebuild is outside the broker. No module from the app or network
//! can name a program, a bundle or an SDK. Nothing is extracted or executed
//! from the supplied archive. The trusted SDK runs its normal Wasm compilers.
use anyhow::{bail, Context, Result};
use clap::Parser;
use serde_json::Value;
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside verify",
    about = "Rebuild a source-bearing ZIP, folder or App Store listing with your trusted PsiDE SDK (Node 22.13+)"
)]
struct Args {
    /// The downloaded app with its source/ snapshot, or @account on --network.
    bundle: String,
    /// Network origin to read for @account. For a private issuer set
    /// CLPSI_PSIDE_CA to the absolute path of a trusted PEM certificate.
    #[arg(long)]
    network: Option<String>,
    /// Absolute path to your trusted local PsiDE installation.
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    #[command(flatten)]
    jobs: super::pside_jobs::Jobs,
    #[command(flatten)]
    selection: super::pside_profile::Selection,
    /// Show full per-file results as JSON.
    #[arg(long, default_value = "text", value_parser=["json","text"])]
    report: String,
}

pub(super) fn node() -> Result<PathBuf> {
    if let Some(node) = super::pside_local::bundled_node() {
        return Ok(node);
    }
    // Never resolve an executable relative to the untrusted project.
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|p| p.is_file())
        .context("install Node 22.13+ on an absolute PATH entry to use the offline PsiDE SDK")
}

fn remote(args: &Args) -> Result<Option<&str>> {
    let network = match (args.bundle.strip_prefix('@'), args.network.as_deref()) {
        (None, None) => return Ok(None),
        (None, Some(_)) => bail!("--network requires an @account"),
        (Some(_), None) => bail!("supply --network https://network.tld for an @account"),
        (Some(name), Some(_)) if !psibase_broker::valid_app(name) => bail!("invalid app account"),
        (Some(_), Some(url)) => url,
    };
    validate_origin(network)?;
    Ok(Some(network))
}

pub(super) fn validate_origin(network: &str) -> Result<()> {
    let origin = url::Url::parse(network).context("invalid --network URL")?;
    let host = origin.host_str().context("missing --network host")?;
    let loopback =
        matches!(host, "localhost" | "127.0.0.1" | "[::1]") || host.ends_with(".localhost");
    if !(origin.scheme() == "https" || origin.scheme() == "http" && loopback)
        || !origin.username().is_empty()
        || origin.password().is_some()
        || origin.path() != "/"
        || origin.query().is_some()
        || origin.fragment().is_some()
    {
        bail!("use an HTTPS network origin without credentials, query or path (HTTP allowed for localhost)");
    }
    Ok(())
}

// Trust an extra issuer only for a requested network read. Keep the Node
// environment empty except for this explicit, single-file allowance.
fn attach_ca(child: &mut Command, pem: &Path) -> Result<()> {
    if !pem.is_absolute() {
        bail!("CLPSI_PSIDE_CA must be an absolute path to a trusted PEM file");
    }
    let path = pem.canonicalize().context("locating CLPSI_PSIDE_CA")?;
    let name = path.to_str().context("CLPSI_PSIDE_CA must be UTF-8")?;
    if !path.is_file() || name.contains('*') {
        bail!("CLPSI_PSIDE_CA must identify one regular file without wildcards");
    }
    child
        .env("NODE_EXTRA_CA_CERTS", name)
        .arg(format!("--allow-fs-read={name}"));
    Ok(())
}

pub(super) fn allow_network(
    child: &mut Command,
    executable: &Path,
    sdk: &Path,
    network: bool,
) -> Result<()> {
    if network {
        if let Some(pem) = env::var_os("CLPSI_PSIDE_CA") {
            attach_ca(child, Path::new(&pem))?;
        }
    }
    // Later Node releases control outbound traffic separately. Grant it
    // only to the explicit remote mode on runtimes supporting the flag.
    let help = Command::new(executable)
        .env_clear()
        .current_dir(&sdk)
        .arg("--help")
        .output()?;
    if String::from_utf8_lossy(&help.stdout).contains("--allow-net") {
        child.arg("--allow-net");
    }
    Ok(())
}

fn command(args: &Args, executable: &Path) -> Result<Command> {
    if !args.sdk.is_absolute() {
        bail!("choose an absolute path to your trusted PsiDE installation with --sdk");
    }
    let sdk = args
        .sdk
        .canonicalize()
        .context("locating the trusted SDK")?;
    let network = remote(args)?;
    let bundle = if network.is_some() {
        None
    } else {
        let input = Path::new(&args.bundle);
        if input.is_symlink() {
            bail!("select the app bundle directly instead of a symbolic link");
        }
        let path = input.canonicalize().context("locating the app bundle")?;
        if !path.is_file() && !path.is_dir() {
            bail!("choose a ZIP or an app directory");
        }
        if sdk.starts_with(&path) {
            bail!("select a trusted SDK outside the bundle");
        }
        Some(path)
    };
    let helper = sdk
        .join("pside.mjs")
        .canonicalize()
        .context("locating the trusted SDK's pside.mjs")?;
    if !helper.starts_with(&sdk) || !helper.is_file() {
        bail!("pside.mjs must be installed in the trusted SDK directory");
    }
    let mut child = Command::new(executable);
    // No inherited credentials, preloads, shell, writable directories,
    // subprocess permissions or project-controlled working directory.
    child
        .env_clear()
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .arg("--permission");
    args.jobs.configure(&mut child, &sdk)?;
    for path in std::iter::once(&sdk).chain(bundle.iter()) {
        let name = path
            .to_str()
            .context("the SDK and bundle paths must be UTF-8")?;
        if name.contains('*') {
            bail!("wildcards in SDK and bundle paths are not supported");
        }
        child.arg(format!("--allow-fs-read={name}"));
    }
    if network.is_some() {
        allow_network(&mut child, executable, &sdk, true)?;
    }
    let configured = bundle.as_ref().is_some_and(|dir| {
        dir.is_dir()
            && (dir.join("build-profile.json").exists()
                || dir.join("source/build-profiles.json").exists())
    });
    child.arg(helper).arg("verify");
    if let Some(url) = network {
        child.arg(&args.bundle).arg("--network").arg(url);
    } else if let Some(path) = bundle {
        child.arg(path);
    }
    args.selection.forward(&mut child, &sdk, configured)?;
    child.args(["--report", "json"]);
    Ok(child)
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(2048)
        .collect()
}

fn digest(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

// Accept an explicit successful rebuild with a complete, consistent set of
// file comparisons. A self-reported flag or process exit alone is insufficient.
fn matched(report: &Value) -> bool {
    let Some(files) = report["files"].as_array() else {
        return false;
    };
    report["ok"] == true
        && report["status"] == "verified"
        && report["errors"].as_array().is_some_and(Vec::is_empty)
        && ["source", "release", "sdk", "bundle"]
            .iter()
            .all(|key| digest(&report[key]))
        && files.iter().any(|row| row["kind"] == "generated")
        && files.iter().all(|row| {
            row["status"] == "match" && digest(&row["expected"]) && row["expected"] == row["actual"]
        })
}

pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside verify").chain(words.iter().map(String::as_str)),
    );
    let result = command(&args, &node()?)?
        .output()
        .context("starting Node with the trusted PsiDE SDK")?;
    let report: Value = serde_json::from_slice(&result.stdout).with_context(|| {
        format!("no valid JSON report from PsiDE. Check the trusted SDK and Node 22.13+ installation. {}", clean(&String::from_utf8_lossy(&result.stderr)))
    })?;
    let ok = result.status.success()
        && matched(&report)
        && args.selection.matches(
            &report["buildProfile"],
            report["files"].as_array().is_some_and(|entries| {
                entries
                    .iter()
                    .any(|row| row["path"] == "build-profile.json")
            }),
        )
        && args.bundle.strip_prefix('@').is_none_or(|name| {
            report["account"] == name
                && report["cid"]
                    .as_str()
                    .is_some_and(|cid| cid.starts_with("bafybei") && cid.len() == 59)
        });
    if !ok && (report["ok"] == true || report["status"] == "verified") {
        bail!("the trusted SDK returned an inconsistent verification report");
    }
    if args.report == "json" {
        println!("{report}");
    } else {
        if let Some(summary) = report["summary"].as_str() {
            println!("{}", clean(summary));
        }
        if let Some(name) = report["buildProfile"]["name"].as_str() {
            println!("profile   {}", clean(name));
        }
        let jobs = &report["jobs"];
        if let (Some(limit), Some(peak), Some(fallbacks)) = (
            jobs["limit"].as_u64(),
            jobs["peak"].as_u64(),
            jobs["fallbacks"].as_u64(),
        ) {
            println!("Compiler jobs  limit {limit} · peak {peak} · fallbacks {fallbacks}");
        }
        for key in [
            "status", "account", "sdk", "source", "release", "bundle", "cid",
        ] {
            if let Some(value) = report[key].as_str() {
                println!("{key:8}  {}", clean(value));
            }
        }
        for e in report["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            eprintln!("{}", clean(e));
        }
        for row in report["files"].as_array().into_iter().flatten() {
            if row["status"] != "match" {
                eprintln!(
                    "{}  {}  {}",
                    clean(row["status"].as_str().unwrap_or("unknown")),
                    clean(row["path"].as_str().unwrap_or("?")),
                    clean(row["reason"].as_str().unwrap_or_default())
                );
            }
        }
    }
    if !ok {
        bail!("the SDK could not reproduce every output from the supplied source");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_bounded_job_limits_and_documents_short_option() {
        let parse =
            |flag: &str| Args::try_parse_from(["verify", "bundle.zip", "--sdk", "/sdk", flag]);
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
    fn only_explicit_success_is_accepted() {
        let h = "a".repeat(64);
        let mut verified = json!({"ok":true,"status":"verified","errors":[],"source":h,"release":h,"sdk":h,"bundle":h,
            "files":[{"path":"site/index.html","status":"match","kind":"generated","expected":h,"actual":h}]});
        assert!(matched(&verified));
        verified["files"][0]["actual"] = json!("b".repeat(64));
        assert!(!matched(&verified));
        for result in [
            json!(null),
            json!({"ok":true}),
            json!({"status":"verified"}),
            json!({"ok":"true","status":"verified"}),
            json!({"ok":true,"status":"partial"}),
        ] {
            assert!(!matched(&result));
        }
    }

    #[test]
    fn verify_requires_a_capable_sdk_and_forwards_only_explicit_profiles() {
        use crate::pside_build::Scratch;
        use std::fs;
        let root = Scratch::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let sdk = root.0.join("sdk");
        let bundle = root.0.join("bundle");
        fs::create_dir(&sdk).unwrap();
        fs::create_dir(&bundle).unwrap();
        fs::write(sdk.join("pside.mjs"), "").unwrap();
        let parse = |extra: &[&str]| {
            Args::try_parse_from(
                [
                    "verify",
                    bundle.to_str().unwrap(),
                    "--sdk",
                    sdk.to_str().unwrap(),
                ]
                .into_iter()
                .chain(extra.iter().copied()),
            )
            .unwrap()
        };
        let cmd = |extra: &[&str]| command(&parse(extra), Path::new("/node"));
        assert!(cmd(&[]).is_ok());
        assert!(cmd(&["--profile=debug"]).is_err());
        fs::write(bundle.join("build-profile.json"), "{}").unwrap();
        assert!(cmd(&[]).is_err());
        fs::write(sdk.join("build-profiles.mjs"), "").unwrap();
        assert!(!cmd(&[]).unwrap().get_args().any(|s| s == "--profile"));
        let explicit = cmd(&["--profile=release"]).unwrap();
        let words = explicit
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(words.ends_with(&["--profile", "release", "--report", "json"]));
    }

    #[test]
    fn require_an_explicit_network_for_app_store() {
        let mut args = Args {
            bundle: "@tickets".into(),
            network: None,
            sdk: "/trusted".into(),
            jobs: Default::default(),
            selection: Default::default(),
            report: "json".into(),
        };
        assert!(remote(&args).is_err());
        for url in [
            "https://network.tld",
            "http://test.localhost:4444",
            "http://127.0.0.1:1234",
        ] {
            args.network = Some(url.into());
            assert_eq!(remote(&args).unwrap(), Some(url));
        }
        for url in [
            "http://network.tld",
            "https://user:pass@network.tld",
            "https://network.tld/app",
            "https://network.tld?token=ab",
            "file:///a",
        ] {
            args.network = Some(url.into());
            assert!(remote(&args).is_err());
        }
        args.network = Some("https://network.tld".into());
        for name in ["@", "@wrong.name", "bundle.zip", "--key"] {
            args.bundle = name.to_string();
            assert!(remote(&args).is_err());
        }
    }

    #[test]
    fn extra_issuer_grants_read_access_to_one_canonical_file() {
        let mut cmd = Command::new("node");
        cmd.env_clear();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(attach_ca(&mut cmd, Path::new("issuer.pem")).is_err());
        assert!(attach_ca(&mut cmd, root).is_err());
        assert!(attach_ca(&mut cmd, &root.join("missing-issuer.pem")).is_err());
        let sample = root.join("src/../Cargo.toml");
        attach_ca(&mut cmd, &sample).unwrap();
        let path = sample.canonicalize().unwrap();
        assert_eq!(
            cmd.get_envs().collect::<Vec<_>>(),
            vec![("NODE_EXTRA_CA_CERTS".as_ref(), Some(path.as_os_str()))]
        );
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            vec![std::ffi::OsString::from(format!(
                "--allow-fs-read={}",
                path.display()
            ))]
        );
    }

    #[test]
    fn restrict_flags_and_require_a_trusted_sdk() {
        for opt in [
            "--sign",
            "--record",
            "--apply",
            "--node",
            "--out",
            "--report=other",
            "--profile=other",
        ] {
            assert!(
                Args::try_parse_from(["verify", "bundle.zip", "--sdk", "/trusted", opt]).is_err()
            );
        }
        let args = Args::try_parse_from([
            "verify",
            "bundle.zip",
            "--sdk",
            "./project",
            "--report",
            "json",
        ])
        .unwrap();
        assert!(command(&args, Path::new("/node")).is_err());
    }
}
