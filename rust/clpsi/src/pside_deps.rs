//! Local interface resolution. Writes are confined to a fresh output, with
//! the same project snapshot and SDK boundary as pside build.
use super::{pside_build as build, pside_verify as verify};
use anyhow::{ensure, Context, Result};
use clap::Parser;
use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside deps",
    about = "Inspect, pin or compare typed dependencies in the selected SDK",
    after_help = "Examples with CLPSI_PSIDE_SDK set to a trusted SDK directory
  clpsi pside deps list ./app
  clpsi pside deps add ./app --account tokens --methods getToken,transfer --out ./linked
  clpsi pside deps bindings ./app --account nft --out ./nft-bindings
  clpsi pside deps check ./app --network https://network.example
  clpsi pside deps vendor ./app --source ./date-lib --publisher dates --out ./draft

Omit --network for offline checks. Mutations save a new project. Inputs are never replaced."
)]
struct Args {
    #[arg(value_parser=["list","check","add","update","remove","bindings","vendor","export"])]
    action: String,
    /// Local project folder, or a built app folder for checking.
    project: PathBuf,
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    #[arg(long)]
    account: Option<String>,
    /// Comma-separated names. The default includes every action.
    #[arg(long)]
    methods: Option<String>,
    #[arg(long)]
    publisher: Option<String>,
    /// Local schema source, release, or library directory.
    #[arg(long, conflicts_with = "network")]
    source: Option<PathBuf>,
    /// Destination network. Private CAs use CLPSI_PSIDE_CA.
    #[arg(long)]
    network: Option<String>,
    /// Use PSIBASE_TOKEN only for reads on this explicitly chosen HTTPS network.
    #[arg(long, requires = "network")]
    use_login: bool,
    #[arg(long)]
    out: Option<PathBuf>,
    #[arg(long,default_value="text",value_parser=["text","json"])]
    report: String,
}
pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside deps").chain(words.iter().map(String::as_str)),
    );
    let (sdk, helper) = build::trusted_sdk(&args.sdk)?;
    let node = verify::node()?.canonicalize()?;
    let source_dir = |dir: &PathBuf| -> Result<PathBuf> {
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "expected a regular directory"
        );
        let path = dir.canonicalize()?;
        ensure!(
            !sdk.starts_with(&path) && !node.starts_with(&path),
            "choose a source outside the SDK and Node installation"
        );
        Ok(path)
    };
    let project = source_dir(&args.project)?;
    let extra = args.source.as_ref().map(source_dir).transpose()?;
    if let Some(network) = &args.network {
        verify::validate_origin(network)?;
    }
    let destination = args
        .out
        .as_ref()
        .map(|out| build::new_destination(out, Some(&project)))
        .transpose()?;
    let parent = destination
        .as_ref()
        .map(|(p, _)| p.clone())
        .unwrap_or_else(env::temp_dir);
    let tmp = build::Scratch::new(&parent.canonicalize()?)?;
    let mut cmd = Command::new(&node);
    cmd.env_clear()
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", build::grant(&sdk)?));
    let mut remaining = 64 << 20;
    let mut copy = |dir: &PathBuf, name: &str| -> Result<PathBuf> {
        let path = tmp.0.join(name);
        build::snapshot(dir, &path, &mut remaining, 0)?;
        cmd.arg(format!("--allow-fs-read={}", build::grant(&path)?));
        Ok(path)
    };
    let input = copy(&project, "input")?;
    let from = extra.as_ref().map(|path| copy(path, "extra")).transpose()?;
    let stage = tmp.0.join("stage");
    let output = stage.join("result");
    if destination.is_some() {
        build::private_dir(&stage)?;
        cmd.arg(format!("--allow-fs-read={}", build::grant(&stage)?))
            .arg(format!("--allow-fs-write={}", build::grant(&stage)?));
    }
    if args.network.is_some() {
        verify::allow_network(&mut cmd, &node, &sdk, true)?;
    }
    if args.use_login {
        let network = args.network.as_deref().context("missing network")?;
        ensure!(
            network.starts_with("https://"),
            "--use-login requires HTTPS"
        );
        let token = env::var("PSIBASE_TOKEN").context("set PSIBASE_TOKEN from psibase login")?;
        ensure!(!token.trim().is_empty(), "empty PSIBASE_TOKEN");
        cmd.env("CLPSI_LOGIN_NETWORK", network)
            .env("CLPSI_LOGIN_TOKEN", token);
    }
    cmd.arg(helper)
        .arg("deps")
        .arg(args.action)
        .arg(input)
        .arg("--report")
        .arg(args.report);
    if let Some(path) = from {
        cmd.arg("--source").arg(path);
    }
    if destination.is_some() {
        cmd.arg("--out").arg(&output);
    }
    for (k, v) in [
        ("--account", args.account),
        ("--network", args.network),
        ("--publisher", args.publisher),
        ("--methods", args.methods),
    ] {
        if let Some(value) = v {
            cmd.arg(k).arg(value);
        }
    }
    let status = cmd.status().context("starting PsiDE dependency tool")?;
    ensure!(status.success(), "dependency operation failed");
    if let Some((_, dest)) = destination {
        build::install(&output, &dest)?;
    }
    Ok(())
}
