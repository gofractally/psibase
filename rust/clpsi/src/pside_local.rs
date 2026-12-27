//! Local PsiDE commands are selected only on the user's command line. A client
//! plugin (including one supplied by --dev) cannot choose a host executable.
use super::{pside_build, pside_verify};
use anyhow::{ensure, Context, Result};
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const HELP: &str = "Usage: clpsi pside COMMAND [ARGS]

Local commands use the installed PsiDE SDK, CLPSI_PSIDE_SDK or --sdk /absolute/path
  test [DIR]             Run the editor's project tests (default: current directory)
  audit [DIR]            Review project source and show coding standards
  build DIR --out DIR    Build a new directory with optional --profile debug|release
  verify BUNDLE          Rebuild a bundle and optionally require --profile debug|release
  debug DIR              Run one local Wasm method with source lines
  locate BUNDLE          Map --module FILE --offset BYTE to a debug source line
  deps ACTION DIR        Manage project dependencies
  agent                  Use the coding assistant or local project tools
  test-ui [DIR]          Run the original browser scenario harness
  efficiency [DIR]       Measure action, query, event and row traffic

Deployment requires explicit SDK selection
  deploy DIR --sdk PATH  Validate or install a release (see deploy --help)

Run clpsi pside test --help or clpsi pside audit --help for options.
The test and audit commands need no login or chain.

App commands use the network plugin or an explicit --dev override
  clpsi pside                            Open the terminal view
  clpsi pside templates                  List templates
  clpsi pside new NAME -o FILE.zip       Create a starter
  clpsi pside test tickets               Run the legacy demo when no tickets directory exists
  clpsi pside test file PATH             Run one legacy chain script

Use ./tickets or ./file to explicitly select a local project.";

fn resources(exe: &Path) -> Option<&Path> {
    // Both Contents/Resources/bin and Contents/Resources/lib/PsiDE/bin
    // contain clpsi. Never search the current (possibly untrusted) project.
    let directory = exe.parent()?;
    if directory.ends_with("Contents/Resources/bin") {
        directory.parent()
    } else if directory.ends_with("Contents/Resources/lib/PsiDE/bin") {
        directory.ancestors().nth(3)
    } else {
        None
    }
}

pub(super) fn bundled_node() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?.canonicalize().ok()?;
    let root = resources(&exe)?;
    let node = root.join("runtime/node");
    (node.is_file() && node.canonicalize().ok()? == node).then_some(node)
}

fn bundled_sdk() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?.canonicalize().ok()?;
    let root = resources(&exe)?;
    let sdk = root.join("lib/PsiDE");
    (sdk.join("pside.mjs").is_file() && sdk.canonicalize().ok()? == sdk).then_some(sdk)
}

// Keep the existing clap parsers and their explicit --sdk and environment
// precedence for build, verify, deps, agent and test-ui.
pub(super) fn defaults(words: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    if env::var_os("CLPSI_PSIDE_SDK").is_none()
        && !words
            .iter()
            .take_while(|s| *s != "--")
            .any(|s| s == "--sdk" || s.starts_with("--sdk="))
    {
        if let Some(sdk) = bundled_sdk().and_then(|s| s.into_os_string().into_string().ok()) {
            result.push(format!("--sdk={sdk}"));
        }
    }
    result.extend_from_slice(words);
    result
}

// The Node driver owns the command syntax. Remove only clpsi's SDK selector.
fn split_sdk(args: &[String]) -> Result<(Option<PathBuf>, Vec<&str>)> {
    let mut sdk = None;
    let mut passthrough = Vec::new();
    let mut it = args.iter().map(String::as_str);
    while let Some(word) = it.next() {
        if word == "--" {
            passthrough.push(word);
            passthrough.extend(it);
            break;
        }
        // A suite/case label supplied as a value must not select an SDK.
        if matches!(word, "--suite" | "--case" | "--report" | "--browser") {
            passthrough.push(word);
            passthrough.extend(it.next());
            continue;
        }
        let value = if word == "--sdk" {
            it.next().context("expected an absolute path after --sdk")?
        } else if let Some(value) = word.strip_prefix("--sdk=") {
            value
        } else {
            passthrough.push(word);
            continue;
        };
        ensure!(sdk.is_none(), "supply --sdk only once");
        ensure!(
            Path::new(value).is_absolute(),
            "select your trusted SDK by absolute path with --sdk"
        );
        sdk = Some(PathBuf::from(value));
    }
    Ok((sdk, passthrough))
}

