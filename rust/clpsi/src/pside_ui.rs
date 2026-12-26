//! Run a local source tree through the trusted SDK's browser test harness.
//! Only the operator can choose this command, its SDK and its input tree.
//! Unlike verify, this intentionally runs edited app code in a test frame.
use anyhow::{bail, Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser};
use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside test-ui",
    about = "Run tests/ui.json or native tests/home.json in a local preview (Node 22.13+, Playwright Core and a browser)"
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

// Legacy checkouts use release/psibase.json and test/. The SDK reads
// the manifest to select the same UI scenario as the interactive editor.
fn has_ui_inputs(has: impl Fn(&str) -> bool) -> bool {
    has("pside.json")
        && (has("psibase.json") || has("release/psibase.json"))
        && [
            "tests/home.json",
            "tests/ui.json",
            "test/home.json",
            "test/ui.json",
        ]
        .into_iter()
        .any(has)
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
    if !project.is_dir()
        || sdk.starts_with(&project)
        || !has_ui_inputs(|path| project.join(path).is_file())
    {
        bail!("choose a PsiDE project with tests/ui.json or tests/home.json separate from the trusted SDK root");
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
    browser_environment(&mut cmd);
    cmd.arg(runner)
        .arg(project)
        .arg(args.browser)
        .arg(args.report);
    Ok(cmd)
}

pub(super) fn browser_environment(cmd: &mut Command) {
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
}

pub(super) fn run(words: &[String], efficiency: bool) -> Result<()> {
    let mut cli = Args::command();
    if efficiency {
        cli = cli.name("clpsi pside efficiency").about("Measure a local app's action, PQL, event, live update and row traffic during its browser tests");
    }
    let argv = std::iter::once(cli.get_name()).chain(words.iter().map(String::as_str));
    let args = Args::from_arg_matches(&cli.clone().get_matches_from(argv))?;
    let mut cmd = command(args)?;
    if efficiency {
        cmd.arg("efficiency");
    }
    if !cmd
        .status()
        .context("starting the local browser test")?
        .success()
    {
        bail!("UI test did not pass");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_application_and_legacy_ui_scripts() {
        for (manifest, tests) in [("psibase.json", "tests"), ("release/psibase.json", "test")] {
            for scenario in ["ui.json", "home.json"] {
                let script = format!("{tests}/{scenario}");
                let files = ["pside.json", manifest, &script];
                assert!(has_ui_inputs(|path| files.contains(&path)));
                for absent in files {
                    assert!(!has_ui_inputs(
                        |path| path != absent && files.contains(&path)
                    ));
                }
            }
        }
    }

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
