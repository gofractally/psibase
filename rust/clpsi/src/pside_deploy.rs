//! Publish a reviewed package through the same Files and App Store driver
//! as PsiDE. Build and verification do not inherit publication authority.
use anyhow::{ensure, Context, Result};
use clap::Parser;
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside deploy",
    about = "Validate a release locally or stage it and request App Store installation"
)]
struct Args {
    /// A release folder created by clpsi pside build.
    release: PathBuf,
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    #[arg(long)]
    account: String,
    /// Network origin. Use HTTPS outside localhost.
    #[arg(long)]
    node: String,
    /// Publish the listing in the same transaction.
    #[arg(long)]
    list: bool,
    /// Required for uploading or signing. The default is a local check.
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    sign: Option<PathBuf>,
    #[arg(long)]
    ca: Option<PathBuf>,
    #[arg(long)]
    proxy: Option<String>,
    #[arg(long)]
    folder: Option<String>,
    #[arg(long)]
    psibase: Option<PathBuf>,
}

fn outside(file: &Path, root: &Path) -> Result<PathBuf> {
    let path = file
        .canonicalize()
        .context("locating a local deployment dependency")?;
    ensure!(
        path.is_file() && !path.starts_with(root),
        "select a file outside the release"
    );
    Ok(path)
}

pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::try_parse_from(
        std::iter::once("clpsi pside deploy").chain(words.iter().map(String::as_str)),
    )?;
    super::pside_verify::validate_origin(&args.node)?;
    ensure!(
        psibase_broker::valid_app(&args.account),
        "invalid primary app"
    );
    ensure!(
        args.release.symlink_metadata()?.is_dir(),
        "choose a release directory without links"
    );
    let root = args.release.canonicalize()?;
    let (sdk, helper) = super::pside_build::trusted_sdk(&args.sdk)?;
    ensure!(
        !sdk.starts_with(&root),
        "choose a trusted SDK outside the release"
    );
    let node = outside(&super::pside_verify::node()?, &root)?;
    let mut cmd = Command::new(node);
    cmd.current_dir(&sdk)
        .env_clear()
        .stdin(Stdio::null())
        .arg(helper)
        .arg("deploy")
        .arg(&root)
        .arg("--node")
        .arg(&args.node)
        .arg("--account")
        .arg(&args.account);
    if let Some(folder) = args.folder {
        cmd.arg("--folder").arg(folder);
    }
    if let Some(proxy) = args.proxy {
        cmd.arg("--proxy").arg(proxy);
    }
    if args.list {
        cmd.arg("--list");
    }
    if args.apply {
        let cli = match args.psibase {
            Some(file) => file,
            None => env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .filter(|p| p.is_absolute())
                .map(|p| {
                    p.join(if cfg!(windows) {
                        "psibase.exe"
                    } else {
                        "psibase"
                    })
                })
                .find(|p| p.is_file())
                .context("locate psibase with --psibase")?,
        };
        cmd.arg("--apply")
            .arg("--psibase")
            .arg(outside(&cli, &root)?);
        if let Some(file) = args.sign {
            cmd.arg("--sign").arg(outside(&file, &root)?);
        }
        if let Some(file) = args.ca {
            cmd.arg("--ca").arg(outside(&file, &root)?);
        }
        if let Some(token) = env::var_os("PSIBASE_TOKEN") {
            cmd.env("PSIBASE_TOKEN", token);
        }
    }
    ensure!(
        cmd.status()
            .context("launching the trusted App Store driver")?
            .success(),
        "PsiDE deployment did not complete"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publication_requires_explicit_flags() {
        let args = Args::try_parse_from([
            "deploy",
            "build",
            "--account",
            "git",
            "--node",
            "https://example.test",
            "--sdk",
            "/sdk",
        ])
        .unwrap();
        assert!(!args.apply && !args.list);
        assert!(args.sign.is_none());
    }
}
