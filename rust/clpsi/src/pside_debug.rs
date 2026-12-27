use super::{pside_build, pside_profile, pside_verify};
use anyhow::{bail, ensure, Context, Result};
use clap::Parser;
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside debug",
    about = "Build and trace one local Wasm export with the project's Debug settings"
)]
struct Args {
    #[arg(help = "A local PsiDE project")]
    project: PathBuf,
    #[arg(long, help = "Relative compiled Wasm path, e.g. site/tables.wasm")]
    module: String,
    #[arg(long, help = "Name of a standalone Wasm export")]
    method: String,
    #[arg(
        long,
        default_value = "[]",
        help = r#"JSON array of numeric arguments, e.g. [13,6] or ["42n"]"#
    )]
    args: String,
    #[arg(
        long,
        value_name = "FILE:LINE",
        help = "Source path and positive line number"
    )]
    breakpoint: Option<String>,
    #[arg(
        long,
        env = "CLPSI_PSIDE_SDK",
        help = "Absolute path to your trusted local PsiDE installation"
    )]
    sdk: PathBuf,
}

fn project_path(path: &str) -> bool {
    !path.starts_with('-')
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

pub(super) fn check_module(path: &str) -> Result<()> {
    ensure!(
        project_path(path) && path.ends_with(".wasm") && !path.starts_with("source/"),
        "choose a relative .wasm path inside the build directory"
    );
    Ok(())
}

fn validate(args: &Args) -> Result<()> {
    check_module(&args.module)?;
    ensure!(
        !args.method.is_empty()
            && !args.method.starts_with('-')
            && !args.method.chars().any(char::is_control),
        "specify one exported method name"
    );
    ensure!(
        args.args.len() <= 64 * 1024
            && serde_json::from_str::<Vec<serde_json::Value>>(&args.args).is_ok(),
        "supply --args as a JSON array within 64 KiB"
    );
    if let Some(point) = &args.breakpoint {
        ensure!(
            point
                .rsplit_once(':')
                .is_some_and(|(path, line)| project_path(path)
                    && line.parse::<u32>().is_ok_and(|n| n > 0)
                    && line.bytes().all(|c| c.is_ascii_digit())),
            "use --breakpoint with a project path and line, e.g. services/demo.rs:14"
        );
    }
    Ok(())
}

fn run_bounded(cmd: &mut Command, deadline: Duration) -> Result<ExitStatus> {
    let mut child = cmd.spawn().context("starting the trusted PsiDE debugger")?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() < deadline => thread::sleep(Duration::from_millis(20)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                result?;
                bail!("debug session exceeded {} seconds", deadline.as_secs());
            }
        }
    }
}

pub(super) fn run(words: &[String]) -> Result<()> {
    let args = Args::parse_from(
        std::iter::once("clpsi pside debug").chain(words.iter().map(String::as_str)),
    );
    validate(&args)?;
    let (sdk, helper) = pside_build::trusted_sdk(&args.sdk)?;
    pside_profile::require_support(&sdk)?;
    let project = pside_build::source_dir(&args.project, &sdk, &helper)?;
    let node = pside_verify::node()?.canonicalize()?;
    ensure!(
        !node.starts_with(&project),
        "choose a Node installation outside the project"
    );
    let temp = pside_build::Scratch::new(&std::env::temp_dir().canonicalize()?)?;
    let source = temp.0.join("source");
    pside_build::snapshot(&project, &source, &mut (64 << 20), 0)?;
    let mut cmd = Command::new(node);
    let out = temp.0.join("debug.log");
    let log = std::fs::File::create_new(&out)?;
    cmd.env_clear()
        .env("PSIDE_BUILD_THREADS", "1")
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", pside_build::grant(&sdk)?))
        .arg(format!("--allow-fs-read={}", pside_build::grant(&source)?));
    if let Err(error) = pside_build::allow_cache(&mut cmd, &sdk, Some(&project)) {
        eprintln!("Compiler cache unavailable ({error}). Building clean.");
    }
    cmd.arg(helper)
        .arg("debug")
        .arg(&source)
        .arg("--module")
        .arg(args.module)
        .arg("--method")
        .arg(args.method)
        .arg("--args")
        .arg(args.args);
    if let Some(point) = args.breakpoint {
        cmd.arg("--breakpoint").arg(point);
    }
    let result = run_bounded(&mut cmd, Duration::from_secs(120))?;
    let mut bytes = Vec::new();
    std::fs::File::open(out)?
        .take(2 << 20)
        .read_to_end(&mut bytes)?;
    let output: String = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    if !result.success() {
        eprint!("{output}");
        bail!("debug session failed");
    }
    print!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_takes_one_wasm_target_and_no_host_authority() {
        let parse = |tail: &[&str]| {
            Args::try_parse_from(
                [
                    "debug",
                    "app",
                    "--sdk",
                    "/sdk",
                    "--module",
                    "site/demo.wasm",
                    "--method",
                    "run",
                ]
                .into_iter()
                .chain(tail.iter().copied()),
            )
        };
        let args = parse(&[]).unwrap();
        assert!(validate(&args).is_ok());
        assert_eq!(args.args, "[]");
        assert!(
            validate(&parse(&["--breakpoint", "src/demo.cpp:9", "--args", "[13,6]"]).unwrap())
                .is_ok()
        );
        for flag in [
            "--profile=release",
            "--network=any",
            "--sign",
            "--out=dir",
            "--module=site/demo.wasm",
            "--method=other",
        ] {
            assert!(parse(&[flag]).is_err(), "{flag}");
        }
        for flag in [
            "--args=15",
            "--args={}",
            "--breakpoint=/src/mod.rs:2",
            "--breakpoint=src/mod.rs:0",
            "--breakpoint=../file:1",
        ] {
            assert!(validate(&parse(&[flag]).unwrap()).is_err(), "{flag}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn time_limit_stops_the_child() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("10");
        assert!(run_bounded(&mut cmd, Duration::from_millis(10))
            .unwrap_err()
            .to_string()
            .contains("exceeded"));
    }
}
