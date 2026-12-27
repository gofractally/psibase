//! A local rebuild is outside the broker. No module from the app or network
//! can name a program, a bundle or an SDK. Nothing is extracted or executed
//! from the supplied archive. The trusted SDK runs its normal Wasm compilers.
use anyhow::{bail, Context, Result};
use clap::Parser;
use serde_json::Value;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Parser)]
#[command(
    name = "clpsi pside verify",
    about = "Rebuild a source-bearing ZIP, folder or App Store listing with your trusted PsiDE SDK"
)]
struct Args {
    /// The downloaded app with its source/ snapshot, or @account on --network.
    bundle: String,
    #[command(flatten)]
    selection: super::pside_sdk::Selection,
    #[command(flatten)]
    resources: super::pside_jobs::Resources,
    /// Also check a detached source record from build --release.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Show full per-file results as JSON.
    #[arg(long, default_value = "text", value_parser=["json","text"])]
    report: String,
}

pub(super) fn node() -> Result<PathBuf> {
    // Never resolve an executable relative to the untrusted project.
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|p| p.is_file())
        .context("install Node 22.13+ on an absolute PATH entry to use the offline PsiDE SDK")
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

pub(super) async fn run(opt: &crate::NodeOptions, words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside verify").chain(words.iter().map(String::as_str)),
    );
    let account = args.bundle.strip_prefix('@');
    let scratch = tempfile::tempdir()?;
    let path = if let Some(name) = account {
        args.selection.require_network()?;
        anyhow::ensure!(psibase_broker::valid_app(name), "invalid App Store account");
        scratch.path().join("release")
    } else {
        let input = Path::new(&args.bundle);
        anyhow::ensure!(
            !input.is_symlink() && (input.is_dir() || input.is_file()),
            "choose a ZIP or release directory without links"
        );
        input.canonicalize()?
    };
    let source = path.is_dir().then(|| path.join("source"));
    let sel = args
        .selection
        .select(
            opt,
            source.as_deref(),
            if account.is_some() {
                "remote"
            } else {
                "verify"
            },
        )
        .await?;
    let cid = if let Some(name) = account {
        eprintln!("Checking App Store listing and Files contents for @{name}");
        Some(
            crate::pside_store::fetch(sel.node.as_ref().context("select a network")?, name, &path)
                .await?,
        )
    } else {
        None
    };
    anyhow::ensure!(
        !sel.kit.dir.starts_with(&path),
        "keep the SDK outside the app"
    );
    let mut cmd = sel.kit.cmd("verify");
    cmd.arg(&path).args(["--report", "json"]);
    args.resources.configure(&mut cmd);
    if let Some(record) = args.record {
        cmd.arg("--record").arg(std::path::absolute(record)?);
    }
    let result = super::pside_jobs::run(&mut cmd, &[])?;
    let mut report: Value =
        serde_json::from_slice(&result.stdout).context("no verification report from native SDK")?;
    if let Some(cid) = cid {
        report["cid"] = Value::String(cid);
    }
    let ok = result.status.success()
        && matched(&report)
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
        for flag in ["-j1", "--jobs=18", "-j64"] {
            assert!(parse(flag).is_ok());
        }
        for flag in ["-j0", "--jobs=-1", "-j65", "--jobs=auto", "--jobs"] {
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
    fn require_an_explicit_network_for_app_store() {
        for good in ["https://network.tld", "http://test.localhost:4444"] {
            validate_origin(good).unwrap();
        }
        for bad in [
            "http://network.tld",
            "https://user:pass@network.tld",
            "https://network.tld/app",
            "https://network.tld?token=ab",
            "file:///a",
        ] {
            assert!(validate_origin(bad).is_err());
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
        for opt in ["--sign", "--apply", "--node", "--out", "--report=other"] {
            assert!(
                Args::try_parse_from(["verify", "bundle.zip", "--sdk", "/trusted", opt]).is_err()
            );
        }
        assert!(Args::try_parse_from([
            "verify",
            "bundle.zip",
            "--record",
            "record.json",
            "--offline"
        ])
        .is_ok());
    }
}