// Only preserve the two exact legacy plugin forms. Unknown arguments, typos
// and missing project paths must never fall back to a downloaded plugin.
pub(super) fn legacy(args: &[String]) -> bool {
    let Some((first, rest)) = args.split_first() else {
        return false;
    };
    if !matches!(first.as_str(), "tickets" | "file")
        || !matches!(Path::new(first).symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    {
        return false;
    }
    let tail = match rest {
        [path, tail @ ..] if first == "file" && !path.starts_with('-') => tail,
        tail if first == "tickets" => tail,
        _ => return false,
    };
    tail.is_empty()
        || matches!(tail,[report,value] if report=="--report" && matches!(value.as_str(),"json"|"text"))
        || matches!(tail,[report] if matches!(report.as_str(),"--report=json"|"--report=text"))
}

pub(super) fn help() -> Result<()> {
    println!("{HELP}");
    Ok(())
}

// Refuse host code inside the source tree, even if a developer launches the
// command via a package manager that prepends a project directory to PATH.
// The SDK still parses the command and reports invalid arguments itself.
fn project_directory(pass: &[&str]) -> Option<PathBuf> {
    let mut args = pass.iter().copied();
    let mut dir = ".";
    while let Some(arg) = args.next() {
        match arg {
            "--suite" | "--case" | "--report" | "--browser" => {
                args.next();
            }
            "--" => {
                dir = args.next().unwrap_or(".");
                break;
            }
            word if !word.starts_with('-') => {
                dir = word;
                break;
            }
            _ => (),
        }
    }
    let root = Path::new(dir).canonicalize().ok()?;
    root.join("pside.json").is_file().then_some(root)
}

fn outside(path: &Path, project: Option<&Path>) -> bool {
    if !path.is_absolute() {
        return false;
    }
    match project {
        Some(root) => path.canonicalize().is_ok_and(|p| !p.starts_with(root)),
        None => true,
    }
}

fn browser_environment(cmd: &mut Command, project: Option<&Path>) -> Result<()> {
    super::pside_ui::browser_environment(cmd);
    if let Some(paths) = env::var_os("PATH") {
        let trusted = env::split_paths(&paths).filter(|p| outside(p, project));
        cmd.env("PATH", env::join_paths(trusted)?);
    }
    for key in [
        "CHROME",
        "WEBKIT",
        "PLAYWRIGHT_CORE",
        "PLAYWRIGHT_BROWSERS_PATH",
    ] {
        if let Some(value) = env::var_os(key) {
            if value.is_empty() || (key == "PLAYWRIGHT_BROWSERS_PATH" && value == "0") {
                continue;
            }
            ensure!(
                outside(Path::new(&value), project),
                "{key} must point to a trusted installation outside the project"
            );
        }
    }
    Ok(())
}

pub(super) fn run(verb: &str, args: &[String]) -> Result<()> {
    let (selected, pass) = split_sdk(args)?;
    let sdk = selected.or_else(||env::var_os("CLPSI_PSIDE_SDK").map(PathBuf::from))
        .or_else(bundled_sdk)
        .context("choose a trusted local PsiDE installation with --sdk /path/to/PsiDE or CLPSI_PSIDE_SDK")?;
    let (_, helper) = pside_build::trusted_sdk(&sdk)?;
    let node = pside_verify::node()?;
    let project = project_directory(&pass);
    ensure!(
        outside(&node, project.as_deref()) && outside(&helper, project.as_deref()),
        "choose a trusted Node installation and SDK outside the project"
    );
    let mut cmd = Command::new(node);
    // Keep the caller's directory so that relative project paths (including
    // the implicit '.') work. Never inherit Node preloads or clpsi credentials.
    cmd.env_clear()
        .stdin(Stdio::null())
        .arg(helper)
        .arg(verb)
        .args(pass);
    if verb == "test" {
        browser_environment(&mut cmd, project.as_deref())?;
    }
    let status = cmd.status().context("starting the installed PsiDE CLI")?;
    if !status.success() {
        // A partial audit and a violation have different machine-readable codes.
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn mac_layout_resolves_both_binaries() {
        let root = Path::new("PsiDE Preview.app/Contents/Resources");
        for bin in ["bin/clpsi", "lib/PsiDE/bin/clpsi"] {
            assert_eq!(resources(&root.join(bin)), Some(root));
        }
        assert_eq!(resources(Path::new("/tmp/project/bin/clpsi")), None);
    }
    #[cfg(unix)]
    #[test]
    fn only_the_explicit_sdk_is_consumed() {
        let args = words(&[
            "demo project",
            "--sdk",
            "/absolute sdk",
            "--list",
            "--",
            "--sdk=other",
        ]);
        let (sdk, args) = split_sdk(&args).unwrap();
        assert_eq!(sdk, Some(PathBuf::from("/absolute sdk")));
        assert_eq!(args, ["demo project", "--list", "--", "--sdk=other"]);
        for bad in [
            &["--sdk", "relative"][..],
            &["--sdk"],
            &["--sdk=/one", "--sdk=/two"],
        ] {
            assert!(split_sdk(&words(bad)).is_err());
        }
    }
    #[test]
    fn labels_cannot_set_sdk_or_select_project() {
        let args = words(&["--case", "--sdk=/project", "--", "./app"]);
        let (sdk, pass) = split_sdk(&args).unwrap();
        assert!(sdk.is_none());
        assert_eq!(pass, ["--case", "--sdk=/project", "--", "./app"]);
        let here = std::env::current_dir().unwrap();
        assert!(!outside(&here, Some(&here)));
        assert!(!outside(Path::new("./node"), None));
    }

    #[test]
    fn only_explicit_legacy_suites_use_the_plugin() {
        for args in [
            &[][..],
            &["."],
            &["./tickets"],
            &["missing"],
            &["--help"],
            &["tickets", "--list"],
            &["file"],
            &["file", "--sdk", "/trusted"],
        ] {
            assert!(!legacy(&words(args)));
        }
        if !Path::new("tickets").exists() {
            assert!(legacy(&words(&["tickets", "--report", "json"])));
        }
        if !Path::new("file").exists() {
            assert!(legacy(&words(&["file", "tests/chain.json"])));
        }
    }
}
