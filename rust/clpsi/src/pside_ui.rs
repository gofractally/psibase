//! Run a local source tree through the trusted SDK's browser test harness.
//! Only the operator can choose this command, its SDK and its input tree.
//! Unlike verify, this intentionally runs edited app code in a test frame.
use anyhow::{bail, Context, Result};
use clap::Parser;
use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside test-ui",
    about = "Run Tickets test/home.json in a fresh local Home preview (Node 22+, Playwright Core and a browser)"
)]
struct Args {
    /// Local source directory. Defaults to the SDK's Tickets example.
    project: Option<PathBuf>,
    /// Absolute path to the trusted local PsiDE installation.
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    #[arg(long, default_value = "chromium", value_parser = ["chromium", "webkit"])]
    browser: String,
    #[arg(long, default_value = "text", value_parser = ["text", "json"])]
    report: String,
}

fn command(args: Args) -> Result<Command> {
    if !args.sdk.is_absolute() {
        bail!("choose an absolute path to your trusted PsiDE installation with --sdk");
    }
    let sdk = args
        .sdk
        .canonicalize()
        .context("locating the trusted SDK")?;
    let project = args
        .project
        .unwrap_or_else(|| sdk.join("examples/tickets"))
        .canonicalize()
        .context("locating the project directory")?;
    if !project.is_dir() || sdk.starts_with(&project) || !project.join("test/home.json").is_file() {
        bail!("choose a Tickets project with test/home.json separate from the trusted SDK root");
    }
    let runner = sdk
        .join("test-ui.mjs")
        .canonicalize()
        .context("locating the trusted SDK's test-ui.mjs")?;
    if !runner.is_file() || !runner.starts_with(&sdk) || runner.starts_with(&project) {
        bail!("test-ui.mjs must be part of the trusted SDK outside the app");
    }
    let mut cmd = Command::new(super::pside_verify::node()?);
    cmd.current_dir(sdk).env_clear().stdin(Stdio::null());
    // Playwright needs access to its installed engines. Do not inherit
    // deploy credentials, Node preloads or the user's clpsi session settings.
    for key in [
        "PATH",
        "HOME",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SystemRoot",
        "USERPROFILE",
        "LOCALAPPDATA",
        "PLAYWRIGHT_BROWSERS_PATH",
        "PLAYWRIGHT_CORE",
        "CHROME",
        "WEBKIT",
    ] {
        if let Some(val) = env::var_os(key) {
            cmd.env(key, val);
        }
    }
    cmd.arg(runner)
        .arg(project)
        .arg(args.browser)
        .arg(args.report);
    Ok(cmd)
}

pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside test-ui").chain(words.iter().map(String::as_str)),
    );
    if !command(args)?
        .status()
        .context("starting the local browser test")?
        .success()
    {
        bail!("Home UI test did not pass");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ui_tests_only_take_local_inputs() {
        for option in [
            "--network",
            "--sign",
            "--apply",
            "--browser=external",
            "--report=html",
        ] {
            assert!(Args::try_parse_from(["test-ui", "--sdk", "/sdk", option]).is_err());
        }
        let args = Args::try_parse_from(["test-ui", "--sdk", ".", "--browser", "webkit"]).unwrap();
        assert!(command(args).is_err());
    }
}
